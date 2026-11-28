#[test]
fn a_reply_without_a_content_type_is_relayed_as_json() {
    let r = super::Reply {
        status: 200,
        headers: Default::default(),
        body: "{}".into(),
        ttfb_ms: 0,
    };
    assert_eq!(
        super::relay(r).headers()["content-type"],
        "application/json"
    );
}
