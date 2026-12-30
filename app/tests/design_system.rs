//! The design system (spec 20261229-220534-design-system, contracts/checks.md): a color, a corner, a
//! spacing, a text size, a height, an opacity or a duration is written only in `ui/theme.slint`, and
//! a control only in `ui/elements/`. The rules for people are in docs/design-system.md.
//!
//! Reads the interface with Slint's own parser (research R3), so a value inside an expression counts
//! and each failure names its element. The parser's version is pinned to Slint's in Cargo.toml.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use i_slint_compiler::diagnostics::{BuildDiagnostics, Spanned};
use i_slint_compiler::lookup::named_colors;
use i_slint_compiler::parser::{NodeOrToken, SyntaxKind, SyntaxNode, parse, parse_file};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/// The only exceptions; an entry that matches nothing fails.
const EXCEPTIONS: &[Exception] = &[];

/// What has not moved to the design system yet: file, rule and how many are left. A count only goes
/// down; the list and its code go away with the last entry (tasks.md T033).
const NOT_MOVED: &[(&str, Rule, usize)] = &[
    ("components/action-button.slint", Rule::Height, 1),
    ("components/action-button.slint", Rule::Control, 2),
    ("components/audio-list.slint", Rule::Corner, 2),
    ("components/audio-list.slint", Rule::TextSize, 1),
    ("components/audio-list.slint", Rule::Spacing, 12),
    ("components/audio-list.slint", Rule::Opacity, 7),
    ("components/audio-list.slint", Rule::Duration, 2),
    ("components/audio-list.slint", Rule::Height, 5),
    ("components/audio-list.slint", Rule::Control, 4),
    ("components/audio-sheets.slint", Rule::Color, 1),
    ("components/audio-sheets.slint", Rule::Spacing, 10),
    ("components/audio-sheets.slint", Rule::Opacity, 1),
    ("components/audio-sheets.slint", Rule::Height, 2),
    ("components/audio-sheets.slint", Rule::Control, 3),
    ("components/device-rows.slint", Rule::Spacing, 2),
    ("components/device-rows.slint", Rule::Opacity, 1),
    ("components/device-rows.slint", Rule::Height, 1),
    ("components/device-rows.slint", Rule::Control, 2),
    ("components/dock.slint", Rule::Spacing, 2),
    ("components/icon-button.slint", Rule::Spacing, 1),
    ("components/icon-button.slint", Rule::Opacity, 1),
    ("components/icon-button.slint", Rule::Duration, 2),
    ("components/icon-button.slint", Rule::Control, 2),
    ("components/info-bubbles.slint", Rule::Spacing, 6),
    ("components/info-bubbles.slint", Rule::Duration, 7),
    ("components/info-bubbles.slint", Rule::Height, 6),
    ("components/info-bubbles.slint", Rule::Control, 1),
    ("components/lock-mark.slint", Rule::Duration, 1),
    ("components/lock-mark.slint", Rule::Height, 2),
    ("components/menu.slint", Rule::Color, 1),
    ("components/menu.slint", Rule::Spacing, 22),
    ("components/menu.slint", Rule::Opacity, 1),
    ("components/menu.slint", Rule::Duration, 1),
    ("components/menu.slint", Rule::Height, 6),
    ("components/menu.slint", Rule::Control, 4),
    ("components/notice.slint", Rule::Spacing, 9),
    ("components/notice.slint", Rule::Duration, 1),
    ("components/notice.slint", Rule::Height, 4),
    ("components/notice.slint", Rule::Control, 1),
    ("components/panel-rows.slint", Rule::Corner, 1),
    ("components/panel-rows.slint", Rule::Spacing, 3),
    ("components/panel-rows.slint", Rule::Duration, 2),
    ("components/panel-rows.slint", Rule::Height, 5),
    ("components/panel-rows.slint", Rule::Control, 2),
    ("components/panel-shell.slint", Rule::Corner, 2),
    ("components/panel-shell.slint", Rule::TextSize, 1),
    ("components/panel-shell.slint", Rule::Spacing, 11),
    ("components/panel-shell.slint", Rule::Duration, 1),
    ("components/panel-shell.slint", Rule::Height, 5),
    ("components/panel-shell.slint", Rule::Control, 3),
    ("components/popover-button.slint", Rule::Spacing, 2),
    ("components/popover-button.slint", Rule::Duration, 2),
    ("components/popover-button.slint", Rule::Control, 1),
    ("components/progress-ring.slint", Rule::Height, 1),
    ("components/quality-rows.slint", Rule::Corner, 2),
    ("components/quality-rows.slint", Rule::Spacing, 2),
    ("components/quality-rows.slint", Rule::Opacity, 1),
    ("components/quality-rows.slint", Rule::Height, 4),
    ("components/quality-rows.slint", Rule::Control, 1),
    ("components/raised.slint", Rule::Height, 2),
    ("components/record-panel.slint", Rule::Corner, 1),
    ("components/record-panel.slint", Rule::Spacing, 11),
    ("components/record-panel.slint", Rule::Opacity, 1),
    ("components/record-panel.slint", Rule::Duration, 2),
    ("components/record-panel.slint", Rule::Height, 1),
    ("components/segmented.slint", Rule::Corner, 2),
    ("components/segmented.slint", Rule::Spacing, 4),
    ("components/segmented.slint", Rule::Opacity, 1),
    ("components/segmented.slint", Rule::Height, 1),
    ("components/segmented.slint", Rule::Control, 2),
    ("components/select.slint", Rule::Corner, 1),
    ("components/select.slint", Rule::TextSize, 1),
    ("components/select.slint", Rule::Spacing, 13),
    ("components/select.slint", Rule::Opacity, 1),
    ("components/select.slint", Rule::Duration, 2),
    ("components/select.slint", Rule::Height, 7),
    ("components/select.slint", Rule::Control, 2),
    ("components/settings-panel.slint", Rule::Corner, 2),
    ("components/settings-panel.slint", Rule::Spacing, 7),
    ("components/settings-panel.slint", Rule::Opacity, 1),
    ("components/settings-panel.slint", Rule::Duration, 2),
    ("components/settings-panel.slint", Rule::Height, 3),
    ("components/settings-panel.slint", Rule::Control, 5),
    ("components/slider-button.slint", Rule::Corner, 2),
    ("components/slider-button.slint", Rule::Spacing, 2),
    ("components/slider-button.slint", Rule::Duration, 2),
    ("components/slider-button.slint", Rule::Height, 3),
    ("components/slider-button.slint", Rule::Control, 1),
    ("components/source-cards.slint", Rule::Color, 2),
    ("components/source-cards.slint", Rule::Corner, 8),
    ("components/source-cards.slint", Rule::Spacing, 13),
    ("components/source-cards.slint", Rule::Opacity, 2),
    ("components/source-cards.slint", Rule::Height, 6),
    ("components/source-cards.slint", Rule::Control, 4),
    ("components/state-message.slint", Rule::Height, 1),
    ("components/stream-panel.slint", Rule::Corner, 4),
    ("components/stream-panel.slint", Rule::Spacing, 22),
    ("components/stream-panel.slint", Rule::Duration, 3),
    ("components/stream-panel.slint", Rule::Height, 7),
    ("components/stream-panel.slint", Rule::Control, 2),
    ("components/tag.slint", Rule::Color, 1),
    ("components/tag.slint", Rule::Corner, 1),
    ("components/tag.slint", Rule::Height, 1),
    ("components/title-bar.slint", Rule::Color, 3),
    ("components/title-bar.slint", Rule::Corner, 1),
    ("components/title-bar.slint", Rule::Spacing, 3),
    ("components/title-bar.slint", Rule::Duration, 1),
    ("components/title-bar.slint", Rule::Height, 3),
    ("components/title-bar.slint", Rule::Control, 1),
    ("components/toggle.slint", Rule::Corner, 2),
    ("components/toggle.slint", Rule::Spacing, 1),
    ("components/toggle.slint", Rule::Opacity, 1),
    ("components/toggle.slint", Rule::Height, 1),
    ("components/toggle.slint", Rule::Control, 2),
    ("components/toolbar.slint", Rule::Spacing, 2),
    ("components/toolbar.slint", Rule::Height, 1),
    ("components/tooltip.slint", Rule::TextSize, 1),
    ("components/tooltip.slint", Rule::Spacing, 1),
    ("main.slint", Rule::Duration, 2),
    ("main.slint", Rule::Height, 1),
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
    } else if matches!(property, "height" | "min-height") && !in_elements {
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
                let animated = node.parent().is_some_and(|p| p.kind() == SyntaxKind::PropertyAnimation);
                let timer = place(&node).1 == "Timer";
                let rule = if (animated && matches!(property.as_str(), "duration" | "delay"))
                    || (timer && property == "interval")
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

/// What is wrong with the interface, each as a line to read: the faults outside `exceptions` and
/// `not_moved`, and the entries of both that are not true any more.
fn problems(found: &[Fault], exceptions: &[Exception], not_moved: &[(&str, Rule, usize)]) -> Vec<String> {
    let mut lines = Vec::new();
    let covers = |e: &Exception, f: &Fault| {
        e.file == f.file && e.component == f.component && e.element == f.element && e.property == f.property
    };
    for e in exceptions {
        let entry = format!("exception ui/{} {} / {} {}", e.file, e.component, e.element, e.property);
        if e.reason.trim().is_empty() {
            lines.push(format!("{entry}: has no reason"));
        }
        if !found.iter().any(|f| covers(e, f)) {
            lines.push(format!("{entry}: matches nothing; remove it"));
        }
    }
    let mut left: BTreeMap<(&str, Rule), Vec<&Fault>> = BTreeMap::new();
    for fault in found.iter().filter(|f| !exceptions.iter().any(|e| covers(e, f))) {
        left.entry((&fault.file, fault.rule)).or_default().push(fault);
    }
    for (file, rule, count) in not_moved {
        let now = left.get(&(*file, *rule)).map_or(0, Vec::len);
        if now < *count {
            lines.push(format!(
                "not moved ui/{file} {rule:?}: {now} left, the list says {count}; lower it"
            ));
        }
    }
    for ((file, rule), faults) in &left {
        let allowed = not_moved
            .iter()
            .find(|(f, r, _)| f == file && r == rule)
            .map_or(0, |(_, _, count)| *count);
        if faults.len() > allowed {
            if allowed > 0 {
                lines.push(format!(
                    "ui/{file} {rule:?}: {} now, {allowed} before; one of these is new:",
                    faults.len()
                ));
            }
            lines.extend(faults.iter().map(|f| f.to_string()));
        }
    }
    lines
}

#[test]
fn values_and_controls_come_from_the_design_system() {
    let found: Vec<Fault> = checked_files()
        .iter()
        .flat_map(|file| faults(file, &tree(file)))
        .collect();
    if std::env::var_os("DESIGN_SYSTEM_COUNTS").is_some() {
        let mut counts: BTreeMap<(&str, Rule), usize> = BTreeMap::new();
        for fault in &found {
            *counts.entry((&fault.file, fault.rule)).or_default() += 1;
        }
        for ((file, rule), count) in counts {
            println!("    (\"{file}\", Rule::{rule:?}, {count}),");
        }
    }
    let lines = problems(&found, EXCEPTIONS, NOT_MOVED);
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

#[test]
fn an_element_off_the_page_is_named() {
    let read = |source: &str| {
        let mut diagnostics = BuildDiagnostics::default();
        let node = parse(source.to_string(), None, &mut diagnostics);
        assert!(!diagnostics.has_errors(), "{:?}", diagnostics.to_string_vec());
        node
    };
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
