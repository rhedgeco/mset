use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{
    CstInputValue, CstLeafNode, CstNode, CstObject, CstObjectProp, CstRootNode,
};

#[derive(Parser)]
#[command(version, about = "Update and compare JSON/JSONC files")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Three-way update: apply the changes from SNAPSHOT to NEW onto FILE, keeping FILE's edits
    ///
    /// Values in FILE that still match SNAPSHOT are updated to NEW (or removed if NEW drops
    /// them). Values that were changed or added in FILE are kept. FILE's comments and
    /// formatting are preserved.
    Update {
        /// File to update
        file: PathBuf,
        /// What FILE was last updated to; use an empty file if there is none
        #[arg(long, value_name = "SNAPSHOT")]
        from: PathBuf,
        /// What to update FILE to
        #[arg(long, value_name = "NEW")]
        to: PathBuf,
        /// Write the result to this file instead of stdout (can be FILE itself)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Bring back keys that were deleted from FILE but are still in NEW
        #[arg(long)]
        restore_deleted: bool,
    },
    /// Report paths present in both files whose values differ
    ///
    /// Exits with 0 if no values differ, 1 if any do, and 2 on error.
    Check { left: PathBuf, right: PathBuf },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Command::Update {
            file,
            from,
            to,
            output,
            restore_deleted,
        } => {
            // Everything is read before anything is written, so OUTPUT may be FILE itself.
            let current = load(&file)?;
            let from = load(&from)?;
            let to = load(&to)?;
            update_root(&current, from.value(), to.value(), restore_deleted);

            let updated = current.to_string();
            match output {
                Some(path) => fs::write(&path, updated)
                    .map_err(|e| format!("failed to write {}: {e}", path.display()))?,
                None => print!("{updated}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { left, right } => {
            let left_root = load(&left)?;
            let right_root = load(&right)?;

            let mut changes = Vec::new();
            if let (Some(l), Some(r)) = (left_root.value(), right_root.value()) {
                collect_changes(&l, &r, "", &mut changes);
            }

            for change in &changes {
                println!("{}: {} -> {}", change.path, change.left, change.right);
            }
            Ok(if changes.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
    }
}

fn load(path: &Path) -> Result<CstRootNode, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    CstRootNode::parse(&text, &ParseOptions::default())
        .map_err(|e| format!("failed to parse {}: {e}", path.display()))
}

// ---- update ----

fn update_root(
    current: &CstRootNode,
    from: Option<CstNode>,
    to: Option<CstNode>,
    restore_deleted: bool,
) {
    let Some(cur) = current.value() else {
        // An empty FILE only gets NEW's value if it wasn't emptied on purpose.
        if let Some(to) = &to
            && (from.is_none() || restore_deleted)
        {
            current.set_value(to_input(to));
        }
        return;
    };

    if let (Some(cur_obj), Some(to_obj)) =
        (cur.as_object(), to.as_ref().and_then(|t| t.as_object()))
    {
        let from_obj = from.as_ref().and_then(|f| f.as_object());
        update_object(&cur_obj, from_obj.as_ref(), &to_obj, restore_deleted);
    } else if from.as_ref().is_some_and(|f| same(&cur, f)) {
        match &to {
            Some(to) if !same(&cur, to) => current.set_value(to_input(to)),
            Some(_) => {}
            None => current.clear_children(),
        }
    }
}

/// Updates `cur` in place. Objects present in both `cur` and `to` are updated recursively;
/// anything else is replaced or removed only if it is unchanged from `from`. New keys are
/// appended to the end of the object.
fn update_object(cur: &CstObject, from: Option<&CstObject>, to: &CstObject, restore_deleted: bool) {
    for prop in cur.properties() {
        let (Some(name), Some(cur_value)) = (prop.decoded_name(), prop.value()) else {
            continue;
        };
        let from_value = from.and_then(|f| f.get(&name)).and_then(|p| p.value());
        let to_value = to.get(&name).and_then(|p| p.value());

        if let (Some(cur_obj), Some(to_obj)) = (
            cur_value.as_object(),
            to_value.as_ref().and_then(|t| t.as_object()),
        ) {
            let from_obj = from_value.as_ref().and_then(|f| f.as_object());
            update_object(&cur_obj, from_obj.as_ref(), &to_obj, restore_deleted);
        } else if from_value.is_some_and(|f| same(&cur_value, &f)) {
            match to_value {
                Some(to_value) if !same(&cur_value, &to_value) => {
                    prop.set_value(to_input(&to_value))
                }
                Some(_) => {}
                None => remove_prop(prop),
            }
        }
        // Otherwise the value was changed or added locally, so it is kept as is.
    }

    for prop in to.properties() {
        let (Some(name), Some(to_value)) = (prop.decoded_name(), prop.value()) else {
            continue;
        };
        if cur.get(&name).is_some() {
            continue;
        }
        let deleted_locally = from.is_some_and(|f| f.get(&name).is_some());
        if !deleted_locally || restore_deleted {
            cur.append(&name, to_input(&to_value));
        }
    }
}

/// Removes a property along with the comment lines directly above it (up to a blank line).
fn remove_prop(prop: CstObjectProp) {
    let siblings: Vec<_> = prop.previous_siblings().collect();
    let mut siblings = siblings.into_iter();

    // Skip the property's own indentation. If anything else shares its line, there are no
    // comment lines above it to remove.
    let starts_line = loop {
        match siblings.next() {
            Some(n) if n.is_whitespace() => {}
            Some(n) => break n.is_newline(),
            None => break false,
        }
    };

    let mut comments = Vec::new();
    if starts_line {
        'lines: loop {
            let mut line = Vec::new();
            loop {
                match siblings.next() {
                    Some(n) if n.is_whitespace() => {}
                    Some(n) if n.is_comment() => line.push(n),
                    Some(n) if n.is_newline() => break,
                    // The line also holds code, so its comments belong to that code.
                    _ => break 'lines,
                }
            }
            if line.is_empty() {
                break; // blank line
            }
            comments.extend(line);
        }
    }

    for comment in comments {
        let is_line_comment =
            matches!(&comment, CstNode::Leaf(CstLeafNode::Comment(c)) if c.is_line_comment());
        if !is_line_comment {
            // Line comments take their indentation and line break with them; block comments don't.
            let before: Vec<_> = comment.previous_siblings().collect();
            for node in before {
                if node.is_whitespace() {
                    node.remove();
                } else {
                    if node.is_newline() {
                        node.remove();
                    }
                    break;
                }
            }
        }
        comment.remove();
    }

    prop.remove();
}

fn same(a: &CstNode, b: &CstNode) -> bool {
    values_equal(&to_input(a), &to_input(b))
}

// ---- check ----

struct Change {
    path: String,
    left: String,
    right: String,
}

fn collect_changes(left: &CstNode, right: &CstNode, path: &str, out: &mut Vec<Change>) {
    if let (Some(l), Some(r)) = (left.as_object(), right.as_object()) {
        for prop in l.properties() {
            let (Some(name), Some(lv)) = (prop.decoded_name(), prop.value()) else {
                continue;
            };
            if let Some(rv) = r.get(&name).and_then(|p| p.value()) {
                collect_changes(&lv, &rv, &key_path(path, &name), out);
            }
        }
        return;
    }

    if let (Some(l), Some(r)) = (left.as_array(), right.as_array()) {
        // Only indices present in both arrays are compared.
        for (i, (lv, rv)) in l.elements().iter().zip(r.elements().iter()).enumerate() {
            collect_changes(lv, rv, &format!("{path}[{i}]"), out);
        }
        return;
    }

    let (l, r) = (to_input(left), to_input(right));
    if !values_equal(&l, &r) {
        out.push(Change {
            path: display_path(path),
            left: render(&l),
            right: render(&r),
        });
    }
}

fn key_path(parent: &str, key: &str) -> String {
    let is_ident = key
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if is_ident {
        format!("{parent}.{key}")
    } else {
        format!("{parent}[{}]", quote(key))
    }
}

/// Formats paths jq-style: `.`, `.a.b`, `.[0]`, `.a["some key"]`.
fn display_path(path: &str) -> String {
    if path.is_empty() || path.starts_with('[') {
        format!(".{path}")
    } else {
        path.to_string()
    }
}

// ---- value helpers ----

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

/// Renders a value as compact single-line JSON.
fn render(value: &CstInputValue) -> String {
    match value {
        CstInputValue::Null => "null".to_string(),
        CstInputValue::Bool(b) => b.to_string(),
        CstInputValue::Number(n) => n.clone(),
        CstInputValue::String(s) => quote(s),
        CstInputValue::Array(items) => {
            let items: Vec<_> = items.iter().map(render).collect();
            format!("[{}]", items.join(", "))
        }
        CstInputValue::Object(props) => {
            let props: Vec<_> = props
                .iter()
                .map(|(k, v)| format!("{}: {}", quote(k), render(v)))
                .collect();
            format!("{{{}}}", props.join(", "))
        }
    }
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
