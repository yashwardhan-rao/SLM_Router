//! Measured cloud spend: the cloud's own token counts from the log, priced with the config.

mod common;
use common::*;
use serde_json::json;
use slm_router::{
    config::Config,
    stats::{markdown, summarize, text},
};

const TIERS: &str = r#"
[[tier]]
name = "local"
base_url = "http://127.0.0.1:1/v1"
model = "l"
local = true

[[tier]]
name = "mid"
base_url = "http://127.0.0.1:2/v1"
model = "m"
input_per_mtok = 1.0
output_per_mtok = 2.0

[[tier]]
name = "top"
base_url = "http://127.0.0.1:3/v1"
model = "t"
input_per_mtok = 3.0
output_per_mtok = 15.0
"#;

fn row(
    tier: Option<&str>,
    target: &str,
    tokens: (u64, u64),
    estimated: bool,
    outcome: &str,
) -> String {
    let mut r = json!({"v": 1, "ts": 10, "target": target, "failed_over": false,
        "prompt_tokens": tokens.0, "completion_tokens": tokens.1, "saved_usd": null,
        "total_ms": 5, "outcome": outcome, "tokens_estimated": estimated});
    if let Some(t) = tier {
        r["tier"] = json!(t);
    }
    r.to_string()
}

fn ladder() -> Vec<slm_router::config::TierCfg> {
    Config::from_toml(TIERS).unwrap().ladder()
}

#[test]
fn cloud_rows_are_priced_with_their_tier_and_local_rows_cost_nothing() {
    let log = [
        row(Some("local"), "local", (1_000_000, 1_000_000), false, "ok"),
        row(Some("mid"), "cloud", (1_000_000, 500_000), false, "ok"), // 1.0 + 1.0
        row(Some("top"), "cloud", (200_000, 100_000), false, "ok"),   // 0.6 + 1.5
        // A stream the client left still billed what it generated so far.
        row(
            Some("top"),
            "cloud",
            (0, 100_000),
            false,
            "client_disconnect",
        ), // 1.5
        row(Some("top"), "cloud", (100_000, 0), true, "ok"), // 0.3, estimated
        // A 429 or 5xx reply is a cloud request that used no tokens.
        row(Some("top"), "cloud", (0, 0), false, "upstream_error"),
    ]
    .join("\n");
    let s = summarize(log.as_bytes(), 100, None).priced(&ladder(), 0);
    assert!(
        (s.spend.spent_usd.unwrap() - 5.9).abs() < 1e-9,
        "{:?}",
        s.spend.spent_usd
    );
    assert_eq!(
        (
            s.spend.spent_requests,
            s.spend.spent_estimated,
            s.spend.spent_unpriced
        ),
        (5, 1, 0)
    );
}

#[test]
fn a_tier_the_config_no_longer_prices_is_counted_not_charged_zero() {
    let log = [
        row(Some("mid"), "cloud", (1_000_000, 0), false, "ok"),
        row(Some("gone"), "cloud", (1_000_000, 0), false, "ok"),
        // Before v0.6.0 a row had no tier: its target names it, and no tier here is called cloud.
        row(None, "cloud", (1_000_000, 0), false, "ok"),
    ]
    .join("\n");
    let s = summarize(log.as_bytes(), 100, None).priced(&ladder(), 0);
    assert!((s.spend.spent_usd.unwrap() - 1.0).abs() < 1e-9);
    assert_eq!((s.spend.spent_requests, s.spend.spent_unpriced), (1, 2));
}

#[test]
fn spend_is_null_without_prices_or_cloud_rows_and_text_says_why() {
    let local_only = row(Some("local"), "local", (10, 10), false, "ok");
    let s = summarize(local_only.as_bytes(), 100, None).priced(&ladder(), 0);
    assert_eq!((s.spend.spent_usd, s.spend.spent_requests), (None, 0));
    has_lines(&text(&s), &["cloud spend: n/a (no cloud requests)"]);

    // Not priced at all, e.g. the log summarised without a config.
    let cloud = row(Some("mid"), "cloud", (10, 10), false, "ok");
    let s = summarize(cloud.as_bytes(), 100, None);
    assert_eq!(s.spend.spent_usd, None);
    let j = serde_json::to_value(&s).unwrap();
    assert!(j["spent_usd"].is_null() && j.get("spent_unpriced").is_some());
}

#[test]
fn text_and_json_show_measured_spend_beside_the_estimate() {
    let log = [
        row(Some("mid"), "cloud", (1_000_000, 0), false, "ok"),
        row(Some("top"), "cloud", (0, 0), true, "ok"),
        row(Some("gone"), "cloud", (5, 5), false, "ok"),
    ]
    .join("\n");
    let s = summarize(log.as_bytes(), 100, None).priced(&ladder(), 0);
    has_lines(
        &text(&s),
        &[
            "cloud spend: $1.000000 (2 requests at the config's current prices; 1 with estimated tokens; 1 on a tier with no price)",
        ],
    );
    has_lines(
        &markdown(&s, None),
        &["| Cloud spend USD (measured) | 1.000000 (2 requests, 1 estimated, 1 unpriced) |"],
    );
    let j = serde_json::to_value(&s).unwrap();
    assert_eq!(
        (
            &j["spent_requests"],
            &j["spent_estimated"],
            &j["spent_unpriced"]
        ),
        (&json!(2), &json!(1), &json!(1))
    );
}

#[test]
fn stats_and_report_price_the_log_with_the_config_they_are_given() {
    let lines = [
        line(now_ms(), "local", false, (10, 5), None, 10),
        line(now_ms(), "cloud", false, (10, 5), None, 10),
        line(now_ms(), "cloud", true, (10, 5), None, 10),
    ];
    let raw = Some((lines.join("\n") + "\n").into_bytes());
    let priced = "[pricing]\ninput_per_mtok = 1.0\noutput_per_mtok = 2.0\n";
    let out = run_cmd("report", priced, raw.clone(), &["--json"]);
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    // Two cloud rows of 10 prompt and 5 completion tokens at $1 and $2 per million.
    assert!(
        (j["spent_usd"].as_f64().unwrap() - 40e-6).abs() < 1e-12,
        "{j}"
    );
    assert_eq!(j["spent_requests"], 2);
    let out = run_cmd("stats", "", raw, &[]);
    has_lines(
        &stdout(&out),
        &["cloud spend: n/a (2 on a tier with no price)"],
    );
}

fn dated(mid: &str, top: &str) -> Vec<slm_router::config::TierCfg> {
    let toml = TIERS
        .replace(
            "output_per_mtok = 2.0",
            &format!("output_per_mtok = 2.0\nprices_as_of = {mid:?}"),
        )
        .replace(
            "output_per_mtok = 15.0",
            &format!("output_per_mtok = 15.0\nprices_as_of = {top:?}"),
        );
    Config::from_toml(&toml).unwrap().ladder()
}

/// 2026-12-18 at noon UTC, in milliseconds.
const DEC_18: u64 = 20_805 * 86_400_000 + 43_200_000;

#[test]
fn the_oldest_price_date_is_shown_and_a_stale_one_is_flagged() {
    let log = row(Some("mid"), "cloud", (10, 10), false, "ok");
    let fresh =
        summarize(log.as_bytes(), 100, None).priced(&dated("2026-11-28", "2026-10-01"), DEC_18);
    assert_eq!(fresh.spend.prices_as_of.as_deref(), Some("2026-10-01"));
    has_lines(&text(&fresh), &["prices: as of 2026-10-01"]);
    assert_eq!(
        serde_json::to_value(&fresh).unwrap()["prices_as_of"],
        "2026-10-01"
    );

    let stale =
        summarize(log.as_bytes(), 100, None).priced(&dated("2026-11-28", "2026-06-20"), DEC_18);
    has_lines(
        &text(&stale),
        &["prices: as of 2026-06-20, 181 days ago; check them and update prices_as_of"],
    );
    assert!(markdown(&stale, None).contains("| Prices as of | 2026-06-20 |"));

    // Prices without a date ask for one; a config with no prices says nothing about dates.
    let undated = summarize(log.as_bytes(), 100, None).priced(&ladder(), DEC_18);
    has_lines(
        &text(&undated),
        &["prices: undated; set prices_as_of on each priced tier"],
    );
    let unpriced = summarize(log.as_bytes(), 100, None);
    assert!(!text(&unpriced).contains("prices:"));
}

#[test]
fn a_price_date_that_is_not_a_real_date_is_a_config_error() {
    let toml = TIERS.replace(
        "output_per_mtok = 2.0",
        "output_per_mtok = 2.0\nprices_as_of = \"2026-02-30\"",
    );
    let e = Config::from_toml(&toml).unwrap_err();
    assert!(
        e.contains("prices_as_of \"2026-02-30\" must be a date"),
        "{e}"
    );
}
