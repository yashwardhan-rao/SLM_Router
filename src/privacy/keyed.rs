//! Secrets with no provider prefix and no upper-case env name: JWTs, `Bearer` tokens, passwords
//! in URLs, and `key: value`, `key=value` or `"key": "value"` pairs whose key names a secret in
//! any case. Each value must mix letters and digits, as random strings do, so code such as
//! `password: hashedPassword,` or `Authorization: Bearer $TOKEN` is not one.

/// Words of a key name (split on `_`, `-` and camelCase, any case) that mark its value as a secret.
const WORDS: [&str; 4] = ["secret", "token", "password", "passwd"];
/// `key` marks one only after these: `api_key`, `accessKey`, `AccountKey`, `private_key`.
const KEY_AFTER: [&str; 5] = ["api", "access", "account", "private", "secret"];
/// A name ending in one of these describes a secret without holding it: `secretName`, `token_id`.
const DESCRIBES: [&str; 12] = [
    "name", "id", "ref", "path", "file", "type", "url", "arn", "version", "count", "len", "size",
];
/// The most bytes looked at around each match. Real names and values are shorter, and the cap
/// keeps every scan linear however many separators a prompt holds.
const CAP: usize = 256;

pub fn has_token(text: &str) -> bool {
    has_jwt(text) || has_bearer(text) || has_url_password(text) || has_keyed(text)
}

/// At least 8 characters, letters and digits, and nothing that marks code or a placeholder.
fn random(v: &str) -> bool {
    v.len() >= 8
        && v.bytes().any(|b| b.is_ascii_digit())
        && v.bytes().any(|b| b.is_ascii_alphabetic())
        && !v.contains(|c: char| "()[]{}<>`=:".contains(c))
        && !v.starts_with(['/', '.', '$'])
}

/// `eyJ` is base64 for `{"`: a JWT's header and payload both start with it, prose never does.
fn has_jwt(text: &str) -> bool {
    let b64 = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    text.split(|c| !b64(c)).any(|tok| {
        let mut parts = tok.split('.');
        matches!((parts.next(), parts.next(), parts.next()),
            (Some(h), Some(p), Some(_)) if h.len() >= 10 && h.starts_with("eyJ") && p.starts_with("eyJ"))
    })
}

fn has_bearer(text: &str) -> bool {
    // ASCII lower-casing keeps every byte offset, so indices into `lower` work on `text`.
    let lower = text.to_ascii_lowercase();
    lower.match_indices("bearer ").any(|(i, _)| {
        let rest = head(&text[i + 7..], CAP);
        let tok = rest.split(|c: char| c.is_whitespace() || "\"',;".contains(c));
        tok.into_iter()
            .next()
            .is_some_and(|t| t.len() >= 20 && random(t))
    })
}

/// `scheme://user:password@host`.
fn has_url_password(text: &str) -> bool {
    text.match_indices("://").any(|(i, _)| {
        let rest = head(&text[i + 3..], CAP);
        let end = rest.find(|c: char| c.is_whitespace() || "/?#".contains(c));
        let auth = &rest[..end.unwrap_or(rest.len())];
        let cred = auth.rsplit_once('@').map(|(c, _)| c);
        cred.and_then(|c| c.split_once(':'))
            .is_some_and(|(_, pw)| random(pw))
    })
}

fn has_keyed(text: &str) -> bool {
    let name_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    text.match_indices([':', '=']).any(|(i, _)| {
        let back = tail(&text[..i], CAP).trim_end_matches([' ', '\t']);
        let back = back.strip_suffix(['"', '\'']).unwrap_or(back);
        let name = &back[back.trim_end_matches(name_char).len()..];
        if !secret_name(name) {
            return false;
        }
        let fwd = head(&text[i + 1..], CAP).trim_start_matches([' ', '\t']);
        let value = match fwd.chars().next() {
            Some(q @ ('"' | '\'')) => fwd[1..].split_once(q).map(|(v, _)| v),
            _ => fwd
                .split(|c: char| c.is_whitespace() || ",;}]\"'".contains(c))
                .next(),
        };
        // Base64 padding is part of a key, not code: `AccountKey=abc123==`.
        value.is_some_and(|v| random(v.trim_end_matches('=')))
    })
}

fn secret_name(name: &str) -> bool {
    let mut words: Vec<String> = Vec::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c == '_' || c == '-' {
            prev_lower = false;
            words.push(String::new());
            continue;
        }
        if words.is_empty() || (c.is_ascii_uppercase() && prev_lower) {
            words.push(String::new());
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        words.last_mut().unwrap().push(c.to_ascii_lowercase());
    }
    if words
        .last()
        .is_some_and(|w| DESCRIBES.contains(&w.as_str()))
    {
        return false;
    }
    words.iter().enumerate().any(|(n, w)| {
        WORDS.contains(&w.as_str())
            || w == "apikey"
            || (w == "key" && n > 0 && KEY_AFTER.contains(&words[n - 1].as_str()))
    })
}

/// At most `n` bytes from the start of `s`, cut on a character boundary.
fn head(s: &str, n: usize) -> &str {
    let mut n = n.min(s.len());
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}

/// At most `n` bytes from the end of `s`, cut on a character boundary.
fn tail(s: &str, n: usize) -> &str {
    let mut i = s.len().saturating_sub(n);
    while !s.is_char_boundary(i) {
        i += 1;
    }
    &s[i..]
}
