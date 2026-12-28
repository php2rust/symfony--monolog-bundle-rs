//! The PHP functions and operators the bundle's closures use, on
//! `PhpArray` values: `isset()`, `empty()`, `===` against a string,
//! `version_compare()`, `strtolower()`/`strtoupper()` and the
//! `preg_grep()` of the Loggly tag check.
//!
//! `version_compare()` follows PHP's documented algorithm (canonical
//! form, special forms `dev < alpha = a < beta = b < RC = rc < # < pl =
//! p`); `tests/data/version_compare.json` holds its results recorded from
//! PHP 8.4.27.
//!
//! Upstream: none

use std::cmp::Ordering;

use php2rs_compatibility_tools::value::{Key, PhpString, Value};

/// `$v[$key]`, when `$v` is an array that has the key.
pub fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_array().and_then(|a| a.get(&Key::from(key)))
}

/// `isset($v[$key])`.
pub fn isset(v: &Value, key: &str) -> bool {
    get(v, key).is_some_and(|x| !x.is_null())
}

/// `empty($v[$key])`.
pub fn empty(v: &Value, key: &str) -> bool {
    get(v, key).is_none_or(|x| !x.is_truthy())
}

/// `$expected === $v[$key]`, for a string `$expected`.
pub fn is(v: &Value, key: &str, expected: &str) -> bool {
    matches!(get(v, key), Some(Value::String(s)) if s.as_bytes() == expected.as_bytes())
}

/// `strtolower()` (ASCII only since PHP 8.2).
pub fn strtolower(s: &[u8]) -> PhpString {
    PhpString::from(s.to_ascii_lowercase())
}

/// `strtoupper()` (ASCII only since PHP 8.2).
pub fn strtoupper(s: &[u8]) -> PhpString {
    PhpString::from(s.to_ascii_uppercase())
}

/// `preg_match('/^[a-z0-9][a-z0-9\.\-_]*$/i', $tag)`: a Loggly tag.
/// `$` also matches before a final newline.
pub fn is_loggly_tag(tag: &[u8]) -> bool {
    let tag = tag.strip_suffix(b"\n").unwrap_or(tag);
    let Some((first, rest)) = tag.split_first() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && rest
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}

/// `version_compare($version1, $version2)`: -1, 0 or 1.
pub fn version_compare(version1: &[u8], version2: &[u8]) -> i32 {
    match (version1.is_empty(), version2.is_empty()) {
        (true, true) => return 0,
        (true, false) => return -1,
        (false, true) => return 1,
        (false, false) => {}
    }
    let v1 = canonical(version1);
    let v2 = canonical(version2);
    compare_canonical(&v1, &v2)
}

/// `version_compare($version1, $version2, $operator)` for `<`, `lt`,
/// `<=`, `le`, `>`, `gt`, `>=`, `ge`, `==`, `eq`, `!=`, `<>` and `ne`;
/// `None` for another operator (PHP's `ValueError`).
pub fn version_compare_op(version1: &[u8], version2: &[u8], operator: &str) -> Option<bool> {
    let c = version_compare(version1, version2);
    Some(match operator {
        "<" | "lt" => c == -1,
        "<=" | "le" => c != 1,
        ">" | "gt" => c == 1,
        ">=" | "ge" => c != -1,
        "==" | "eq" => c == 0,
        "!=" | "<>" | "ne" => c != 0,
        _ => return None,
    })
}

/// The canonical form: `-`, `_` and `+` become `.`, a `.` goes between
/// a digit and a non-digit, other non-alphanumeric characters become `.`,
/// and no two dots follow each other. A version that starts with `#` is
/// kept as it is.
fn canonical(version: &[u8]) -> Vec<u8> {
    if version.first() == Some(&b'#') {
        return version.to_vec();
    }
    let digit = |c: u8| c.is_ascii_digit() && c != b'.';
    let non_digit = |c: u8| !c.is_ascii_digit() && c != b'.';
    let mut out = Vec::with_capacity(version.len() * 2);
    let Some((&first, rest)) = version.split_first() else {
        return out;
    };
    out.push(first);
    let mut lp = first;
    for &c in rest {
        let last_is_dot = out.last() == Some(&b'.');
        if matches!(c, b'-' | b'_' | b'+') {
            if !last_is_dot {
                out.push(b'.');
            }
        } else if (non_digit(lp) && digit(c)) || (digit(lp) && non_digit(c)) {
            if !last_is_dot {
                out.push(b'.');
            }
            out.push(c);
        } else if !c.is_ascii_alphanumeric() {
            if !last_is_dot {
                out.push(b'.');
            }
        } else {
            out.push(c);
        }
        lp = c;
    }
    // PHP 8.4 drops a trailing dot (PHP 8.3 kept it: "1." < "1").
    if out.last() == Some(&b'.') {
        out.pop();
    }
    out
}

/// The order of a special form, by the longest name that starts it
/// (in PHP's list order); -6 for none.
fn special_form_order(form: &[u8]) -> i32 {
    const FORMS: [(&[u8], i32); 10] = [
        (b"dev", 0),
        (b"alpha", 1),
        (b"a", 1),
        (b"beta", 2),
        (b"b", 2),
        (b"RC", 3),
        (b"rc", 3),
        (b"#", 4),
        (b"pl", 5),
        (b"p", 5),
    ];
    FORMS
        .iter()
        .find(|(name, _)| form.starts_with(name))
        .map_or(-6, |(_, order)| *order)
}

fn compare_special(a: &[u8], b: &[u8]) -> i32 {
    match special_form_order(a).cmp(&special_form_order(b)) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// `strtol($s, NULL, 10)` of a part that starts with a digit.
fn strtol(part: &[u8]) -> i64 {
    part.iter()
        .take_while(|c| c.is_ascii_digit())
        .fold(0_i64, |n, &c| {
            n.saturating_mul(10).saturating_add(i64::from(c - b'0'))
        })
}

const NUMBER: &[u8] = b"#N#";

/// PHP's walk over the two canonical versions: part by part while both
/// have text left and each part so far was followed by a dot; then, if
/// the parts were equal, what follows the last part decides.
fn compare_canonical(v1: &[u8], v2: &[u8]) -> i32 {
    let (mut p1, mut p2) = (v1, v2);
    let (mut n1, mut n2) = (true, true);
    let mut compare = 0;
    while !p1.is_empty() && !p2.is_empty() && n1 && n2 {
        let (part1, rest1) = split_part(p1);
        let (part2, rest2) = split_part(p2);
        n1 = rest1.is_some();
        n2 = rest2.is_some();
        let d1 = part1.first().is_some_and(u8::is_ascii_digit);
        let d2 = part2.first().is_some_and(u8::is_ascii_digit);
        compare = match (d1, d2) {
            (true, true) => match strtol(part1).cmp(&strtol(part2)) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            },
            (false, false) => compare_special(part1, part2),
            (true, false) => compare_special(NUMBER, part2),
            (false, true) => compare_special(part1, NUMBER),
        };
        if compare != 0 {
            return compare;
        }
        if let Some(rest) = rest1 {
            p1 = rest;
        }
        if let Some(rest) = rest2 {
            p2 = rest;
        }
    }
    if n1 {
        if p1.first().is_some_and(u8::is_ascii_digit) {
            1
        } else {
            version_compare(p1, NUMBER)
        }
    } else if n2 {
        if p2.first().is_some_and(u8::is_ascii_digit) {
            -1
        } else {
            version_compare(NUMBER, p2)
        }
    } else {
        compare
    }
}

/// The text up to the first dot, and what follows the dot if there is
/// one.
fn split_part(s: &[u8]) -> (&[u8], Option<&[u8]>) {
    s.iter()
        .position(|&c| c == b'.')
        .map_or((s, None), |i| (&s[..i], Some(&s[i + 1..])))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "test code: a panic is a test failure")]

    use serde_json::Value as Json;

    use super::version_compare;

    /// `version_compare()` against PHP's results
    /// (`tests/data/configuration.json`, `"version_compare"`).
    #[test]
    fn version_compare_recorded() {
        let data: Json = serde_json::from_str(include_str!("../tests/data/configuration.json"))
            .expect("configuration.json");
        let mut failures = Vec::new();
        for case in data["version_compare"].as_array().expect("cases") {
            let a = case[0].as_str().expect("version1");
            let b = case[1].as_str().expect("version2");
            let expected = case[2].as_i64().expect("result");
            let actual = i64::from(version_compare(a.as_bytes(), b.as_bytes()));
            if actual != expected {
                failures.push(format!("{a:?} vs {b:?}: php {expected}, rust {actual}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
