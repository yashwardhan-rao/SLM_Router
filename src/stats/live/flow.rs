//! The flow diagram: every request, split by the rule that decided it, joined into its tier.

use super::{BOLD, DIM, cells, hue, mark, panel, why};
use crate::stats::Summary;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};

struct Group {
    tier: String,
    local: bool,
    total: usize,
    /// Reason in words and its count, largest first.
    rules: Vec<(String, usize)>,
}

/// Grouped by tier, so a rule that sent requests to two tiers gets a row in each and no lines
/// cross. Local tiers come first.
fn groups(s: &Summary) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for r in &s.rows {
        let tier = r.tier.as_ref().unwrap_or(&r.target);
        let i = out.iter().position(|g| g.tier == *tier).unwrap_or_else(|| {
            out.push(Group {
                tier: tier.clone(),
                local: r.target == "local",
                total: 0,
                rules: Vec::new(),
            });
            out.len() - 1
        });
        out[i].total += 1;
        let name = why(&r.reason);
        match out[i].rules.iter_mut().find(|(n, _)| n == name) {
            Some((_, n)) => *n += 1,
            None => out[i].rules.push((name.to_string(), 1)),
        }
    }
    out.sort_by_key(|g| (!g.local, std::cmp::Reverse(g.total)));
    for g in &mut out {
        g.rules.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    }
    out
}

/// Merges the smallest rules of the busiest group until `height` rows are enough.
fn fold(groups: &mut [Group], height: usize) {
    while groups.iter().map(|g| g.rules.len()).sum::<usize>() > height {
        let Some(g) = groups.iter_mut().max_by_key(|g| g.rules.len()) else {
            return;
        };
        if g.rules.len() < 2 {
            return;
        }
        let last = g.rules.pop().map_or(0, |r| r.1);
        if let Some(r) = g.rules.last_mut() {
            *r = ("other rules".into(), r.1 + last);
        }
    }
}

/// The line-drawing character that connects these sides; `None` sides stay open.
fn joint(left: bool, right: bool, up: bool, down: bool) -> &'static str {
    match (left, right, up, down) {
        (true, true, true, true) => "┼",
        (true, true, false, true) => "┬",
        (true, true, true, false) => "┴",
        (true, false, true, true) => "┤",
        (false, true, true, true) => "├",
        (false, true, false, true) => "╭",
        (false, true, true, false) => "╰",
        (true, false, false, true) => "╮",
        (true, false, true, false) => "╯",
        (false, false, _, _) => "│",
        _ => "─",
    }
}

pub fn draw(f: &mut ratatui::Frame, area: Rect, s: &Summary) {
    let block = panel("where requests went, and why");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let (w, h) = (inner.width as usize, inner.height as usize);
    if h == 0 || w < 50 {
        return;
    }
    let mut groups = groups(s);
    fold(&mut groups, h);
    let rules: usize = groups.iter().map(|g| g.rules.len()).sum();
    // Air between the tiers first, then between the rules, when the height allows it.
    let gap = usize::from(rules + groups.len() - 1 <= h);
    let step = if 2 * rules - 1 <= h { 2 } else { 1 };
    let gap = if step == 2 { 0 } else { gap };

    let who = 10; // " requests ", under its number
    let goal = |g: &Group| format!("{} {} {:.0}%", g.tier, g.total, share(g, s));
    let goals = groups.iter().map(|g| goal(g).chars().count()).max();
    let goals = goals.unwrap_or(0) + 5;
    let name = groups
        .iter()
        .flat_map(|g| g.rules.iter().map(|r| r.0.chars().count()));
    let name = name.max().unwrap_or(0).min(19) + 2;
    let count = s.requests.to_string().len();
    let bar = w.saturating_sub(who + 1 + 2 + name + count + 1 + 1 + goals);
    let most = groups.iter().flat_map(|g| g.rules.iter().map(|r| r.1));
    let most = most.max().unwrap_or(1) as u64;

    let mut y = 0;
    let mut rows: Vec<(usize, usize)> = Vec::new(); // group and rule of each occupied line
    let mut at = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        for ri in 0..g.rules.len() {
            rows.push((gi, ri));
            at.push(y);
            y += step;
        }
        y += gap;
    }
    let (first, last) = (at[0], at[at.len() - 1]);
    let trunk = (first + last) / 2;
    let span = |gi: usize| {
        let mine = || rows.iter().zip(&at).filter(move |((g, _), _)| *g == gi);
        let a = mine().map(|(_, y)| *y).min().unwrap_or(0);
        let b = mine().map(|(_, y)| *y).max().unwrap_or(0);
        (a, b)
    };
    let mut lines = vec![Line::default(); h.saturating_sub(last + 1) / 2];
    for y in first..=last {
        let mut line: Vec<Span> = Vec::new();
        let label = match y {
            _ if y == trunk => format!("{:>9} ", s.requests),
            _ if y == trunk + 1 => " requests ".into(),
            _ => " ".repeat(who),
        };
        line.push(Span::styled(label, BOLD));
        let here = at.iter().position(|a| *a == y).map(|i| rows[i]);
        let split = joint(y == trunk, here.is_some(), y > first, y < last);
        // A trunk with no rule on its line still needs its stub towards the label.
        let split = if y == trunk && here.is_none() {
            "┤"
        } else {
            split
        };
        line.push(Span::styled(split, DIM));
        if let Some((gi, ri)) = here {
            let (rule, n) = &groups[gi].rules[ri];
            let fill = cells(*n as u64, most, bar);
            line.push(Span::styled("─ ", DIM));
            line.push(Span::raw(format!("{rule:<name$.name$}")));
            line.push(Span::styled(format!("{n:>count$} "), BOLD));
            line.push(Span::styled("━".repeat(fill), hue(groups[gi].local)));
            line.push(Span::styled("─".repeat(bar - fill), hue(groups[gi].local)));
        } else {
            line.push(Span::raw(" ".repeat(2 + name + count + 1 + bar)));
        }
        if let Some(gi) = (0..groups.len()).find(|g| (span(*g).0..=span(*g).1).contains(&y)) {
            let (a, b) = span(gi);
            let out = y == (a + b) / 2;
            let c = joint(here.is_some(), out, y > a, y < b);
            line.push(Span::styled(c, hue(groups[gi].local)));
            if out {
                line.push(Span::styled("▶ ", hue(groups[gi].local)));
                line.push(mark(groups[gi].local));
                line.push(Span::styled(format!(" {}", goal(&groups[gi])), BOLD));
            }
        }
        lines.push(Line::from(line));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn share(g: &Group, s: &Summary) -> f64 {
    g.total as f64 * 100.0 / s.requests.max(1) as f64
}
