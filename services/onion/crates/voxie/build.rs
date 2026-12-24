use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

fn main() {
    println!("cargo:rerun-if-changed=../../../../voxie/gen/rust");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let contracts_root = manifest_dir.join("../../../../voxie/gen/rust");
    if !contracts_root.exists() {
        panic!(
            "generated Rust contracts are missing at {}; run `make -C voxie generate` first",
            contracts_root.display()
        );
    }
    patch_tree(&contracts_root);
}

fn patch_tree(root: &Path) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            if child.is_dir() {
                stack.push(child);
            } else if child.file_name().and_then(|name| name.to_str()) == Some("types.rs") {
                patch_types_file(&child);
            }
        }
    }
}

fn patch_types_file(path: &Path) {
    let Ok(original) = fs::read_to_string(path) else {
        return;
    };
    let mut patched = original.replace(
        "skip_serializing_if = \"Option::is_none\",\n        skip_serializing_if = \"Vec::is_empty\"",
        "skip_serializing_if = \"Vec::is_empty\"",
    ).replace(
        "skip_serializing_if = \"Option::is_none\", skip_serializing_if = \"Vec::is_empty\"",
        "skip_serializing_if = \"Vec::is_empty\"",
    );
    patched = patch_serde_omissions(&patched);

    let struct_pattern = Regex::new(r"(?s)pub struct (\w+) \{(.*?)\n\}").expect("struct regex");
    let field_pattern = Regex::new(r"(?m)pub (\w+): ([^,\n]+),").expect("field regex");
    let mut vec_fields_by_struct: HashMap<String, HashSet<String>> = HashMap::new();
    for struct_match in struct_pattern.captures_iter(&original) {
        let struct_name = struct_match
            .get(1)
            .expect("struct name")
            .as_str()
            .to_string();
        let body = struct_match
            .get(2)
            .map(|value| value.as_str())
            .unwrap_or("");
        let mut fields = HashSet::new();
        for field_match in field_pattern.captures_iter(body) {
            let field_name = field_match.get(1).expect("field name").as_str();
            let field_type = field_match.get(2).expect("field type").as_str();
            if field_type.trim_start().starts_with("Vec<") {
                fields.insert(field_name.to_string());
            }
        }
        if !fields.is_empty() {
            vec_fields_by_struct.insert(struct_name, fields);
        }
    }

    for (struct_name, fields) in vec_fields_by_struct {
        let validate_pattern = Regex::new(&format!(
            r"(?s)impl {struct_name} \{{\n    pub fn validate\(&self\) -> Result<\(\), ValidationError> \{{.*?\n    \}}\n\}}"
        ))
        .expect("validate regex");
        let Some(found) = validate_pattern.find(&patched) else {
            continue;
        };
        let start = found.start();
        let end = found.end();
        let mut block = patched[start..end].to_string();
        for field in fields {
            block = block.replace(
                &format!("if self.{field}.is_none() {{"),
                &format!("if self.{field}.is_empty() {{"),
            );
            block = block.replace(
                &format!("if let Some(value) = &self.{field} {{"),
                &format!("{{ let value = &self.{field};"),
            );
        }
        patched.replace_range(start..end, &block);
    }

    if patched != original {
        if let Err(error) = fs::write(path, patched) {
            panic!("failed to patch {}: {error}", path.display());
        }
    }
}

fn skip_function_for_type(type_name: &str) -> Option<&'static str> {
    if type_name.starts_with("Vec<") {
        return Some("Vec::is_empty");
    }
    match type_name {
        "String" => Some("String::is_empty"),
        "bool" => Some("__onk_is_false"),
        "i8" => Some("__onk_is_zero_i8"),
        "i16" => Some("__onk_is_zero_i16"),
        "i32" => Some("__onk_is_zero_i32"),
        "i64" => Some("__onk_is_zero_i64"),
        "u8" => Some("__onk_is_zero_u8"),
        "u16" => Some("__onk_is_zero_u16"),
        "u32" => Some("__onk_is_zero_u32"),
        "u64" => Some("__onk_is_zero_u64"),
        "usize" => Some("__onk_is_zero_usize"),
        "isize" => Some("__onk_is_zero_isize"),
        "f32" => Some("__onk_is_zero_f32"),
        "f64" => Some("__onk_is_zero_f64"),
        _ => None,
    }
}

fn patch_serde_omissions(content: &str) -> String {
    let field_attribute = Regex::new(
        r"(?m)^    #\[serde\(([^\n]*)\)\]\n    pub ((?:r#)?\w+):(?: |\n        )([^,\n]+),\n",
    )
    .expect("serde field regex");
    let mut output = String::with_capacity(content.len() + 1024);
    let mut last = 0;
    let mut helpers = HashSet::new();
    for captures in field_attribute.captures_iter(content) {
        let whole = captures.get(0).expect("whole match");
        let attr = captures.get(1).expect("attr").as_str();
        let type_name = captures.get(3).expect("type").as_str().trim();
        output.push_str(&content[last..whole.start()]);
        last = whole.end();

        if !attr.contains("skip_serializing_if") && type_name.starts_with("Option<") {
            output.push_str(&format!(
                "    #[serde({attr}, skip_serializing_if = \"Option::is_none\")]\n    pub {}: {},\n",
                captures.get(2).expect("pub field").as_str(),
                captures.get(3).expect("type").as_str()
            ));
            continue;
        }
        let should_skip = !attr.contains("skip_serializing_if")
            && !attr.contains("with = \"serde_i64_string\"")
            && !attr.contains("with = \"serde_u64_string\"")
            && !type_name.starts_with("Option<")
            && !type_name.starts_with("std::collections::HashMap")
            && !type_name.starts_with("std::collections::BTreeMap")
            && !type_name.starts_with("Box<");
        if should_skip {
            if let Some(skip_fn) = skip_function_for_type(type_name) {
                output.push_str(&format!(
                    "    #[serde({attr}, skip_serializing_if = \"{skip_fn}\")]\n    pub {}: {},\n",
                    captures.get(2).expect("pub field").as_str(),
                    captures.get(3).expect("type").as_str()
                ));
                helpers.insert(skip_fn);
                continue;
            }
        }
        output.push_str(&content[whole.start()..whole.end()]);
    }
    output.push_str(&content[last..]);

    if !helpers.is_empty() && !output.contains("fn __onk_is_false(") {
        output.push_str(
            "\n#[allow(dead_code)]\nfn __onk_is_false(value: &bool) -> bool {\n    !*value\n}\n",
        );
    }
    for (suffix, type_name) in [
        ("i8", "i8"),
        ("i16", "i16"),
        ("i32", "i32"),
        ("i64", "i64"),
        ("u8", "u8"),
        ("u16", "u16"),
        ("u32", "u32"),
        ("u64", "u64"),
        ("usize", "usize"),
        ("isize", "isize"),
        ("f32", "f32"),
        ("f64", "f64"),
    ] {
        let helper = format!("__onk_is_zero_{suffix}");
        if helpers.contains(helper.as_str()) && !output.contains(&format!("fn {helper}(")) {
            output.push_str(&format!(
                "#[allow(dead_code)]\nfn {helper}(value: &{type_name}) -> bool {{\n    *value == 0 as {type_name}\n}}\n"
            ));
        }
    }
    output
}
