use super::Event;
use anyhow::Result;
use serde::Deserialize;
use tao::{event_loop::EventLoopProxy, window::Window};
use wry::{NewWindowResponse, WebView, WebViewBuilder};

// 空參數也使用空結構。Serde 的 unit variant 會忽略多餘欄位。
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Ready {},
    BeginResize {},
    FullHeight {},
    SetLanguage {
        language: sliderust::i18n::Language,
    },
    SetShortcut {
        shortcut: sliderust::shortcut::Shortcut,
    },
    SetSwitchShortcut {
        shortcut: sliderust::shortcut::Shortcut,
    },
    ClearSwitchShortcut {},
    SetLogin {
        enabled: bool,
    },
    OpenLoginSettings {},
    AddService {
        service: sliderust::lookup::LookupService,
    },
    RemoveService {
        service: sliderust::lookup::LookupService,
    },
    ChooseService {
        token: u32,
        service: usize,
    },
    Lookup {
        token: u32,
        service: usize,
    },
    CancelLookup {
        token: u32,
    },
    Switcher {},
    Previous {},
    SetSleep {
        minutes: u16,
    },
    SetSleepWhenHidden {
        enabled: bool,
    },
    Add {
        address: String,
    },
    Select {
        id: u64,
    },
    Remove {
        id: u64,
    },
    TabAction {
        id: u64,
        operation: super::tabs::TabAction,
    },
    PadMenu {
        id: u64,
    },
    SaveSite {
        id: u64,
        title: String,
        preferences: sliderust::preferences::SitePreferences,
    },
    Zoom {
        operation: super::site::Zoom,
    },
    Move {
        id: u64,
        position: usize,
    },
    UndoRemove {},
    ShowImport {},
    ImportPage {
        batch: u32,
        offset: usize,
    },
    CancelImport {
        batch: u32,
    },
    Import {
        batch: u32,
        indices: Vec<usize>,
    },
    FocusAddress {},
    NewPad {},
    ShowSettings {},
    SelectIndex {
        index: usize,
    },
    Navigate {
        address: String,
    },
    Back {},
    Forward {},
    Reload {},
    Stop {},
    DismissFailure {},
    Home {},
    Hide {},
    Pin {},
    Overlay {
        open: bool,
    },
    Side {},
    Width {
        width: f64,
    },
    HotEdge {},
    PinOnce {},
    PauseEdge {},
    Presentation {},
    External {},
    Quit {},
}

fn decode_command(request: &wry::http::Request<String>) -> Option<Command> {
    if *request.uri() != "about:blank" || request.body().len() > 16 * 1024 {
        return None;
    }
    serde_json::from_str(request.body()).ok()
}

pub fn build(window: &Window, proxy: EventLoopProxy<Event>, ephemeral: bool) -> Result<WebView> {
    Ok(WebViewBuilder::new()
        .with_html(document())
        .with_incognito(ephemeral)
        .with_devtools(false)
        .with_accept_first_mouse(true)
        .with_navigation_handler(|url| url == "about:blank")
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            if let Some(command) = decode_command(&request) {
                let _ = proxy.send_event(Event::Command(command));
            }
        })
        .build_as_child(window)?)
}

pub fn toast(view: &WebView, message: &str, brief: bool) {
    if let Ok(encoded) = serde_json::to_string(message)
        && let Err(error) = view.evaluate_script(&format!("window.showToast({encoded},{brief})"))
    {
        eprintln!("提示訊息無法顯示：{error}");
    }
}

fn document() -> String {
    include_str!("../../ui/index.html")
        .replace("/* SLIDERUST_STYLE */", include_str!("../../ui/style.css"))
        .replace(
            "// SLIDERUST_I18N",
            &include_str!("../../ui/i18n.js")
                .replace("/* SLIDERUST_ENGLISH */", sliderust::i18n::ENGLISH_CATALOG),
        )
        .replace("// SLIDERUST_TABS", include_str!("../../ui/tabs.js"))
        .replace(
            "// SLIDERUST_SETTINGS",
            include_str!("../../ui/settings.js"),
        )
        .replace(
            "// SLIDERUST_SWITCHER",
            include_str!("../../ui/switcher.js"),
        )
        .replace("// SLIDERUST_LOOKUP", include_str!("../../ui/lookup.js"))
        .replace("// SLIDERUST_RAIL", include_str!("../../ui/rail.js"))
        .replace("// SLIDERUST_PAGE", include_str!("../../ui/page.js"))
        .replace("// SLIDERUST_SCRIPT", include_str!("../../ui/app.js"))
        .replace("/* SLIDERUST_VERSION */", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::super::browser::{RAIL_WIDTH, STATUS_HEIGHT, TOOLBAR_HEIGHT};

    #[test]
    fn only_local_size_bounded_commands_are_dispatched() {
        let request = |uri: &str, body: &str| {
            let msg = wry::http::Request::builder()
                .uri(uri)
                .body(body.to_string())
                .unwrap();
            super::decode_command(&msg)
        };
        let command = r#"{"action":"quit"}"#;
        assert!(request("about:blank", command).is_some());
        for uri in ["https://example.org/", "about:srcdoc", "/"] {
            assert!(request(uri, command).is_none());
        }
        let huge = format!("{command}{}", " ".repeat(16 * 1024));
        assert!(request("about:blank", &huge).is_none());
        assert!(request("about:blank", r#"{"action":"quit","action":"quit"}"#).is_none());
    }

    #[test]
    fn import_requires_an_explicit_batch_and_rejects_untrusted_fields() {
        use serde_json::{from_value, json};
        for payload in [
            json!({"action":"quit", "extra":true}),
            json!({"action":"clear_switch_shortcut", "shortcut":null}),
            json!({"action":"set_login", "enabled":"yes"}),
            json!({"action":"open_login_settings", "url":"https://bad.test/"}),
            json!({"action":"save_site", "id":1, "title":"a","preferences":{"path":"/tmp"}}),
            json!({"action":"choose_service", "token":3, "service":0, "text":"foo"}),
            json!({"action":"import", "indices":[0]}),
            json!({"action":"import", "batch":"1", "indices":[0]}),
            json!({"action":"import", "batch":1,"indices":[0],"address":"https://untrusted.test"}),
            json!({"action":"tab_action", "id":1, "operation":"keep", "address":"file:///tmp"}),
            json!({"action":"lookup", "token":1, "service":0, "url":"javascript:void(0)"}),
        ] {
            assert!(
                from_value::<super::Command>(payload.clone()).is_err(),
                "{payload}"
            );
        }
        assert!(
            from_value::<super::Command>(json!({
                "action":"import", "batch":1, "indices":[0]
            }))
            .is_ok()
        );
    }

    #[test]
    fn sleep_when_hidden_command_accepts_only_an_explicit_boolean() {
        for enabled in [false, true] {
            let command = serde_json::from_value::<super::Command>(serde_json::json!({
                "action": "set_sleep_when_hidden",
                "enabled": enabled,
            }))
            .unwrap();
            assert!(
                matches!(command, super::Command::SetSleepWhenHidden { enabled: actual } if actual == enabled)
            );
        }
        for invalid in [
            serde_json::json!({"action": "set_sleep_when_hidden"}),
            serde_json::json!({"action": "set_sleep_when_hidden", "enabled": null}),
            serde_json::json!({"action": "set_sleep_when_hidden", "enabled": "true"}),
            serde_json::json!({"action": "set_sleep_when_hidden", "enabled": 1}),
            serde_json::json!({"action": "set_sleep_when_hidden", "enabled": []}),
            serde_json::json!({"action": "set_sleep_when_hidden", "enabled": {}}),
            serde_json::json!({"action": "set_sleep_when_hidden", "enabled": true, "extra": 1}),
        ] {
            assert!(
                serde_json::from_value::<super::Command>(invalid.clone()).is_err(),
                "不完整或含額外欄位的命令應被拒絕：{invalid}"
            );
        }
    }

    /// 原生網頁視圖的位置由 Rust 常數決定，控制面板由 CSS 決定；兩邊不一致時網頁會蓋住工具列或留下空隙。
    #[test]
    fn stylesheet_layout_matches_the_native_page_bounds() {
        let stylesheet = include_str!("../../ui/style.css");
        for (property, expected) in [
            ("--rail-width", RAIL_WIDTH),
            ("--toolbar-height", TOOLBAR_HEIGHT),
            ("--status-height", STATUS_HEIGHT),
        ] {
            let declarations: Vec<_> = stylesheet
                .match_indices(&format!("{property}: "))
                .map(|(start, matched)| &stylesheet[start + matched.len()..])
                .filter_map(|rest| rest.split_once(';'))
                .map(|(value, _)| value)
                .collect();
            assert_eq!(declarations, [format!("{expected}px")], "{property}");
        }
    }

    #[test]
    fn document_replaces_every_placeholder_and_embeds_the_package_version() {
        let document = super::document();
        assert!(!document.contains("SLIDERUST_"), "尚有未替換的占位符");
        assert!(document.contains(concat!(
            "const APP_VERSION = '",
            env!("CARGO_PKG_VERSION"),
            "';"
        )));
    }
}
