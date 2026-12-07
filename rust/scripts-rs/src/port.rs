//! The Rust port of `scripts/` (`scripts/tokens_studio.mjs`).
//!
//! Pure Rust port (`#![forbid(unsafe_code)]`) of `preferFirefoxColor`, `buildStudioFile`,
//! `formatTokensFile`, and `importStudioTokens` plus their CSS color/shadow/formatter helpers.

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::js;
use crate::utf16;

const SETS: [&str; 3] = ["base", "light", "dark"];

fn studio_type_for_group(group: &str) -> Option<&'static str> {
    match group {
        "background-color" | "text-color" | "icon-color" | "border-color" | "versatile-color" => {
            Some("color")
        }
        "space" => Some("spacing"),
        "size" => Some("sizing"),
        "border-radius" => Some("borderRadius"),
        "font-size" => Some("fontSizes"),
        "font-weight" => Some("fontWeights"),
        "opacity" => Some("opacity"),
        "box-shadow" => Some("boxShadow"),
        _ => None,
    }
}

fn firefox_colors() -> Vec<(String, [f64; 4])> {
    let mut out = Vec::with_capacity(18);
    for (name, rgb) in [("white", [255.0, 255.0, 255.0]), ("black", [0.0, 0.0, 0.0])] {
        for alpha in [10, 20, 30, 40, 50, 60, 70, 80, 90] {
            out.push((
                format!("var(--color-{name}-alpha-{alpha})"),
                [rgb[0], rgb[1], rgb[2], f64::from(alpha) / 100.0],
            ));
        }
    }
    out
}

fn js_parse_float(s: &str) -> f64 {
    let s = s.trim_start();
    if s.is_empty() {
        return f64::NAN;
    }
    if s.starts_with("Infinity") || s.starts_with("+Infinity") {
        return f64::INFINITY;
    }
    if s.starts_with("-Infinity") {
        return f64::NEG_INFINITY;
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    if matches!(bytes.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let mut has_digits = false;
    while matches!(bytes.get(i), Some(b'0'..=b'9')) {
        has_digits = true;
        i += 1;
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        while matches!(bytes.get(i), Some(b'0'..=b'9')) {
            has_digits = true;
            i += 1;
        }
    }
    if !has_digits {
        return f64::NAN;
    }
    let mut end = i;
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let exp_start = j;
        while matches!(bytes.get(j), Some(b'0'..=b'9')) {
            j += 1;
        }
        if j > exp_start {
            end = j;
        }
    }
    s[..end].parse::<f64>().unwrap_or(f64::NAN)
}

fn parse_color(text: &str) -> Option<[f64; 4]> {
    let value = text.trim().to_lowercase();
    match value.as_str() {
        "white" => return Some([255.0, 255.0, 255.0, 1.0]),
        "black" => return Some([0.0, 0.0, 0.0, 1.0]),
        "transparent" => return Some([0.0, 0.0, 0.0, 0.0]),
        _ => {}
    }
    for (name, rgba) in firefox_colors() {
        if value == name {
            return Some(rgba);
        }
    }
    if let Some(rest) = value.strip_prefix('#')
        && matches!(rest.len(), 3 | 4 | 6 | 8)
        && rest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        let hex = if rest.len() < 6 {
            let mut expanded = String::with_capacity(rest.len() * 2);
            for ch in rest.chars() {
                expanded.push(ch);
                expanded.push(ch);
            }
            expanded
        } else {
            rest.to_string()
        };
        let channel = |idx: usize| -> f64 {
            f64::from(u8::from_str_radix(&hex[idx..idx + 2], 16).unwrap_or(0))
        };
        let alpha = if hex.len() == 8 {
            channel(6) / 255.0
        } else {
            1.0
        };
        return Some([channel(0), channel(2), channel(4), alpha]);
    }
    let inner = value
        .strip_prefix("rgba(")
        .or_else(|| value.strip_prefix("rgb("))
        .and_then(|s| s.strip_suffix(')'))?;
    if inner.is_empty() || inner.contains(['(', ')']) {
        return None;
    }
    let parts: Vec<&str> = inner
        .split(|c: char| c.is_whitespace() || c == ',' || c == '/')
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 3 || parts.len() > 4 {
        return None;
    }
    let mut numbers = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        let number = js_parse_float(part);
        if number.is_nan() {
            return None;
        }
        let scaled = if part.ends_with('%') {
            if i == 3 {
                number / 100.0
            } else {
                (number * 255.0) / 100.0
            }
        } else {
            number
        };
        if scaled.is_nan() {
            return None;
        }
        numbers.push(scaled);
    }
    Some([
        numbers[0],
        numbers[1],
        numbers[2],
        numbers.get(3).copied().unwrap_or(1.0),
    ])
}

fn hex_byte(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    let clamped = n.clamp(0.0, 255.0);
    let rounded = js::math_round(clamped) as u8;
    format!("{rounded:02x}")
}

fn to_hex([r, g, b, a]: [f64; 4]) -> String {
    let mut out = format!("#{}{}{}", hex_byte(r), hex_byte(g), hex_byte(b));
    if a < 1.0 {
        out.push_str(&hex_byte(a * 255.0));
    }
    out
}

/// Port of `preferFirefoxColor` (`scripts/tokens_studio.mjs:114`).
pub fn prefer_firefox_color(text: String) -> Result<String, String> {
    let Some(color) = parse_color(&text) else {
        return Ok(text);
    };
    let hex = to_hex(color);
    for (name, primitive) in firefox_colors() {
        if to_hex(primitive) == hex {
            return Ok(name);
        }
    }
    Ok(text)
}

fn same_color(a: &str, b: &str) -> bool {
    let Some(x) = parse_color(a) else {
        return false;
    };
    let Some(y) = parse_color(b) else {
        return false;
    };
    to_hex(x) == to_hex(y)
}

fn is_valid_number_str(s: &str) -> bool {
    if let Some((int, frac)) = s.split_once('.') {
        !frac.is_empty()
            && int.bytes().all(|b| b.is_ascii_digit())
            && frac.bytes().all(|b| b.is_ascii_digit())
    } else {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
    }
}

fn is_valid_length(s: &str) -> bool {
    if s == "0" {
        return true;
    }
    let body = s.strip_prefix('-').unwrap_or(s);
    let Some(num) = body.strip_suffix("px").or_else(|| body.strip_suffix("rem")) else {
        return false;
    };
    if let Some((int, frac)) = num.split_once('.') {
        let int_ok = int.bytes().all(|b| b.is_ascii_digit());
        let frac_ok = frac.bytes().all(|b| b.is_ascii_digit());
        if !int_ok || !frac_ok {
            return false;
        }
        !int.is_empty() || !frac.is_empty()
    } else {
        !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit())
    }
}

fn split_top_level(text: &str, on_comma: bool) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth: i32 = 0;
    let mut current = String::new();
    for ch in text.chars() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        }
        let is_sep = if on_comma {
            ch == ','
        } else {
            ch.is_whitespace()
        };
        if depth == 0 && is_sep {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn parse_shadow(text: &str) -> Option<Vec<Value>> {
    let mut layers = Vec::new();
    for layer in split_top_level(text, true) {
        let parts = split_top_level(layer.trim(), false);
        let mut kind = "dropShadow";
        let mut color: Option<String> = None;
        let mut lengths = Vec::new();
        for part in parts {
            if part == "inset" {
                kind = "innerShadow";
            } else if is_valid_length(&part) {
                lengths.push(if js_parse_float(&part) == 0.0 {
                    "0".to_string()
                } else {
                    part
                });
            } else if color.is_none()
                && let Some(parsed) = parse_color(&part)
            {
                color = Some(to_hex(parsed));
            } else {
                return None;
            }
        }
        let color = color?;
        if lengths.len() < 2 || lengths.len() > 4 {
            return None;
        }
        let x = lengths[0].clone();
        let y = lengths[1].clone();
        let blur = lengths.get(2).cloned().unwrap_or_else(|| "0".to_string());
        let spread = lengths.get(3).cloned().unwrap_or_else(|| "0".to_string());

        let mut obj = Map::with_capacity(6);
        obj.insert("x".to_string(), Value::String(x));
        obj.insert("y".to_string(), Value::String(y));
        obj.insert("blur".to_string(), Value::String(blur));
        obj.insert("spread".to_string(), Value::String(spread));
        obj.insert("color".to_string(), Value::String(color));
        obj.insert("type".to_string(), Value::String(kind.to_string()));
        layers.push(Value::Object(obj));
    }
    if layers.is_empty() {
        None
    } else {
        Some(layers)
    }
}

fn js_prop_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n
            .as_f64()
            .map(js::number_to_string)
            .unwrap_or_else(|| n.to_string()),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Object(m) if js::is_undefined(v) => {
            let _ = m;
            "undefined".to_string()
        }
        other => js_to_string(other),
    }
}

fn shadow_to_css(value: &Value) -> String {
    let items: Vec<&Value> = match value {
        Value::Array(arr) => arr.iter().collect(),
        other => vec![other],
    };
    items
        .into_iter()
        .map(|layer| {
            let obj = layer.as_object();
            let inset = obj.is_some_and(|o| {
                o.get("type").and_then(Value::as_str) == Some("innerShadow")
                    || o.get("inset").is_some_and(is_truthy)
            });
            let get_field = |primary: &str, fallback: Option<&str>| -> Option<String> {
                let o = obj?;
                let v = o
                    .get(primary)
                    .filter(|val| !js::is_undefined(val))
                    .or_else(|| fallback.and_then(|f| o.get(f)))
                    .filter(|val| !js::is_undefined(val) && !val.is_null())?;
                Some(js_prop_str(v))
            };
            let spread_raw = get_field("spread", None);
            let spread_str = match spread_raw {
                None => String::new(),
                Some(s) if js_parse_float(&s) == 0.0 => String::new(),
                Some(s) => s,
            };
            let raw_parts = [
                Some(if inset {
                    "inset".to_string()
                } else {
                    String::new()
                }),
                get_field("x", Some("offsetX")),
                get_field("y", Some("offsetY")),
                get_field("blur", None),
                Some(spread_str),
                get_field("color", None),
            ];
            raw_parts
                .into_iter()
                .flatten()
                .filter(|p| !p.is_empty())
                .map(|p| {
                    if js_parse_float(&p) == 0.0 {
                        "0".to_string()
                    } else {
                        p
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Object(_) if js::is_undefined(v) => false,
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn same_shadow(a: &str, b: &str) -> bool {
    let Some(x) = parse_shadow(a) else {
        return false;
    };
    let Some(y) = parse_shadow(b) else {
        return false;
    };
    x == y
}

#[derive(Debug, Clone)]
struct ZenToken {
    name: String,
    file: String,
    group: String,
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

fn load_zen_tokens(tokens_dir: &Path) -> Result<Vec<ZenToken>, String> {
    let mut files = Vec::new();
    collect_token_files(tokens_dir, &mut files)?;
    let mut tokens = Vec::new();
    let mut seen: HashMap<String, String> = HashMap::new();
    for path in files {
        let rel = path
            .strip_prefix(tokens_dir)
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
                let val_opt = def.get("value").filter(|v| !js::is_undefined(v));
                if is_external == val_opt.is_some() {
                    return Err(format!(
                        "{file}: {token_name} needs either a \"value\" or \"external\": true"
                    ));
                }
                tokens.push(ZenToken {
                    name: token_name.clone(),
                    file: file.clone(),
                    group: group.clone(),
                    value: val_opt.cloned().unwrap_or(Value::Null),
                    external: is_external,
                });
            }
        }
    }
    Ok(tokens)
}

struct StudioToken {
    studio_type: &'static str,
    values: Vec<(&'static str, Value)>,
}

fn to_studio(group: &str, value: &Value, external: bool) -> Option<StudioToken> {
    let studio_type = studio_type_for_group(group)?;
    if external {
        return None;
    }
    if studio_type == "color" {
        if let Some(obj) = value.as_object() {
            let light_str = obj.get("light").and_then(Value::as_str)?;
            let dark_str = obj.get("dark").and_then(Value::as_str)?;
            let light = parse_color(light_str)?;
            let dark = parse_color(dark_str)?;
            return Some(StudioToken {
                studio_type,
                values: vec![
                    ("light", Value::String(to_hex(light))),
                    ("dark", Value::String(to_hex(dark))),
                ],
            });
        }
        let s = value.as_str()?;
        let color = parse_color(s)?;
        return Some(StudioToken {
            studio_type,
            values: vec![("base", Value::String(to_hex(color)))],
        });
    }
    let s = value.as_str()?;
    if studio_type == "boxShadow" {
        let shadow = parse_shadow(s)?;
        let val = if shadow.len() == 1 {
            shadow.into_iter().next().unwrap_or(Value::Null)
        } else {
            Value::Array(shadow)
        };
        return Some(StudioToken {
            studio_type,
            values: vec![("base", val)],
        });
    }
    if studio_type == "opacity" || studio_type == "fontWeights" {
        return is_valid_number_str(s).then(|| StudioToken {
            studio_type,
            values: vec![("base", Value::String(s.to_string()))],
        });
    }
    is_valid_length(s).then(|| StudioToken {
        studio_type,
        values: vec![("base", Value::String(s.to_string()))],
    })
}

fn resolve_pull_dir(tokens_dir: &Path) -> PathBuf {
    let mut base = tokens_dir.to_path_buf();
    for _ in 0..3 {
        if let Some(parent) = base.parent() {
            base = parent.to_path_buf();
        }
    }
    base.join(".tokens-studio")
}

/// Port of `buildStudioFile` (`scripts/tokens_studio.mjs:260`).
pub fn build_studio_file(tokens_dir: &Path) -> Result<Value, String> {
    let mut sets: Map<String, Value> = SETS
        .iter()
        .map(|s| ((*s).to_string(), Value::Object(Map::new())))
        .collect();

    for token in load_zen_tokens(tokens_dir)? {
        let Some(studio) = to_studio(&token.group, &token.value, token.external) else {
            continue;
        };
        for (set_name, val) in studio.values {
            let set_map = sets
                .get_mut(set_name)
                .and_then(Value::as_object_mut)
                .ok_or_else(|| format!("Missing token set {set_name}"))?;
            let group_map = set_map
                .entry(token.group.clone())
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or_else(|| format!("Group {} is not an object", token.group))?;
            let mut entry = Map::with_capacity(2);
            entry.insert("value".to_string(), val);
            entry.insert(
                "type".to_string(),
                Value::String(studio.studio_type.to_string()),
            );
            let short_name = token.name.get(2..).unwrap_or(&token.name).to_string();
            group_map.insert(short_name, Value::Object(entry));
        }
    }

    let make_theme = |name: &str, mode: &str| -> Value {
        let mut selected = Map::with_capacity(2);
        selected.insert("base".to_string(), Value::String("enabled".to_string()));
        selected.insert(mode.to_string(), Value::String("enabled".to_string()));

        let mut theme = Map::with_capacity(4);
        theme.insert("id".to_string(), Value::String(format!("zen-{mode}")));
        theme.insert("name".to_string(), Value::String(name.to_string()));
        theme.insert("group".to_string(), Value::String("Zen".to_string()));
        theme.insert("selectedTokenSets".to_string(), Value::Object(selected));
        Value::Object(theme)
    };

    let mut metadata = Map::with_capacity(1);
    metadata.insert(
        "tokenSetOrder".to_string(),
        Value::Array(
            SETS.iter()
                .map(|s| Value::String((*s).to_string()))
                .collect(),
        ),
    );

    let mut file = sets;
    file.insert(
        "$themes".to_string(),
        Value::Array(vec![
            make_theme("Light", "light"),
            make_theme("Dark", "dark"),
        ]),
    );
    file.insert("$metadata".to_string(), Value::Object(metadata));

    let json = serde_json::to_string_pretty(&Value::Object(file))
        .map_err(|e| format!("Failed serializing studio file: {e}"))?;
    Ok(Value::String(format!("{json}\n")))
}

fn parse_array_index(key: &str) -> Option<u32> {
    if key == "0" {
        return Some(0);
    }
    if key.starts_with('0') || key.is_empty() {
        return None;
    }
    let idx = key.parse::<u32>().ok()?;
    (idx < u32::MAX).then_some(idx)
}

fn js_object_entries(val: &Value) -> Result<Vec<(String, Value)>, String> {
    if val.is_null() || js::is_undefined(val) {
        return Err("TypeError: Cannot convert undefined or null to object".to_string());
    }
    match val {
        Value::Object(obj) => {
            let mut indices: Vec<(u32, String, Value)> = Vec::new();
            let mut strings: Vec<(String, Value)> = Vec::new();
            for (k, v) in obj {
                if let Some(idx) = parse_array_index(k) {
                    indices.push((idx, k.clone(), v.clone()));
                } else {
                    strings.push((k.clone(), v.clone()));
                }
            }
            indices.sort_by_key(|(idx, _, _)| *idx);
            let mut out = Vec::with_capacity(indices.len() + strings.len());
            for (_, k, v) in indices {
                out.push((k, v));
            }
            out.extend(strings);
            Ok(out)
        }
        Value::Array(arr) => Ok(arr
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v.clone()))
            .collect()),
        Value::String(s) => {
            let units: Vec<u16> = s.encode_utf16().collect();
            Ok((0..units.len())
                .map(|i| {
                    let ch = utf16::slice_units(&units, i, i + 1);
                    (i.to_string(), js::utf16_string(ch))
                })
                .collect())
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(Vec::new()),
    }
}

fn json_escape_utf16_units(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len() + 2);
    out.push('"');
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if (0xD800..=0xDBFF).contains(&u)
            && i + 1 < units.len()
            && (0xDC00..=0xDFFF).contains(&units[i + 1])
        {
            if let Ok(s) = String::from_utf16(&units[i..i + 2]) {
                out.push_str(&s);
            }
            i += 2;
            continue;
        }
        if (0xD800..=0xDFFF).contains(&u) {
            out.push_str(&format!("\\u{u:04x}"));
        } else if let Some(ch) = char::from_u32(u32::from(u)) {
            let escaped = serde_json::to_string(&ch).unwrap_or_default();
            if escaped.len() >= 2 {
                out.push_str(&escaped[1..escaped.len() - 1]);
            }
        }
        i += 1;
    }
    out.push('"');
    out
}

fn stringify_primitive(val: &Value) -> String {
    if let Some(f) = js::as_number(val) {
        if f.is_finite() {
            return js::number_to_string(f);
        }
        return "null".to_string();
    }
    if let Some(units) = js::string_units(val) {
        return json_escape_utf16_units(&units);
    }
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(true) => "true".to_string(),
        Value::Bool(false) => "false".to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()),
        _ => "null".to_string(),
    }
}

fn format_print(
    val: &Value,
    indent: usize,
    column: usize,
    trailing: usize,
) -> Result<String, String> {
    let is_object = match val {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
        Value::Array(_) => true,
        Value::Object(_) => {
            !js::is_undefined(val)
                && js::as_number(val).is_none()
                && js::string_units(val).is_none()
        }
    };
    if !is_object {
        return Ok(stringify_primitive(val));
    }
    let is_array = val.is_array();
    let entries: Vec<(Option<String>, Value)> = match val {
        Value::Array(arr) => arr.iter().cloned().map(|v| (None, v)).collect(),
        _ => js_object_entries(val)?
            .into_iter()
            .map(|(k, v)| (Some(k), v))
            .collect(),
    };
    let (open, close) = if is_array { ("[", "]") } else { ("{", "}") };
    if entries.is_empty() {
        return Ok(format!("{open}{close}"));
    }
    let key_prefix = |name: &Option<String>| -> String {
        match name {
            None => String::new(),
            Some(k) => {
                let quoted = serde_json::to_string(k).unwrap_or_else(|_| "\"\"".to_string());
                format!("{quoted}: ")
            }
        }
    };
    let flat_parts: Result<Vec<String>, String> = entries
        .iter()
        .map(|(name, item)| {
            Ok(format!(
                "{}{}",
                key_prefix(name),
                format_print(item, 0, 0, 0)?
            ))
        })
        .collect();
    let flat = flat_parts?.join(", ");
    let inline = if is_array {
        format!("[{flat}]")
    } else {
        format!("{{ {flat} }}")
    };
    if !inline.contains('\n') && column + inline.encode_utf16().count() + trailing <= 80 {
        return Ok(inline);
    }
    let pad = " ".repeat(indent + 2);
    let mut lines = Vec::with_capacity(entries.len());
    for (i, (name, item)) in entries.iter().enumerate() {
        let prefix = format!("{pad}{}", key_prefix(name));
        let comma = usize::from(i + 1 < entries.len());
        let printed = format_print(item, indent + 2, prefix.encode_utf16().count(), comma)?;
        let suffix = if comma == 1 { "," } else { "" };
        lines.push(format!("{prefix}{printed}{suffix}"));
    }
    Ok(format!(
        "{open}\n{}\n{}{close}",
        lines.join("\n"),
        " ".repeat(indent)
    ))
}

/// Port of `formatTokensFile` (`scripts/tokens_studio.mjs:322`).
pub fn format_tokens_file(groups: Value) -> Result<Value, String> {
    let group_entries = js_object_entries(&groups)?;
    let mut body = Vec::with_capacity(group_entries.len());
    for (group, tokens) in group_entries {
        let token_entries = js_object_entries(&tokens)?;
        let mut lines = Vec::with_capacity(token_entries.len());
        let total = token_entries.len();
        for (i, (name, token_val)) in token_entries.into_iter().enumerate() {
            let quoted_name = serde_json::to_string(&name).unwrap_or_else(|_| "\"\"".to_string());
            let prefix = format!("    {quoted_name}: ");
            let comma = usize::from(i + 1 < total);
            let printed = format_print(&token_val, 4, prefix.encode_utf16().count(), comma)?;
            let suffix = if comma == 1 { "," } else { "" };
            lines.push(format!("{prefix}{printed}{suffix}"));
        }
        let quoted_group = serde_json::to_string(&group).unwrap_or_else(|_| "\"\"".to_string());
        body.push(format!("  {quoted_group}: {{\n{}\n  }}", lines.join("\n")));
    }
    Ok(Value::String(format!("{{\n{}\n}}\n", body.join(",\n"))))
}

fn js_to_string(v: &Value) -> String {
    if let Some(f) = js::as_number(v) {
        return js::number_to_string(f);
    }
    if js::is_undefined(v) {
        return "undefined".to_string();
    }
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(|item| {
                if item.is_null() || js::is_undefined(item) {
                    String::new()
                } else {
                    js_to_string(item)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
        Value::Number(n) => n.to_string(),
    }
}

#[derive(Default)]
struct IncomingEntry {
    group: Option<String>,
    sets: HashMap<String, Value>,
}

fn collect_incoming(
    tree: &Value,
    set_name: &str,
    incoming: &mut Vec<(String, IncomingEntry)>,
    index_by_name: &mut HashMap<String, usize>,
    group: Option<&str>,
) {
    let Some(obj) = tree.as_object() else {
        return;
    };
    for (key, node) in obj {
        if key.starts_with('$') || node.is_null() {
            continue;
        }
        let Some(node_obj) = node.as_object() else {
            continue;
        };
        let val = node_obj
            .get("$value")
            .filter(|v| !js::is_undefined(v))
            .or_else(|| node_obj.get("value"))
            .filter(|v| !js::is_undefined(v));
        let Some(value) = val else {
            let next_group = group.unwrap_or(key.as_str());
            collect_incoming(node, set_name, incoming, index_by_name, Some(next_group));
            continue;
        };
        let token_name = format!("--{key}");
        let idx = if let Some(&existing) = index_by_name.get(&token_name) {
            existing
        } else {
            let idx = incoming.len();
            incoming.push((
                token_name.clone(),
                IncomingEntry {
                    group: group.map(str::to_string),
                    sets: HashMap::new(),
                },
            ));
            index_by_name.insert(token_name, idx);
            idx
        };
        incoming[idx]
            .1
            .sets
            .insert(set_name.to_string(), value.clone());
    }
}

fn read_incoming(
    source: &Path,
    display_source: &str,
) -> Result<Vec<(String, IncomingEntry)>, String> {
    if !source.exists() {
        return Err(format!(
            "{display_source} does not exist. Run `npm run tokens:pull`, which downloads it with the Tokens Studio CLI."
        ));
    }
    let mut incoming = Vec::new();
    let mut index_by_name = HashMap::new();
    if source.is_dir() {
        for set_name in SETS {
            let path = source.join(format!("{set_name}.json"));
            if path.exists() {
                let raw = std::fs::read_to_string(&path)
                    .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
                let parsed: Value =
                    serde_json::from_str(&raw).map_err(|e| format!("SyntaxError: {e}"))?;
                collect_incoming(&parsed, set_name, &mut incoming, &mut index_by_name, None);
            }
        }
    } else {
        let raw = std::fs::read_to_string(source)
            .map_err(|e| format!("Failed reading {}: {e}", source.display()))?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("SyntaxError: {e}"))?;
        for set_name in SETS {
            if let Some(sub) = parsed.get(set_name) {
                collect_incoming(sub, set_name, &mut incoming, &mut index_by_name, None);
            }
        }
    }
    Ok(incoming)
}

fn file_for_new_token(tokens_dir: &Path, name: &str) -> Result<String, String> {
    let comp_dir = tokens_dir.join("components");
    let mut components: Vec<String> = std::fs::read_dir(&comp_dir)
        .map_err(|e| format!("Failed reading {}: {e}", comp_dir.display()))?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let fname = e.file_name().to_str()?.to_string();
            fname.strip_suffix(".tokens.json").map(str::to_string)
        })
        .collect();
    components.sort_by_key(|b| std::cmp::Reverse(b.len()));
    let found = components
        .into_iter()
        .find(|prefix| name.starts_with(&format!("--zen-{prefix}-")));
    Ok(match found {
        Some(component) => format!("components/{component}.tokens.json"),
        None => "base.tokens.json".to_string(),
    })
}

fn is_valid_new_token_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("--zen-") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn from_studio(name: &str, entry: &IncomingEntry) -> Result<Value, String> {
    let group = entry.group.as_deref().unwrap_or("undefined");
    let Some(studio_type) = studio_type_for_group(group) else {
        return Err(format!("\"{group}\" is not a token category"));
    };
    if !is_valid_new_token_name(name) {
        return Err("the name must be lowercase and start with zen-".to_string());
    }
    let css = |val: &Value| -> Result<String, String> {
        if studio_type == "boxShadow" {
            return Ok(shadow_to_css(val));
        }
        let s = js_to_string(val);
        if studio_type == "color" {
            prefer_firefox_color(s)
        } else {
            Ok(s)
        }
    };
    let value = match (entry.sets.get("light"), entry.sets.get("dark")) {
        (Some(light), Some(dark)) => {
            let mut obj = Map::with_capacity(2);
            obj.insert("light".to_string(), Value::String(css(light)?));
            obj.insert("dark".to_string(), Value::String(css(dark)?));
            Value::Object(obj)
        }
        _ => match entry.sets.get("base") {
            Some(base) => Value::String(css(base)?),
            None => return Err("it needs a value in both the light and the dark set".to_string()),
        },
    };
    if to_studio(group, &value, false).is_none() {
        return Err(format!("its value is not a literal {studio_type} value"));
    }
    Ok(value)
}

/// Port of `importStudioTokens` (`scripts/tokens_studio.mjs:428`).
pub fn import_studio_tokens(source: Value, tokens_dir: &Path) -> Result<Value, String> {
    let (path, display_source, check_fs) = if js::is_undefined(&source) {
        let p = resolve_pull_dir(tokens_dir);
        let s = p.to_string_lossy().into_owned();
        (p, s, true)
    } else if let Value::String(s) = source {
        (PathBuf::from(&s), s, true)
    } else {
        let s = js_to_string(&source);
        (PathBuf::from(&s), s, false)
    };
    if !check_fs {
        return Err(format!(
            "{display_source} does not exist. Run `npm run tokens:pull`, which downloads it with the Tokens Studio CLI."
        ));
    }
    let incoming_list = read_incoming(&path, &display_source)?;
    let incoming: HashMap<String, IncomingEntry> = incoming_list
        .iter()
        .map(|(k, _)| k.clone())
        .zip(incoming_list.iter().map(|(_, e)| IncomingEntry {
            group: e.group.clone(),
            sets: e.sets.clone(),
        }))
        .collect();

    struct OpenFile {
        path: PathBuf,
        groups: Value,
        dirty: bool,
    }
    let mut files: HashMap<String, OpenFile> = HashMap::new();
    let open_file = |files: &mut HashMap<String, OpenFile>, rel: &str| -> Result<(), String> {
        if !files.contains_key(rel) {
            let p = tokens_dir.join(rel);
            let raw = std::fs::read_to_string(&p)
                .map_err(|e| format!("Failed reading {}: {e}", p.display()))?;
            let groups: Value =
                serde_json::from_str(&raw).map_err(|e| format!("SyntaxError: {e}"))?;
            files.insert(
                rel.to_string(),
                OpenFile {
                    path: p,
                    groups,
                    dirty: false,
                },
            );
        }
        Ok(())
    };

    let tokens = load_zen_tokens(tokens_dir)?;
    let mut changed: Vec<Value> = Vec::new();
    let mut missing: Vec<Value> = Vec::new();
    let mut ignored: Vec<Value> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();

    for token in &tokens {
        let studio_tok = to_studio(&token.group, &token.value, token.external);
        let next = incoming.get(&token.name);
        if studio_tok.is_some() && next.is_none() {
            missing.push(Value::String(token.name.clone()));
        }
        let (Some(studio_tok), Some(next)) = (studio_tok, next) else {
            continue;
        };
        known.insert(token.name.clone());
        open_file(&mut files, &token.file)?;
        let current_val = files[&token.file]
            .groups
            .as_object()
            .and_then(|g| g.get(&token.group))
            .and_then(Value::as_object)
            .and_then(|t| t.get(&token.name))
            .and_then(Value::as_object)
            .and_then(|d| d.get("value"))
            .cloned()
            .ok_or_else(|| format!("Missing definition for {}", token.name))?;

        let update_val = |current: &Value, next_val: Option<&Value>| -> Result<Value, String> {
            let Some(nv) = next_val else {
                return Ok(current.clone());
            };
            let text = if studio_tok.studio_type == "boxShadow" {
                shadow_to_css(nv)
            } else {
                js_to_string(nv)
            };
            let current_str = js_to_string(current);
            let equal = match studio_tok.studio_type {
                "boxShadow" => same_shadow(&current_str, &text),
                "color" => same_color(&current_str, &text),
                _ => current_str == text,
            };
            if equal {
                return Ok(current.clone());
            }
            Ok(Value::String(if studio_tok.studio_type == "color" {
                prefer_firefox_color(text)?
            } else {
                text
            }))
        };

        let next_value = if let Some(cur_obj) = current_val.as_object() {
            let mut obj = Map::with_capacity(2);
            let light_cur = cur_obj.get("light").unwrap_or(&Value::Null);
            let dark_cur = cur_obj.get("dark").unwrap_or(&Value::Null);
            let light_next = next.sets.get("light").or_else(|| next.sets.get("base"));
            let dark_next = next.sets.get("dark").or_else(|| next.sets.get("base"));
            obj.insert("light".to_string(), update_val(light_cur, light_next)?);
            obj.insert("dark".to_string(), update_val(dark_cur, dark_next)?);
            Value::Object(obj)
        } else if let (Some(nl), Some(nd)) = (next.sets.get("light"), next.sets.get("dark")) {
            let light = update_val(&current_val, Some(nl))?;
            let dark = update_val(&current_val, Some(nd))?;
            if light == dark {
                light
            } else {
                let mut obj = Map::with_capacity(2);
                obj.insert("light".to_string(), light);
                obj.insert("dark".to_string(), dark);
                Value::Object(obj)
            }
        } else {
            update_val(&current_val, next.sets.get("base"))?
        };

        if next_value == current_val {
            continue;
        }
        if to_studio(&token.group, &next_value, false).is_none() {
            let mut ig = Map::with_capacity(2);
            ig.insert("name".to_string(), Value::String(token.name.clone()));
            ig.insert(
                "reason".to_string(),
                Value::String(format!(
                    "its new value is not a literal {} value",
                    studio_tok.studio_type
                )),
            );
            ignored.push(Value::Object(ig));
            continue;
        }
        let file = files
            .get_mut(&token.file)
            .ok_or_else(|| format!("Missing opened token file {}", token.file))?;
        if let Some(def) = file
            .groups
            .as_object_mut()
            .and_then(|g| g.get_mut(&token.group))
            .and_then(Value::as_object_mut)
            .and_then(|t| t.get_mut(&token.name))
            .and_then(Value::as_object_mut)
        {
            def.insert("value".to_string(), next_value);
            file.dirty = true;
            changed.push(Value::String(token.name.clone()));
        }
    }

    let mut added: Vec<Value> = Vec::new();
    let defined: HashSet<String> = tokens.iter().map(|t| t.name.clone()).collect();
    for (name, entry) in incoming_list {
        if known.contains(&name) {
            continue;
        }
        if defined.contains(&name) {
            let mut ig = Map::with_capacity(2);
            ig.insert("name".to_string(), Value::String(name));
            ig.insert(
                "reason".to_string(),
                Value::String("it is defined in code with a computed value".to_string()),
            );
            ignored.push(Value::Object(ig));
            continue;
        }
        let new_val = match from_studio(&name, &entry) {
            Ok(v) => v,
            Err(reason) => {
                let mut ig = Map::with_capacity(2);
                ig.insert("name".to_string(), Value::String(name));
                ig.insert("reason".to_string(), Value::String(reason));
                ignored.push(Value::Object(ig));
                continue;
            }
        };
        let rel = file_for_new_token(tokens_dir, &name)?;
        open_file(&mut files, &rel)?;
        let file = files
            .get_mut(&rel)
            .ok_or_else(|| format!("Missing opened token file {rel}"))?;
        let group_name = entry.group.clone().unwrap_or_default();
        if let Some(root) = file.groups.as_object_mut() {
            let group_obj = root
                .entry(group_name)
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or_else(|| "Group must be object".to_string())?;
            let mut def = Map::with_capacity(1);
            def.insert("value".to_string(), new_val);
            group_obj.insert(name.clone(), Value::Object(def));
            file.dirty = true;
            added.push(Value::String(name));
        }
    }

    for file in files.values() {
        if file.dirty {
            let formatted = format_tokens_file(file.groups.clone())?;
            let text = formatted.as_str().unwrap_or_default();
            std::fs::write(&file.path, text)
                .map_err(|e| format!("Failed writing {}: {e}", file.path.display()))?;
        }
    }

    let mut result = Map::with_capacity(4);
    result.insert("changed".to_string(), Value::Array(changed));
    result.insert("added".to_string(), Value::Array(added));
    result.insert("missing".to_string(), Value::Array(missing));
    result.insert("ignored".to_string(), Value::Array(ignored));
    Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_firefox_alpha_primitives_when_matching() {
        assert_eq!(prefer_firefox_color("white".into()).unwrap(), "white");
        assert_eq!(
            prefer_firefox_color("#ffffff80".into()).unwrap(),
            "var(--color-white-alpha-50)"
        );
        assert_eq!(
            prefer_firefox_color("rgba(0%, 0%, 0%, 10%)".into()).unwrap(),
            "var(--color-black-alpha-10)"
        );
    }

    #[test]
    fn builds_studio_file_from_real_tokens() {
        let tokens_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/zen/tokens");
        let studio = build_studio_file(&tokens_dir).unwrap();
        let text = studio.as_str().unwrap();
        assert!(text.contains("\"zen-light\""));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn formats_tokens_file_with_80_col_wrapping() {
        let input: Value = serde_json::from_str(
            r#"{"space":{"--zen-gap":{"value":"8px"},"--zen-long":{"value":{"light":"very-long-light-value-that-pushes-over-eighty-columns-easily"}}},"empty":{}}"#,
        )
        .unwrap();
        let out = format_tokens_file(input).unwrap();
        let s = out.as_str().unwrap();
        assert!(s.contains("    \"--zen-gap\": { \"value\": \"8px\" },"));
        assert!(s.contains("    \"--zen-long\": {\n      \"value\": {"));
        assert!(s.contains("  \"empty\": {\n\n  }"));
    }
}
