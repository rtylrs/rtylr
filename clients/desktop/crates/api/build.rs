//! Generates typed models and service clients from `voxie/gen/openapi`.
//!
//! Output lands in OUT_DIR and is never committed, matching how the TypeScript
//! contracts are produced. Run `make -C voxie generate` first.

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let spec_root = manifest.join("../../../../voxie/gen/openapi");
    println!("cargo:rerun-if-changed={}", spec_root.display());
    println!("cargo:rerun-if-changed=build.rs");

    let mut specs = Vec::new();
    collect_specs(&spec_root, &spec_root, &mut specs);
    if specs.is_empty() {
        panic!(
            "no OpenAPI specs under {}; run `make -C voxie generate` first",
            spec_root.display()
        );
    }
    specs.sort();

    let mut gen = Generator::default();
    for (rel, path) in &specs {
        println!("cargo:rerun-if-changed={}", path.display());
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        gen.add_spec(rel, &doc);
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("contracts.rs");
    std::fs::write(out, gen.emit()).unwrap();
}

fn collect_specs(root: &Path, dir: &Path, out: &mut Vec<(Vec<String>, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_specs(root, &path, out);
        } else if path.file_name().is_some_and(|n| n == "openapi.json") {
            let rel = path
                .parent()
                .unwrap()
                .strip_prefix(root)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            out.push((rel, path));
        }
    }
}

#[derive(Default)]
struct Module {
    items: Vec<String>,
    names: BTreeSet<String>,
    children: BTreeMap<String, Module>,
}

impl Module {
    fn at(&mut self, path: &[String]) -> &mut Module {
        let mut m = self;
        for seg in path {
            m = m.children.entry(seg.clone()).or_default();
        }
        m
    }

    fn emit(&self, out: &mut String) {
        for item in &self.items {
            out.push_str(item);
            out.push('\n');
        }
        for (name, child) in &self.children {
            let _ = writeln!(out, "pub mod {} {{", module_ident(name));
            child.emit(out);
            out.push_str("}\n");
        }
    }
}

#[derive(Default)]
struct Generator {
    root: Module,
    schemas_seen: BTreeSet<String>,
}

fn split_schema_name(full: &str) -> (Vec<String>, String) {
    let mut parts: Vec<String> = full.split('.').map(str::to_string).collect();
    let name = parts.pop().unwrap();
    if parts.is_empty() {
        parts.push("shared".into());
    }
    (parts, type_ident(&name))
}

fn type_path(full: &str) -> String {
    let (ns, name) = split_schema_name(full);
    let mut p = String::from("crate::contracts");
    for seg in ns {
        p.push_str("::");
        p.push_str(&module_ident(&seg));
    }
    p.push_str("::");
    p.push_str(&name);
    p
}

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "else", "enum", "extern", "false", "fn", "for", "if",
    "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static",
    "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn",
    "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof", "unsized",
    "virtual", "yield", "try", "gen",
];

fn sanitize(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    s
}

fn module_ident(raw: &str) -> String {
    let s = sanitize(&raw.to_lowercase());
    if matches!(s.as_str(), "self" | "super" | "crate" | "Self") {
        format!("{s}_")
    } else if KEYWORDS.contains(&s.as_str()) {
        format!("r#{s}")
    } else {
        s
    }
}

fn field_ident(raw: &str) -> String {
    let s = sanitize(&snake(raw));
    if matches!(s.as_str(), "self" | "super" | "crate") {
        format!("{s}_")
    } else if KEYWORDS.contains(&s.as_str()) {
        format!("r#{s}")
    } else {
        s
    }
}

fn type_ident(raw: &str) -> String {
    let s = sanitize(raw);
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => "_".into(),
    }
}

fn snake(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let prev_lower =
                i > 0 && (chars[i - 1].is_ascii_lowercase() || chars[i - 1].is_ascii_digit());
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            let prev_upper = i > 0 && chars[i - 1].is_ascii_uppercase();
            if i > 0 && (prev_lower || (prev_upper && next_lower)) && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn pascal(s: &str) -> String {
    snake(s)
        .split('_')
        .filter(|p| !p.is_empty())
        .map(type_ident)
        .collect()
}

fn doc_comment(desc: Option<&Value>, indent: &str) -> String {
    let Some(d) = desc.and_then(Value::as_str) else {
        return String::new();
    };
    let mut s = String::new();
    for line in d.lines().take(6) {
        let _ = writeln!(s, "{indent}/// {}", line.trim().replace("*/", "* /"));
    }
    s
}

/// Rust type for a schema. `int64` strings decode into `Int64`, which accepts
/// both the string and the number form the backend emits.
fn rust_type(schema: &Value) -> String {
    let Some(obj) = schema.as_object() else {
        return "serde_json::Value".into();
    };
    if let Some(r) = obj.get("$ref").and_then(Value::as_str) {
        return type_path(r.trim_start_matches("#/components/schemas/"));
    }
    if let Some(all) = obj.get("allOf").and_then(Value::as_array) {
        if all.len() == 1 {
            return rust_type(&all[0]);
        }
        return "serde_json::Value".into();
    }
    let format = obj.get("format").and_then(Value::as_str);
    match obj.get("type").and_then(Value::as_str) {
        Some("string") => match format {
            Some("int64") => "crate::wire::Int64".into(),
            Some("binary") => "Vec<u8>".into(),
            _ => "String".into(),
        },
        Some("integer") => match format {
            Some("int32") => "i32".into(),
            _ => "i64".into(),
        },
        Some("number") => "f64".into(),
        Some("boolean") => "bool".into(),
        Some("array") => format!(
            "Vec<{}>",
            obj.get("items")
                .map(rust_type)
                .unwrap_or_else(|| "serde_json::Value".into())
        ),
        Some("object") => match obj.get("additionalProperties") {
            Some(ap) if ap.is_object() => {
                format!("std::collections::BTreeMap<String, {}>", rust_type(ap))
            }
            _ => "serde_json::Value".into(),
        },
        _ => "serde_json::Value".into(),
    }
}

impl Generator {
    fn add_spec(&mut self, rel: &[String], doc: &Value) {
        if let Some(schemas) = doc
            .pointer("/components/schemas")
            .and_then(Value::as_object)
        {
            for (name, schema) in schemas {
                if self.schemas_seen.insert(name.clone()) {
                    self.add_schema(name, schema);
                }
            }
        }
        if let Some(paths) = doc.get("paths").and_then(Value::as_object) {
            self.add_services(rel, paths);
        }
    }

    fn add_schema(&mut self, full: &str, schema: &Value) {
        let (ns, name) = split_schema_name(full);
        let module = self.root.at(&ns);
        module.names.insert(name.clone());
        let obj = schema.as_object();
        let props = obj
            .and_then(|o| o.get("properties"))
            .and_then(Value::as_object);
        let is_object =
            obj.is_some_and(|o| o.get("type").and_then(Value::as_str) == Some("object"));
        let mut s = doc_comment(obj.and_then(|o| o.get("description")), "");
        if !is_object && props.is_none() {
            let _ = writeln!(s, "pub type {name} = {};", rust_type(schema));
            module.items.push(s);
            return;
        }
        let required: BTreeSet<&str> = obj
            .and_then(|o| o.get("required"))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        s.push_str("#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]\n#[serde(default)]\n");
        let _ = writeln!(s, "pub struct {name} {{");
        let mut used = BTreeSet::new();
        for (wire, prop) in props.into_iter().flatten() {
            let mut ident = field_ident(wire);
            while !used.insert(ident.clone()) {
                ident.push('_');
            }
            s.push_str(&doc_comment(prop.get("description"), "    "));
            let bare = ident.trim_start_matches("r#");
            if bare != wire {
                let _ = writeln!(s, "    #[serde(rename = \"{wire}\")]");
            }
            let ty = rust_type(prop);
            if required.contains(wire.as_str()) {
                let _ = writeln!(s, "    pub {ident}: {ty},");
            } else {
                let _ = writeln!(s, "    #[serde(skip_serializing_if = \"Option::is_none\")]");
                let _ = writeln!(s, "    pub {ident}: Option<{ty}>,");
            }
        }
        s.push_str("}\n");
        module.items.push(s);
    }

    fn add_services(&mut self, rel: &[String], paths: &Map<String, Value>) {
        // Services group by OpenAPI tag; each method keeps its contract name.
        let mut services: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut queries = Vec::new();
        let module_names = self.root.at(rel).names.clone();
        let mut query_names = BTreeSet::new();
        for (path, item) in paths {
            let Some(item) = item.as_object() else {
                continue;
            };
            for method in ["get", "post", "put", "patch", "delete"] {
                let Some(op) = item.get(method) else { continue };
                let op_id = op
                    .get("operationId")
                    .and_then(Value::as_str)
                    .unwrap_or("Service_op");
                let (tag, op_name) = op_id.split_once('_').unwrap_or(("Service", op_id));
                let tag = op
                    .get("tags")
                    .and_then(|t| t.get(0))
                    .and_then(Value::as_str)
                    .unwrap_or(tag);
                let fn_name = field_ident(op_name);
                let mut query_ty = format!("{}Query", pascal(op_name));
                if module_names.contains(&query_ty) || query_names.contains(&query_ty) {
                    query_ty = format!("{}{}Query", type_ident(tag), pascal(op_name));
                }
                let (method_src, query_src) = operation(path, method, op, &fn_name, &query_ty);
                if let Some(q) = query_src {
                    query_names.insert(query_ty);
                    queries.push(q);
                }
                services
                    .entry(tag.to_string())
                    .or_default()
                    .push(method_src);
            }
        }
        let module = self.root.at(rel);
        module.items.extend(queries);
        for (tag, methods) in services {
            let ty = format!("{}Client", type_ident(&tag));
            let mut s = String::new();
            let _ = writeln!(
                s,
                "#[derive(Clone, Copy)]\npub struct {ty}<'a>(pub &'a crate::Client);"
            );
            let _ = writeln!(s, "impl<'a> {ty}<'a> {{");
            for m in methods {
                s.push_str(&m);
            }
            s.push_str("}\n");
            module.items.push(s);
        }
    }

    fn emit(&self) -> String {
        let mut out = String::from(
            "// Code generated by rtylr-api/build.rs from voxie OpenAPI. DO NOT EDIT.\n",
        );
        self.root.emit(&mut out);
        out
    }
}

fn operation(
    path: &str,
    method: &str,
    op: &Value,
    fn_name: &str,
    query_ty: &str,
) -> (String, Option<String>) {
    let params: Vec<&Map<String, Value>> = op
        .get("parameters")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default();
    let path_params: Vec<&Map<String, Value>> = params
        .iter()
        .copied()
        .filter(|p| p["in"] == "path")
        .collect();
    let query_params: Vec<&Map<String, Value>> = params
        .iter()
        .copied()
        .filter(|p| p["in"] == "query")
        .collect();

    let mut args = String::new();
    let mut fmt_path = String::new();
    let mut fmt_args = Vec::new();
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        let end = rest[start..]
            .find('}')
            .map(|e| start + e)
            .unwrap_or(rest.len() - 1);
        fmt_path.push_str(&rest[..start].replace('{', "{{").replace('}', "}}"));
        fmt_path.push_str("{}");
        let name = &rest[start + 1..end];
        fmt_args.push(format!("crate::wire::encode_path(&{})", field_ident(name)));
        rest = &rest[end + 1..];
    }
    fmt_path.push_str(&rest.replace('{', "{{").replace('}', "}}"));
    for p in &path_params {
        let name = p["name"].as_str().unwrap_or("id");
        let _ = write!(args, ", {}: impl std::fmt::Display", field_ident(name));
    }

    let mut query_src = None;
    let query_arg = if query_params.is_empty() {
        "&[]".to_string()
    } else {
        let mut s = String::from(
            "#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]\n",
        );
        let _ = writeln!(s, "pub struct {query_ty} {{");
        let mut pairs = String::new();
        for p in &query_params {
            let wire = p["name"].as_str().unwrap_or("q");
            let ident = field_ident(wire);
            s.push_str(&doc_comment(p.get("description"), "    "));
            let ty = p
                .get("schema")
                .map(rust_type)
                .unwrap_or_else(|| "String".into());
            let _ = writeln!(s, "    pub {ident}: Option<{ty}>,");
            let _ = writeln!(
                pairs,
                "        if let Some(v) = &self.{ident} {{ q.push((\"{wire}\", v.to_string())); }}"
            );
        }
        s.push_str("}\n");
        let _ = writeln!(s, "impl crate::wire::ToQuery for {query_ty} {{");
        let _ = writeln!(
            s,
            "    fn to_query(&self) -> Vec<(&'static str, String)> {{"
        );
        s.push_str("        let mut q = Vec::new();\n");
        s.push_str(&pairs);
        s.push_str("        q\n    }\n}\n");
        query_src = Some(s);
        let _ = write!(args, ", query: &{query_ty}");
        "&crate::wire::ToQuery::to_query(query)".to_string()
    };

    let body_schema = op.pointer("/requestBody/content/application~1json/schema");
    let binary_body = op.pointer("/requestBody/content/*~1*/schema").is_some();
    let body_arg = if let Some(schema) = body_schema {
        let _ = write!(args, ", body: &{}", rust_type(schema));
        "crate::Body::Json(serde_json::to_value(body).map_err(crate::ApiError::encode)?)"
    } else if binary_body {
        args.push_str(", body: Vec<u8>");
        "crate::Body::Bytes(body)"
    } else {
        "crate::Body::None"
    };

    let ok = op.pointer("/responses/200/content/application~1json/schema");
    let binary_ok = op.pointer("/responses/200/content/*~1*/schema").is_some();
    let (ret, call) = if let Some(schema) = ok {
        (rust_type(schema), "send_json")
    } else if binary_ok {
        ("Vec<u8>".to_string(), "send_bytes")
    } else {
        ("serde_json::Value".to_string(), "send_json")
    };

    let mut s = doc_comment(op.get("description").or(op.get("summary")), "    ");
    let _ = writeln!(s, "    /// `{} {}`", method.to_uppercase(), path);
    let _ = writeln!(
        s,
        "    pub fn {fn_name}(&self{args}) -> Result<{ret}, crate::ApiError> {{"
    );
    let path_expr = if fmt_args.is_empty() {
        format!("\"{fmt_path}\".to_string()")
    } else {
        format!("format!(\"{fmt_path}\", {})", fmt_args.join(", "))
    };
    let _ = writeln!(
        s,
        "        self.0.{call}(crate::Method::{}, &{path_expr}, {query_arg}, {body_arg})",
        type_ident(method)
    );
    s.push_str("    }\n");
    (s, query_src)
}
