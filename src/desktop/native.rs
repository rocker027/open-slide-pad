use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use sliderust::panel::Frame;
use tao::{platform::macos::WindowExtMacOS, window::Window};

const WINDOW_RADIUS: f64 = 12.0;

pub fn mouse() -> (f64, f64) {
    let point = NSEvent::mouseLocation();
    (point.x, point.y)
}
pub fn left_mouse_down() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}
pub fn window_frame(host: &Window) -> Frame {
    frame(window(host).frame())
}
pub fn is_live_resize(host: &Window) -> bool {
    window(host).inLiveResize()
}
fn frame(rect: NSRect) -> Frame {
    Frame {
        left: rect.origin.x,
        bottom: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}
pub fn screens() -> Vec<(Frame, Frame)> {
    let mtm = MainThreadMarker::new().expect("AppKit 必須在主執行緒");
    NSScreen::screens(mtm)
        .iter()
        .map(|screen| (frame(screen.frame()), frame(screen.visibleFrame())))
        .collect()
}
fn window(window: &Window) -> &NSWindow {
    // Tao 擁有此 NSWindow；借用期間 Window 尚在且所有操作都在主執行緒。
    unsafe { &*window.ns_window().cast::<NSWindow>() }
}
pub fn set_frame(host: &Window, frame: Frame) {
    window(host).setFrame_display(
        NSRect::new(
            NSPoint::new(frame.left, frame.bottom),
            NSSize::new(frame.width, frame.height),
        ),
        true,
    );
}
pub fn animate_frame(host: &Window, target: Frame, offset: f64, opacity: f64) {
    window(host).setFrameOrigin(NSPoint::new(target.left + offset, target.bottom));
    window(host).setAlphaValue(opacity);
}
/// 本機 Safari 的版本（例如 "18.6"）；讀不到就交給呼叫端決定替代值。
pub fn safari_version() -> Option<String> {
    use objc2_foundation::{NSBundle, NSString};
    let safari = NSBundle::bundleWithPath(&NSString::from_str("/Applications/Safari.app"))?;
    let version =
        safari.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))?;
    Some(version.downcast::<NSString>().ok()?.to_string())
}
/// 系統設定「輔助使用 → 顯示器 → 減少動態效果」。
pub fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
pub fn round_corners(host: &Window) {
    let Some(content) = window(host).contentView() else {
        return;
    };
    content.setWantsLayer(true);
    if let Some(layer) = content.layer() {
        // SAFETY: CALayer 的 cornerRadius 是 CGFloat 屬性，在主執行緒設定。
        let _: () = unsafe { objc2::msg_send![&layer, setCornerRadius: WINDOW_RADIUS] };
        layer.setCornerCurve(objc2_foundation::ns_string!("continuous"));
        layer.setMasksToBounds(true);
    }
}
pub fn is_active() -> bool {
    MainThreadMarker::new()
        .is_some_and(|mtm| objc2_app_kit::NSApplication::sharedApplication(mtm).isActive())
}
pub fn has_other_key_window(host: &Window) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let application = objc2_app_kit::NSApplication::sharedApplication(mtm);
    application.modalWindow().is_some()
        || application
            .keyWindow()
            .is_some_and(|key| !std::ptr::eq(&*key, window(host)))
}
pub fn has_focus(view: &wry::WebView) -> bool {
    use wry::WebViewExtMacOS;
    view.ns_window().firstResponder().is_some_and(|responder| {
        responder
            .downcast_ref::<objc2_app_kit::NSView>()
            .is_some_and(|focused| focused.isDescendantOf(&view.webview()))
    })
}
pub fn return_focus(host: &Window) -> bool {
    use objc2::{msg_send, sel};
    use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSWorkspace};
    use objc2_foundation::NSObjectProtocol;
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let current = NSApplication::sharedApplication(mtm);
    if !current.isActive() || has_other_key_window(host) {
        return false;
    }
    let Some(owner) = NSWorkspace::sharedWorkspace().menuBarOwningApplication() else {
        return false;
    };
    if owner.processIdentifier() == std::process::id() as i32 {
        return false;
    }
    if current.respondsToSelector(sel!(yieldActivationToApplication:)) {
        // SAFETY: 已確認此系統版本實作該方法，參數為仍存活的 NSRunningApplication。
        let _: () = unsafe { msg_send![&current, yieldActivationToApplication: &*owner] };
    }
    owner.activateWithOptions(NSApplicationActivationOptions::empty())
}

pub struct MotionWatch(objc2::rc::Retained<objc2::runtime::AnyObject>);

impl MotionWatch {
    pub fn start(proxy: tao::event_loop::EventLoopProxy<super::Event>) -> Option<Self> {
        use objc2_app_kit::NSEventMask;
        let motion = NSEventMask::MouseMoved
            | NSEventMask::LeftMouseDragged
            | NSEventMask::RightMouseDragged
            | NSEventMask::OtherMouseDragged;
        let notify = block2::RcBlock::new(move |_: std::ptr::NonNull<NSEvent>| {
            let _ = proxy.send_event(super::Event::PointerMoved);
        });
        NSEvent::addGlobalMonitorForEventsMatchingMask_handler(motion, &notify).map(Self)
    }
}

impl Drop for MotionWatch {
    fn drop(&mut self) {
        // SAFETY: 監聽器由 addGlobalMonitorForEvents 取得，且只移除一次。
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

pub fn opacity(host: &Window, opacity: f64) {
    window(host).setAlphaValue(opacity);
}

/// 啟動期的對話框出現在事件迴圈開始之前，這時 tao 還沒套用啟用政策，App 也尚未啟用。
/// 對話框會開在一般視窗層級、可能被其他 App 的視窗蓋住，看起來像啟動卡住；
/// 先設定政策並帶到前景，對話框才會以 modal 層級顯示在最上層。
fn bring_to_front(application: &objc2_app_kit::NSApplication) {
    application.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
    // macOS 14 的 activate() 在最低支援的 macOS 13 上不存在。
    #[allow(deprecated)]
    application.activateIgnoringOtherApps(true);
}

/// 設定無法載入時，詢問是否備份原檔並以預設值啟動；回傳 true 代表使用者選擇重設。
/// 第一個按鈕（Return 預設）是結束，避免誤按就丟掉網站清單。
pub fn confirm_reset(message: &str) -> bool {
    use objc2_app_kit::{NSAlert, NSAlertSecondButtonReturn, NSApplication};
    use objc2_foundation::NSString;
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    bring_to_front(&NSApplication::sharedApplication(mtm));
    let alert = NSAlert::new(mtm);
    // 偏好尚未載入，與啟動錯誤一樣使用產品預設語言。
    let language = sliderust::i18n::Language::default();
    alert.setMessageText(&NSString::from_str(
        &language.text("Open Slide Pad 無法載入設定"),
    ));
    alert.setInformativeText(&NSString::from_str(&format!(
        "{}\n\n{}",
        language.text(message),
        language.text(
            "可以先結束再自行修復。也可以把目前的設定檔改名備份，然後以預設設定啟動。網站登入資料不受影響。"
        )
    )));
    alert.addButtonWithTitle(&NSString::from_str(&language.text("結束")));
    alert.addButtonWithTitle(&NSString::from_str(&language.text("備份並重設")));
    alert.runModal() == NSAlertSecondButtonReturn
}

pub fn alert(message: &str) {
    use objc2_app_kit::{NSAlert, NSApplication};
    use objc2_foundation::NSString;
    if let Some(mtm) = MainThreadMarker::new() {
        bring_to_front(&NSApplication::sharedApplication(mtm));
        let alert = NSAlert::new(mtm);
        // 尚未成功載入偏好時，啟動錯誤使用產品預設語言。
        let language = sliderust::i18n::Language::default();
        alert.setMessageText(&NSString::from_str(
            &language.text("Open Slide Pad 無法啟動"),
        ));
        alert.setInformativeText(&NSString::from_str(&language.text(message)));
        alert.addButtonWithTitle(&NSString::from_str(&language.text("好")));
        alert.runModal();
    }
}

pub fn copy_link(address: &str) -> anyhow::Result<()> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: AppKit 提供的文字類型常數在所有支援的 macOS 上均存在。
    let written = board.setString_forType(&NSString::from_str(address), unsafe {
        NSPasteboardTypeString
    });
    anyhow::ensure!(written, "無法複製連結");
    Ok(())
}

pub fn confirm_start(language: sliderust::i18n::Language, address: &str) -> bool {
    use objc2_app_kit::{NSAlert, NSAlertSecondButtonReturn};
    use objc2_foundation::NSString;
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        &language.text("要將目前連結設為起始網址嗎？"),
    ));
    alert.setInformativeText(&NSString::from_str(address));
    for title in ["取消", "設為起始頁"] {
        alert.addButtonWithTitle(&NSString::from_str(&language.text(title)));
    }
    alert.runModal() == NSAlertSecondButtonReturn
}

pub enum QuitChoice {
    Cancel,
    Keep,
    Discard,
}

pub fn confirm_quit(language: sliderust::i18n::Language, urls: Option<&[String]>) -> QuitChoice {
    use objc2_app_kit::{
        NSAlert, NSAlertSecondButtonReturn, NSAlertThirdButtonReturn, NSApplication,
    };
    use objc2_foundation::NSString;
    let Some(mtm) = MainThreadMarker::new() else {
        return QuitChoice::Cancel;
    };
    bring_to_front(&NSApplication::sharedApplication(mtm));
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        &language.text("結束會關閉所有臨時分頁"),
    ));
    let mut detail = language.text("未送出的內容不會保留。");
    if let Some(urls) = urls {
        detail.push_str(&format!("\n\n{}", urls.join("\n")));
    } else {
        detail.push_str(&language.text("請先確認分頁已載入，且常用網站還有空間。"));
    }
    alert.setInformativeText(&NSString::from_str(&detail));
    for title in ["取消", "直接結束"] {
        alert.addButtonWithTitle(&NSString::from_str(&language.text(title)));
    }
    if urls.is_some() {
        alert.addButtonWithTitle(&NSString::from_str(&language.text("保留全部連結並結束")));
    }
    let choice = alert.runModal();
    if choice == NSAlertSecondButtonReturn {
        QuitChoice::Discard
    } else if urls.is_some() && choice == NSAlertThirdButtonReturn {
        QuitChoice::Keep
    } else {
        QuitChoice::Cancel
    }
}
