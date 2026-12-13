//! 從磁碟讀取真實 v1 JSON，確認新偏好不會略過設定檔驗證。
use serde_json::json;
use sliderust::{model::Settings, storage::SettingsStore};

fn load_with(key: &str, value: serde_json::Value) -> anyhow::Result<Settings> {
    let dir = tempfile::tempdir()?;
    let mut old = serde_json::to_value(Settings::default().add("example.org")?)?;
    old[key] = value;
    std::fs::write(dir.path().join("settings.json"), serde_json::to_vec(&old)?)?;
    SettingsStore::open(dir.path())?.load()
}

#[test]
fn rejects_untrusted_lookup_destinations() {
    for template in [
        "javascript:alert({query})",
        "http://example.org/?q={query}",
        "https://{query}.example.org/",
        "https://user:pw@example.org/?q={query}",
        "https://example.org/?q={query}&x={query}",
        "https://example.org/?q=constant",
        "https://example.org/?q={query}\n",
        "https://example.org/?q=ok#{query}",
    ] {
        let services = json!([{"name":"Docs", "template":template}]);
        assert!(
            load_with("lookup_services", services).is_err(),
            "{template}"
        );
    }
}

#[test]
fn rejects_unsafe_per_site_preferences() {
    for policy in [
        json!({"zoom":0}),
        json!({"zoom":400}),
        json!({"width":-1}),
        json!({"width":10000}),
        json!({"sleep":3}),
        json!({"unknown":true}),
    ] {
        assert!(
            load_with("site_preferences", json!({"1":policy})).is_err(),
            "{policy}"
        );
    }
}

#[test]
fn settings_reject_unrepresentable_ids_and_oversized_encoded_addresses() {
    for id in [0, 1u64 << 53, u64::MAX] {
        assert!(load_with("next_id", json!(id)).is_err());
    }
    let url = format!("https://example.com/{}", "查".repeat(950));
    assert!(url.len() < 8192);
    assert!(sliderust::model::web_url(&url).is_err());
}

#[test]
fn rejects_duplicate_shortcuts() {
    let shortcut = serde_json::to_value(sliderust::shortcut::Shortcut::default()).unwrap();
    assert!(load_with("switch_shortcut", shortcut).is_err());
}

#[test]
fn rejects_oversized_settings_on_write() {
    let dir = tempfile::tempdir().unwrap();
    let store = SettingsStore::open(dir.path()).unwrap();
    let good = Settings::default().add("example.org").unwrap();
    store.save(&good).unwrap();
    let mut huge = good.clone();
    huge.unknown_fields
        .insert("future".into(), json!("a".repeat(256 * 1024)));
    assert!(store.save(&huge).is_err());
    assert_eq!(store.load().unwrap(), good);
}

#[test]
fn v1_retains_future_fields_and_never_copies_them_to_the_webview() {
    let old = load_with("future", json!({"__proto__":true})).unwrap();
    let renamed = old.rename(1, "Example").unwrap();
    assert_eq!(
        serde_json::to_value(&renamed).unwrap()["future"]["__proto__"],
        true
    );
    assert!(
        serde_json::to_value(renamed.without_unknown_fields())
            .unwrap()
            .get("future")
            .is_none()
    );
    assert_eq!(renamed.version, 1);
}
