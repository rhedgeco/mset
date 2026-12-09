use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{
    CstInputValue, CstLeafNode, CstNewlineKind, CstNode, CstObject, CstObjectProp, CstRootNode,
};

#[derive(Parser)]
#[command(version, about = "Union, intersect, and difference JSON/JSONC files")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Combine both files; where a key is in both, FIRST's value wins
    ///
    /// Objects are merged recursively. Keys only in SECOND are appended to the end of their
    /// object, along with their comments. FIRST's comments and formatting are preserved.
    Union(SetArgs),
    /// Keep only the keys that are in both files with equal values
    ///
    /// Objects are intersected recursively; a key whose values differ is dropped. FIRST's
    /// comments and formatting are preserved.
    Intersect(SetArgs),
    /// Remove the keys that are in both files with equal values
    ///
    /// Objects are compared recursively; a key is kept if it is missing from SECOND or its
    /// values differ. FIRST's comments and formatting are preserved.
    Difference(SetArgs),
}

#[derive(Args)]
struct SetArgs {
    /// Base file; its comments, formatting, and key order are kept
    first: PathBuf,
    second: PathBuf,
    /// Write the result to this file instead of stdout (can be either input)
    #[arg(short, long)]
    output: Option<PathBuf>,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let (args, op): (SetArgs, fn(&File, &File) -> String) = match cli.command {
        Command::Union(args) => (args, union),
        Command::Intersect(args) => (args, intersect),
        Command::Difference(args) => (args, difference),
    };

    // Everything is read before anything is written, so OUTPUT may be one of the inputs.
    let first = File::load(&args.first)?;
    let second = File::load(&args.second)?;
    let text = op(&first, &second);

    match args.output {
        Some(path) => fs::write(&path, text)
            .map_err(|e| format!("failed to write {}: {e}", path.display()))?,
        None => print!("{text}"),
    }
    Ok(())
}

/// A parsed input. The tree is only read; output is written as new text.
struct File {
    root: CstRootNode,
    /// One level of indentation, if the file has any.
    unit: Option<String>,
    newline: &'static str,
}

impl File {
    fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let root = CstRootNode::parse(&text, &ParseOptions::default())
            .map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
        let unit = root.single_indent_text().filter(|u| !u.is_empty());
        let newline = match root.newline_kind() {
            CstNewlineKind::CarriageReturnLineFeed => "\r\n",
            _ => "\n",
        };
        Ok(Self {
            root,
            unit,
            newline,
        })
    }

    /// The file with its root value written as `value`, keeping the comments around it.
    fn with_value(&self, value: &str) -> String {
        let mut out: String = self
            .root
            .children()
            .iter()
            .map(|c| {
                if c.is_trivia() {
                    c.to_string()
                } else {
                    value.to_string()
                }
            })
            .collect();
        if !out.is_empty() && !out.ends_with(['\n', '\r']) {
            out.push_str(self.newline);
        }
        out
    }

    fn unchanged(&self) -> String {
        self.with_value(&self.root.value().map(|v| copy(&v)).unwrap_or_default())
    }
}

// ---- union ----

fn union(first: &File, second: &File) -> String {
    let Some(b) = second.root.value() else {
        return first.unchanged();
    };
    // Nothing to merge into, so SECOND is written as it is.
    let Some(a) = first.root.value() else {
        return second.unchanged();
    };
    match (a.as_object(), b.as_object()) {
        (Some(a), Some(b)) => first.with_value(&union_object(first, &a, "", second, &b, "")),
        // FIRST's value wins as a whole.
        _ => first.unchanged(),
    }
}

/// Writes `a` with the keys of `b` it lacks appended, recursing into objects present in both.
/// Where both have a key with non-object values, `a`'s value is kept. The indents are those of
/// the lines each object starts on.
fn union_object(
    first: &File,
    a: &CstObject,
    a_indent: &str,
    second: &File,
    b: &CstObject,
    b_indent: &str,
) -> String {
    let mut a_layout = Layout::new(a, a_indent);
    let b_layout = Layout::new(b, b_indent);

    let last = a_layout.entries.last();
    // New keys go on their own lines unless FIRST's object is written on one line.
    let multiline = match last {
        Some(e) => !e.linebreak.is_empty() || !e.trailing.is_empty(),
        None => b_layout.entries.iter().any(|e| !e.linebreak.is_empty()),
    };
    let unit = first.unit.as_deref().or(second.unit.as_deref());
    let indent = match last {
        Some(e) if !e.linebreak.is_empty() => e.line_indent.clone(),
        _ => format!("{a_indent}{}", unit.unwrap_or("  ")),
    };

    let mut extra = Vec::new();
    for e in &b_layout.entries {
        if e.name.is_none() || a_layout.get(e.name.as_deref()).is_some() {
            continue;
        }
        let reindent = Reindent {
            from: &e.line_indent,
            from_unit: second.unit.as_deref(),
            to: &indent,
            to_unit: unit,
            newline: first.newline,
        };
        let value = e.prop.value().map(|v| copy(&v)).unwrap_or_default();
        let text = reindent.apply(&prop_text(&e.prop, &value), false);
        extra.push(if multiline {
            Item {
                lead: format!(
                    "{}{}{indent}",
                    first.newline,
                    reindent.apply(&e.comments, true)
                ),
                text,
                trailing: reindent.apply(&e.trailing, false),
            }
        } else {
            // Comment lines can't go inside a one-line object, so they're left out.
            let lead = if a_layout.entries.is_empty() && extra.is_empty() {
                ""
            } else {
                " "
            };
            Item {
                lead: lead.to_string(),
                text,
                trailing: String::new(),
            }
        });
    }

    // An object that was written empty on one line needs a line for its closing brace.
    if multiline && !extra.is_empty() && !a_layout.end.iter().any(|n| n.is_newline()) {
        let end = text(&a_layout.end);
        a_layout.close = Some(format!("{}{}{a_indent}", end.trim_end(), first.newline));
    }

    a_layout
        .write(
            |e| {
                let value = e.prop.value()?;
                let merged = (|| {
                    let other = b_layout.get(e.name.as_deref())?;
                    let (x, y) = (value.as_object()?, other.prop.value()?.as_object()?);
                    Some(union_object(
                        first,
                        &x,
                        &e.line_indent,
                        second,
                        &y,
                        &other.line_indent,
                    ))
                })();
                Some(merged.unwrap_or_else(|| copy(&value)))
            },
            extra,
        )
        .0
}

// ---- intersect ----

fn intersect(first: &File, second: &File) -> String {
    let Some(a) = first.root.value() else {
        return first.unchanged();
    };
    let Some(b) = second.root.value() else {
        return String::new();
    };
    if let (Some(x), Some(y)) = (a.as_object(), b.as_object()) {
        first.with_value(&intersect_object(&x, &y).0)
    } else if same(&a, &b) {
        first.unchanged()
    } else {
        String::new()
    }
}

/// Writes `a` without the keys that are missing from `b` or whose values differ, recursing
/// into objects present in both. A nested object is dropped if nothing in it matched, unless
/// the two objects were equal to begin with (e.g. both `{}`). Also returns how many keys are
/// left.
fn intersect_object(a: &CstObject, b: &CstObject) -> (String, usize) {
    Layout::new(a, "").write(
        |e| {
            let x = e.prop.value()?;
            let y = b.get(e.name.as_deref()?)?.value()?;
            match (x.as_object(), y.as_object()) {
                (Some(xo), Some(yo)) => {
                    let (text, kept) = intersect_object(&xo, &yo);
                    (kept > 0 || same(&x, &y)).then_some(text)
                }
                _ => same(&x, &y).then(|| copy(&x)),
            }
        },
        Vec::new(),
    )
}

// ---- difference ----

fn difference(first: &File, second: &File) -> String {
    let (Some(a), Some(b)) = (first.root.value(), second.root.value()) else {
        return first.unchanged();
    };
    if let (Some(x), Some(y)) = (a.as_object(), b.as_object()) {
        first.with_value(&difference_object(&x, &y).0)
    } else if same(&a, &b) {
        String::new()
    } else {
        first.unchanged()
    }
}

/// Writes `a` without the keys whose values are equal in `b`, recursing into objects present
/// in both. A nested object is dropped if nothing in it differs. Also returns how many keys
/// are left.
fn difference_object(a: &CstObject, b: &CstObject) -> (String, usize) {
    Layout::new(a, "").write(
        |e| {
            let x = e.prop.value()?;
            let other = e.name.as_deref().and_then(|n| b.get(n));
            let Some(y) = other.and_then(|p| p.value()) else {
                return Some(copy(&x));
            };
            match (x.as_object(), y.as_object()) {
                (Some(xo), Some(yo)) => {
                    let (text, kept) = difference_object(&xo, &yo);
                    (kept > 0).then_some(text)
                }
                _ => (!same(&x, &y)).then(|| copy(&x)),
            }
        },
        Vec::new(),
    )
}

// ---- writing objects ----

/// An object's text, split up around its properties.
struct Layout {
    entries: Vec<Entry>,
    /// Trivia between the last property and the closing brace.
    end: Vec<CstNode>,
    /// Text to write before the closing brace instead of `end`.
    close: Option<String>,
}

/// A property and the text around it. Written in order, the parts reproduce the source.
struct Entry {
    prop: CstObjectProp,
    name: Option<String>,
    /// Trivia before the property that isn't about it: blank lines and the comments they
    /// separate from it. Kept when the property is removed.
    detached: Vec<CstNode>,
    /// The line break the property's lines start after, or empty if it shares its line with
    /// whatever comes before it.
    linebreak: String,
    /// The comment lines directly above the property, with their line breaks.
    comments: String,
    /// Text before the property on its own line, usually just indentation.
    indent: String,
    /// Comments after the property on the same line, with the space before them.
    trailing: String,
    /// Indentation of the line the property is on.
    line_indent: String,
}

/// A property to write. A comma is added after `text` if another property follows.
struct Item {
    lead: String,
    text: String,
    trailing: String,
}

impl Layout {
    /// `indent` is the indentation of the line the object starts on.
    fn new(obj: &CstObject, indent: &str) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        let mut trivia = Vec::new();
        // Braces and commas are written fresh, so only properties and trivia are kept.
        for child in obj.children().into_iter().filter(|c| !c.is_token()) {
            match child.as_object_prop() {
                Some(prop) => {
                    let trivia = std::mem::take(&mut trivia);
                    let before = take_trailing(entries.last_mut(), trivia);
                    entries.push(Entry::new(prop, &before, indent));
                }
                None => trivia.push(child),
            }
        }
        let end = take_trailing(entries.last_mut(), trivia);
        Self {
            entries,
            end,
            close: None,
        }
    }

    fn get(&self, name: Option<&str>) -> Option<&Entry> {
        let name = name?;
        self.entries
            .iter()
            .find(|e| e.name.as_deref() == Some(name))
    }

    /// Writes the object with each property's value given by `value`, followed by `extra`.
    /// A property whose value is `None` is removed along with the comment lines directly above
    /// it and its trailing comments. Also returns how many properties were written.
    fn write(
        &self,
        mut value: impl FnMut(&Entry) -> Option<String>,
        extra: Vec<Item>,
    ) -> (String, usize) {
        let mut out = String::from("{");
        let mut count = 0;
        // The trailing comments of the last property written, which go after its comma if
        // another property follows.
        let mut held = String::new();
        // Trivia since the last property written, and whether properties were removed from it.
        let mut gap = Vec::new();
        let mut removed = false;
        // Where a run of removed properties started, for a following property on the same line.
        let mut start: Option<String> = None;

        let push = |out: &mut String, count: &mut usize, held: &mut String, item: Item| {
            if *count > 0 {
                out.push(',');
            }
            out.push_str(held);
            *held = item.trailing;
            out.push_str(&item.lead);
            out.push_str(&item.text);
            *count += 1;
        };

        for e in &self.entries {
            gap.extend(e.detached.iter().cloned());
            let Some(value) = value(e) else {
                if start.is_none() || !e.detached.is_empty() {
                    let ws = &e.indent[..e.indent.len() - e.indent.trim_start().len()];
                    start = Some(format!("{}{ws}", e.linebreak));
                }
                removed = true;
                continue;
            };
            let lead = match start.take() {
                Some(start) if e.linebreak.is_empty() && e.indent.trim().is_empty() => start,
                _ => format!("{}{}{}", e.linebreak, e.comments, e.indent),
            };
            let gap_text = gap_text(&gap, removed, count == 0, !e.linebreak.is_empty(), false);
            gap.clear();
            removed = false;
            push(
                &mut out,
                &mut count,
                &mut held,
                Item {
                    lead: gap_text + &lead,
                    text: prop_text(&e.prop, &value),
                    trailing: e.trailing.clone(),
                },
            );
        }
        for item in extra {
            let gap_text = gap_text(&gap, removed, count == 0, true, false);
            gap.clear();
            removed = false;
            push(
                &mut out,
                &mut count,
                &mut held,
                Item {
                    lead: gap_text + &item.lead,
                    ..item
                },
            );
        }

        gap.extend(self.end.iter().cloned());
        if count == 0 && gap.iter().all(|n| n.is_whitespace() || n.is_newline()) {
            return ("{}".to_string(), 0);
        }
        out.push_str(&held);
        match &self.close {
            Some(close) => out.push_str(close),
            None => out.push_str(&gap_text(&gap, removed, count == 0, false, true)),
        }
        out.push('}');
        (out, count)
    }
}

/// The text of the trivia between two things written in an object. Where properties were
/// `removed` from it, its blank lines are collapsed into one, and dropped next to the braces.
fn gap_text(
    nodes: &[CstNode],
    removed: bool,
    at_start: bool,
    ends_line: bool,
    at_end: bool,
) -> String {
    if !removed {
        return text(nodes);
    }
    // The first line continues the line before; each later line starts with its line break.
    let mut lines = Vec::new();
    let mut from = 0;
    for (i, node) in nodes.iter().enumerate() {
        if node.is_newline() {
            lines.push(&nodes[from..i]);
            from = i;
        }
    }
    lines.push(&nodes[from..]);
    let blank = |line: &[CstNode]| line.iter().all(|n| n.is_whitespace() || n.is_newline());

    // Only whole lines are tidied; the last runs on into whatever follows, unless that starts
    // a new line itself.
    let whole = if ends_line && !at_end {
        lines.len()
    } else {
        lines.len() - 1
    };
    let last_content = (1..whole).rev().find(|&i| !blank(lines[i])).unwrap_or(0);

    let mut out = text(lines[0]);
    let mut prev_blank = at_start;
    for (i, line) in lines.iter().enumerate().skip(1) {
        if i < whole && blank(line) {
            if prev_blank || (at_end && i > last_content) {
                continue;
            }
            prev_blank = true;
        } else {
            prev_blank = false;
        }
        out.push_str(&text(line));
    }
    out
}

impl Entry {
    /// `before` is the trivia between the previous property (or the opening brace) and this one.
    fn new(prop: CstObjectProp, before: &[CstNode], obj_indent: &str) -> Self {
        let name = prop.decoded_name();
        let breaks: Vec<usize> = (0..before.len())
            .filter(|&i| before[i].is_newline())
            .collect();
        let Some(&last) = breaks.last() else {
            return Self {
                prop,
                name,
                detached: Vec::new(),
                linebreak: String::new(),
                comments: String::new(),
                indent: text(before),
                trailing: String::new(),
                line_indent: obj_indent.to_string(),
            };
        };

        // Walk up over the comment lines directly above. The text before the first line break
        // is on the line of whatever came before, so it never belongs to this property.
        let mut start = breaks.len() - 1;
        while start > 0
            && before[breaks[start - 1] + 1..breaks[start]]
                .iter()
                .any(|n| n.is_comment())
        {
            start -= 1;
        }
        let start = breaks[start];

        let indent = text(&before[last + 1..]);
        let line_indent = indent[..indent.len() - indent.trim_start().len()].to_string();
        Self {
            prop,
            name,
            detached: before[..start].to_vec(),
            linebreak: before[start].to_string(),
            comments: text(&before[start + 1..=last]),
            indent,
            trailing: String::new(),
            line_indent,
        }
    }
}
/// Moves the comments on the same line as `entry`'s property out of `trivia` (the trivia after
/// it) and into its trailing text, returning the rest.
fn take_trailing(entry: Option<&mut Entry>, mut trivia: Vec<CstNode>) -> Vec<CstNode> {
    let Some(entry) = entry else {
        return trivia;
    };
    let line_end = trivia
        .iter()
        .position(|n| n.is_newline())
        .unwrap_or(trivia.len());
    if let Some(last_comment) = trivia[..line_end].iter().rposition(|n| n.is_comment()) {
        entry.trailing = text(&trivia[..=last_comment]);
        trivia.drain(..=last_comment);
    }
    trivia
}

/// A property's text with its value written as `value`.
fn prop_text(prop: &CstObjectProp, value: &str) -> String {
    let children = prop.children();
    let mut out = match children.split_last() {
        Some((_value, rest)) => text(rest),
        None => String::new(),
    };
    out.push_str(value);
    out
}

/// A value's text, with objects written fresh so they have no trailing commas.
fn copy(value: &CstNode) -> String {
    match value.as_object() {
        Some(obj) => {
            let layout = Layout::new(&obj, "");
            layout.write(|e| Some(copy(&e.prop.value()?)), Vec::new()).0
        }
        None => value.to_string(),
    }
}

fn text(nodes: &[CstNode]) -> String {
    nodes.iter().map(|n| n.to_string()).collect()
}

/// Moves text copied from another file from one indentation to another.
struct Reindent<'a> {
    from: &'a str,
    from_unit: Option<&'a str>,
    to: &'a str,
    to_unit: Option<&'a str>,
    newline: &'a str,
}

impl Reindent<'_> {
    /// Re-indents each line (after the first unless `first_line`) that starts with `from`,
    /// converting each level of indentation beyond it from one indent unit to the other. Line
    /// breaks are converted to `newline`.
    fn apply(&self, text: &str, first_line: bool) -> String {
        let mut out = String::new();
        for (i, line) in text.split('\n').enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if i > 0 {
                out.push_str(self.newline);
            }
            let rest = (i > 0 || first_line)
                .then(|| line.strip_prefix(self.from))
                .flatten()
                .filter(|_| !line.is_empty());
            let Some(mut rest) = rest else {
                out.push_str(line);
                continue;
            };
            out.push_str(self.to);
            if let (Some(from), Some(to)) = (self.from_unit, self.to_unit) {
                while let Some(r) = rest.strip_prefix(from) {
                    out.push_str(to);
                    rest = r;
                }
            }
            out.push_str(rest);
        }
        out
    }
}

// ---- comparing values ----

fn same(a: &CstNode, b: &CstNode) -> bool {
    values_equal(&to_input(a), &to_input(b))
}

fn to_input(node: &CstNode) -> CstInputValue {
    if let Some(obj) = node.as_object() {
        return CstInputValue::Object(
            obj.properties()
                .into_iter()
                .filter_map(|p| Some((p.decoded_name()?, to_input(&p.value()?))))
                .collect(),
        );
    }
    if let Some(arr) = node.as_array() {
        return CstInputValue::Array(arr.elements().iter().map(to_input).collect());
    }
    match node {
        CstNode::Leaf(CstLeafNode::StringLit(s)) => {
            CstInputValue::String(s.decoded_value().unwrap_or_else(|_| s.raw_value()))
        }
        CstNode::Leaf(CstLeafNode::NumberLit(n)) => CstInputValue::Number(n.to_string()),
        CstNode::Leaf(CstLeafNode::BooleanLit(b)) => CstInputValue::Bool(b.value()),
        CstNode::Leaf(CstLeafNode::WordLit(w)) => CstInputValue::String(w.to_string()),
        _ => CstInputValue::Null,
    }
}

fn values_equal(a: &CstInputValue, b: &CstInputValue) -> bool {
    match (a, b) {
        (CstInputValue::Null, CstInputValue::Null) => true,
        (CstInputValue::Bool(a), CstInputValue::Bool(b)) => a == b,
        // Treat numerically equal literals (e.g. `1` and `1.0`) as the same.
        (CstInputValue::Number(a), CstInputValue::Number(b)) => {
            a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if x == y)
        }
        (CstInputValue::String(a), CstInputValue::String(b)) => a == b,
        (CstInputValue::Array(a), CstInputValue::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| values_equal(a, b))
        }
        (CstInputValue::Object(a), CstInputValue::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.iter()
                        .find(|(other_key, _)| other_key == key)
                        .is_some_and(|(_, other)| values_equal(value, other))
                })
        }
        _ => false,
    }
}
