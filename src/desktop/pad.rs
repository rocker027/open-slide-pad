//! 一個已建立原生網頁視圖的網站分頁，以及它的載入狀態。
use super::browser;
use anyhow::Result;
use sliderust::load::{LoadFailure, LoadWatch};
use sliderust::model::web_url;
use sliderust::sleep::SleepTimer;
use tao::dpi::LogicalSize;
use wry::{WebView, WebViewExtMacOS};

/// 進度條至少前進這麼多才重畫，避免每次輪詢都送一次畫面更新。
const PROGRESS_STEP: f64 = 0.02;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum NavigationUpdate {
    None,
    Chrome,
    Visibility,
}

impl NavigationUpdate {
    fn for_change(was_failed: bool, failed: bool, changed: bool) -> Self {
        if was_failed != failed {
            Self::Visibility
        } else if changed {
            Self::Chrome
        } else {
            Self::None
        }
    }
}

pub(super) struct BrowserPad {
    pub(super) view: WebView,
    pub(super) navigation: browser::Navigation,
    pub(super) sleep: SleepTimer,
    pub(super) title: String,
    pub(super) address: String,
    /// App 要求載入、尚未顯示的網址；失敗時「重試」與網址列都用它，不用 WebKit 退回的舊網址。
    pub(super) pending: Option<String>,
    pub(super) load: LoadWatch,
    pub(super) progress: f64,
    pub(super) history: (bool, bool),
    pub(super) painted: bool,
    pub(super) size: LogicalSize<f64>,
}

impl BrowserPad {
    pub(super) fn presentable(&self) -> bool {
        self.painted && self.load.failure().is_none()
    }

    pub(super) fn paint(&mut self, address: &str) -> bool {
        let first = !self.painted && web_url(address).is_ok();
        self.painted |= first;
        first
    }

    pub(super) fn fit(&mut self, size: LogicalSize<f64>) -> Result<()> {
        if self.size != size {
            self.view
                .set_bounds(browser::bounds(size.width, size.height))?;
            self.size = size;
        }
        Ok(())
    }

    pub(super) fn view_id(&self) -> u64 {
        self.navigation.source().view_id
    }

    pub(super) fn loading(&self) -> bool {
        // SAFETY: 主執行緒在 Wry 擁有的 WebView 生命週期內讀取狀態。
        self.load.is_loading() || unsafe { self.view.webview().isLoading() }
    }

    pub(super) fn visit(&mut self, address: String) -> Result<()> {
        web_url(&address)?;
        self.view.load_url(&address)?;
        self.navigation.advance();
        self.pending = Some(address);
        self.load.request();
        Ok(())
    }

    // 同一個 view 也會連續導覽。排隊的 A 完成事件不可結束已開始的 B。
    pub(super) fn accepts_load(&self, address: &str, finished: bool) -> bool {
        let current = browser::current_url(&self.view);
        // SAFETY: 主執行緒在 Wry 擁有的 WebView 生命週期內讀取狀態。
        let loading = unsafe { self.view.webview().isLoading() };
        accepts_load(
            address,
            current.as_deref(),
            finished,
            loading,
            self.pending.as_deref(),
        )
    }

    /// 進度、網址與歷史只影響控制面板。只有進出失敗頁才要切換原生頁面的可見性。
    pub(super) fn refresh_navigation(&mut self) -> NavigationUpdate {
        let was_hidden = !self.presentable();
        // 首次載入失敗時原生 URL 可能為空，仍須處理載入狀態。
        let load_changed = self.refresh_load();
        let history_changed = self.refresh_history();
        self.settle_paint();
        NavigationUpdate::for_change(
            was_hidden,
            !self.presentable(),
            load_changed || history_changed,
        )
    }

    fn settle_paint(&mut self) {
        if !self.painted
            && !self.loading()
            && let Some(address) = browser::current_url(&self.view)
        {
            self.paint(&address);
        }
    }

    // pushState／replaceState 不會觸發載入 callback，直接讀原生導覽狀態。
    fn refresh_history(&mut self) -> bool {
        let Some(address) = browser::current_url(&self.view) else {
            return false;
        };
        let history = unsafe {
            let view = self.view.webview();
            (view.canGoBack(), view.canGoForward())
        };
        // 停止載入或在同份文件的歷史中前後移動時，WebKit 可能不再送出 commit。
        if self.navigation.document().is_none()
            && self.pending.is_none()
            && self.load.failure().is_none()
            && !self.loading()
            && web_url(&address).is_ok()
        {
            self.navigation.resume_document();
        }
        let moved = self.address != address && web_url(&address).is_ok();
        if moved {
            self.address = address;
        }
        let changed = moved || self.history != history;
        self.history = history;
        changed
    }

    fn refresh_load(&mut self) -> bool {
        // 已在主執行緒，Wry 保持 WKWebView 的所有權。
        let view = self.view.webview();
        let changed = self.load.observe(unsafe { view.isLoading() });
        let progress = if self.load.is_loading() {
            unsafe { view.estimatedProgress() }
        } else {
            0.0
        };
        let moved = (progress - self.progress).abs() >= PROGRESS_STEP;
        if changed || moved {
            self.progress = progress;
        }
        changed || moved
    }

    fn has_document(&self) -> bool {
        browser::current_url(&self.view).is_some_and(|url| !url.starts_with("about:"))
    }

    pub(super) fn keeps_page(&self) -> bool {
        // SAFETY: 主執行緒在 Wry 擁有的 WebView 生命週期內讀取狀態。
        let native_loading = unsafe { self.view.webview().isLoading() };
        self.load.failure() == Some(LoadFailure::Unreachable)
            && self.painted
            && self.has_document()
            && !native_loading
    }

    pub(super) fn can_dismiss(&self) -> bool {
        self.keeps_page()
            || (self.load.failure() == Some(LoadFailure::Unreachable)
                && browser::current_url(&self.view).is_some_and(|url| url.starts_with("about:"))
                && browser::has_previous_page(&self.view))
    }

    pub(super) fn dismiss_failure(&mut self) {
        if self.keeps_page() {
            self.show_kept_page();
        } else if self.can_dismiss() && browser::go_to_previous_page(&self.view) {
            self.navigation.advance();
            self.pending = None;
        }
    }

    fn show_kept_page(&mut self) {
        self.load.dismissed();
        self.pending = None;
        self.refresh_history();
        // SAFETY: 主執行緒在 Wry 擁有的 WebView 生命週期內讀取狀態。
        if let Some(title) = unsafe { self.view.webview().title() } {
            self.title = title.to_string();
        }
    }

    /// 重新載入；失敗畫面上則重試當初要求的網址（失敗的載入沒有可 reload 的頁面）。
    pub(super) fn reload(&mut self) -> Result<()> {
        if self.load.failure().is_none() && self.has_document() {
            if unsafe { self.view.webview().reload() }.is_some() {
                self.navigation.advance();
            }
            return Ok(());
        }
        let target = self.pending.clone().unwrap_or_else(|| self.address.clone());
        self.visit(target)
    }
}

fn accepts_load(
    address: &str,
    current: Option<&str>,
    finished: bool,
    loading: bool,
    pending: Option<&str>,
) -> bool {
    if current != Some(address) {
        return false;
    }
    if finished && loading {
        return false;
    }
    // 重導向的目標網址可能不同，等 WebKit 確認載入完成再接受。
    finished || pending.is_none_or(|requested| requested == address)
}

#[cfg(test)]
mod tests {
    use super::{LoadWatch, NavigationUpdate, accepts_load};

    #[test]
    fn stale_load_cannot_complete_a_later_request() {
        let a = "https://old.test/";
        let b = "https://new.test/";
        assert!(!accepts_load(a, Some(b), true, false, Some(b)));
        assert!(!accepts_load(a, Some(a), true, true, Some(b)));
        assert!(!accepts_load(a, Some(a), false, true, Some(b)));
        assert!(accepts_load(b, Some(b), false, true, Some(b)));
        assert!(accepts_load(a, Some(a), true, false, Some(b))); // redirect
    }

    #[test]
    fn progress_and_history_leave_views_alone_but_failure_and_recovery_switch_views() {
        let mut load = LoadWatch::requested();
        let mut observe = |changed| {
            let failed = load.failure().is_some();
            let settled = load.observe(false);
            NavigationUpdate::for_change(failed, load.failure().is_some(), changed || settled)
        };
        assert_eq!(observe(true), NavigationUpdate::Chrome);
        assert_eq!(observe(false), NavigationUpdate::Visibility);
        assert_eq!(observe(false), NavigationUpdate::None);
        let failed = load.failure().is_some();
        load.finished();
        assert_eq!(
            NavigationUpdate::for_change(failed, load.failure().is_some(), true),
            NavigationUpdate::Visibility
        );
    }
}
