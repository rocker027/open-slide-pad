//! 只讀取 macOS「服務」傳入的剪貼簿。不監視一般剪貼簿，也不把選字送回設定。
use super::{App, Event};
use anyhow::{Context, Result, ensure};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{NSApplication, NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, ns_string};
use sliderust::lookup::{LookupService, MAX_SELECTION_BYTES, PendingLookup, Preview};
use tao::event_loop::EventLoopProxy;

define_class!(
    // SAFETY: NSObject 沒有額外的子類限制，僅在主執行緒由 AppKit 呼叫。
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    #[ivars=EventLoopProxy<Event>]
    pub(super) struct SelectionProvider;

    // SAFETY: NSObjectProtocol 沒有額外要求。
    unsafe impl NSObjectProtocol for SelectionProvider {}

    impl SelectionProvider {
        // SAFETY: 遵循 AppKit 的 Services 方法簽名，未寫入呼叫端的 error 指標。
        #[unsafe(method(lookupSelection:userData:error:))]
        fn lookup(&self, board: &NSPasteboard, _user_data: Option<&NSString>, _error:*mut *mut NSString) {
            // SAFETY: AppKit 的純文字型別常數在整個程序中有效。
            let selected = board.stringForType(unsafe{NSPasteboardTypeString})
                .or_else(|| board.stringForType(ns_string!("NSStringPboardType")))
                .filter(|value|value.length()<=MAX_SELECTION_BYTES && value.len()<=MAX_SELECTION_BYTES)
                .map(|value|value.to_string());
            let _ = self.ivars().send_event(Event::Selection(selected));
        }
    }
);

impl SelectionProvider {
    pub(super) fn register(proxy: EventLoopProxy<Event>) -> Retained<Self> {
        let provider = Self::new(proxy);
        // SAFETY: provider 實作 Info.plist 中的 lookupSelection:userData:error:。
        unsafe {
            NSApplication::sharedApplication(provider.mtm()).setServicesProvider(Some(&provider))
        };
        provider
    }

    pub(super) fn new(proxy: EventLoopProxy<Event>) -> Retained<Self> {
        let mtm = MainThreadMarker::new().expect("AppKit 必須在主執行緒");
        let this = Self::alloc(mtm).set_ivars(proxy);
        // SAFETY: 已配置本類別，呼叫 NSObject 的指定初始化方法。App 保留 provider。
        unsafe { msg_send![super(this), init] }
    }
}

#[derive(Default)]
pub(super) struct Lookups {
    pending: PendingLookup,
    // 冷啟動時控制頁可能尚未接收 ready，僅保留最新一次。
    waiting: Option<Result<Preview>>,
}

impl Lookups {
    pub fn clear(&mut self) {
        self.waiting = None;
        self.pending.clear();
    }
}

impl App {
    pub(super) fn receive_selection(&mut self, selection: Option<String>) -> Result<()> {
        self.lookups.clear();
        let result = selection
            .context("選字需為單行文字，最多 1800 位元組，不可含控制字元")
            .and_then(|text| {
                self.lookups
                    .pending
                    .begin(text, &self.settings.lookup_services)
            });
        self.lookups.waiting = Some(result);
        self.show_pending_selection()
    }

    pub(super) fn show_pending_selection(&mut self) -> Result<()> {
        if !self.chrome_ready {
            return Ok(());
        }
        if let Some(preview) = self.lookups.waiting.take() {
            self.render()?;
            match preview {
                Ok(preview) => {
                    let encoded = serde_json::to_string(&preview)?;
                    self.focus_chrome(&format!("window.previewLookup({encoded})"), true)?;
                }
                Err(_) => self.focus_chrome("window.invalidLookup()", true)?,
            }
        }
        Ok(())
    }

    pub(super) fn choose_service(&mut self, token: u32, service: usize) -> Result<()> {
        ensure!(self.overlay && self.visible, "預覽已失效，請重新選取文字");
        let preview = self.lookups.pending.choose(token, service)?;
        let encoded = serde_json::to_string(&preview)?;
        self.chrome
            .evaluate_script(&format!("window.previewLookup({encoded},{token})"))?;
        Ok(())
    }

    pub(super) fn submit_lookup(&mut self, token: u32, service: usize) -> Result<()> {
        ensure!(self.overlay && self.visible, "預覽已失效，請重新選取文字");
        let destination = self.lookups.pending.confirm(token, service)?;
        self.open_temporary(&destination)
    }

    pub(super) fn cancel_lookup(&mut self, token: u32) {
        self.lookups.pending.cancel(token);
    }

    pub(super) fn edit_service(&mut self, service: LookupService, add: bool) -> Result<()> {
        service.validate()?;
        let mut next = self.settings.clone();
        if add {
            next.lookup_services.push(service);
        } else {
            let index = next
                .lookup_services
                .iter()
                .position(|s| *s == service)
                .context("找不到查詢服務")?;
            next.lookup_services.remove(index);
        }
        self.commit(next)?;
        self.lookups.clear();
        self.chrome
            .evaluate_script("window.showSettings('general')")?;
        Ok(())
    }
}
