use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstLeafNode, CstNode, CstObject, CstRootNode};

#[derive(Parser)]
#[command(version, about = "Merge and compare JSON/JSONC files")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Deep-merge OVERLAY into BASE, keeping BASE's comments and formatting
    Merge {
        /// File whose structure, comments, and formatting are kept
        base: PathBuf,
        /// File whose values are merged in, overriding BASE unless --keep-existing is set
        overlay: PathBuf,
        /// Write the result to this file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Only add keys missing from BASE; never overwrite its existing values
        #[arg(long)]
        keep_existing: bool,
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
        Command::Merge {
            base,
            overlay,
            output,
            keep_existing,
        } => {
            let base_root = load(&base)?;
            let overlay_root = load(&overlay)?;
            merge_root(&base_root, &overlay_root, keep_existing);

            let merged = base_root.to_string();
            match output {
                Some(path) => fs::write(&path, merged)
                    .map_err(|e| format!("failed to write {}: {e}", path.display()))?,
                None => print!("{merged}"),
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

// ---- merge ----

fn merge_root(base: &CstRootNode, overlay: &CstRootNode, keep_existing: bool) {
    let Some(overlay_value) = overlay.value() else {
        return;
    };
    match (base.object_value(), overlay_value.as_object()) {
        (Some(base_obj), Some(overlay_obj)) => {
            merge_objects(&base_obj, &overlay_obj, keep_existing)
        }
        _ if keep_existing && base.value().is_some() => {}
        _ => base.set_value(to_input(&overlay_value)),
    }
}

/// Objects are merged recursively; any other value in `overlay` replaces the one in `base`,
/// unless `keep_existing` is set. New keys are appended to the end of the base object.
fn merge_objects(base: &CstObject, overlay: &CstObject, keep_existing: bool) {
    for prop in overlay.properties() {
        let (Some(name), Some(value)) = (prop.decoded_name(), prop.value()) else {
            continue;
        };
        let Some(base_prop) = base.get(&name) else {
            base.append(&name, to_input(&value));
            continue;
        };
        match (base_prop.object_value(), value.as_object()) {
            (Some(base_obj), Some(overlay_obj)) => {
                merge_objects(&base_obj, &overlay_obj, keep_existing)
            }
            _ if keep_existing => {}
            _ => {
                // Leave equal values untouched so their formatting and inner comments survive.
                let unchanged = base_prop.value().is_some_and(|base_value| {
                    values_equal(&to_input(&base_value), &to_input(&value))
                });
                if !unchanged {
                    base_prop.set_value(to_input(&value));
                }
            }
        }
    }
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
