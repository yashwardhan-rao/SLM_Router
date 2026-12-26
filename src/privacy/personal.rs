//! Personal data: email addresses, phone numbers and payment card numbers. Names, addresses and
//! national ID numbers are not detected.

/// What follows `@` in asset names such as `icon@2x.png`, never an email's top-level domain here.
const FILE_EXTS: [&str; 12] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "js", "ts", "json", "css", "html", "txt",
];
/// Reserved for documentation (RFC 2606), so `user@example.com` in a question is nobody's address.
const EXAMPLE_DOMAINS: [&str; 3] = ["example.com", "example.org", "example.net"];

pub fn has_personal_data(text: &str) -> bool {
    has_email(text) || has_phone(text) || has_card(text)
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
            && !scp_path(&rest[domain.len()..])
            && labels.len() >= 2
            && labels.iter().all(|l| !l.is_empty())
            && tld.len() >= 2
            && tld.bytes().all(|b| b.is_ascii_alphabetic())
            && !FILE_EXTS.contains(&tld.as_str())
            && !example
    })
}

/// `:org/repo.git`, what follows the host in a git remote. A sentence's colon has a space after it.
fn scp_path(after: &str) -> bool {
    let path = after.strip_prefix(':');
    path.is_some_and(|p| p.starts_with(|c: char| !c.is_whitespace()))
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
        // A run that stops on a letter, or on `:` and a digit, is part of a longer token: a hash, a time.
        let time = b.get(j) == Some(&b':') && b.get(j + 1).is_some_and(u8::is_ascii_digit);
        let cut = k == j && j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || time);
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

/// A payment card number: 13 to 19 digits, as one run or in groups of 3 to 6 split by one space
/// or dash, starting 2 to 6 (the card networks) and passing the Luhn check. So a millisecond
/// timestamp (it starts with 1), a version or a list of small numbers does not count.
fn has_card(text: &str) -> bool {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() || (i > 0 && b[i - 1].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        let (mut digits, mut groups) = (Vec::new(), vec![0usize]);
        let mut j = i;
        while j < b.len() && digits.len() <= 19 {
            let next_digit = b.get(j + 1).is_some_and(u8::is_ascii_digit);
            if b[j].is_ascii_digit() {
                digits.push(u32::from(b[j] - b'0'));
                *groups.last_mut().unwrap() += 1;
            } else if b" -".contains(&b[j]) && next_digit {
                // An expiry date or a security code often follows: `4111 1111 1111 1111 12/27`.
                let card = matches!(groups[..], [_] | [4, 4, 4, 4] | [4, 6, 5]);
                if b[j] == b' ' && card && luhn(&digits) {
                    return true;
                }
                groups.push(0);
            } else {
                break;
            }
            j += 1;
        }
        let ends = b
            .get(j)
            .is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'-');
        let grouped = groups.len() == 1 || groups.iter().all(|g| (3..=6).contains(g));
        if ends && grouped && luhn(&digits) {
            return true;
        }
        i = j.max(i + 1);
    }
    false
}

/// A card network's length and first digit, and the Luhn check: double every second digit from
/// the right, less 9 when that passes 9.
fn luhn(digits: &[u32]) -> bool {
    let doubled = |d: u32| if d * 2 > 9 { d * 2 - 9 } else { d * 2 };
    let sum: u32 = (digits.iter().rev().enumerate())
        .map(|(n, &d)| if n % 2 == 1 { doubled(d) } else { d })
        .sum();
    (13..=19).contains(&digits.len()) && (2..=6).contains(&digits[0]) && sum.is_multiple_of(10)
}

#[cfg(test)]
#[path = "personal_tests.rs"]
mod tests;
