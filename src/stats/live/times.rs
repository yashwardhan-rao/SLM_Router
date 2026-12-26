//! Response times: one column per request, from its first word up to its last, on a log scale.

use super::{BOLD, DIM, age, duration, hue, mark, median, panel};
use crate::stats::{Summary, rec::Rec};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};

const AXIS: u16 = 6;
const DAY: u64 = 86_400_000;

/// Time to first word and tokens a second for one side. Streamed answers only: an unstreamed
/// reply's first byte comes when the whole answer is done.
fn pace(rows: &[Rec], local: bool) -> Line<'static> {
    let mine =
        || (rows.iter()).filter(move |r| (r.target == "local") == local && r.outcome == "ok");
    let streamed = || mine().filter(|r| r.stream);
    let side = if local { " local " } else { " cloud " };
    let mut line = vec![mark(local), Span::styled(side, BOLD)];
    if let Some(all) = median(mine().map(|r| r.total_ms).collect()) {
        line.push(Span::raw(format!("typically {}", duration(all))));
    }
    if let Some(first) = median(streamed().map(|r| r.ttfb_ms).collect()) {
        line.push(Span::styled(
            format!("  first word {}", duration(first)),
            DIM,
        ));
    }
    let speed = streamed().filter(|r| r.completion_tokens >= 20 && r.total_ms > r.ttfb_ms);
    let speed = speed.map(|r| r.completion_tokens * 1_000 / (r.total_ms - r.ttfb_ms));
    if let Some(speed) = median(speed.collect()) {
        line.push(Span::styled(format!("  {speed} tok/s"), DIM));
    }
    Line::from(line)
}

pub fn draw(f: &mut ratatui::Frame, area: Rect, s: &Summary, now_ms: u64) {
    let block = panel("response time, one mark per request");
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height < 7 || inner.width < 40 {
        return;
    }
    let buf = f.buffer_mut();
    for (i, local) in [true, false].into_iter().enumerate() {
        let w = inner.width - 1;
        buf.set_line(inner.x + 1, inner.y + i as u16, &pace(&s.rows, local), w);
    }
    let plot = Rect {
        x: inner.x + AXIS,
        y: inner.y + 2,
        width: inner.width - AXIS - 1,
        height: inner.height - 4,
    };
    let n = s.rows.len().min(plot.width as usize);
    let rows = &s.rows[s.rows.len() - n..];
    let at = columns(rows, plot);
    marks(buf, plot, rows, &at);
    ages(buf, plot, rows, &at, now_ms);
}

/// A day or more without a request before row `i`.
fn quiet(rows: &[Rec], i: usize) -> bool {
    i > 0 && rows[i].ts.saturating_sub(rows[i - 1].ts) >= DAY
}

/// Each request's column, evenly spaced, with extra room after a quiet spell when it fits.
fn columns(rows: &[Rec], plot: Rect) -> Vec<u16> {
    let (n, width) = (rows.len(), plot.width as usize);
    let step = (width / n).clamp(1, 4);
    let gaps = (0..n).filter(|i| quiet(rows, *i)).count();
    let spare = width.saturating_sub((n - 1) * step + 1);
    let extra = spare.checked_div(gaps).unwrap_or(0).min(3);
    let mut x = plot.x as usize;
    (0..n)
        .map(|i| {
            if i > 0 {
                x += step + if quiet(rows, i) { extra } else { 0 };
            }
            x as u16
        })
        .collect()
}

fn marks(buf: &mut Buffer, plot: Rect, rows: &[Rec], at: &[u16]) {
    let log = |ms: u64| (ms.max(1) as f64).log10();
    let low = rows.iter().map(|r| log(r.total_ms.min(r.ttfb_ms)));
    let high = rows.iter().map(|r| log(r.total_ms));
    let low = low.fold(f64::MAX, f64::min);
    let high = high.fold(low + 1.0, f64::max);
    let y = |ms: u64| {
        let up = (log(ms) - low).max(0.0) / (high - low);
        plot.bottom() - 1 - (up * f64::from(plot.height - 1)).round() as u16
    };
    for ms in [10, 100, 1_000, 10_000, 100_000, 1_000_000] {
        if (low..=high).contains(&log(ms)) {
            let label = format!(
                "{:>5}",
                if ms < 1_000 {
                    duration(ms)
                } else {
                    format!("{}s", ms / 1_000)
                }
            );
            buf.set_string(plot.x - AXIS, y(ms), label, DIM);
            buf.set_string(plot.x, y(ms), "┈".repeat(plot.width as usize), DIM);
        }
    }
    for (i, r) in rows.iter().enumerate() {
        let (x, local) = (at[i], r.target == "local");
        let (top, bottom) = (y(r.total_ms), y(r.ttfb_ms.min(r.total_ms)));
        if r.stream {
            for y in top..=bottom {
                buf.set_string(x, y, "│", hue(local));
            }
        }
        match r.outcome.as_str() {
            "ok" => buf.set_span(x, top, &mark(local), 1),
            _ => buf.set_span(x, top, &Span::styled("×", super::BAD), 1),
        };
    }
}

/// The baseline, and how old the requests are. Columns are requests, not time, so every quiet day
/// or longer is marked.
fn ages(buf: &mut Buffer, plot: Rect, rows: &[Rec], at: &[u16], now_ms: u64) {
    let base = plot.bottom();
    let used = at[at.len() - 1] + 1 - plot.x;
    buf.set_string(plot.x, base, "─".repeat(used as usize), DIM);
    let label = |r: &Rec| age(now_ms.saturating_sub(r.ts));
    let newest = label(&rows[rows.len() - 1]);
    let end = plot.x + used;
    let last = end.saturating_sub(newest.len() as u16).max(plot.x);
    let mut free = plot.x;
    for (i, r) in rows.iter().enumerate() {
        let x = at[i];
        if i > 0 && !quiet(rows, i) {
            continue;
        }
        buf.set_string(x, base, if i == 0 { "└" } else { "┴" }, DIM);
        let text = label(r);
        let len = text.len() as u16;
        if x >= free && x + len < last {
            buf.set_string(x, base + 1, text, DIM);
            free = x + len + 2;
        }
    }
    buf.set_string(last, base + 1, newest, Style::new());
}
