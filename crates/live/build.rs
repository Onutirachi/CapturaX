//! Lists the compiled viewer scripts (`viewer/dist/*.js`) for the embedded page (research R7,
//! contracts/http.md "Static routes"): writes `$OUT_DIR/viewer_js.rs`, a table of
//! `("/js/<name>.js", include_bytes!(…))` sorted by path, which `src/assets.rs` includes.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../viewer/dist");

    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dist = manifest.join("../../viewer/dist");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&dist).expect("viewer/dist must exist (compiled by tsc, committed)") {
        let entry = entry.expect("viewer/dist entry");
        let name = entry
            .file_name()
            .into_string()
            .expect("viewer/dist names must be UTF-8");
        // Only plain top-level `.js` files: anything else would be left out of the page without a
        // word, so it stops the build instead.
        assert!(entry.path().is_file(), "viewer/dist/{name}: only files are embedded");
        let stem = name
            .strip_suffix(".js")
            .unwrap_or_else(|| panic!("viewer/dist/{name}: not a .js file"));
        assert!(
            !stem.is_empty()
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "viewer/dist/{name}: the name must be letters, digits, '-' or '_'"
        );
        names.push(name);
    }
    names.sort();

    let mut table =
        String::from("/// `/js/<name>.js` for each file of `viewer/dist`, sorted.\nconst JS: &[(&str, &[u8])] = &[\n");
    for name in &names {
        let file = dist.join(name);
        writeln!(
            table,
            "    ({:?}, include_bytes!({:?})),",
            format!("/js/{name}"),
            path_text(&file)
        )
        .unwrap();
    }
    table.push_str("];\n");

    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("viewer_js.rs"), table).expect("write viewer_js.rs");
}

fn path_text(path: &Path) -> String {
    path.to_str().expect("the viewer path must be UTF-8").to_owned()
}
