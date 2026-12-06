//! The Rust port of `src/zen/tokens/`.
//!
//! Pure Rust port (`#![forbid(unsafe_code)]`) of `mergeZenTokens` and its helpers
//! `tokenFiles`, `loadZenTokens`, and `cssValue` from `src/zen/tokens/tokens.mjs`.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

const VERSATILE_COLOR_CATEGORIES: [&str; 4] = [
    "background-color",
    "border-color",
    "text-color",
    "icon-color",
];

#[derive(Debug, Clone)]
struct ZenToken {
    name: String,
    file: String,
    categories: Vec<String>,
    value: Value,
    external: bool,
}

fn is_valid_custom_property_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("--") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn collect_token_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("Failed reading {}: {e}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed iterating {}: {e}", dir.display()))?;

    entries.sort_by_key(|a| a.file_name());

    for entry in entries {
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("Failed reading file type {}: {e}", path.display()))?;
        if file_type.is_dir() {
            collect_token_files(&path, out)?;
        } else if entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.ends_with(".tokens.json"))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn load_zen_tokens(base_dir: &Path) -> Result<Vec<ZenToken>, String> {
    let mut files = Vec::new();
    collect_token_files(base_dir, &mut files)?;

    let mut tokens = Vec::new();
    let mut seen: HashMap<String, String> = HashMap::new();

    for path in files {
        let rel = path
            .strip_prefix(base_dir)
            .map_err(|e| format!("Relative path error: {e}"))?;
        let file = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");

        let raw =
            std::fs::read_to_string(&path).map_err(|e| format!("Failed reading {file}: {e}"))?;
        let groups: Map<String, Value> =
            serde_json::from_str(&raw).map_err(|e| format!("SyntaxError: {file}: {e}"))?;

        for (group, entries_val) in groups {
            if group.starts_with('$') {
                continue;
            }
            let entries = entries_val
                .as_object()
                .ok_or_else(|| format!("TypeError: {file}: group \"{group}\" must be an object"))?;

            for (token_name, def_val) in entries {
                if !is_valid_custom_property_name(token_name) {
                    return Err(format!(
                        "{file}: \"{token_name}\" is not a custom property name"
                    ));
                }
                if let Some(prev_file) = seen.get(token_name) {
                    return Err(format!(
                        "{file}: {token_name} is already defined in {prev_file}"
                    ));
                }
                seen.insert(token_name.clone(), file.clone());

                let def = def_val.as_object().ok_or_else(|| {
                    format!("TypeError: {file}: {token_name} definition must be an object")
                })?;

                let is_external = def.get("external").and_then(Value::as_bool) == Some(true);
                let val_opt = def.get("value").filter(|v| !is_js_undefined(v));
                if is_external == val_opt.is_some() {
                    return Err(format!(
                        "{file}: {token_name} needs either a \"value\" or \"external\": true"
                    ));
                }

                let mut categories = if group == "versatile-color" {
                    VERSATILE_COLOR_CATEGORIES
                        .iter()
                        .map(|s| (*s).to_string())
                        .collect()
                } else {
                    vec![group.clone()]
                };
                if let Some(also) = def.get("also").and_then(Value::as_array) {
                    for cat in also {
                        if let Some(s) = cat.as_str() {
                            categories.push(s.to_string());
                        }
                    }
                }

                tokens.push(ZenToken {
                    name: token_name.clone(),
                    file: file.clone(),
                    categories,
                    value: val_opt.cloned().unwrap_or(Value::Null),
                    external: is_external,
                });
            }
        }
    }

    Ok(tokens)
}

fn css_value(token: &ZenToken) -> Value {
    if let Some(obj) = token.value.as_object() {
        let light = js_prop_to_string(obj.get("light"));
        let dark = js_prop_to_string(obj.get("dark"));
        Value::String(format!("light-dark({light}, {dark})"))
    } else {
        token.value.clone()
    }
}

fn js_prop_to_string(val: Option<&Value>) -> String {
    match val {
        None => "undefined".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
    }
}

fn is_js_undefined(v: &Value) -> bool {
    matches!(
        v,
        Value::Object(m) if m.len() == 1 && m.get("$undefined").and_then(Value::as_bool) == Some(true)
    )
}

fn clone_js_iterable_array(v: &Value) -> Result<Vec<Value>, String> {
    match v {
        Value::Array(arr) => Ok(arr.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("TypeError: tokens is not iterable".to_string()),
    }
}

/// Port of `mergeZenTokens` (`src/zen/tokens/tokens.mjs:98`).
pub fn merge_zen_tokens(tokens_table: Value, tokens_dir: &Path) -> Result<Value, String> {
    if tokens_table.is_null() || is_js_undefined(&tokens_table) {
        return Err("TypeError: Cannot convert undefined or null to object".to_string());
    }

    let mut merged: Map<String, Value> = match &tokens_table {
        Value::Object(obj) => {
            let mut out = Map::with_capacity(obj.len());
            for (category, tokens) in obj {
                out.insert(
                    category.clone(),
                    Value::Array(clone_js_iterable_array(tokens)?),
                );
            }
            out
        }
        Value::Array(arr) => {
            let mut out = Map::with_capacity(arr.len());
            for (idx, tokens) in arr.iter().enumerate() {
                out.insert(
                    idx.to_string(),
                    Value::Array(clone_js_iterable_array(tokens)?),
                );
            }
            out
        }
        Value::String(s) => {
            let mut out = Map::new();
            for (idx, ch) in s.chars().enumerate() {
                out.insert(
                    idx.to_string(),
                    Value::Array(vec![Value::String(ch.to_string())]),
                );
            }
            out
        }
        Value::Bool(_) | Value::Number(_) | Value::Null => Map::new(),
    };

    for token in load_zen_tokens(tokens_dir)? {
        let token_value = if token.external {
            Value::Object(Map::new())
        } else {
            css_value(&token)
        };

        for category in &token.categories {
            let arr = merged
                .get_mut(category)
                .and_then(Value::as_array_mut)
                .ok_or_else(|| {
                    format!(
                        "{}: {} uses unknown category \"{category}\"",
                        token.file, token.name
                    )
                })?;

            let mut entry = Map::with_capacity(2);
            entry.insert("name".to_string(), Value::String(token.name.clone()));
            entry.insert("value".to_string(), token_value.clone());
            arr.push(Value::Object(entry));
        }
    }

    Ok(Value::Object(merged))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_real_zen_tokens_into_empty_category_table() {
        let mut table = Map::new();
        for cat in [
            "space",
            "size",
            "border-radius",
            "font-size",
            "font-weight",
            "opacity",
            "background-color",
            "border-color",
            "text-color",
            "icon-color",
            "box-shadow",
            "outline",
        ] {
            table.insert(cat.to_string(), Value::Array(vec![]));
        }

        let tokens_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/zen/tokens");
        let res = merge_zen_tokens(Value::Object(table), &tokens_dir).expect("merge succeeds");
        let obj = res.as_object().unwrap();
        assert!(!obj["space"].as_array().unwrap().is_empty());
        assert!(!obj["background-color"].as_array().unwrap().is_empty());
    }
}
