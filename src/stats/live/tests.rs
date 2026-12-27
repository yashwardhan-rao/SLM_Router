use super::{Frame, draw};
use crate::stats::{Summary, summarize};
use ratatui::{Terminal, backend::TestBackend};

const NOW: u64 = 100 * 86_400_000;

fn row(days_ago: u64, target: &str, reason: &str, outcome: &str) -> String {
    let ts = NOW - days_ago * 86_400_000;
    format!(
        r#"{{"v":1,"ts":{ts},"target":"{target}","tier":"{target}","reason":"{reason}","outcome":"{outcome}","status":200,"stream":true,"failed_over":false,"ttfb_ms":90,"total_ms":2500,"prompt_tokens":20,"completion_tokens":300,"saved_usd":0.001,"classifier_score":0.4}}"#
    )
}

fn log(rows: &[String]) -> Summary {
    summarize(rows.join("\n").as_bytes(), NOW, None)
}

fn screen(s: Option<&Summary>, up: bool, (w, h): (u16, u16)) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let frame = Frame {
        summary: s,
        up,
        now_ms: NOW,
        log_path: "x.jsonl",
        every_secs: 2,
    };
    t.draw(|f| draw(f, &frame)).unwrap();
    t.backend().to_string()
}

fn mixed() -> Vec<String> {
    let mut rows = vec![row(9, "local", "default", "ok"); 6];
    rows.extend(vec![row(3, "cloud", "complexity", "ok"); 3]);
    rows.push(row(0, "cloud", "forced", "ok"));
    rows
}

#[test]
fn the_flow_counts_every_request_once_and_names_both_tiers() {
    let out = screen(Some(&log(&mixed())), true, (120, 32));
    let out = out.split_whitespace().collect::<Vec<_>>().join(" "); // columns may move
    for want in [
        "looked easy 6",
        "looked hard 3",
        "you picked it 1",
        "local 6 60%",
        "cloud 4 40%",
        "● running",
        "9d ago",
    ] {
        assert!(out.contains(want), "{want} missing from\n{out}");
    }
}

#[test]
fn a_small_window_keeps_the_numbers_and_the_list() {
    let out = screen(Some(&log(&mixed())), false, (80, 24));
    for want in [
        "6 local (60%)",
        "latest requests",
        "not running",
        "where requests went",
    ] {
        assert!(out.contains(want), "{want} missing from\n{out}");
    }
}

#[test]
fn a_failed_request_is_called_out() {
    let mut rows = mixed();
    rows.push(row(0, "cloud", "complexity", "upstream_error"));
    let out = screen(Some(&log(&rows)), true, (120, 32));
    assert!(
        out.contains("1 failed") && out.contains("failed, HTTP 200"),
        "{out}"
    );
}

#[test]
fn no_log_or_an_empty_window_says_how_to_start() {
    for s in [None, Some(&log(&[]))] {
        assert!(screen(s, true, (120, 32)).contains("No requests"));
    }
}

#[test]
fn every_size_and_volume_draws_without_panicking() {
    let reasons = "forced policy pinned stateful capability context complexity default \
                   local_unavailable circuit_open made_up_reason_with_a_long_name";
    let many: Vec<String> = (0..300)
        .map(|i| {
            let reason = reasons.split_whitespace().nth(i % 11).unwrap();
            let target = ["local", "cloud", "a_tier_with_a_very_long_name"][i % 3];
            row(i as u64 % 90, target, reason, "ok")
        })
        .collect();
    let logs = [log(&mixed()[..1]), log(&mixed()), log(&many)];
    for s in &logs {
        for w in [1, 59, 60, 79, 99, 100, 120, 219] {
            for h in (1..60).step_by(3) {
                screen(Some(s), true, (w, h));
            }
        }
    }
}
