//! Personal data: email addresses and phone numbers. Names are not detected.

/// What follows `@` in asset names such as `icon@2x.png`, never an email's top-level domain here.
const FILE_EXTS: [&str; 12] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "js", "ts", "json", "css", "html", "txt",
];
/// Reserved for documentation (RFC 2606), so `user@example.com` in a question is nobody's address.
const EXAMPLE_DOMAINS: [&str; 3] = ["example.com", "example.org", "example.net"];

pub fn has_personal_data(text: &str) -> bool {
    has_email(text) || has_phone(text)
}

/// `local@domain.tld`: a non-empty local part right before the `@`, so `@app.route` and
/// `@types/node` are not addresses, and a domain with an alphabetic top-level part. `git@host:`
/// (an scp-style git remote) is not one either.
fn has_email(text: &str) -> bool {
    let local_char = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let domain_char = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    text.match_indices('@').any(|(i, _)| {
        let before = &text[..i];
        let local = &before[before.trim_end_matches(local_char).len()..];
        let rest = &text[i + 1..];
        let end = rest.find(|c| !domain_char(c)).unwrap_or(rest.len());
        // A sentence may end right after the address.
        let domain = rest[..end].trim_end_matches(['.', '-']);
        let labels: Vec<&str> = domain.split('.').collect();
        let tld = labels[labels.len() - 1].to_ascii_lowercase();
        let lower = domain.to_ascii_lowercase();
        let example = EXAMPLE_DOMAINS
            .iter()
            .any(|e| lower == *e || lower.ends_with(&format!(".{e}")));
        !local.is_empty()
            && !local.starts_with('.')
            && !rest[domain.len()..].starts_with(':')
            && labels.len() >= 2
            && labels.iter().all(|l| !l.is_empty())
            && tld.len() >= 2
            && tld.bytes().all(|b| b.is_ascii_alphabetic())
            && !FILE_EXTS.contains(&tld.as_str())
            && !example
    })
}

/// A run of digits and phone separators that starts a token and reads as a phone number.
fn has_phone(text: &str) -> bool {
    let b = text.as_bytes();
    let run_byte = |c: u8| c.is_ascii_digit() || b" +-.()".contains(&c);
    let mut i = 0;
    while i < b.len() {
        let joined = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b"_-./".contains(&b[i - 1]));
        if !(b[i].is_ascii_digit() || b[i] == b'+' || b[i] == b'(') || joined {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && run_byte(b[j]) {
            j += 1;
        }
        let mut k = j;
        while k > i && !b[k - 1].is_ascii_digit() {
            k -= 1;
        }
        // A run that stops on a letter or `:` is part of a longer token: a time, a hash.
        let cut = k == j && j < b.len() && (b[j].is_ascii_alphanumeric() || b"_:".contains(&b[j]));
        if !cut && phone_like(&text[i..k]) {
            return true;
        }
        i = j.max(i + 1);
    }
    false
}

/// 10 to 15 digits. With a leading `+` (international form) any grouping counts; without one,
/// 2 to 4 groups of at most 5 digits, the last of at least 3, as in `(555) 123-4567` or
/// `020 7946 0958`. That keeps out timestamps, IPv4 addresses, decimals and number lists.
fn phone_like(s: &str) -> bool {
    let plus = s.starts_with('+');
    let body = s.trim_start_matches(['+', '(']);
    let groups: Vec<&str> = body
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .collect();
    let digits: usize = groups.iter().map(|g| g.len()).sum();
    let seps_ok = body
        .split(|c: char| c.is_ascii_digit())
        .all(|s| s.len() <= 2);
    let grouped = (2..=4).contains(&groups.len())
        && groups.iter().all(|g| g.len() <= 5)
        && groups.last().is_some_and(|g| g.len() >= 3);
    let dotted_ok =
        !body.contains('.') || (groups.len() >= 3 && groups.iter().any(|g| g.len() >= 4));
    // Equal-width groups split only by spaces read as a list (`1024 2048 4096`, two zip codes).
    let spaced = body.bytes().all(|c| c.is_ascii_digit() || c == b' ');
    let list = spaced && !plus && groups.iter().all(|g| g.len() == groups[0].len());
    (10..=15).contains(&digits)
        && !body.contains('+')
        && seps_ok
        && (plus || grouped)
        && dotted_ok
        && !list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_and_phone_numbers_are_found() {
        for s in [
            "mail jane.doe+work@acme-corp.co.uk about it",
            "Contact: priya@gmail.com.",
            "call me at +1 (555) 123-4567",
            "+44 20 7946 0958",
            "my number is +919876543210",
            "555-123-4567",
            "(555) 123-4567.",
            "phone: 020 7946 0958 after six",
            "98765-43210",
            "+91 98765 43210",
            "my cell 415 555 0134",
            "555.123.4567",
        ] {
            assert!(has_personal_data(s), "{s}");
        }
    }

    #[test]
    fn code_numbers_and_identifiers_are_not_personal_data() {
        for s in [
            "@app.route('/users')",
            "npm i @types/node",
            "ping @maintainer about it",
            "git clone git@github.com:org/repo.git",
            "use icon@2x.png here",
            "npm install lodash@4.17.21",
            "validate user@example.com with a regex",
            "user@localhost",
            "ts 1797449222",
            "ts 1797449222829",
            "192.168.100.200",
            "2026-12-17 10:30:00",
            "2026-12-17T10:30:00Z",
            "550e8400-e29b-41d4-a716-446655440000",
            "version 10.20.30.40 and v1.2.3",
            "sha 3f786850e387550fdab836ed7e6dc881de23001b",
            "1 + 2 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10",
            "1 2 3 4 5 6 7 8 9 10",
            "pi is 3.14159265358979",
            "12345.67890",
            "card 4111 1111 1111 1111",
            "buffer sizes 1024 2048 4096",
            "sort 100 200 300 400",
            "years 1990 2000 2010",
            "zip codes 94103 10001",
            "order #4711 0815 2231",
            "98765 43210",
        ] {
            assert!(!has_personal_data(s), "{s}");
        }
    }
}
