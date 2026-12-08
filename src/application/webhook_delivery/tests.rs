
use super::*;

#[test]
fn backoff_starts_at_30s_doubles_and_caps_at_an_hour() {
    assert_eq!(backoff_secs(0), 30);
    assert_eq!(backoff_secs(1), 60);
    assert_eq!(backoff_secs(2), 120);
    assert_eq!(backoff_secs(6), 1920);
    assert_eq!(backoff_secs(7), 3600);
    assert_eq!(backoff_secs(40), 3600);
}

/// RFC 4231 test case 2: HMAC-SHA256("Jefe", "what do ya want for nothing?").
#[test]
fn signature_is_hmac_sha256_over_timestamp_dot_body() {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(b"Jefe").unwrap();
    mac.update(b"what do ya want for nothing?");
    assert_eq!(
        hex::encode(mac.finalize().into_bytes()),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    // Our framing: the timestamp, a dot, the body.
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(b"whsec_k").unwrap();
    mac.update(b"1700000000.{\"a\":1}");
    let expected = hex::encode(mac.finalize().into_bytes());
    assert_eq!(signature("whsec_k", 1_700_000_000, "{\"a\":1}"), expected);
    assert_eq!(
        signature_header("whsec_k", 1_700_000_000, "{\"a\":1}"),
        format!("t=1700000000,v1={expected}")
    );
}

#[test]
fn origin_keeps_scheme_host_and_port_only() {
    assert_eq!(
        origin_of("https://sanshain.corp/auth/oidc/callback").as_deref(),
        Some("https://sanshain.corp")
    );
    assert_eq!(
        origin_of("http://localhost:3000/auth/oidc/callback").as_deref(),
        Some("http://localhost:3000")
    );
    assert_eq!(origin_of("not a url"), None);
}

#[test]
fn envelope_carries_links_only_with_a_base_url() {
    let data = serde_json::json!({"producer": "orders", "api_type": "openapi", "version": "1.0.0"});
    let without = envelope(
        "e1",
        WebhookEventType::VersionPublished,
        "2026-01-01T00:00:00Z",
        &data,
        None,
    );
    assert_eq!(without["id"], "e1");
    assert_eq!(without["type"], "version.published");
    assert_eq!(without["sanshain_version"], env!("CARGO_PKG_VERSION"));
    assert!(without.get("links").is_none());
    let with = envelope(
        "e1",
        WebhookEventType::VersionPublished,
        "2026-01-01T00:00:00Z",
        &data,
        Some("https://s.example"),
    );
    assert_eq!(
        with["links"]["version"],
        "https://s.example/producers.html?service=orders&api_type=openapi&version=1.0.0"
    );
    assert_eq!(with["links"]["graph"], "https://s.example/graph.html");
    let dep = serde_json::json!({"consumer": "web app", "producer": "orders", "api_type": "openapi", "version": "1.0.0"});
    let links = links_for(
        WebhookEventType::DependencyRecorded,
        &dep,
        "https://s.example",
    );
    assert_eq!(
        links["consumer"],
        "https://s.example/consumers.html?name=web+app"
    );
}

#[test]
fn slack_and_teams_bodies_carry_the_summary_and_the_link() {
    let data = serde_json::json!({
        "producer": "orders", "api_type": "openapi", "version": "2.0.0", "stability": "ga",
        "promoted": false, "stream": "trunk", "actor": "alice",
        "compatibility": {"against": "1.4.0", "impact": "major"},
    });
    let env = envelope(
        "e1",
        WebhookEventType::VersionPublished,
        "2026-01-01T00:00:00Z",
        &data,
        Some("https://s.example"),
    );
    let slack: serde_json::Value =
        serde_json::from_str(&render_body(WebhookFormat::Slack, &env)).unwrap();
    let text = slack["text"].as_str().unwrap();
    assert!(text.starts_with("*version.published* — Producer orders published as GA: openapi 2.0.0 on trunk (major change against 1.4.0), by alice"), "{text}");
    assert!(text.contains("<https://s.example/producers.html?service=orders&api_type=openapi&version=2.0.0|Open in Sanshain>"));
    let teams: serde_json::Value =
        serde_json::from_str(&render_body(WebhookFormat::Teams, &env)).unwrap();
    assert_eq!(teams["type"], "message");
    let card = &teams["attachments"][0]["content"];
    assert_eq!(
        teams["attachments"][0]["contentType"],
        "application/vnd.microsoft.card.adaptive"
    );
    assert_eq!(card["type"], "AdaptiveCard");
    assert_eq!(
        card["body"][1]["text"],
        "Producer orders published as GA: openapi 2.0.0 on trunk (major change against 1.4.0), by alice"
    );
    assert_eq!(card["actions"][0]["type"], "Action.OpenUrl");
    assert_eq!(
        card["actions"][0]["url"],
        "https://s.example/producers.html?service=orders&api_type=openapi&version=2.0.0"
    );
    // No base URL: no link, no actions.
    let env = envelope(
        "e1",
        WebhookEventType::VersionPublished,
        "2026-01-01T00:00:00Z",
        &data,
        None,
    );
    let slack: serde_json::Value =
        serde_json::from_str(&render_body(WebhookFormat::Slack, &env)).unwrap();
    assert!(!slack["text"].as_str().unwrap().contains("Open in Sanshain"));
    let teams: serde_json::Value =
        serde_json::from_str(&render_body(WebhookFormat::Teams, &env)).unwrap();
    assert!(teams["attachments"][0]["content"].get("actions").is_none());
    // json is the envelope itself.
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&render_body(WebhookFormat::Json, &env)).unwrap(),
        env
    );
}

#[test]
fn chat_bodies_escape_caller_supplied_text_but_not_the_link() {
    let data = serde_json::json!({
        "producer": "<https://evil.example|orders>", "api_type": "openapi", "version": "1.0.0",
        "stability": "ga", "promoted": false, "stream": "dev", "actor": "a&b", "compatibility": null,
    });
    let env = envelope(
        "e1",
        WebhookEventType::VersionPublished,
        "2026-01-01T00:00:00Z",
        &data,
        Some("https://s.example"),
    );
    let slack: serde_json::Value =
        serde_json::from_str(&render_body(WebhookFormat::Slack, &env)).unwrap();
    let text = slack["text"].as_str().unwrap();
    assert!(
        text.contains("&lt;https://evil.example|orders&gt;"),
        "{text}"
    );
    assert!(text.contains("by a&amp;b"), "{text}");
    assert!(!text.contains("<https://evil.example|orders>"), "{text}");
    assert!(text.contains("<https://s.example/producers.html?service=%3Chttps%3A%2F%2Fevil.example%7Corders%3E&api_type=openapi&version=1.0.0|Open in Sanshain>"), "the deep link itself stays a link: {text}");

    let data = serde_json::json!({"name": "[click](https://evil.example) *now*", "source": "trunk", "as_of": "x", "actor": "bob"});
    let env = envelope(
        "e1",
        WebhookEventType::BranchCut,
        "2026-01-01T00:00:00Z",
        &data,
        None,
    );
    let teams: serde_json::Value =
        serde_json::from_str(&render_body(WebhookFormat::Teams, &env)).unwrap();
    let text = teams["attachments"][0]["content"]["body"][1]["text"]
        .as_str()
        .unwrap();
    assert!(
        text.contains("\\[click\\](https://evil.example) \\*now\\*"),
        "{text}"
    );
    assert_eq!(teams_escape("a_b"), "a\\_b");
    assert_eq!(slack_escape("a<b>&c"), "a&lt;b&gt;&amp;c");
}

#[test]
fn the_lease_covers_the_worst_case_pass() {
    let config = WebhookDeliveryConfig::default();
    assert_eq!(config.lease_secs(), 50 * 10 + 60);
    let config = WebhookDeliveryConfig {
        batch_size: 5,
        delivery_timeout_secs: 3,
        ..Default::default()
    };
    assert_eq!(config.lease_secs(), 15 + 60);
}

#[test]
fn summaries_state_the_fact_per_type() {
    let rejected = serde_json::json!({"producer": "orders", "api_type": "proto", "version": "1.0.0", "rule": "immutable_ga", "message": "nope", "proposed_version": "1.0.1"});
    assert_eq!(
        summary(WebhookEventType::ProvideRejected, &rejected),
        "Provide of orders proto 1.0.0 rejected (immutable_ga) — publish as 1.0.1 instead: nope"
    );
    let deprecated = serde_json::json!({"producer": "orders", "api_type": "openapi", "version": "1.1.0", "elements": [{"path": "/a", "method": "GET"}], "document_deprecated": true});
    assert_eq!(
        summary(WebhookEventType::VersionDeprecated, &deprecated),
        "Producer orders deprecated in openapi 1.1.0: GET /a — the whole document is deprecated"
    );
    let dep = serde_json::json!({"consumer": "web", "producer": "orders", "api_type": "openapi", "version": "1.0.0", "stream": "dev", "snapshot_pinned": true, "endpoints": [{}, {}]});
    assert_eq!(
        summary(WebhookEventType::DependencyRecorded, &dep),
        "Consumer web now requires orders openapi 1.0.0 on dev: 2 endpoint(s) (snapshot-pinned)"
    );
    let cut = serde_json::json!({"name": "rel", "source": "trunk", "as_of": "2026-01-01T00:00:00Z", "actor": "bob"});
    assert_eq!(
        summary(WebhookEventType::BranchCut, &cut),
        "Sanshain-branch rel cut from trunk as of 2026-01-01T00:00:00Z by bob"
    );
    let bad = serde_json::json!({"system": "orders", "recorded": false, "warning": "not valid YAML", "resources": 0, "trunk": false});
    assert_eq!(
        summary(WebhookEventType::CatalogRecorded, &bad),
        "Catalog push of orders recorded nothing: not valid YAML"
    );
    let good = serde_json::json!({"system": "orders", "recorded": true, "warning": null, "resources": 2, "trunk": true});
    assert_eq!(
        summary(WebhookEventType::CatalogRecorded, &good),
        "Catalog push of orders recorded 2 Peripheral Resource(s) on trunk"
    );
}
