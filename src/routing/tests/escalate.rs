use super::super::{Features, Forced, Policy, RoutingConfig, TierSpec, escalation_target};

fn ladder() -> [TierSpec; 2] {
    RoutingConfig::default().legacy_specs()
}

#[test]
fn only_a_free_auto_request_may_move_up_from_a_local_tier() {
    let (specs, f) = (ladder(), Features::default());
    assert_eq!(escalation_target(&specs, 0, &f, Policy::Auto), Some(1));
    // Nothing above the top, and a remote tier's answer is not checked.
    assert_eq!(escalation_target(&specs, 1, &f, Policy::Auto), None);
    for policy in [Policy::LocalOnly, Policy::CloudOnly] {
        assert_eq!(escalation_target(&specs, 0, &f, policy), None);
    }
    let private = Features {
        private: true,
        ..Features::default()
    };
    assert_eq!(escalation_target(&specs, 0, &private, Policy::Auto), None);
    for forced in [Forced::Local, Forced::Cloud, Forced::Tier(0)] {
        let f = Features {
            forced,
            ..Features::default()
        };
        assert_eq!(escalation_target(&specs, 0, &f, Policy::Auto), None);
    }
}

#[test]
fn it_is_one_step_up_and_private_stays_put_between_local_tiers() {
    let [local, cloud] = ladder();
    let specs = [local, local, cloud];
    let f = Features::default();
    assert_eq!(escalation_target(&specs, 0, &f, Policy::Auto), Some(1));
    assert_eq!(escalation_target(&specs, 1, &f, Policy::Auto), Some(2));
    let private = Features {
        private: true,
        ..Features::default()
    };
    assert_eq!(escalation_target(&specs, 0, &private, Policy::Auto), None);
}
