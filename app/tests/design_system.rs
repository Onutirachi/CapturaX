//! The design system (spec 20261229-220534-design-system, contracts/checks.md): a color, a corner, a
//! spacing, a text size, a height, an opacity or a duration is written only in `ui/theme.slint`, and
//! a control only in `ui/elements/`. The rules for people are in docs/design-system.md.
//!
//! Reads the interface with Slint's own parser (research R3), so a value inside an expression counts
//! and each failure names its element. The parser's version is pinned to Slint's in Cargo.toml.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use i_slint_compiler::diagnostics::{BuildDiagnostics, Spanned};
use i_slint_compiler::lookup::named_colors;
use i_slint_compiler::parser::{NodeOrToken, SyntaxKind, SyntaxNode, parse, parse_file};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Color,
    Corner,
    TextSize,
    Spacing,
    Opacity,
    Duration,
    Height,
    Control,
}

impl Rule {
    /// What to use in place of the value.
    fn instead(self) -> &'static str {
        match self {
            Self::Color => "a color of Theme.c",
            Self::Corner => "Theme.radius-*",
            Self::TextSize => "Theme.text-*",
            Self::Spacing => "Theme.space-*",
            Self::Opacity => "Theme.disabled or Theme.locked",
            Self::Duration => "Theme.quick, move, chrome or delay-*",
            Self::Height => "Theme.control*, row*, footer, menu-* or icon-*",
            Self::Control => "an element of ui/elements/",
        }
    }
}

/// A value or a control written by hand.
#[derive(Clone, Debug)]
struct Fault {
    /// Relative to `ui/`, with forward slashes.
    file: String,
    line: usize,
    rule: Rule,
    component: String,
    /// The element's id, or its type when it has none.
    element: String,
    property: String,
    value: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ui/{}:{}: {} / {}: `{}: {}` is written by hand; use {}",
            self.file,
            self.line,
            self.component,
            self.element,
            self.property,
            self.value,
            self.rule.instead()
        )
    }
}

/// A measure that belongs to one drawing only. `property` is the one named in the failure.
struct Exception {
    file: &'static str,
    component: &'static str,
    element: &'static str,
    property: &'static str,
    reason: &'static str,
}

impl Exception {
    fn covers(&self, fault: &Fault) -> bool {
        self.file == fault.file
            && self.component == fault.component
            && self.element == fault.element
            && self.property == fault.property
    }
}

/// The only exceptions; an entry that matches nothing fails.
const EXCEPTIONS: &[Exception] = &[
    Exception {
        file: "elements/notice.slint",
        component: "EventNotice",
        element: "Timer",
        property: "interval",
        reason: "the step of the count of its own 5 s, which stops while the pointer is on it",
    },
    Exception {
        file: "components/panel-shell.slint",
        component: "PanelLayer",
        element: "Rectangle",
        property: "height",
        reason: "a panel's size, and there is one",
    },
    Exception {
        file: "components/panel-shell.slint",
        component: "PanelLayer",
        element: "TouchArea",
        property: "control",
        reason: "a click beside the panel closes it; it is not a control",
    },
    Exception {
        file: "components/settings-panel.slint",
        component: "SettingsPanel",
        element: "Image",
        property: "height",
        reason: "the logo's size",
    },
    Exception {
        file: "components/audio-list.slint",
        component: "Grip",
        element: "focus",
        property: "control",
        reason: "drags a source to another place in the list, and there is one",
    },
    Exception {
        file: "components/record-panel.slint",
        component: "RecordPanel",
        element: "Rectangle",
        property: "duration",
        reason: "the recording dot's slow blink, and there is one",
    },
    Exception {
        file: "components/record-panel.slint",
        component: "RecordPanel",
        element: "Timer",
        property: "interval",
        reason: "the recording dot's slow blink, and there is one",
    },
    Exception {
        file: "components/info-bubbles.slint",
        component: "Bubble",
        element: "Timer",
        property: "interval",
        reason: "the bubble's controls open and close sooner than a popover: they stand over the video",
    },
    Exception {
        file: "components/info-bubbles.slint",
        component: "Bubble",
        element: "focus",
        property: "control",
        reason: "a bubble is dragged, and opens its controls; there is one",
    },
    Exception {
        file: "components/title-bar.slint",
        component: "TitleBar",
        element: "root",
        property: "height",
        reason: "the title bar's height, as the system's",
    },
    Exception {
        file: "components/title-bar.slint",
        component: "WindowButton",
        element: "area",
        property: "control",
        reason: "a window button follows the operating system (FR-008)",
    },
    Exception {
        file: "main.slint",
        component: "AppWindow",
        element: "Timer",
        property: "interval",
        reason: "how long an opening takes before the ring shows, and the controls stay after the pointer leaves",
    },
    Exception {
        file: "main.slint",
        component: "AppWindow",
        element: "top-zone",
        property: "height",
        reason: "the part of the video that brings the controls back",
    },
];

fn ui() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")
}

/// Every `.slint` file of a folder of `ui/`, in order, relative to `ui/`.
fn files_of(folder: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(ui().join(folder)) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .map(|entry| entry.expect("read ui/").file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".slint"))
        .map(|name| format!("{folder}/{name}"))
        .collect();
    files.sort();
    files
}

fn checked_files() -> Vec<String> {
    let mut files = files_of("elements");
    files.extend(files_of("components"));
    files.push("main.slint".into());
    files
}

fn tree(file: &str) -> SyntaxNode {
    let mut diagnostics = BuildDiagnostics::default();
    let node = parse_file(ui().join(file), &mut diagnostics).unwrap_or_else(|| panic!("read ui/{file}"));
    assert!(
        !diagnostics.has_errors(),
        "ui/{file}: {:?}",
        diagnostics.to_string_vec()
    );
    node
}

/// Every token under `node`.
fn tokens(node: &SyntaxNode) -> Vec<(SyntaxKind, String, usize)> {
    let mut found = Vec::new();
    for child in node.children_with_tokens() {
        match child {
            NodeOrToken::Node(node) => found.extend(tokens(&node)),
            NodeOrToken::Token(token) => found.push((token.kind(), token.text().to_string(), token.span().offset)),
        }
    }
    found
}

/// The number and the unit of a number literal.
fn number(text: &str) -> (f64, &str) {
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    (text[..end].parse().unwrap_or(f64::NAN), &text[end..])
}

/// A length other than 0. A number without a unit is a factor (`2 * Theme.space-8`, `height / 2`).
fn is_length(text: &str) -> bool {
    let (value, unit) = number(text);
    value != 0.0 && !unit.is_empty() && unit != "%"
}

/// The type a property is declared with.
fn value_type(node: &SyntaxNode) -> String {
    node.child_node(SyntaxKind::Type)
        .map(|t| t.text().to_string().trim().to_string())
        .unwrap_or_default()
}

/// The rule a property's name puts its value under. The lengths a component declares for itself count
/// as well (`property <length> pad: 12px`): a name in between does not hide the number.
fn rule_of(property: &str, in_elements: bool) -> Option<Rule> {
    let part = |word: &str| property.split('-').any(|p| p == word);
    if part("radius") {
        Some(Rule::Corner)
    } else if property == "font-size" {
        Some(Rule::TextSize)
    } else if ["padding", "spacing", "pad", "gap", "margin"].into_iter().any(part) {
        Some(Rule::Spacing)
    } else if property == "opacity" {
        Some(Rule::Opacity)
    } else if matches!(property, "height" | "min-height" | "max-height" | "preferred-height") && !in_elements {
        Some(Rule::Height)
    } else {
        None
    }
}

fn breaks(rule: Rule, text: &str) -> bool {
    match rule {
        Rule::Opacity => ![0.0, 1.0].contains(&number(text).0),
        Rule::Duration => number(text).0 != 0.0,
        _ => is_length(text),
    }
}

/// The text of the first child of this kind, as Slint compares names.
fn name_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<String> {
    let child = if node.kind() == kind {
        node.clone()
    } else {
        node.child_node(kind)?
    };
    Some(child.text().to_string().trim().replace('_', "-"))
}

/// The component and the element (its id, else its type) a node belongs to.
fn place(node: &SyntaxNode) -> (String, String) {
    let mut element = None;
    let mut component = String::from("-");
    let mut at = Some(node.clone());
    while let Some(node) = at {
        match node.kind() {
            SyntaxKind::Element if element.is_none() => {
                let parent = node.parent();
                let id = parent
                    .as_ref()
                    .filter(|p| p.kind() == SyntaxKind::SubElement)
                    .and_then(|p| p.child_text(SyntaxKind::Identifier));
                let root = parent.is_some_and(|p| p.kind() == SyntaxKind::Component);
                element = Some(if root {
                    "root".into()
                } else {
                    id.map(|i| i.to_string())
                        .or_else(|| name_of(&node, SyntaxKind::QualifiedName))
                        .unwrap_or_else(|| "?".into())
                });
            }
            SyntaxKind::Component => {
                component = name_of(&node, SyntaxKind::DeclaredIdentifier).unwrap_or_default();
                break;
            }
            _ => {}
        }
        at = node.parent();
    }
    (component, element.unwrap_or_else(|| "-".into()))
}

/// Everything written by hand in one file.
fn faults(file: &str, document: &SyntaxNode) -> Vec<Fault> {
    let in_elements = file.starts_with("elements/");
    let source = document.source_file.clone();
    let mut found = Vec::new();
    let mut add = |node: &SyntaxNode, rule: Rule, property: &str, value: &str, offset: usize| {
        let (component, element) = place(node);
        let before = &source.source().unwrap_or_default()[..offset];
        found.push(Fault {
            file: file.to_string(),
            line: before.matches('\n').count() + 1,
            rule,
            component,
            element,
            property: property.to_string(),
            value: value.to_string(),
        });
    };

    for node in document.descendants() {
        match node.kind() {
            SyntaxKind::Binding | SyntaxKind::PropertyDeclaration => {
                let property = if node.kind() == SyntaxKind::Binding {
                    node.child_text(SyntaxKind::Identifier).map(|n| n.replace('_', "-"))
                } else {
                    name_of(&node, SyntaxKind::DeclaredIdentifier)
                };
                let (Some(property), Some(value)) = (property, node.child_node(SyntaxKind::BindingExpression)) else {
                    continue;
                };
                let declared = node.kind() == SyntaxKind::PropertyDeclaration;
                let animated = node.parent().is_some_and(|p| p.kind() == SyntaxKind::PropertyAnimation);
                let timer = place(&node).1 == "Timer";
                let rule = if (animated && matches!(property.as_str(), "duration" | "delay"))
                    || (timer && property == "interval")
                    || (declared && value_type(&node) == "duration")
                {
                    Some(Rule::Duration)
                } else {
                    rule_of(&property, in_elements)
                };
                for (kind, text, offset) in tokens(&value) {
                    if kind == SyntaxKind::NumberLiteral
                        && let Some(rule) = rule
                        && breaks(rule, &text)
                    {
                        add(&node, rule, &property, &text, offset);
                    }
                }
            }
            // A color anywhere: a literal, a name (`white`, `Colors.white`) or `rgb(…)`.
            SyntaxKind::Expression => {
                let property = node
                    .ancestors_named(SyntaxKind::Binding)
                    .or_else(|| node.ancestors_named(SyntaxKind::PropertyDeclaration))
                    .unwrap_or_else(|| "color".into());
                if let Some(token) = node.child_token(SyntaxKind::ColorLiteral) {
                    add(&node, Rule::Color, &property, token.text(), token.span().offset);
                }
                if let Some(name) = node.child_node(SyntaxKind::QualifiedName) {
                    let text = name.text().to_string().trim().to_string();
                    let plain = text.strip_prefix("Colors.").unwrap_or(&text);
                    let named =
                        plain != "transparent" && named_colors().contains_key(plain) && !declares(document, plain);
                    let made = matches!(plain, "rgb" | "rgba" | "hsv" | "oklch");
                    if named || made {
                        add(&node, Rule::Color, &property, &text, name.span().offset);
                    }
                }
            }
            SyntaxKind::Element if !in_elements => {
                let base = name_of(&node, SyntaxKind::QualifiedName).unwrap_or_default();
                let clicked = node.children().any(|c| {
                    c.kind() == SyntaxKind::CallbackConnection
                        && c.child_text(SyntaxKind::Identifier).is_some_and(|n| n == "clicked")
                });
                if matches!(base.as_str(), "TextInput" | "FocusScope") || (base == "TouchArea" && clicked) {
                    let inside = node.children().next().map_or(node.span().offset, |c| c.span().offset);
                    add(&node, Rule::Control, "control", &base, inside);
                }
            }
            _ => {}
        }
    }
    found
}

/// Whether the file declares something of this name (`tag`, `tan`): then it is not the color.
fn declares(document: &SyntaxNode, name: &str) -> bool {
    document.descendants().any(|n| {
        (n.kind() == SyntaxKind::DeclaredIdentifier && n.text().to_string().trim() == name)
            || (n.kind() == SyntaxKind::SubElement && n.child_text(SyntaxKind::Identifier).is_some_and(|i| i == name))
    })
}

trait AncestorName {
    fn ancestors_named(&self, kind: SyntaxKind) -> Option<String>;
}

impl AncestorName for SyntaxNode {
    /// The name of the nearest binding or declaration this node is in, within its element.
    fn ancestors_named(&self, kind: SyntaxKind) -> Option<String> {
        let mut at = Some(self.clone());
        while let Some(node) = at {
            if node.kind() == kind {
                return node
                    .child_text(SyntaxKind::Identifier)
                    .map(|n| n.replace('_', "-"))
                    .or_else(|| name_of(&node, SyntaxKind::DeclaredIdentifier));
            }
            if node.kind() == SyntaxKind::Element {
                return None;
            }
            at = node.parent();
        }
        None
    }
}

/// What is wrong with the interface, each as a line to read: the faults outside `exceptions`, and the
/// exceptions that match nothing or give no reason.
fn problems(found: &[Fault], exceptions: &[Exception]) -> Vec<String> {
    let mut lines = Vec::new();
    for e in exceptions {
        let entry = format!("exception ui/{} {} / {} {}", e.file, e.component, e.element, e.property);
        if e.reason.trim().is_empty() {
            lines.push(format!("{entry}: has no reason"));
        }
        if !found.iter().any(|f| e.covers(f)) {
            lines.push(format!("{entry}: matches nothing; remove it"));
        }
    }
    let left = found.iter().filter(|f| !exceptions.iter().any(|e| e.covers(f)));
    lines.extend(left.map(|f| f.to_string()));
    lines
}

#[test]
fn values_and_controls_come_from_the_design_system() {
    let found: Vec<Fault> = checked_files()
        .iter()
        .flat_map(|file| faults(file, &tree(file)))
        .collect();
    let lines = problems(&found, EXCEPTIONS);
    assert!(
        lines.is_empty(),
        "docs/design-system.md has the rules:\n{}",
        lines.join("\n")
    );
}

/// The elements page and the preview pages are not built with the app (`app/build.rs`): nothing else
/// tells when one no longer compiles. The local `tmp-*` pages are left out.
#[test]
fn preview_pages_compile() {
    use i_slint_compiler::generator::OutputFormat;
    use i_slint_compiler::{CompilerConfiguration, compile_syntax_node};
    let mut failures = Vec::new();
    for file in files_of("previews") {
        if file.starts_with("previews/tmp-") {
            continue;
        }
        let diagnostics = BuildDiagnostics::default();
        let mut config = CompilerConfiguration::new(OutputFormat::Interpreter);
        config.style = Some("fluent".into());
        let (_, diagnostics, _) = pollster::block_on(compile_syntax_node(tree(&file), diagnostics, config));
        if diagnostics.has_errors() {
            failures.push(format!("ui/{file}:\n  {}", diagnostics.to_string_vec().join("\n  ")));
        }
    }
    assert!(
        failures.is_empty(),
        "preview pages with errors:\n{}",
        failures.join("\n")
    );
}

/// The components a file exports, by name.
fn exported(document: &SyntaxNode) -> Vec<String> {
    document
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::ExportsList)
        .filter_map(|n| n.child_node(SyntaxKind::Component))
        // The parser gives a global the same node, with its own keyword: nothing to draw.
        .filter(|n| n.child_text(SyntaxKind::Identifier).as_deref() != Some("global"))
        .filter_map(|n| name_of(&n, SyntaxKind::DeclaredIdentifier))
        .collect()
}

/// The elements of `files` that `page` never draws, each as a line to read.
fn off_the_page(files: &[(String, SyntaxNode)], page: &SyntaxNode) -> Vec<String> {
    let drawn: BTreeSet<String> = page
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::Element)
        .filter_map(|n| name_of(&n, SyntaxKind::QualifiedName))
        .collect();
    let mut lines = Vec::new();
    for (file, document) in files {
        for name in exported(document).into_iter().filter(|n| !drawn.contains(n)) {
            lines.push(format!(
                "ui/{file}: {name} is not on ui/previews/elements.slint; add a section for it"
            ));
        }
    }
    lines
}

#[test]
fn every_element_is_on_the_page() {
    let files: Vec<(String, SyntaxNode)> = files_of("elements")
        .into_iter()
        .map(|file| {
            let document = tree(&file);
            (file, document)
        })
        .collect();
    let lines = off_the_page(&files, &tree("previews/elements.slint"));
    assert!(lines.is_empty(), "elements nobody can see:\n{}", lines.join("\n"));
}

fn read(source: &str) -> SyntaxNode {
    let mut diagnostics = BuildDiagnostics::default();
    let node = parse(source.to_string(), None, &mut diagnostics);
    assert!(!diagnostics.has_errors(), "{:?}", diagnostics.to_string_vec());
    node
}

/// A fault of each rule, planted on line 3, is named with its file, line, element and value (SC-003).
#[test]
fn a_planted_value_is_named() {
    let told = |file: &str, line: &str| {
        let source = format!("component Planted inherits Rectangle {{\n    here := Rectangle {{\n{line}\n    }}\n}}");
        problems(&faults(file, &read(&source)), &[])
    };
    let planted = [
        ("background: #ff7304;", "`background: #ff7304`", Rule::Color),
        (
            "background: true ? white : transparent;",
            "`background: white`",
            Rule::Color,
        ),
        ("border-radius: 10px;", "`border-radius: 10px`", Rule::Corner),
        ("Text { font-size: 13px; }", "`font-size: 13px`", Rule::TextSize),
        (
            "HorizontalLayout { padding-left: true ? 14px : 0; }",
            "`padding-left: 14px`",
            Rule::Spacing,
        ),
        ("HorizontalLayout { spacing: 10px; }", "`spacing: 10px`", Rule::Spacing),
        ("property <length> pad: 14px;", "`pad: 14px`", Rule::Spacing),
        ("opacity: 0.35;", "`opacity: 0.35`", Rule::Opacity),
        (
            "animate background { duration: 150ms; }",
            "`duration: 150ms`",
            Rule::Duration,
        ),
        ("Timer { interval: 1.5s; }", "`interval: 1.5s`", Rule::Duration),
        ("height: 44px;", "`height: 44px`", Rule::Height),
        ("max-height: 44px;", "`max-height: 44px`", Rule::Height),
        ("preferred-height: 44px;", "`preferred-height: 44px`", Rule::Height),
        ("property <duration> pace: 150ms;", "`pace: 150ms`", Rule::Duration),
        ("TextInput { }", "`control: TextInput`", Rule::Control),
        ("FocusScope { }", "`control: FocusScope`", Rule::Control),
        ("TouchArea { clicked => { } }", "`control: TouchArea`", Rule::Control),
    ];
    for (line, value, rule) in planted {
        let lines = told("components/planted.slint", line);
        assert_eq!(lines.len(), 1, "{line}: {lines:?}");
        assert!(
            lines[0].starts_with("ui/components/planted.slint:3: Planted / "),
            "{line}: {lines:?}"
        );
        assert!(
            lines[0].contains(value) && lines[0].contains(rule.instead()),
            "{line}: {lines:?}"
        );
    }
    let allowed = [
        "background: Theme.c.accent; border-radius: self.height / 2; opacity: 0;",
        "HorizontalLayout { padding: 0; spacing: Theme.space-8; }",
        "TouchArea { }",
        "animate background { duration: 0ms; }",
    ];
    for line in allowed {
        assert!(told("components/planted.slint", line).is_empty(), "{line}");
    }
    // An element has its own size and makes the controls.
    assert!(told("elements/planted.slint", "height: 44px; FocusScope { }").is_empty());
    assert_eq!(told("elements/planted.slint", "border-radius: 10px;").len(), 1);
}

#[test]
fn an_exception_covers_one_place_and_says_why() {
    let found = faults(
        "main.slint",
        &read(
            "component Planted inherits Rectangle {\n    here := Rectangle { height: 44px; }\n    Rectangle { height: 45px; }\n}",
        ),
    );
    let exception = |element, reason| Exception {
        file: "main.slint",
        component: "Planted",
        element,
        property: "height",
        reason,
    };
    let lines = problems(&found, &[exception("here", "one drawing")]);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("ui/main.slint:3: "), "{lines:?}");
    let lines = problems(&found[..1], &[exception("here", " "), exception("gone", "one drawing")]);
    assert_eq!(
        lines,
        [
            "exception ui/main.slint Planted / here height: has no reason",
            "exception ui/main.slint Planted / gone height: matches nothing; remove it",
        ]
    );
}

#[test]
fn an_element_off_the_page_is_named() {
    let element = read(
        "component Inner { } export global State { } export component Seen { } export component Missing inherits Rectangle { }",
    );
    let page = read("import { Seen, Missing } from \"x.slint\"; export component Page { Seen { } }");
    let lines = off_the_page(&[("elements/x.slint".into(), element)], &page);
    assert_eq!(
        lines,
        ["ui/elements/x.slint: Missing is not on ui/previews/elements.slint; add a section for it"]
    );
}
