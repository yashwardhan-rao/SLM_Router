//! `slm-router ask` arguments, and the question it builds from them and from piped stdin.

#[test]
fn the_cli_takes_the_question_and_defaults_to_auto() {
    use clap::Parser;
    use slm_router::cli::{Cli, Command};
    let args = ["slm-router", "ask", "why?", "--session", "s", "--url", "u"];
    let Command::Ask {
        text,
        model,
        session,
        url,
        ..
    } = Cli::try_parse_from(args).unwrap().command
    else {
        panic!("expected ask")
    };
    let got = (text.as_deref(), model.as_str(), session, url);
    assert_eq!(
        got,
        (Some("why?"), "auto", Some("s".into()), Some("u".into()))
    );
    let piped_only = Cli::try_parse_from(["slm-router", "ask"]).unwrap().command;
    assert!(matches!(piped_only, Command::Ask { text: None, .. }));
}

#[test]
fn piped_text_follows_the_question_or_is_the_question() {
    use slm_router::ask::question;
    let q = |a: Option<&str>, p: &[u8]| question(a.map(String::from), p);
    assert_eq!(q(Some("why?"), b""), Ok("why?".into()));
    assert_eq!(q(Some("why?"), b" \r\n"), Ok("why?".into()));
    let notes = b"\xef\xbb\xbf  fn main() {}\r\n\n";
    assert_eq!(
        q(Some("sum up"), notes),
        Ok("sum up\n\n  fn main() {}".into())
    );
    assert_eq!(q(None, notes), Ok("  fn main() {}".into()));
    assert_eq!(q(Some(" "), b"caf\xe9"), Ok("caf\u{fffd}".into()));
    assert!(q(None, b"\n").unwrap_err().contains("pipe text in"));
    assert!(q(Some(""), b"").is_err());
}
