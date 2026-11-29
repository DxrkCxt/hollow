// SPDX-License-Identifier: GPL-3.0-only

//! Nested YAML accessors used by the typed `config.yml` parsers.

pub(super) fn nav<'a>(
    v: &'a serde_norway::Value,
    keys: &[&str],
) -> Option<&'a serde_norway::Value> {
    let mut cur = v;
    for &k in keys {
        cur = cur.as_mapping()?.get(k)?;
    }
    Some(cur)
}

pub(super) fn get_str<'a>(v: &'a serde_norway::Value, keys: &[&str], default: &'a str) -> &'a str {
    nav(v, keys).and_then(|n| n.as_str()).unwrap_or(default)
}

pub(super) fn get_string(v: &serde_norway::Value, keys: &[&str], default: &str) -> String {
    match nav(v, keys) {
        Some(serde_norway::Value::String(s)) => s.clone(),
        Some(serde_norway::Value::Number(n)) => n.to_string(),
        Some(serde_norway::Value::Bool(b)) => b.to_string(),
        Some(serde_norway::Value::Null) => String::new(),
        _ => default.to_string(),
    }
}

pub(super) fn get_bool(v: &serde_norway::Value, keys: &[&str], default: bool) -> bool {
    nav(v, keys).and_then(|n| n.as_bool()).unwrap_or(default)
}

pub(super) fn get_i32(v: &serde_norway::Value, keys: &[&str], default: i32) -> i32 {
    nav(v, keys)
        .and_then(|n| n.as_i64())
        .map(|x| x as i32)
        .unwrap_or(default)
}

pub(super) fn get_i64(v: &serde_norway::Value, keys: &[&str], default: i64) -> i64 {
    nav(v, keys).and_then(|n| n.as_i64()).unwrap_or(default)
}

pub(super) fn get_f32(v: &serde_norway::Value, keys: &[&str], default: f32) -> f32 {
    nav(v, keys)
        .and_then(|n| n.as_f64())
        .map(|x| x as f32)
        .unwrap_or(default)
}

pub(super) fn get_f64(v: &serde_norway::Value, keys: &[&str], default: f64) -> f64 {
    nav(v, keys).and_then(|n| n.as_f64()).unwrap_or(default)
}

pub(super) fn get_string_list(
    v: &serde_norway::Value,
    keys: &[&str],
    default: &[&str],
) -> Vec<String> {
    match nav(v, keys) {
        Some(serde_norway::Value::Sequence(seq)) => seq
            .iter()
            .filter_map(|n| n.as_str().map(str::to_string))
            .collect(),
        Some(serde_norway::Value::String(s)) => vec![s.clone()],
        None => default.iter().map(|s| (*s).to_string()).collect(),
        _ => default.iter().map(|s| (*s).to_string()).collect(),
    }
}
