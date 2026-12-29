use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt" | "md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    paths.sort();

    for p in paths {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            collect_files(base, &p, out);
        } else if p.is_file() {
            let Ok(rel) = p.strip_prefix(base) else {
                continue;
            };
            let rel_posix = rel.to_string_lossy().replace('\\', "/");
            let mime = mime_for_path(&p).to_string();
            let abs = fs::canonicalize(&p).unwrap_or(p);
            out.push((rel_posix, mime, abs));
        }
    }
}

fn write_asset_table(
    out: &mut fs::File,
    const_name: &str,
    items: &[(String, String, PathBuf)],
) -> std::io::Result<()> {
    writeln!(
        out,
        "pub static {const_name}: &[(&str, &str, &[u8])] = &["
    )?;
    for (rel, mime, abs) in items {
        let abs_str = abs.to_string_lossy();
        writeln!(
            out,
            "    ({rel:?}, {mime:?}, include_bytes!({abs_str:?})),"
        )?;
    }
    writeln!(out, "];")?;
    Ok(())
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=dist");
    println!("cargo:rerun-if-changed=../docs/assets");

    let dist_dir = manifest_dir.join("dist");
    let mut dist_items = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut dist_items);
    }

    let docs_assets_dir = manifest_dir.join("../docs/assets");
    let mut doc_items = Vec::new();
    if docs_assets_dir.is_dir() {
        collect_files(&docs_assets_dir, &docs_assets_dir, &mut doc_items);
    }

    let dest = out_dir.join("embedded_assets.rs");
    let mut file = fs::File::create(&dest).expect("create embedded_assets.rs");
    write_asset_table(&mut file, "DIST_ASSETS", &dist_items).expect("write DIST_ASSETS");
    write_asset_table(&mut file, "DOC_ASSETS", &doc_items).expect("write DOC_ASSETS");
}
