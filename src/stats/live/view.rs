//! The frame's layout, its status line and the headline numbers.

use super::{BAD, BOLD, DIM, Frame, age, cells, flow, hue, mark, panel, table, thousands, times};
use crate::stats::Summary;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

/// Below this nothing useful fits.
const SMALLEST: (u16, u16) = (60, 12);

pub fn draw(f: &mut ratatui::Frame, d: &Frame) {
    let all = f.area();
    if all.width < SMALLEST.0 || all.height < SMALLEST.1 {
        let ask = format!("Make this window at least {}x{}", SMALLEST.0, SMALLEST.1);
        return f.render_widget(Paragraph::new(ask), all);
    }
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(all);
    header(f, head, d);
    let keys = [
        Span::styled(" q ", BOLD),
        Span::styled("quit", DIM),
        Span::styled(format!("   refreshes every {}s", d.every_secs), DIM),
    ];
    f.render_widget(Line::from_iter(keys), foot);
    let Some(s) = d.summary.filter(|s| s.requests > 0) else {
        return empty(f, body, d);
    };
    if all.width >= 100 && all.height >= 28 {
        let middle = (all.height * 2 / 5).clamp(11, 18);
        let [top, middle, rest] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(middle),
            Constraint::Fill(1),
        ])
        .areas(body);
        tiles(f, top, s);
        let [left, right] =
            Layout::horizontal([Constraint::Fill(6), Constraint::Fill(5)]).areas(middle);
        flow::draw(f, left, s);
        times::draw(f, right, s, d.now_ms);
        table::draw(f, rest, s, d.now_ms);
    } else {
        let rows = if all.height >= 22 { 8 } else { 0 };
        let [top, middle, rest] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(rows),
            Constraint::Fill(1),
        ])
        .areas(body);
        compact(f, top, s);
        flow::draw(f, middle, s);
        table::draw(f, rest, s, d.now_ms);
    }
}

fn header(f: &mut ratatui::Frame, area: Rect, d: &Frame) {
    let status = match d.up {
        true => Span::styled("● running", Style::new().fg(Color::Green)),
        false => Span::styled("○ not running, start it with: slm-router start", BAD),
    };
    let left = [Span::styled(" slm-router  ", BOLD), status];
    f.render_widget(Line::from_iter(left), area);
    let last = d.summary.and_then(|s| s.rows.last());
    if let Some(r) = last.filter(|_| area.width >= 80) {
        let last = format!("last request {} ", age(d.now_ms.saturating_sub(r.ts)));
        // Only its own cells: a line styles its whole area, status included.
        let [_, right] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(last.len() as u16)])
                .areas(area);
        f.render_widget(Line::styled(last, DIM), right);
    }
}

fn empty(f: &mut ratatui::Frame, area: Rect, d: &Frame) {
    let text = vec![
        Line::default(),
        Line::styled("No requests in this window yet", BOLD),
        Line::default(),
        Line::from("Send one from another terminal:"),
        Line::styled("slm-router ask \"What is the capital of France?\"", BOLD),
        Line::default(),
        Line::styled(d.log_path.to_string(), DIM),
    ];
    let p = Paragraph::new(text).centered();
    f.render_widget(p.block(panel("waiting for the first request")), area);
}

fn money(usd: Option<f64>) -> String {
    match usd {
        None => "n/a".into(),
        Some(v) if v >= 1.0 => format!("${v:.2}"),
        Some(v) => format!("${v:.4}"),
    }
}

/// Failures of any kind, with what they were.
fn problems(s: &Summary) -> (usize, String) {
    let errors: usize = s.errors.iter().map(|c| c.count).sum();
    let kinds = [
        (errors, "failed"),
        (s.failovers, "failed over"),
        (s.client_disconnects, "hung up"),
    ];
    let named: Vec<String> = kinds
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    (kinds.iter().map(|k| k.0).sum(), named.join(", "))
}

/// One bar for all requests: the local share, a gap, then the cloud share.
fn split(s: &Summary, width: usize) -> Line<'static> {
    // The gap keeps the two apart without colour too.
    let gap = usize::from(s.local > 0 && s.cloud > 0);
    let width = width.saturating_sub(gap);
    let local = cells(s.local as u64, s.requests as u64, width);
    let local = local.min(width.saturating_sub(gap));
    Line::from_iter([
        Span::styled("━".repeat(local), hue(true)),
        Span::raw(" ".repeat(gap)),
        Span::styled("━".repeat(width - local), hue(false)),
    ])
}

fn tiles(f: &mut ratatui::Frame, area: Rect, s: &Summary) {
    let areas: [Rect; 5] = Layout::horizontal([Constraint::Fill(1); 5]).areas(area);
    let span = match (s.rows.first(), s.rows.last()) {
        (Some(a), Some(b)) => (b.ts.saturating_sub(a.ts)).div_ceil(86_400_000).max(1),
        _ => 0,
    };
    let days = if span == 1 { "day" } else { "days" };
    let (bad, what) = problems(s);
    let kept = format!("on {} tokens", thousands(s.tokens_kept_local));
    let plain = |v: String| Line::styled(v, BOLD);
    let dim = |v: String| Line::styled(v, DIM);
    let bar = split(s, areas[1].width.saturating_sub(4) as usize);
    let tiles = [
        (
            "requests",
            plain(s.requests.to_string()),
            dim(format!("over {span} {days}")),
        ),
        ("stayed local", plain(format!("{:.0}%", s.pct_local)), bar),
        (
            "cloud cost",
            plain(money(s.spend.spent_usd)),
            dim(match s.spend.spent_unpriced {
                0 => "at list prices".into(),
                n => format!("{n} not priced"),
            }),
        ),
        ("saved, estimate", plain(money(s.saved_usd)), dim(kept)),
        match bad {
            0 => ("problems", plain("0".into()), dim("none".into())),
            n => ("problems", Line::styled(n.to_string(), BAD), dim(what)),
        },
    ];
    for (area, (title, value, note)) in areas.into_iter().zip(tiles) {
        let block = panel(title).padding(ratatui::widgets::Padding::horizontal(1));
        f.render_widget(Paragraph::new(vec![value, note]).block(block), area);
    }
}

fn compact(f: &mut ratatui::Frame, area: Rect, s: &Summary) {
    let (bad, what) = problems(s);
    let mut line = vec![
        Span::raw(" "),
        mark(true),
        Span::styled(format!(" {} local ({:.0}%)   ", s.local, s.pct_local), BOLD),
        mark(false),
        Span::styled(format!(" {} cloud", s.cloud), BOLD),
        Span::styled(format!("   cost {}", money(s.spend.spent_usd)), DIM),
        Span::styled(format!("   saved ~{}", money(s.saved_usd)), DIM),
    ];
    if bad > 0 {
        line.push(Span::styled(format!("   {what}"), BAD));
    }
    let bar = split(s, area.width.saturating_sub(2) as usize);
    let bar = Line::from_iter(std::iter::once(Span::raw(" ")).chain(bar.spans));
    f.render_widget(Paragraph::new(vec![Line::from(line), bar]), area);
}
