use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let contracts_root = manifest_dir.join("../../../../../voxie/gen/rust");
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
    let mut vec_fields = HashSet::new();
    for struct_match in struct_pattern.captures_iter(&original) {
        let body = struct_match
            .get(2)
            .map(|value| value.as_str())
            .unwrap_or("");
        for field_match in field_pattern.captures_iter(body) {
            let field_name = field_match.get(1).expect("field name").as_str();
            let field_type = field_match.get(2).expect("field type").as_str();
            if field_type.trim_start().starts_with("Vec<") {
                vec_fields.insert(field_name.to_string());
            }
        }
    }

    for field in &vec_fields {
        patched = patched.replace(
            &format!("if self.{field}.is_none() {{"),
            &format!("if self.{field}.is_empty() {{"),
        );
        patched = patched.replace(
            &format!("if let Some(value) = &self.{field} {{"),
            &format!("{{ let value = &self.{field};"),
        );
    }

    if patched != original {
        if let Err(error) = fs::write(path, patched) {
            panic!("failed to patch {}: {error}", path.display());
        }
    }
}
