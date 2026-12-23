use super::Event;
use anyhow::Result;
use objc2::rc::Retained;
use objc2_web_kit::WKBackForwardListItem;
use sliderust::model::{navigation_allowed, web_url};
use std::{cell::Cell, rc::Rc};
use tao::{event_loop::EventLoopProxy, window::Window};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder, WebViewBuilderExtDarwin,
    dpi::{LogicalPosition, LogicalSize},
};

// 控制面板的版面數字；ui/style.css 的 :root 自訂屬性必須是同一組，由 chrome.rs 的測試綁定。
pub const RAIL_WIDTH: f64 = 56.0;
pub const TOOLBAR_HEIGHT: f64 = 42.0;
pub const STATUS_HEIGHT: f64 = 22.0;
/// 網頁左右各留一段，讓無框視窗邊緣的拖曳調整區不被原生網頁視圖蓋住。
pub const PAGE_GUTTER: f64 = 8.0;
/// 控制面板在網頁四周佔掉的寬與高。
pub const CHROME_WIDTH: f64 = RAIL_WIDTH + PAGE_GUTTER * 2.0;
pub const CHROME_HEIGHT: f64 = TOOLBAR_HEIGHT + STATUS_HEIGHT;

/// WebKit 回呼與主事件迴圈之間可能還有下一次導覽。事件送出時就固定來源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub(super) view_id: u64,
    pub(super) request: u64,
}

#[derive(Clone, Copy)]
struct NavigationState {
    source: Source,
    committed: bool,
}

#[derive(Clone)]
pub(super) struct Navigation(Rc<Cell<NavigationState>>);

impl Navigation {
    pub(super) fn new(view_id: u64) -> Self {
        Self(Rc::new(Cell::new(NavigationState {
            source: Source {
                view_id,
                request: 0,
            },
            committed: false,
        })))
    }

    pub(super) fn source(&self) -> Source {
        self.0.get().source
    }

    // 要求新頁面後，舊文件仍可執行腳本。新文件開始顯示前，兩者的事件都不採用。
    pub(super) fn advance(&self) {
        let mut state = self.0.get();
        state.source.request = state.source.request.wrapping_add(1);
        state.committed = false;
        self.0.set(state);
    }

    pub(super) fn document(&self) -> Option<Source> {
        let state = self.0.get();
        state.committed.then_some(state.source)
    }

    pub(super) fn resume_document(&self) {
        self.0.set(NavigationState {
            source: self.source(),
            committed: true,
        });
    }

    fn commit(&self, address: &str) {
        // 網頁本身發起的導覽也會更換文件，先讓前一份文件排隊中的事件失效。
        if self.document().is_some() {
            self.advance();
        }
        if web_url(address).is_ok() {
            self.resume_document();
        }
    }
}

pub(super) struct Page<'a> {
    pub address: Option<&'a str>,
    pub navigation: Navigation,
}

pub fn bounds(width: f64, height: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(RAIL_WIDTH + PAGE_GUTTER, TOOLBAR_HEIGHT).into(),
        size: LogicalSize::new(
            (width - CHROME_WIDTH).max(1.0),
            (height - CHROME_HEIGHT).max(1.0),
        )
        .into(),
    }
}

pub(super) fn build(
    window: &Window,
    page: Page<'_>,
    proxy: EventLoopProxy<Event>,
    width: f64,
    height: f64,
    ephemeral: bool,
    user_agent: &str,
) -> Result<WebView> {
    let navigation = page.navigation;
    let id = navigation.source().view_id;
    let popup_source = navigation.clone();
    let title_source = navigation.clone();
    let loaded = proxy.clone();
    let popup = proxy.clone();
    let crashed = proxy.clone();
    let mut builder = WebViewBuilder::new()
        .with_bounds(bounds(width, height))
        .with_incognito(ephemeral)
        .with_user_agent(user_agent)
        .with_devtools(false)
        .with_accept_first_mouse(true)
        // 遠端 WebView 不註冊 IPC，也不注入具權限的腳本。
        .with_navigation_handler(|address| navigation_allowed(&address))
        .with_new_window_req_handler(move |address, _| {
            if let Some(source) = popup_source.document()
                && web_url(&address).is_ok()
            {
                let _ = popup.send_event(Event::Popup(source, address));
            }
            NewWindowResponse::Deny
        })
        .with_on_web_content_process_terminate_handler(move || {
            let _ = crashed.send_event(Event::Crashed(id));
        })
        .with_document_title_changed_handler(move |title| {
            if let Some(source) = title_source.document() {
                let _ = proxy.send_event(Event::Title(source, title.chars().take(100).collect()));
            }
        })
        .with_on_page_load_handler(move |event, address| {
            // Wry 在 macOS 的 Started 對應 WKNavigationDelegate.didCommitNavigation。
            let finished = matches!(event, PageLoadEvent::Finished);
            if !finished {
                navigation.commit(&address);
            }
            if let Some(source) = navigation.document() {
                let _ = loaded.send_event(Event::Load(source, finished, address));
            }
        });
    if let Some(address) = page.address {
        builder = builder.with_url(address);
    }
    Ok(builder.build_as_child(window)?)
}

/// 歷史中離目前最近的一個 http(s) 頁面。
/// 被 WebKit 封鎖的網址每次失敗都會留下一筆 about:blank，所以「回到原本的頁面」不能只退一步。
fn previous_page(view: &WebView) -> Option<Retained<WKBackForwardListItem>> {
    use wry::WebViewExtMacOS;
    // 已在主執行緒，Wry 保持 WKWebView 的所有權。
    let visited = unsafe { view.webview().backForwardList().backList() }.to_vec();
    visited.into_iter().rev().find(|item| {
        unsafe { item.URL() }
            .absoluteString()
            .is_some_and(|address| web_url(&address.to_string()).is_ok())
    })
}

pub fn has_previous_page(view: &WebView) -> bool {
    previous_page(view).is_some()
}

/// 跳回最近的一個 http(s) 頁面；沒有就不動並回傳 false。
pub fn go_to_previous_page(view: &WebView) -> bool {
    use wry::WebViewExtMacOS;
    let Some(page) = previous_page(view) else {
        return false;
    };
    unsafe { view.webview().goToBackForwardListItem(&page) };
    true
}

/// 首次導覽尚未開始時原生 URL 可能為空，不能使用內部 unwrap 的便利方法。
pub fn current_url(view: &WebView) -> Option<String> {
    use wry::WebViewExtMacOS;
    unsafe { view.webview().URL() }
        .and_then(|url| url.absoluteString())
        .map(|address| address.to_string())
}

#[cfg(test)]
mod tests {
    use super::Navigation;

    #[test]
    fn only_the_committed_document_can_send_titles_popups_and_finishes() {
        let navigation = Navigation::new(4);
        let callback = navigation.clone();
        assert_eq!(callback.document(), None);
        navigation.commit("https://example.com/");
        let queued = callback.document().unwrap();
        navigation.advance();
        assert_ne!(navigation.source(), queued);
        assert_eq!(callback.document(), None);
        navigation.commit("about:blank");
        assert_eq!(callback.document(), None);
        navigation.commit("https://example.com/");
        assert_eq!(callback.document(), Some(navigation.source()));
        assert_ne!(callback.document(), Some(queued));
        let previous = callback.document();
        navigation.commit("https://example.com/next");
        assert_ne!(callback.document(), previous);
    }

    #[test]
    fn resuming_the_same_document_does_not_revive_queued_events() {
        let navigation = Navigation::new(4);
        navigation.commit("https://example.com/");
        let queued = navigation.document().unwrap();
        navigation.advance();
        navigation.resume_document();
        assert_eq!(navigation.document(), Some(navigation.source()));
        assert_ne!(navigation.source(), queued);
    }
}
