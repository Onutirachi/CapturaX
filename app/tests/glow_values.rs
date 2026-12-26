//! The viewer page's ambient light repeats the app's (direct link FR-027): its constants in
//! `viewer/src/glow.ts` must match `app/src/render/glow.rs` (code structure FR-012, research R2).
//!
//! The app is a binary and the viewer is TypeScript, so both files are read as text. Each failure
//! names the constant and both values.

use std::fs;
use std::path::Path;

/// A viewer constant, the app constant it repeats, and how the app's value reads as a number.
struct Pair {
    viewer: &'static str,
    app: &'static str,
    read: Read,
}

enum Read {
    /// A plain number (`2.0`) or a list (`[0.2126, 0.7152, 0.0722]`).
    Number,
    /// `Duration::from_millis(n)`, compared with the viewer's milliseconds.
    Millis,
    /// One side of the last size in a list of `(width, height)`.
    LastSize { height: bool },
}

const PAIRS: &[Pair] = &[
    Pair {
        viewer: "FIELD_WIDTH",
        app: "CHAIN",
        read: Read::LastSize { height: false },
    },
    Pair {
        viewer: "FIELD_HEIGHT",
        app: "CHAIN",
        read: Read::LastSize { height: true },
    },
    Pair {
        viewer: "TAU_MS",
        app: "TAU",
        read: Read::Millis,
    },
    Pair {
        viewer: "MAX_STEP_MS",
        app: "MAX_STEP",
        read: Read::Millis,
    },
    Pair {
        viewer: "UPDATE_MS",
        app: "UPDATE_INTERVAL",
        read: Read::Millis,
    },
    Pair {
        viewer: "BLUR_SIGMA",
        app: "BLUR_SIGMA",
        read: Read::Number,
    },
    Pair {
        viewer: "SATURATION",
        app: "SATURATION",
        read: Read::Number,
    },
    Pair {
        viewer: "LIFT",
        app: "LIFT",
        read: Read::Number,
    },
    Pair {
        viewer: "ALPHA",
        app: "ALPHA",
        read: Read::Number,
    },
    Pair {
        viewer: "EDGE_GROW",
        app: "EDGE_GROW",
        read: Read::Number,
    },
    Pair {
        viewer: "WEIGHTS",
        app: "WEIGHTS",
        read: Read::Number,
    },
];

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The text after `= ` up to `;` of the first `const <name>` (TypeScript `const NAME = ...;`,
/// Rust `const NAME: T = ...;`).
fn value<'a>(source: &'a str, name: &str) -> Option<&'a str> {
    source.lines().find_map(|line| {
        let rest = line.trim_start();
        let rest = rest.strip_prefix("export ").unwrap_or(rest);
        let rest = rest.strip_prefix("pub ").unwrap_or(rest);
        let rest = rest.strip_prefix("const ")?.strip_prefix(name)?;
        if !rest.starts_with([' ', ':']) {
            return None;
        }
        let (_, value) = rest.split_once('=')?;
        Some(value.trim().trim_end_matches(';').trim())
    })
}

/// Every number in `text`, in order (`[0.2126, 0.7152]`, `(32, 18)`, `2.0`).
fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter(|s| !s.is_empty() && s.chars().any(|c| c.is_ascii_digit()))
        .map(|s| s.parse().unwrap_or_else(|e| panic!("{s:?}: {e}")))
        .collect()
}

#[test]
fn the_viewer_glow_repeats_the_app_glow() {
    let viewer = read("viewer/src/glow.ts");
    let app = read("app/src/render/glow.rs");
    let mut wrong = Vec::new();
    for pair in PAIRS {
        let theirs =
            value(&viewer, pair.viewer).unwrap_or_else(|| panic!("viewer/src/glow.ts: no constant {}", pair.viewer));
        let ours = value(&app, pair.app).unwrap_or_else(|| panic!("app/src/render/glow.rs: no constant {}", pair.app));
        let expected = match pair.read {
            Read::Number => numbers(ours),
            Read::Millis => {
                let millis = ours
                    .strip_prefix("Duration::from_millis(")
                    .unwrap_or_else(|| panic!("{}: not Duration::from_millis: {ours}", pair.app));
                numbers(millis)
            }
            Read::LastSize { height } => {
                let all = numbers(ours);
                let last = all.chunks(2).last().unwrap_or_else(|| panic!("{}: no sizes", pair.app));
                vec![last[usize::from(height)]]
            }
        };
        let found = numbers(theirs);
        if found != expected {
            wrong.push(format!(
                "{} = {found:?} in the viewer, {} = {expected:?} in the app",
                pair.viewer, pair.app
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "the viewer's glow differs from the app's:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn the_reader_finds_constants_and_numbers() {
    let source = "export const A = 15;\nconst AB: f32 = 2.0;\n    const W: [f32; 2] = [0.5, -1];";
    assert_eq!(value(source, "A"), Some("15"));
    assert_eq!(value(source, "AB"), Some("2.0"));
    assert_eq!(numbers(value(source, "W").unwrap()), [0.5, -1.0]);
    assert_eq!(value(source, "B"), None);
}
