//! The viewer page embedded in the binary (research R7, contracts/http.md "Static routes"): a fixed
//! table of paths, each with its bytes and type. Nothing maps to a file at run time: a path is
//! found only when it is one of the table's exactly (no decoding, no `..`, no prefix match).

/// One embedded file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    pub bytes: &'static [u8],
    /// The `Content-Type` header's value.
    pub content_type: &'static str,
}

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css";
const JS_TYPE: &str = "text/javascript";
const JSON: &str = "application/json";
const SVG: &str = "image/svg+xml";
const FONT: &str = "font/ttf";

/// The routes not made at build time.
const FIXED: &[(&str, &str, &[u8])] = &[
    ("/", HTML, include_bytes!("../../../viewer/index.html")),
    ("/style.css", CSS, include_bytes!("../../../viewer/style.css")),
    ("/lang/en.json", JSON, include_bytes!("../../../viewer/lang/en.json")),
    (
        "/lang/pt-BR.json",
        JSON,
        include_bytes!("../../../viewer/lang/pt-BR.json"),
    ),
    (
        "/logo-light.svg",
        SVG,
        include_bytes!("../../../brand/CapturaX-light.svg"),
    ),
    (
        "/logo-dark.svg",
        SVG,
        include_bytes!("../../../brand/CapturaX-dark.svg"),
    ),
    ("/x.svg", SVG, include_bytes!("../../../brand/X.svg")),
    ("/favicon.svg", SVG, include_bytes!("../../../brand/X.svg")),
    // The app's font (FR-026).
    (
        "/inter.ttf",
        FONT,
        include_bytes!("../../../app/ui/assets/fonts/Inter.ttf"),
    ),
];

// `JS`: the compiled scripts, listed by build.rs.
include!(concat!(env!("OUT_DIR"), "/viewer_js.rs"));

/// The embedded file at exactly `path` (the request's path without its query).
pub fn lookup(path: &str) -> Option<Asset> {
    let fixed = FIXED
        .iter()
        .find(|(p, ..)| *p == path)
        .map(|&(_, content_type, bytes)| Asset { bytes, content_type });
    fixed.or_else(|| {
        JS.iter().find(|(p, _)| *p == path).map(|&(_, bytes)| Asset {
            bytes,
            content_type: JS_TYPE,
        })
    })
}

/// Every embedded path, for the server's tests.
pub fn paths() -> impl Iterator<Item = &'static str> {
    FIXED.iter().map(|(p, ..)| *p).chain(JS.iter().map(|(p, _)| *p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_has_its_type_and_bytes() {
        let cases = [
            ("/", HTML, &include_bytes!("../../../viewer/index.html")[..]),
            ("/style.css", CSS, include_bytes!("../../../viewer/style.css")),
            ("/js/main.js", JS_TYPE, include_bytes!("../../../viewer/dist/main.js")),
            ("/lang/en.json", JSON, include_bytes!("../../../viewer/lang/en.json")),
            (
                "/lang/pt-BR.json",
                JSON,
                include_bytes!("../../../viewer/lang/pt-BR.json"),
            ),
            (
                "/logo-light.svg",
                SVG,
                include_bytes!("../../../brand/CapturaX-light.svg"),
            ),
            (
                "/logo-dark.svg",
                SVG,
                include_bytes!("../../../brand/CapturaX-dark.svg"),
            ),
            ("/x.svg", SVG, include_bytes!("../../../brand/X.svg")),
            ("/favicon.svg", SVG, include_bytes!("../../../brand/X.svg")),
            (
                "/inter.ttf",
                FONT,
                include_bytes!("../../../app/ui/assets/fonts/Inter.ttf"),
            ),
        ];
        for (path, content_type, bytes) in cases {
            let asset = lookup(path).unwrap_or_else(|| panic!("{path} not embedded"));
            assert_eq!(asset.content_type, content_type, "{path}");
            assert_eq!(asset.bytes, bytes, "{path}");
        }
    }

    #[test]
    fn every_compiled_script_is_embedded() {
        let dist = concat!(env!("CARGO_MANIFEST_DIR"), "/../../viewer/dist");
        let mut on_disk: Vec<String> = std::fs::read_dir(dist)
            .unwrap()
            .map(|e| format!("/js/{}", e.unwrap().file_name().into_string().unwrap()))
            .collect();
        on_disk.sort();
        let embedded: Vec<&str> = JS.iter().map(|(p, _)| *p).collect();
        assert_eq!(embedded, on_disk);
        for path in &on_disk {
            assert_eq!(lookup(path).unwrap().content_type, JS_TYPE);
        }
    }

    #[test]
    fn only_exact_paths_are_found() {
        for path in [
            "",
            "/index.html",
            "//",
            "/style.css/",
            "/style.cs",
            "/Style.css",
            "/STYLE.CSS",
            "/style.css?x=1",
            "/style.css%00",
            "/./style.css",
            "/js/../style.css",
            "/js/../../Cargo.toml",
            "/../viewer/style.css",
            "/js/",
            "/js/main",
            "/js/main.js/",
            "/js/main.ts",
            "/js/../dist/main.js",
            "/js/%6Dain.js",
            "/js//main.js",
            "/lang/",
            "/lang/pt-br.json",
            "/lang/fr.json",
            "/lang/en.json.bak",
            "/brand/X.svg",
            "/X.svg",
            "/main.js",
            "/dist/main.js",
            "\\style.css",
            "style.css",
        ] {
            assert_eq!(lookup(path), None, "{path:?}");
        }
    }

    #[test]
    fn paths_are_unique_and_rooted() {
        let mut all: Vec<&str> = paths().collect();
        assert!(
            all.iter()
                .all(|p| p.starts_with('/') && !p.contains("..") && !p.contains('\\'))
        );
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }
}
