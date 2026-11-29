// SPDX-License-Identifier: GPL-3.0-only

//! Text subsystem: a Rust port of the parts of kyori-adventure used by Hollow.
//!
//! Covers the component model, named/RGB colors with pre-1.16 downsampling, the
//! gson component serializer (4 version profiles), legacy `&`/`§` codes, plain text,
//! and a full MiniMessage parser/serializer.

pub mod color;
pub mod component;
pub mod gson;
pub mod legacy;
pub mod minimessage;
pub mod plain;

pub use color::{Color, NamedColor};
pub use component::{Component, Content, Decoration, Style};

/// Serialize a chat component into a packet buffer.
///
/// Lives here (rather than on `ByteMessage`) so the protocol crate need not depend on
/// the text crate: NBT tag for >= 1.20.3, JSON string for older versions.
pub fn write_component(
    buf: &mut hollow_protocol::ByteMessage,
    component: &Component,
    version: hollow_protocol::registry::Version,
) {
    use hollow_protocol::registry::Version;
    let profile = gson::profile_for(version);
    if version.more_or_equal(Version::V1_20_3) {
        let value = gson::to_value(component, profile);
        let compound = hollow_protocol::nbt::from_json(&value);
        buf.write_compound_tag(&compound, version);
    } else {
        let s = gson::serialize(component, profile);
        buf.write_string(&s);
    }
}

/// Port of ComponentUtils.parse: JSON, then legacy/MiniMessage handling.
pub fn parse(text: &str) -> Component {
    if text.is_empty() {
        return Component::empty();
    }

    // Only JSON objects are text components (avoid stripping quotes/brackets from
    // plain strings like "[1, 2]", "true", or "123", and do not corrupt `&` inside URLs).
    if text.trim_start().starts_with('{')
        && hollow_protocol::json::is_valid_json(text)
        && let Some(c) = gson::deserialize(text)
    {
        return c;
    }

    let mut t = text.to_string();
    if t.contains('\u{00A7}') {
        t = t.replace('\u{00A7}', "&");
    }

    if !t.contains('&') {
        return minimessage::deserialize(&t);
    }

    // Mixed legacy + MiniMessage: convert legacy `&` codes only outside `<...>` tags
    // so URLs (`<click:open_url:'...?a=1&b=2'>`) and escaped `\<`/`\>` remain intact.
    let converted = convert_legacy_outside_tags(&t);
    minimessage::deserialize(&converted)
}

/// Replace legacy `&` formatting codes outside MiniMessage `<...>` tags with MiniMessage tags.
fn convert_legacy_outside_tags(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 16);
    let mut i = 0;
    let mut in_tag = false;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    while i < chars.len() {
        let ch = chars[i];
        if escaped {
            out.push(ch);
            escaped = false;
            i += 1;
            continue;
        }
        if ch == '\\' && !in_tag {
            out.push(ch);
            escaped = true;
            i += 1;
            continue;
        }
        if !in_tag && ch == '<' {
            in_tag = true;
            quote = None;
            out.push(ch);
            i += 1;
            continue;
        }
        if in_tag {
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == '\'' || ch == '"' {
                quote = Some(ch);
            } else if ch == '>' {
                in_tag = false;
            }
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '&' && i + 1 < chars.len() {
            let next = chars[i + 1];
            // Spigot &x&R&R&G&G&B&B
            if next.eq_ignore_ascii_case(&'x') && i + 13 < chars.len() {
                let mut hex = String::with_capacity(6);
                let mut ok = true;
                for k in 0..6 {
                    if chars[i + 2 + k * 2] == '&' && chars[i + 3 + k * 2].is_ascii_hexdigit() {
                        hex.push(chars[i + 3 + k * 2]);
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    out.push_str("<reset><#");
                    out.push_str(&hex);
                    out.push('>');
                    i += 14;
                    continue;
                }
            }
            // &#rrggbb
            if next == '#' && i + 7 < chars.len() {
                let hex: String = chars[i + 2..i + 8].iter().collect();
                if hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    out.push_str("<reset><#");
                    out.push_str(&hex);
                    out.push('>');
                    i += 8;
                    continue;
                }
            }
            if let Some(tag) = legacy_code_to_mm(next) {
                out.push_str(tag);
                i += 2;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn legacy_code_to_mm(code: char) -> Option<&'static str> {
    match code.to_ascii_lowercase() {
        '0' => Some("<reset><black>"),
        '1' => Some("<reset><dark_blue>"),
        '2' => Some("<reset><dark_green>"),
        '3' => Some("<reset><dark_aqua>"),
        '4' => Some("<reset><dark_red>"),
        '5' => Some("<reset><dark_purple>"),
        '6' => Some("<reset><gold>"),
        '7' => Some("<reset><gray>"),
        '8' => Some("<reset><dark_gray>"),
        '9' => Some("<reset><blue>"),
        'a' => Some("<reset><green>"),
        'b' => Some("<reset><aqua>"),
        'c' => Some("<reset><red>"),
        'd' => Some("<reset><light_purple>"),
        'e' => Some("<reset><yellow>"),
        'f' => Some("<reset><white>"),
        'k' => Some("<obfuscated>"),
        'l' => Some("<bold>"),
        'm' => Some("<strikethrough>"),
        'n' => Some("<underlined>"),
        'o' => Some("<italic>"),
        'r' => Some("<reset>"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_config_strings() {
        // <white>Welcome! -> white text
        let c = parse("<white>Welcome!");
        assert_eq!(
            gson::serialize(&c, gson::MODERN),
            "{\"color\":\"white\",\"text\":\"Welcome!\"}"
        );

        // Empty -> empty component
        assert_eq!(gson::serialize(&parse(""), gson::MODERN), "\"\"");

        // JSON input parsed as component
        let c = parse("{\"text\":\"hi\",\"bold\":true}");
        let json = gson::serialize(&c, gson::MODERN);
        assert!(json.contains("\"text\":\"hi\""), "json={json}");
        assert!(json.contains("\"bold\":true"), "json={json}");
    }

    #[test]
    fn parse_gradient_brand() {
        // The default brandName / ping value.
        let c = parse("<gradient:blue:white>Hollow");
        // gradient: each char gets its own color; legacy section form downsamples to named codes.
        let legacy = legacy::serialize_section(&c);
        assert!(legacy.starts_with('\u{00A7}'), "legacy={legacy:?}");
        // plain text round-trips to the literal content
        assert_eq!(plain::serialize(&c), "Hollow");
    }

    #[test]
    fn regression_empty_gradient_urls_and_deep_br() {
        // Empty gradient/pride must not underflow/panic.
        assert_eq!(plain::serialize(&parse("<gradient></gradient>")), "");
        assert_eq!(plain::serialize(&parse("<pride>")), "");
        // Self-closing <br> must not nest unboundedly.
        let brs = "<br>".repeat(200);
        assert_eq!(plain::serialize(&parse(&brs)).len(), 200);
        // URL query `&b=` inside click tag must stay intact.
        let url_comp = parse("<click:open_url:'https://example.com?a=1&b=2'>Go</click>");
        let json = gson::serialize(&url_comp, gson::MODERN);
        assert!(json.contains("https://example.com?a=1&b=2"), "json={json}");
        // Plain JSON arrays/numbers must not lose brackets.
        assert_eq!(plain::serialize(&parse("[1, 2]")), "[1, 2]");
    }
}
