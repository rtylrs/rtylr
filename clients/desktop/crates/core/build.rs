//! Embeds the locale JSON the web Portal ships, plus desktop-only namespaces,
//! so translations have one source of truth. Each file's name is its
//! namespace, exactly as in `clients/app/src/shared/services/i18next.ts`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const LANGS: &[&str] = &["en", "fr", "ar"];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let clients = manifest.join("../../..").canonicalize().unwrap();
    let mut roots = vec![
        clients.join("app/src/locales"),
        clients.join("desktop/locales"),
    ];
    if let Ok(entries) = std::fs::read_dir(clients.join("app/src/modules")) {
        let mut modules: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("locales"))
            .collect();
        modules.sort();
        roots.extend(modules.into_iter().filter(|p| p.is_dir()));
    }

    let mut out = String::from("pub(crate) static LOCALE_FILES: &[(&str, &str, &str)] = &[\n");
    for root in &roots {
        println!("cargo:rerun-if-changed={}", root.display());
        for lang in LANGS {
            for file in json_files(&root.join(lang)) {
                println!("cargo:rerun-if-changed={}", file.display());
                let ns = file.file_stem().unwrap().to_string_lossy();
                let _ = writeln!(
                    out,
                    "    ({lang:?}, {ns:?}, include_str!({:?})),",
                    file.display().to_string()
                );
            }
        }
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("locales.rs");
    std::fs::write(dest, out).unwrap();
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
}
