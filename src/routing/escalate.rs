//! `routing.answer_check = "escalate"`: where a weak local answer may be re-asked. No I/O.

use super::{Features, Forced, Policy, TierSpec, narrowed, next_up};

/// The tier a weak answer from ladder tier `from` may be re-asked on: the next one up, and only
/// for an auto-routed request under `auto`. A forced, `local-only` or private request is never
/// moved, not even to another local tier.
pub fn escalation_target(
    specs: &[TierSpec],
    from: usize,
    f: &Features,
    policy: Policy,
) -> Option<usize> {
    let free = f.forced == Forced::Auto && narrowed(policy, f) == Policy::Auto;
    if !(free && specs.get(from)?.local) {
        return None;
    }
    next_up(specs, from, f, Policy::Auto)
}
