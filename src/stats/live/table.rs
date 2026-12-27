//! The newest requests, each with a bar of its waiting and answering time.

use super::{BAD, BOLD, DIM, age, cells, duration, hue, mark, panel, thousands, why};
use crate::stats::{Summary, rec::Rec};
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};

pub fn draw(f: &mut ratatui::Frame, area: Rect, s: &Summary, now_ms: u64) {
    let key = Line::from_iter([
        Span::styled(" ─", BOLD),
        Span::styled(" waiting  ", DIM),
        Span::styled("━", BOLD),
        Span::styled(" answering ", DIM),
    ]);
    let block = panel("latest requests").title_top(key.right_aligned());
    let inner = block.inner(area);
    f.render_widget(block, area);
    let wide = inner.width >= 96;
    let shown = (inner.height as usize).saturating_sub(1);
    let rows: Vec<&Rec> = s.rows.iter().rev().take(shown).collect();
    let longest = rows.iter().map(|r| r.total_ms).max().unwrap_or(0);

    let mut head = format!(" {:<9}{:<12}{:<20}", "when", "where", "why");
    if wide {
        head += &format!("{:<14}{:<15}", "difficulty", "tokens in/out");
    }
    head += &format!("{:>6}  ", "took");
    let bar = (inner.width as usize).saturating_sub(head.chars().count() + 1);
    let mut lines = vec![Line::styled(head, DIM)];
    lines.extend(rows.iter().map(|r| {
        let ago = age(now_ms.saturating_sub(r.ts));
        let tier = r.tier.as_ref().unwrap_or(&r.target);
        let local = r.target == "local";
        let mut line = vec![
            Span::styled(format!(" {ago:<9}"), DIM),
            mark(local),
            Span::raw(format!(" {tier:<10.9}")),
            match r.outcome.as_str() {
                "ok" => Span::raw(format!("{:<20.19}", why(&r.reason))),
                "client_disconnect" => Span::styled(format!("{:<20}", "you hung up"), BAD),
                _ => Span::styled(
                    format!("{:<20.19}", format!("failed, HTTP {}", r.status)),
                    BAD,
                ),
            },
        ];
        if wide {
            line.extend(difficulty(r.classifier_score));
            let (a, b) = (thousands(r.prompt_tokens), thousands(r.completion_tokens));
            line.push(Span::styled(format!("{:<15}", format!("{a} / {b}")), DIM));
        }
        line.push(Span::styled(format!("{:>6}  ", duration(r.total_ms)), BOLD));
        let all = cells(r.total_ms, longest, bar);
        // Unstreamed, the first byte is the end of the answer, so the two cannot be told apart.
        let wait = match r.stream {
            true => cells(r.ttfb_ms, r.total_ms, all).min(all.saturating_sub(1)),
            false => 0,
        };
        line.push(Span::styled("─".repeat(wait), hue(local)));
        line.push(Span::styled("━".repeat(all - wait), hue(local)));
        Line::from(line)
    }));
    f.render_widget(Paragraph::new(lines), inner);
}

/// The classifier's 0 to 1 score as five cells and a number.
fn difficulty(score: Option<f64>) -> [Span<'static>; 2] {
    let Some(p) = score else {
        return [Span::raw(""), Span::styled(format!("{:<14}", "-"), DIM)];
    };
    let on = (p * 5.0).round().clamp(0.0, 5.0) as usize;
    [
        Span::raw("■".repeat(on)),
        Span::styled(format!("{} {p:<8.2}", "·".repeat(5 - on)), DIM),
    ]
}
