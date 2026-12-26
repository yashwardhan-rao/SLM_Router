//! The docs are part of the interface: these checks stop them drifting from the code.
//! (The example config is checked by `tests/config.rs`.)

use std::{fs, path::Path};

fn sources(dir: &Path, out: &mut String) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push_str(&fs::read_to_string(&p).unwrap());
        }
    }
}

/// Every string that follows `start` up to the next `"` (e.g. the code in `.code("x")`).
fn quoted_after<'a>(text: &'a str, start: &str) -> Vec<&'a str> {
    text.split(start)
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .collect()
}

fn docs() -> String {
    let guides = ["apps", "configuration", "routing"].map(|g| format!("docs/{g}.md"));
    let files = ["README.md", "SPEC.md"].map(String::from);
    (files.iter().chain(&guides))
        .map(|f| fs::read_to_string(f).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_error_code_the_router_returns_is_documented() {
    let mut src = String::new();
    sources(Path::new("src"), &mut src);
    let mut codes = quoted_after(&src, ".code(\"");
    codes.extend(quoted_after(&src, r#""code":""#));
    // Routing errors carry their codes in `RouteError::code`. The match stops compiling when a
    // variant is added, until it is listed here too.
    use slm_router::routing::RouteError::{self, *};
    let listed = |e: RouteError| match e {
        PolicyConflict | ContextExceeded | NeedsCloud | NoSuchTier => e.code(),
    };
    codes.extend([PolicyConflict, ContextExceeded, NeedsCloud, NoSuchTier].map(listed));
    assert!(codes.len() >= 5, "found only {codes:?}");
    let docs = docs();
    for c in codes {
        assert!(
            docs.contains(&format!("`{c}`")),
            "error code `{c}` is not in README, SPEC or the guides"
        );
    }
}

#[test]
fn every_routing_reason_is_in_the_spec_list() {
    let src = fs::read_to_string("src/routing/mod.rs").unwrap();
    let body = src
        .split("pub enum Reason {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    let spec = fs::read_to_string("SPEC.md").unwrap();
    let list = spec
        .split("Reasons: ")
        .nth(1)
        .unwrap()
        .split(". ")
        .next()
        .unwrap();
    let variants: Vec<String> = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && l.ends_with(','))
        .map(|l| {
            // CamelCase variant -> the snake_case name serde logs.
            l.trim_end_matches(',')
                .chars()
                .enumerate()
                .fold(String::new(), |mut s, (i, ch)| {
                    if ch.is_uppercase() && i > 0 {
                        s.push('_');
                    }
                    s.push(ch.to_ascii_lowercase());
                    s
                })
        })
        .collect();
    assert_eq!(
        variants.len(),
        list.matches('`').count() / 2,
        "SPEC lists {list}"
    );
    for v in variants {
        assert!(
            list.contains(&format!("`{v}`")),
            "reason `{v}` missing from SPEC: {list}"
        );
    }
}
