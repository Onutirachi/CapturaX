//! The viewer page looks as the app (design system FR-012, research R6): the values at the top of
//! `viewer/style.css` have the names and the values of `app/ui/theme.slint`, in the light theme and in both
//! dark blocks, and no rule below them writes a color or a measure by hand.
//!
//! The page and the app share no code, so both files are read as text. Each failure names the line, the
//! value and what to use.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The page's own names, each with why the app has no such one.
const OWN: &[(&str, &str)] = &[
    (
        "elevation",
        "the shadow of a raised surface, an image in the app (app/src/shadows.rs)",
    ),
    (
        "watermark",
        "the tone behind the video, drawn by the app's renderer (app/src/render/)",
    ),
    ("video-shadow", "the video's shadow, drawn by the app's renderer"),
    ("on-black-watermark", "the watermark over the black background"),
    ("on-black-video-shadow", "the video's shadow over the black background"),
    ("font", "the app's font with the browser's in its place"),
];

/// The rules that keep a measure of their own: selector, property, reason. An entry that matches nothing fails.
const EXCEPTIONS: &[(&str, &str, &str)] = &[(
    ".debug",
    "font",
    "the delay measurement aid (`?debug`): large enough to read on a photo",
)];

/// The properties whose measures come from the names.
const MEASURED: &[&str] = &["border-radius", "font", "font-size", "gap", "padding"];

struct Declaration {
    /// The `@media` conditions and the selector.
    media: String,
    selector: String,
    property: String,
    value: String,
    line: usize,
}

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// The style sheet without its comments, their lines kept.
fn without_comments(css: &str) -> String {
    let mut plain = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        plain.push_str(&rest[..start]);
        let end = rest[start..].find("*/").map_or(rest.len(), |i| start + i + 2);
        plain.extend(rest[start..end].chars().filter(|c| *c == '\n'));
        rest = &rest[end..];
    }
    plain.push_str(rest);
    plain
}

/// Every declaration, in order. Enough of CSS for one file written by hand: blocks, `@` rules around them,
/// `property: value;`.
fn declarations(css: &str) -> Vec<Declaration> {
    let mut found = Vec::new();
    let mut open: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut line = 1;
    let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for c in without_comments(css).chars() {
        match c {
            '{' => {
                open.push(squeeze(&text));
                text.clear();
            }
            ';' | '}' => {
                if let Some((property, value)) = text.split_once(':') {
                    let (last, around) = open.split_last().expect("a declaration outside a block");
                    found.push(Declaration {
                        media: around.join(" "),
                        selector: last.clone(),
                        property: property.trim().into(),
                        value: squeeze(value),
                        line,
                    });
                }
                text.clear();
                if c == '}' {
                    open.pop().expect("a block closed twice");
                }
            }
            _ => {
                line += usize::from(c == '\n');
                text.push(c);
            }
        }
    }
    found
}

/// The app's names and values: one theme's colors with the measures.
fn app(theme: &str, dark: bool) -> BTreeMap<String, String> {
    let start = if dark {
        "<Palette> dark: {"
    } else {
        "<Palette> light: {"
    };
    let palette = theme.split_once(start).expect("a palette").1;
    let palette = palette.split_once("};").expect("the palette's end").0;
    let colors = palette
        .lines()
        .filter_map(|l| l.trim().trim_end_matches(',').split_once(": "));
    let measures = theme.lines().filter_map(|l| {
        let rest = l.trim().strip_prefix("out property <")?;
        let (kind, rest) = rest.split_once("> ")?;
        let (name, value) = rest.split_once(": ")?;
        matches!(kind, "length" | "float" | "duration").then(|| (name, value.trim_end_matches(';')))
    });
    colors
        .chain(measures)
        .map(|(name, value)| (name.into(), value.into()))
        .collect()
}

fn is_dark(d: &Declaration) -> bool {
    d.selector == ":root[data-theme=\"dark\"]"
        || (d.selector == ":root:not([data-theme=\"light\"])" && d.media.contains("prefers-color-scheme: dark"))
}

/// What differs between the page's names and the app's.
fn wrong_names(css: &str, theme: &str) -> Vec<String> {
    let all = declarations(css);
    let own = |name: &str| OWN.iter().any(|(n, _)| *n == name);
    let names = |of: &dyn Fn(&Declaration) -> bool| -> BTreeMap<String, (String, usize)> {
        all.iter()
            .filter(|d| of(d))
            .filter_map(|d| Some((d.property.strip_prefix("--")?.into(), (d.value.clone(), d.line))))
            .collect()
    };
    let light = names(&|d| d.selector == ":root" && d.media.is_empty());
    let browser = names(&|d| is_dark(d) && !d.media.is_empty());
    let viewer = names(&|d| is_dark(d) && d.media.is_empty());
    let mut wrong = Vec::new();
    for (name, _) in OWN {
        if !light.contains_key(*name) {
            wrong.push(format!("OWN has {name}, which viewer/style.css has not; remove it"));
        }
    }
    let app_light = app(theme, false);
    let app_dark = app(theme, true);
    for (block, dark) in [
        ("light", None),
        ("dark (the browser's)", Some(&browser)),
        ("dark (the viewer's)", Some(&viewer)),
    ] {
        let expected = if dark.is_some() { &app_dark } else { &app_light };
        for name in dark
            .into_iter()
            .flat_map(|d| d.keys())
            .filter(|n| !light.contains_key(*n))
        {
            wrong.push(format!("--{name} is only in the {block} block"));
        }
        for (name, in_light) in &light {
            if own(name) {
                continue;
            }
            let (value, line) = dark.and_then(|d| d.get(name)).unwrap_or(in_light);
            match expected.get(name) {
                None => wrong.push(format!(
                    "viewer/style.css:{line}: --{name} is no name of app/ui/theme.slint"
                )),
                Some(theirs) if theirs != value => wrong.push(format!(
                    "viewer/style.css:{line}: --{name} is {value} in the {block} block and {theirs} in the app"
                )),
                Some(_) => {}
            }
        }
    }
    // The page's own values too: the two dark blocks say the same.
    for (name, (value, line)) in &browser {
        if viewer.get(name).map(|(v, _)| v) != Some(value) {
            wrong.push(format!(
                "viewer/style.css:{line}: --{name} is not the same in the two dark blocks"
            ));
        }
    }
    wrong
}

/// `value` without its `var(--name)`s.
fn without_names(value: &str) -> String {
    let mut plain = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("var(--") {
        plain.push_str(&rest[..start]);
        let end = rest[start..].find([')', ',']).map_or(rest.len(), |i| start + i + 1);
        rest = &rest[end..];
    }
    plain.push_str(rest);
    plain
}

fn has_color(value: &str) -> bool {
    let made = ["#", "rgb", "hsl", "hwb(", "lab(", "lch(", "color("];
    let named = [
        "black", "white", "red", "green", "blue", "orange", "gray", "grey", "yellow",
    ];
    let plain = without_names(value);
    let plain = plain.split("url(").next().unwrap_or_default();
    made.iter().any(|m| plain.contains(m))
        || plain
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .any(|w| named.contains(&w))
}

/// A number other than 0 with a unit of length. A share of the element's own size (`50%`), a weight or a line
/// height is no measure of the design system.
fn has_length(value: &str) -> bool {
    without_names(value)
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .any(|word| {
            let end = word.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(word.len());
            let (number, unit) = word.split_at(end);
            matches!(unit, "px" | "em" | "rem" | "pt" | "vw" | "vh") && number.parse::<f64>().is_ok_and(|n| n != 0.0)
        })
}

/// The values written by hand below the names, and the names used that nothing gives.
fn wrong_rules(css: &str, exceptions: &[(&str, &str, &str)]) -> Vec<String> {
    let all = declarations(css);
    let mut wrong = Vec::new();
    let mut used = vec![false; exceptions.len()];
    for d in &all {
        let Declaration {
            selector,
            property,
            value,
            line,
            ..
        } = d;
        for name in value.split("var(--").skip(1) {
            let end = name.find([')', ',']).unwrap_or(name.len());
            let given = all.iter().any(|d| d.property.strip_prefix("--") == Some(&name[..end]));
            if !given && !name[end..].starts_with(',') {
                wrong.push(format!(
                    "viewer/style.css:{line}: {selector}: nothing gives --{}",
                    &name[..end]
                ));
            }
        }
        if selector == ":root" || is_dark(d) || selector == "@font-face" {
            continue;
        }
        if has_color(value) {
            wrong.push(format!(
                "viewer/style.css:{line}: {selector}: `{property}: {value}` writes a color; use one of the names in :root"
            ));
        }
        let measured = MEASURED.contains(&property.as_str())
            || property.starts_with("padding-")
            || (property.starts_with("border-") && property.ends_with("-radius"));
        if measured && has_length(value) {
            if let Some(i) = exceptions.iter().position(|(s, p, _)| s == selector && p == property) {
                used[i] = true;
            } else {
                wrong.push(format!(
                    "viewer/style.css:{line}: {selector}: `{property}: {value}` writes a measure; use --radius-*, --space-*, --text-* or --control*"
                ));
            }
        }
    }
    for ((selector, property, reason), used) in exceptions.iter().zip(used) {
        if !used {
            wrong.push(format!("exception {selector} {property}: matches nothing; remove it"));
        }
        if reason.is_empty() {
            wrong.push(format!("exception {selector} {property}: has no reason"));
        }
    }
    wrong
}

#[test]
fn the_page_has_the_names_and_values_of_the_app() {
    let wrong = wrong_names(&read("viewer/style.css"), &read("app/ui/theme.slint"));
    assert!(
        wrong.is_empty(),
        "docs/design-system.md has the rules:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn no_rule_of_the_page_writes_a_value_by_hand() {
    let wrong = wrong_rules(&read("viewer/style.css"), EXCEPTIONS);
    assert!(
        wrong.is_empty(),
        "docs/design-system.md has the rules:\n{}",
        wrong.join("\n")
    );
}

/// A change in the page or the app is told, in each block.
#[test]
fn a_planted_difference_is_named() {
    let css = read("viewer/style.css");
    let theme = read("app/ui/theme.slint");
    let told = |css: &str, theme: &str, part: &str| {
        let wrong = wrong_names(css, theme);
        assert!(wrong.iter().any(|w| w.contains(part)), "{part}: {wrong:?}");
    };
    told(
        &css.replace("--accent: #f26a00;", "--accent: #f26a01;"),
        &theme,
        "--accent is #f26a01 in the light block",
    );
    told(
        &css.replace("--space-8: 8px;", "--space-8: 9px;"),
        &theme,
        "--space-8 is 9px in the light block",
    );
    told(
        &css.replace("--space-8: 8px;", "--space-9: 9px;"),
        &theme,
        "--space-9 is no name of app/ui/theme.slint",
    );
    let dark = css.rfind("--accent: #ff7304;").expect("the last dark block");
    let one = format!(
        "{}--accent: #ff7305;{}",
        &css[..dark],
        &css[dark + "--accent: #ff7304;".len()..]
    );
    told(&one, &theme, "--accent is #ff7305 in the dark (the viewer's) block");
    told(&one, &theme, "--accent is not the same in the two dark blocks");
    told(
        &css,
        &theme.replace("control: 40px;", "control: 44px;"),
        "--control is 40px in the light block and 44px in the app",
    );
    told(&css.replace("--elevation:", "--lift:"), &theme, "OWN has elevation");
}

#[test]
fn a_planted_value_is_named() {
    let told = |css: &str, part: &str| {
        let wrong = wrong_rules(css, &[]);
        assert_eq!(wrong.len(), 1, "{css}: {wrong:?}");
        assert!(wrong[0].contains(part), "{part}: {wrong:?}");
    };
    told(
        ":root { --a: #fff; }\n.x { color: #fff; }",
        "style.css:2: .x: `color: #fff` writes a color",
    );
    told(
        ".x { background: linear-gradient(white, transparent); }",
        "writes a color",
    );
    told(".x { box-shadow: 0 0 4px rgb(0 0 0 / 0.5); }", "writes a color");
    told(".x { border-radius: 8px; }", "writes a measure");
    told("@media (max-width: 1px) { .x { padding: 0 6px; } }", "writes a measure");
    told(".x { padding-left: 1em; }", "writes a measure");
    told(".x { gap: 6px; }", "writes a measure");
    told(".x { font: 500 14px/1 serif; }", "writes a measure");
    told(".x { font-size: calc(2 * 7px); }", "writes a measure");
    told(".x { color: var(--gone); }", "nothing gives --gone");
    assert!(
        wrong_rules(
            ".x { border-radius: 50%; gap: 0; opacity: var(--set-by-the-page, 1); }",
            &[]
        )
        .is_empty()
    );
    assert!(
        wrong_rules(
            "/* #fff 8px */\n.x { mask: url(\"/x.svg#a\"); font: 600 var(--a)/1.4 var(--a); --a: 1px; }",
            &[]
        )
        .is_empty()
    );
    let unused = wrong_rules(".x { gap: 6px; }", &[(".x", "gap", "one"), (".y", "gap", "")]);
    assert_eq!(
        unused,
        [
            "exception .y gap: matches nothing; remove it",
            "exception .y gap: has no reason"
        ]
    );
}
