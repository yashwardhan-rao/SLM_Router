//! `routing.context_turns`: rule 5 over earlier user messages as well as the last one.

use super::{Features, Reason, RoutingConfig, complexity::rule5};

/// The last user message, then up to `context_turns` earlier ones, newest first.
pub(super) fn turns<'a>(f: &'a Features, cfg: &RoutingConfig) -> impl Iterator<Item = &'a str> {
    let earlier = f.earlier_user_texts.iter().take(cfg.context_turns);
    std::iter::once(&f.last_user_text)
        .chain(earlier)
        .map(String::as_str)
}

/// Rule 5 on the last user message, then on each earlier one `context_turns` allows, so a
/// follow-up such as "why?" in a hard thread stays hard. Each is scored alone, as the classifier
/// was trained on single messages.
pub(super) fn rule5_turns(f: &Features, cfg: &RoutingConfig) -> Option<Reason> {
    rule5(&f.last_user_text, f.est_prompt_tokens, cfg).or_else(|| {
        let mut earlier = turns(f, cfg).skip(1);
        earlier.find_map(|t| rule5(t, crate::tokens::estimate(t) + 4, cfg))
    })
}
