//! Tests for `secret.rs`, kept apart so that file stays under 200 lines.

use super::*;

#[test]
fn secrets_are_found() {
    for s in [
        "my key is sk-proj-4fT9xQ2mZ8bL1cV7nR3k",
        "use gsk_8Hq2LmZ0pX4rT7vB1nC5yW3e please",
        "(AKIAIOSFODNN7EXAMPLE)",
        "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk=\n",
        "export DB_PASSWORD='hunter2hunter2'",
        "  GROQ_API_KEY = abcdefgh12",
        "    export DB_PASSWORD=\"correct horse battery staple\"",
        "API_KEY = \"9f8e7d6c5b4a\";",
        "DB_PASSWORD=\"correct horse battery staple\"",
        "SLACK_BOT_TOKEN=abcdefghijklmnop",
        "analyze this config: AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        "why does DB_PASSWORD=hunter2hunter2 fail to log in?",
        "GET /v1/x?API_KEY=9f8e7d6c5b4a1234",
        "JWT_SECRET=dGhpc2lzYXNlY3JldGtleTEyMw==",
        "my env: JWT_SECRET=dGhpc2lzYXNlY3JldGtleTEyMw= and more",
        r#"DB_PASSWORD="p\"ss12345678""#,
    ] {
        assert!(has_secret(s), "{s}");
    }
}

#[test]
fn ordinary_text_is_not_a_secret() {
    for s in [
        "what does sk-learn do?",
        "call hf_model_name_for_testing_purposes()",
        "set API_KEY=<your key> in the shell",
        "MAX_TOKENS=4096",
        "MAX_TOKENS=100000000",
        "API_KEY = os.getenv(\"API_KEY\")",
        "API_KEY = os.environ[\"API_KEY\"]",
        "export GITHUB_TOKEN=${GITHUB_TOKEN}",
        "if API_KEY == \"placeholder\":",
        "PRIMARY_KEY = \"customer_id\"",
        "CACHE_KEY=user_profile",
        "TOKENIZER_PATH=/models/tokenizer.json",
        "DB_PASSWORD=is required here",
        "risk-free sk-",
        "the public key is -----BEGIN PUBLIC KEY-----",
        "is it ok to write DB_PASSWORD=is required in the docs?",
        "a base64 tail like aGVsbG8gd29ybGQ= and b == c",
        "use MAX_TOKENS=4096 and TOKEN=${TOKEN} here",
        // Code: a keyword, a field or a camelCase prefix before the name, or a value that
        // is another identifier rather than a random string.
        "const TOKEN = process.env.TOKEN_VALUE;",
        "self.PASSWORD = settings.password",
        "static final String PASSWORD = DEFAULT_PASSWORD;",
        "set myPASS=changeme123 first",
        "the exam PASS = conditional_approval counts",
        "eos is TOKEN = tokenizer.eos_token here",
    ] {
        assert!(!has_secret(s), "{s}");
    }
}

#[test]
fn many_equals_signs_stay_fast() {
    // Each `=` used to scan to the end of the line: these took minutes.
    let t = std::time::Instant::now();
    assert!(!has_secret(&"=".repeat(1 << 20)));
    assert!(!has_secret(&"TOKEN=".repeat(200_000)));
    assert!(!has_secret(&"TOKEN= ".repeat(200_000)));
    assert!(!has_secret(&"TOKEN=\"".repeat(200_000)));
    assert!(!has_secret(&"TOKEN=\"\\\"".repeat(100_000)));
    // A long indent was re-trimmed for every `=`.
    assert!(!has_secret(
        &(" ".repeat(1 << 19) + &"TOKEN=".repeat(100_000))
    ));
    // Linear takes milliseconds; the quadratic bug took minutes, so a wide margin cannot flake.
    assert!(
        t.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        t.elapsed()
    );
}
