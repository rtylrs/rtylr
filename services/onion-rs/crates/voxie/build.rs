use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

fn main() {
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
        "skip_serializing_if = \"Option::is_none\", skip_serializing_if = \"Vec::is_empty\"",
        "skip_serializing_if = \"Vec::is_empty\"",
    );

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
