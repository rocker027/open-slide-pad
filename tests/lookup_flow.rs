use sliderust::lookup::{LookupService, MAX_SELECTION_BYTES, PendingLookup};

fn custom(template: &str) -> LookupService {
    LookupService {
        name: "Docs".into(),
        template: template.into(),
    }
}

#[test]
fn query_cannot_change_the_origin_other_fields_or_the_fragment() {
    let site = custom("https://tools.example:8443/v1?lang=en&q={query}&format=text");
    for raw in [
        "組字 &q=偷改 + # @ /?",
        "https://b.example/?q=x",
        "foo%26q%3Dbar",
        "</script><script>",
    ] {
        let url = site.build(raw).unwrap();
        assert_eq!(
            url.origin().ascii_serialization(),
            "https://tools.example:8443"
        );
        assert!(url.fragment().is_none());
        let pairs: Vec<_> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("lang".into(), "en".into()),
                ("q".into(), raw.into()),
                ("format".into(), "text".into())
            ]
        );
    }
    for raw in [
        "",
        "  ",
        "one\u{2028}two",
        "one\u{2029}two",
        "\u{0000}",
        "a\r\nb",
        "\u{202e}abc",
        &"a".repeat(MAX_SELECTION_BYTES + 1),
    ] {
        assert!(site.build(raw).is_err());
    }
}

#[test]
fn malformed_destinations_never_make_it_to_a_preview() {
    for template in [
        "https://evil.test\\@good.test/?q={query}",
        "https://@evil.test/?q={query}",
        "https://site.test/{query}?x=a",
        "https://site.test/?q=prefix{query}",
        "https://site.test/?{query}=value",
        "https://site.test/?q={query}#more",
        "https://site.test/?q={query}&q=b",
        "https://site.test/?q={query}&%71=b",
        "https://site.test/?q={query}&field={other}",
        "https:///example.org?q={query}",
        "https://site.test/?q={query}&bad=%00",
        "https://site.test/?q=%7Bquery%7D",
    ] {
        assert!(custom(template).validate().is_err(), "{template}");
    }
}

#[test]
fn confirmation_is_bound_to_a_selection_and_destination_and_only_works_once() {
    let mut queue = PendingLookup::default();
    let first = queue.begin("first".into(), &[]).unwrap();
    let second = queue.begin("second".into(), &[]).unwrap();
    assert!(queue.confirm(first.token, first.service).is_err());
    assert!(queue.confirm(second.token, 1).is_err());
    let next = queue.choose(second.token, 1).unwrap();
    assert_ne!(next.host, second.host);
    assert!(queue.confirm(second.token, 0).is_err());
    assert!(queue.confirm(next.token, 0).is_err());
    let confirmed = queue.confirm(next.token, 1).unwrap();
    assert!(confirmed.contains("second"));
    assert!(!confirmed.contains("first"));
    assert!(queue.confirm(next.token, 1).is_err());
    let closed = queue.begin("secret".into(), &[]).unwrap();
    queue.cancel(closed.token);
    assert!(queue.confirm(closed.token, 0).is_err());
    assert!(queue.choose(closed.token, 0).is_err());
}

#[test]
fn cancelled_or_replaced_previews_never_reuse_selected_text() {
    let mut queue = PendingLookup::default();
    let old = queue.begin("hidden".into(), &[]).unwrap();
    let new = queue.begin("present".into(), &[]).unwrap();
    queue.cancel(old.token);
    assert!(queue.confirm(new.token, 0).unwrap().contains("present"));
    let old = queue.begin("previous".into(), &[]).unwrap();
    assert!(queue.begin("\0".into(), &[]).is_err());
    assert!(queue.confirm(old.token, 0).is_err());
}

#[test]
fn a_valid_template_can_fit_the_largest_percent_encoded_selection() {
    let too_long = custom(&format!(
        "https://tools.example/{}?q={{query}}",
        "字".repeat(320)
    ));
    assert!(too_long.template.len() < 1024);
    assert!(too_long.validate().is_err());
    let ok = custom(&format!(
        "https://tools.example/{}?q={{query}}",
        "字".repeat(285)
    ));
    ok.validate().unwrap();
    let url = ok.build(&"#".repeat(MAX_SELECTION_BYTES)).unwrap();
    assert!(url.as_str().len() <= 8192);
}
