//! The full-screen view behind `stats --watch` in a terminal. Pure drawing: `watch` owns the loop.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType},
};

mod flow;
mod table;
#[cfg(test)]
mod tests;
mod times;
mod view;
pub use view::draw;

/// What one frame is drawn from.
pub struct Frame<'a> {
    pub summary: Option<&'a super::Summary>,
    /// Something answers at the router's address.
    pub up: bool,
    pub now_ms: u64,
    pub log_path: &'a str,
    pub every_secs: u64,
}

// Fixed 256-colour entries: older macOS Terminals lack truecolor. The blue and orange pass the
// colour-blind and contrast checks on black and on white; the shapes tell them apart without colour.
const LOCAL: Color = Color::Indexed(33);
const CLOUD: Color = Color::Indexed(202);
const DIM: Style = Style::new().fg(Color::DarkGray);
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const BAD: Style = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);

fn mark(local: bool) -> Span<'static> {
    match local {
        true => Span::styled("●", LOCAL),
        false => Span::styled("◆", CLOUD),
    }
}

fn hue(local: bool) -> Color {
    if local { LOCAL } else { CLOUD }
}

fn panel<'a>(title: &str) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(DIM)
        // Without a colour of its own the title takes the dim border's.
        .title(Line::styled(format!(" {title} "), BOLD.fg(Color::Reset)))
}

/// Cells for `part` of `whole`: at least one for anything above zero, so nothing vanishes.
fn cells(part: u64, whole: u64, width: usize) -> usize {
    if part == 0 || whole == 0 || width == 0 {
        return 0;
    }
    ((part as f64 / whole as f64 * width as f64).round() as usize).clamp(1, width)
}

fn duration(ms: u64) -> String {
    match ms {
        0..1_000 => format!("{ms}ms"),
        1_000..9_950 => format!("{:.1}s", ms as f64 / 1e3),
        9_950..60_000 => format!("{:.0}s", ms as f64 / 1e3),
        _ => format!("{}m{:02}s", ms / 60_000, ms / 1_000 % 60),
    }
}

fn age(ms: u64) -> String {
    match ms / 1_000 {
        0..5 => "now".into(),
        s @ 5..60 => format!("{s}s ago"),
        s @ 60..3_600 => format!("{}m ago", s / 60),
        s @ 3_600..86_400 => format!("{}h ago", s / 3_600),
        s => format!("{}d ago", s / 86_400),
    }
}

fn thousands(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// A logged routing reason in plain words.
fn why(reason: &str) -> &str {
    match reason {
        "default" => "looked easy",
        "complexity" | "classifier" => "looked hard",
        "forced" => "you picked it",
        "policy" => "policy or private",
        "pinned" => "same conversation",
        "capability" => "tools or images",
        "context" => "too long for local",
        "stateful" => "stored conversation",
        "local_unavailable" => "local was down",
        "tier_unavailable" => "tier was down",
        "circuit_open" => "tier kept failing",
        "answer_check" => "local answer weak",
        other => other,
    }
}

fn median(mut v: Vec<u64>) -> Option<u64> {
    v.sort_unstable();
    v.get(v.len().saturating_sub(1) / 2).copied()
}
