use super::*;

const HARD: &str = "Prove that the halting problem is undecidable, step by step.";

fn follow_up(earlier: &[&str]) -> Features {
    Features {
        last_user_text: "why?".into(),
        earlier_user_texts: earlier.iter().map(|t| t.to_string()).collect(),
        ..Default::default()
    }
}

fn turns(n: usize) -> RoutingConfig {
    RoutingConfig {
        context_turns: n,
        ..Default::default()
    }
}

#[test]
fn a_short_follow_up_alone_looks_easy() {
    let f = follow_up(&[HARD]);
    assert_eq!(
        decide(&f, &turns(0), Policy::Auto, None),
        ok(Target::Local, Reason::Default)
    );
}

#[test]
fn context_turns_carry_an_earlier_hard_question_forward() {
    let f = follow_up(&[HARD]);
    assert_eq!(
        decide(&f, &turns(1), Policy::Auto, None),
        ok(Target::Cloud, Reason::Complexity)
    );
}

#[test]
fn only_the_newest_context_turns_count() {
    // Newest first: the hard question is two user turns back.
    let f = follow_up(&["thanks, and what is 2 + 2?", HARD]);
    assert_eq!(
        decide(&f, &turns(1), Policy::Auto, None),
        ok(Target::Local, Reason::Default)
    );
    assert_eq!(
        decide(&f, &turns(2), Policy::Auto, None),
        ok(Target::Cloud, Reason::Complexity)
    );
}

#[test]
fn the_logged_score_is_the_highest_score_considered() {
    let cfg = turns(1);
    let alone = classifier_score(&follow_up(&[]), &cfg).unwrap();
    let hard = classifier_score(&follow_up(&[HARD]), &cfg).unwrap();
    let off = classifier_score(&follow_up(&[HARD]), &turns(0)).unwrap();
    assert!(hard > alone, "{hard} > {alone}");
    assert_eq!(off, alone);
}
