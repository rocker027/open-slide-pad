//! 以獨立資料和本機頁面驗證網站設定、切換、休眠與 macOS 選字服務。
use super::{
    App, Event, browser, chrome::Command, native, recovery_smoke::Recovery,
    services::SelectionProvider, sleep_smoke::Fixture, smoke, tabs::TabAction,
};
use anyhow::{Context, Result, ensure};
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSEventModifierFlags, NSPasteboard, NSPasteboardTypeString, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use sliderust::{lookup::LookupService, preferences::SitePreferences, shortcut::Shortcut};
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use tao::event_loop::ControlFlow;
use wry::WebViewExtMacOS;

#[derive(Debug, Clone, Copy)]
enum Stage {
    Start,
    Revisited,
    DelayedResponse,
    OldDocument,
    InspectOldDocument,
    Committed,
    Stopping,
    Stopped,
    History,
    Back,
    Accepted,
    Zoomed,
    Enlarged,
    Reset,
    Other,
    Switcher,
    Filter,
    Waking,
    Previous,
    Temporary,
    Kept,
    Preview,
    Read,
    Changed,
    Cancelled,
    Recovery,
    OtherWindow,
    Bookmarks,
    Icons,
    InspectIcons,
    Finish,
}

pub(super) struct Probe {
    fixture: Fixture,
    recovery: Recovery,
    started: Instant,
    stage: Stage,
    reply: Option<(&'static str, bool)>,
    first_view: u64,
    selected_at: Instant,
    temp_view: u64,
    import_batch: u32,
}

impl Probe {
    pub fn new() -> Result<Self> {
        Ok(Self {
            fixture: Fixture::new()?,
            recovery: Recovery::new()?,
            started: Instant::now(),
            stage: Stage::Start,
            reply: None,
            first_view: 0,
            selected_at: Instant::now(),
            temp_view: 0,
            import_batch: 0,
        })
    }

    pub fn address(&self) -> &str {
        &self.fixture.address
    }
    pub fn receive(&mut self, name: &'static str, passed: bool) {
        self.reply = Some((name, passed));
    }

    fn result(&mut self, expected: &str) -> Result<bool> {
        let Some((name, passed)) = self.reply.take() else {
            return Ok(false);
        };
        ensure!(
            name == expected && passed,
            "介面檢查失敗 {name} 期待 {expected}"
        );
        Ok(true)
    }

    pub fn poll(&mut self, app: &mut App, flow: &mut ControlFlow) -> Result<()> {
        ensure!(
            self.started.elapsed() < Duration::from_secs(40),
            "工作區測試逾時 {:?} {:?} active={:?} overlay={} loading={} visible={} active_app={}",
            self.stage,
            self.recovery,
            app.current_id(),
            app.overlay,
            !loaded(app),
            app.visible,
            native::is_active()
        );
        match self.stage {
            Stage::Start
                if app.chrome_ready
                    && app.page_loaded
                    && loaded(app)
                    && app.animation.is_none() =>
            {
                // 同網址也可能連續載入，舊回呼不可只靠 URL 或 view_id 混過檢查。
                let source = app.pads[&1].navigation.source();
                let title = app.pads[&1].title.clone();
                app.navigate(self.address())?;
                app.handle(Event::Title(source, "stale".into()), flow)?;
                app.handle(Event::Load(source, true, self.address().into()), flow)?;
                app.handle(Event::Popup(source, self.address().into()), flow)?;
                let pad = &app.pads[&1];
                ensure!(
                    pad.title == title
                        && pad.load.is_loading()
                        && pad.pending.as_deref() == Some(self.address())
                        && app.session.temporary.is_empty()
                        && app.current_url(1).is_err(),
                    "同一 WebView 上的舊事件污染新導覽"
                );
                self.stage = Stage::Revisited;
            }
            Stage::Revisited if loaded(app) => {
                app.navigate(&format!("{}held", self.address()))?;
                self.stage = Stage::DelayedResponse;
            }
            Stage::DelayedResponse if self.fixture.waiting.load(Ordering::Acquire) => {
                // B 已送出請求但尚未回應。讓真實的 A 文件在這個空檔發出事件。
                let proxy = app.proxy.clone();
                app.pads[&1].view.evaluate_script_with_callback(
                    r#"(() => {
                        if (location.pathname !== '/') return false;
                        document.title = 'Former document';
                        window.open('/former-popup', '_blank');
                        return document.title === 'Former document';
                    })()"#,
                    move |result| {
                        let _ = proxy.send_event(Event::SmokeResult("former", result == "true"));
                    },
                )?;
                self.stage = Stage::OldDocument;
            }
            Stage::OldDocument if self.reply.is_some() => {
                ensure!(self.result("former")?, "沒有執行舊文件測試");
                self.selected_at = Instant::now();
                self.stage = Stage::InspectOldDocument;
            }
            Stage::InspectOldDocument
                if self.selected_at.elapsed() >= Duration::from_millis(200) =>
            {
                let pad = &app.pads[&1];
                // SAFETY: 測試在主執行緒讀取 Wry 持有的 WKWebView。
                let old_title = unsafe { pad.view.webview().title() };
                ensure!(
                    self.fixture.waiting.load(Ordering::Acquire)
                        && old_title.is_some_and(|t| t.to_string() == "Former document"),
                    "新文件尚未回應前，應可觀察到舊頁面的原生標題"
                );
                let title_leaked = pad.title == "Former document";
                let popup_leaked = !app.session.temporary.is_empty() || app.current_id() != Some(1);
                ensure!(
                    !title_leaked && !popup_leaked,
                    "舊文件事件影響新導覽 title_leaked={title_leaked} popup_leaked={popup_leaked}"
                );
                self.fixture.waiting.store(false, Ordering::Release);
                self.stage = Stage::Committed;
            }
            Stage::Committed if loaded(app) => {
                ensure!(
                    app.current_id() == Some(1)
                        && app.current_url(1)?.ends_with("/held")
                        && app.session.temporary.is_empty()
                        && app.pads[&1].title == "Sleep fixture",
                    "拒絕舊文件後，新頁面未正常完成"
                );
                app.navigate(&format!("{}cancel", self.address()))?;
                self.stage = Stage::Stopping;
            }
            Stage::Stopping if self.fixture.waiting.load(Ordering::Acquire) => {
                app.handle(Event::Command(Command::Stop {}), flow)?;
                self.fixture.waiting.store(false, Ordering::Release);
                self.stage = Stage::Stopped;
            }
            Stage::Stopped
                if app.current_url(1).is_ok_and(|url| url.ends_with("/held"))
                    && app.pads[&1].navigation.document().is_some() =>
            {
                app.pads[&1].view.evaluate_script(
                    "document.title='Stopped'; history.pushState(null, '', '#step')",
                )?;
                self.stage = Stage::History;
            }
            Stage::History
                if app.pads[&1].title == "Stopped"
                    && app.current_url(1).is_ok_and(|url| url.ends_with("#step")) =>
            {
                app.handle(Event::Command(Command::Back {}), flow)?;
                self.stage = Stage::Back;
            }
            Stage::Back
                if app.current_url(1).is_ok_and(|url| url.ends_with("/held"))
                    && app.pads[&1].navigation.document().is_some() =>
            {
                app.pads[&1].view.evaluate_script(
                    "document.title='Current document'; window.open('/current-popup', '_blank')",
                )?;
                self.stage = Stage::Accepted;
            }
            Stage::Accepted if app.session.temporary.len() == 1 && loaded(app) => {
                let id = app.current_id().context("新文件的彈窗未開啟")?;
                ensure!(
                    app.current_url(id)?.ends_with("/current-popup")
                        && app.pads[&1].title == "Current document",
                    "停止導覽或同頁歷史移動後，合法事件未恢復"
                );
                app.handle(Event::Command(Command::Remove { id }), flow)?;
                ensure!(app.current_id() == Some(1), "關閉彈窗後未回到原頁");
                // 在已打包的 App 僅查詢系統狀態，不註冊、不取消或開啟系統設定。
                if objc2_foundation::NSBundle::mainBundle()
                    .bundlePath()
                    .to_string()
                    .ends_with(".app")
                {
                    let state = super::login::system_status();
                    ensure!(
                        state != super::login::Status::Unavailable,
                        "無法讀取系統登入項目"
                    );
                    eprintln!("WORKSPACE bundle_login_status_read=true");
                }
                let toggle = app.settings.toggle_shortcut.clone();
                let switch = Shortcut {
                    control: true,
                    option: true,
                    shift: true,
                    command: true,
                    key: "F17".into(),
                };
                app.set_switch_shortcut(Some(switch.clone()))?;
                ensure!(
                    app.active_shortcut_id() != app.switch_shortcut_id()
                        && app.store.load()?.switch_shortcut == Some(switch.clone()),
                    "全域快捷鍵未保存"
                );
                ensure!(
                    app.set_shortcut(switch).is_err() && app.settings.toggle_shortcut == toggle,
                    "衝突覆蓋原快捷鍵"
                );
                app.set_switch_shortcut(None)?;
                ensure!(
                    app.switch_shortcut_id().is_none()
                        && app.store.load()?.switch_shortcut.is_none(),
                    "停用切換鍵後仍有綁定"
                );
                for command in [
                    Command::PauseEdge {},
                    Command::Presentation {},
                    Command::PinOnce {},
                ] {
                    app.handle(Event::Command(command), flow)?;
                }
                ensure!(
                    !app.activity(Instant::now()).hot_edge
                        && app.focus.pin_once
                        && app.focus.presenting,
                    "專注模式未套用"
                );
                app.hide();
                ensure!(
                    !app.focus.pin_once && app.store.load()?.hot_edge && !app.store.load()?.pinned,
                    "暫時模式影響保存的設定"
                );
                for command in [Command::Presentation {}, Command::PauseEdge {}] {
                    app.handle(Event::Command(command), flow)?;
                }
                app.handle(Event::Toggle, flow)?;
                self.first_view = app.pads[&1].view_id();
                app.pads[&1].view.focus()?;
                smoke::shortcut("-", 0x1b)?;
                self.stage = Stage::Zoomed;
            }
            Stage::Zoomed if app.settings.site(1).zoom == Some(90) => {
                assert_zoom(app, 1, 0.9)?;
                smoke::menu_key(
                    "+",
                    0x18,
                    NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
                )?;
                self.stage = Stage::Enlarged;
            }
            Stage::Enlarged if app.settings.site(1).zoom.is_none() => {
                assert_zoom(app, 1, 1.)?;
                app.zoom(super::site::Zoom::In)?;
                assert_zoom(app, 1, 1.1)?;
                smoke::shortcut("0", 0x1d)?;
                self.stage = Stage::Reset;
            }
            Stage::Reset if app.settings.site(1).zoom.is_none() => {
                assert_zoom(app, 1, 1.)?;
                app.save_site(
                    1,
                    Some("First fixture"),
                    SitePreferences {
                        zoom: Some(85),
                        width: Some(620),
                        sleep: Some(5),
                    },
                )?;
                app.sync_views()?;
                assert_zoom(app, 1, 0.85)?;
                ensure!(
                    app.frame.width == expected_width(app, 620.)
                        && app.store.load()?.site(1) == app.settings.site(1),
                    "個別寬度或縮放未套用"
                );
                app.handle(
                    Event::Command(Command::Add {
                        address: format!("{}other", self.address()),
                    }),
                    flow,
                )?;
                ensure!(
                    !app.pads[&2].painted
                        && app.pads[&2].view.webview().isHidden()
                        && native::has_focus(&app.pads[&2].view),
                    "首次繪製前應隱藏空白頁，並先交出鍵盤焦點"
                );
                self.stage = Stage::Other;
            }
            Stage::Other if loaded(app) => {
                ensure!(
                    app.pads[&2].painted && native::has_focus(&app.pads[&2].view),
                    "首次繪製後未顯示頁面或遺失鍵盤焦點"
                );
                ensure!(
                    app.frame.width == expected_width(app, app.settings.width),
                    "第二站未恢復預設寬度"
                );
                let due = Instant::now() + Duration::from_secs(301);
                app.tab_action(1, TabAction::PauseSleep)?;
                ensure!(!app.sleep_background(due)?, "暫停後仍休眠");
                app.tab_action(1, TabAction::PauseSleep)?;
                ensure!(
                    app.sleep_background(due)? && app.sleeping.contains_key(&1),
                    "站點休眠時間未生效"
                );
                app.render()?;
                app.pads[&2].view.focus()?;
                smoke::menu_key(
                    "K",
                    0x28,
                    NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
                )?;
                self.stage = Stage::Switcher;
            }
            Stage::Switcher if app.overlay => {
                smoke::inspect(
                    app,
                    "filtered",
                    r#"(() => {
                    const q=document.getElementById('switch-query');
                    q.value='first';
                    q.dispatchEvent(new Event('input'));
                    return document.activeElement===q && document.getElementById('switch-options').children.length===1 &&
                        q.getAttribute('aria-activedescendant')==='switch-option-1';
                })()"#,
                )?;
                self.stage = Stage::Filter;
            }
            Stage::Filter => {
                if self.result("filtered")? {
                    ensure!(
                        app.sleeping.contains_key(&1) && app.current_id() == Some(2),
                        "篩選時提早載入頁面"
                    );
                    self.selected_at = Instant::now();
                    app.chrome.evaluate_script("document.getElementById('switch-query').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}))")?;
                    self.stage = Stage::Waking;
                }
            }
            Stage::Waking if app.current_id() == Some(1) && loaded(app) => {
                ensure!(
                    self.first_view != app.pads[&1].view_id()
                        && app.frame.width == expected_width(app, 620.),
                    "喚醒後視圖或寬度錯誤"
                );
                assert_zoom(app, 1, 0.85)?;
                eprintln!(
                    "WORKSPACE wake_to_loaded_ms={}",
                    self.selected_at.elapsed().as_millis()
                );
                smoke::menu_key(
                    "{",
                    0x21,
                    NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
                )?;
                self.stage = Stage::Previous;
            }
            Stage::Previous if app.current_id() == Some(2) && loaded(app) => {
                measure_switching(app, flow)?;
                verify_lazy_layout(app, flow)?;
                app.handle(Event::Command(Command::Home {}), flow)?;
                app.handle(
                    Event::Command(Command::Navigate {
                        address: format!("{}temporary", self.address()),
                    }),
                    flow,
                )?;
                self.stage = Stage::Temporary;
            }
            Stage::Temporary if loaded(app) => {
                let id = app.current_id().context("臨時頁未開啟")?;
                ensure!(app.session.is_temporary(id), "首頁輸入沒有建立臨時頁");
                app.handle(Event::Command(Command::Pin {}), flow)?;
                let saved = app.store.load()?;
                ensure!(
                    saved.active == Some(2)
                        && saved.pads.len() == 2
                        && saved.next_id == 3
                        && !serde_json::to_string(&saved)?.contains("temporary"),
                    "臨時頁寫入設定"
                );
                self.temp_view = app.pads[&id].view_id();
                app.tab_action(id, TabAction::Keep)?;
                self.stage = Stage::Kept;
            }
            Stage::Kept if app.current_id() == Some(3) => {
                ensure!(
                    app.pads[&3].view_id() == self.temp_view
                        && app.store.load()?.pads[2].url.ends_with("/temporary")
                        && app.session.temporary.is_empty(),
                    "保留網站時遺失視圖或網址"
                );
                app.remove_tab(1)?;
                ensure!(
                    app.store.load()?.site(1) == SitePreferences::default(),
                    "移除後偏好未清除"
                );
                app.undo_remove()?;
                ensure!(app.store.load()?.site(1).zoom == Some(85), "偏好未復原");
                app.sync_views()?;
                let service = LookupService {
                    name: "Local fixture".into(),
                    template: "https://example.com/search?q={query}".into(),
                };
                app.edit_service(service, true)?;
                app.render()?;
                send_selection(app)?;
                self.stage = Stage::Preview;
            }
            Stage::Preview if app.overlay => {
                smoke::inspect(
                    app,
                    "preview",
                    r#"(() => {
                    const p=document.getElementById('lookup-preview');
                    const s=document.getElementById('lookup-service');
                    return p?.textContent==='test <b> & words' && !p.querySelector('b') && s.options.length===4 &&
                        document.getElementById('lookup-host').textContent==='https://duckduckgo.com';
                })()"#,
                )?;
                self.stage = Stage::Read;
            }
            Stage::Read => {
                if self.result("preview")? {
                    app.chrome.evaluate_script("(() => {const s=document.getElementById('lookup-service');s.value='3';s.dispatchEvent(new Event('change'));})()")?;
                    self.stage = Stage::Changed;
                }
            }
            Stage::Changed => {
                if self.reply == Some(("destination", true)) {
                    self.reply = None;
                    app.chrome
                        .evaluate_script("document.getElementById('lookup-cancel').click()")?;
                    self.stage = Stage::Cancelled;
                } else {
                    smoke::inspect(
                        app,
                        "destination",
                        "document.getElementById('lookup-host')?.textContent==='https://example.com'",
                    )?;
                }
            }
            Stage::Cancelled if !app.overlay => {
                ensure!(
                    app.session.temporary.is_empty()
                        && !serde_json::to_string(&app.store.load()?)?.contains("words"),
                    "取消後傳送或保存選字"
                );
                app.chrome.evaluate_script("window.closeOverlay()")?;
                app.open_temporary(&format!("{}cancel", self.address()))?;
                app.sync_views()?;
                self.stage = Stage::Recovery;
            }
            Stage::Recovery => {
                if self.recovery.poll(app, flow, &self.fixture)? {
                    self.stage = Stage::OtherWindow;
                }
            }
            Stage::OtherWindow if native::is_active() => {
                verify_other_window(app)?;
                write_bookmarks(app)?;
                app.show_import()?;
                self.import_batch = app.imports.batch();
                app.imports.clear();
                app.show_import()?;
                ensure!(app.imports.batch() != self.import_batch, "書籤批次重用");
                self.reply = None;
                self.stage = Stage::Bookmarks;
            }
            Stage::Bookmarks if app.imports.ready() => {
                ensure!(
                    app.imports.candidates.len() == 601
                        && app.import(self.import_batch, &[1]).is_err(),
                    "舊書籤索引仍可提交"
                );
                smoke::inspect(
                    app,
                    "bookmarks",
                    r#"(() => {
                    const input=document.getElementById('import-filter');
                    if(!input) return false;
                    input.value='item-600';
                    input.dispatchEvent(new Event('input'));
                    const boxes=document.querySelectorAll('#import-list input');
                    return boxes.length===1 && boxes[0].value==='600';
                })()"#,
                )?;
                self.stage = Stage::Icons;
            }
            Stage::Icons if self.reply.is_some() => {
                ensure!(self.result("bookmarks")?, "缺少書籤檢查結果");
                // 只增加未開啟的測試捷徑。首頁不建立遠端 WebView，也不為它們連網。
                app.chrome.evaluate_script("window.closeOverlay()")?;
                app.overlay = false;
                app.home = true;
                let active = app.settings.active;
                let mut settings = app
                    .settings
                    .add("https://chatgpt.com/zh-Hant/translate/")?
                    .add("https://broken.example.org/")?;
                settings.active = active;
                app.commit(settings)?;
                app.sync_views()?;
                app.render()?;
                app.chrome.evaluate_script(
                    "window.setSiteIcon('https://broken.example.org','iVBORw0KGgoAAAAA')",
                )?;
                self.selected_at = Instant::now();
                self.stage = Stage::InspectIcons;
            }
            Stage::InspectIcons if self.selected_at.elapsed() >= Duration::from_millis(120) => {
                smoke::inspect(
                    app,
                    "icons",
                    r#"(() => {
                    const rows = document.querySelectorAll('#saved-sites .site-monogram');
                    const buttons = document.querySelectorAll('#pads .pad:not(.temporary)');
                    const loaded = node => {
                        const img = node.querySelector('img');
                        return img && img.complete && !img.hidden && img.naturalWidth === 48 &&
                            img.clientWidth === 20 && node.clientWidth === 30 && img.alt === '';
                    };
                    const fallback = node => node.textContent === 'BR' && !node.querySelector('img');
                    return loaded(rows[rows.length-2]) && loaded(buttons[buttons.length-2]) &&
                        fallback(rows[rows.length-1]) && fallback(buttons[buttons.length-1]) &&
                        !buttons[0].querySelector('img') && !!buttons[0].textContent;
                })()"#,
                )?;
                self.stage = Stage::Finish;
            }
            Stage::Finish if self.reply.is_some() => {
                ensure!(self.result("icons")?, "缺少網站圖示檢查結果");
                eprintln!(
                    "WORKSPACE SMOKE late_document=true stop_history_events=true stale_same_view=true zoom_native=true width_restore=true sleep_policy=true pause=true switch_menu=true switch_global=true preview_no_wake=true previous=true temporary=true keep_view=true undo_preferences=true focus_modes=true service_pasteboard=true preview_cancel=true import_batches=true site_icons=true icon_fallback=true pending_page=true page_focus=true lazy_layout=true first_stop_reload=true corrected_stop_reload=true keep_page=true generated_reload=true failed_page_focus=true dialog_keeps_focus=true"
                );
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn loaded(app: &App) -> bool {
    app.current_id()
        .and_then(|id| app.pads.get(&id))
        .is_some_and(|pad| {
            !pad.load.is_loading() && pad.load.failure().is_none() && !pad.view.webview().isHidden()
        })
}

fn assert_zoom(app: &App, id: u64, scale: f64) -> Result<()> {
    // SAFETY: 在主執行緒讀取 Wry 所持有的 WKWebView。
    let actual = unsafe { app.pads[&id].view.webview().pageZoom() };
    ensure!(
        (actual - scale).abs() < 0.001,
        "原生縮放 {actual}，預期 {scale}"
    );
    Ok(())
}

fn expected_width(app: &App, width: f64) -> f64 {
    app.screen
        .panel(
            width,
            app.settings.height,
            app.settings.top_offset,
            app.settings.side,
        )
        .width
}

fn send_selection(app: &App) -> Result<()> {
    let provider = SelectionProvider::new(app.proxy.clone());
    let board = NSPasteboard::pasteboardWithUniqueName();
    // SAFETY: 使用 AppKit 常數與已定義的 Services 簽名，只操作獨立的測試剪貼簿。
    unsafe {
        ensure!(
            board.setString_forType(
                &NSString::from_str("test <b> & words"),
                NSPasteboardTypeString
            ),
            "無法寫入測試服務剪貼簿"
        );
        let _: () = msg_send![&*provider,lookupSelection:&*board, userData:None::<&NSString>, error:std::ptr::null_mut::<*mut NSString>()];
    }
    board.clearContents();
    Ok(())
}

fn measure_switching(app: &mut App, flow: &mut ControlFlow) -> Result<()> {
    let mut us = Vec::new();
    for n in 0..100 {
        let start = Instant::now();
        app.handle(Event::Command(Command::Select { id: 1 + n % 2 }), flow)?;
        us.push(start.elapsed().as_micros());
    }
    us.sort_unstable();
    app.flush_selection();
    ensure!(
        app.store.load()?.active == Some(2),
        "連續切換後未保存最後選取"
    );
    eprintln!(
        "WORKSPACE warm_switch_commands=100 p50_us={} p95_us={}",
        us[49], us[94]
    );
    Ok(())
}

fn verify_lazy_layout(app: &mut App, flow: &mut ControlFlow) -> Result<()> {
    let width = |app: &App, id: u64| app.pads[&id].view.webview().frame().size.width;
    let (hidden, before) = (width(app, 1), app.settings.width);
    for next in [before + 40., before] {
        app.handle(Event::Command(Command::Width { width: next }), flow)
            .with_context(|| format!("寬度 {before} 改為 {next}，目前 {:?}", app.frame))?;
        let expected = app.content_size().width - browser::CHROME_WIDTH;
        ensure!(
            width(app, 1) == hidden && (width(app, 2) - expected).abs() < 1.,
            "改變尺寸時重排了隱藏的網站，或目前網站尺寸不正確"
        );
    }
    app.handle(Event::Command(Command::Select { id: 1 }), flow)?;
    let expected = app.content_size().width - browser::CHROME_WIDTH;
    ensure!(
        (width(app, 1) - expected).abs() < 1.,
        "切回網站時沒有補上目前尺寸"
    );
    app.handle(Event::Command(Command::Select { id: 2 }), flow)
}

fn verify_other_window(app: &App) -> Result<()> {
    let mtm = MainThreadMarker::new().context("原生測試必須在主執行緒")?;
    // SAFETY: 在主執行緒建立視窗，並停用關閉時自動釋放，由 Retained 管理生命週期。
    let dialog = unsafe {
        let dialog = NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            NSRect::new(NSPoint::new(80., 80.), NSSize::new(160., 90.)),
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        );
        dialog.setReleasedWhenClosed(false);
        dialog
    };
    dialog.makeKeyAndOrderFront(None);
    let held = app.activity(Instant::now()).held;
    let returned = native::return_focus(&app.window);
    dialog.close();
    app.window.set_focus();
    ensure!(
        held && !returned,
        "其他視窗取得焦點時，面板不應倒數收合或交出焦點 held={held} returned={returned}"
    );
    Ok(())
}

fn write_bookmarks(app: &App) -> Result<()> {
    let directory = app
        .chrome_root
        .as_ref()
        .context("缺少書籤測試目錄")?
        .join("Default");
    std::fs::create_dir_all(&directory)?;
    let children:Vec<_>=(0..601).map(|index| serde_json::json!({"type":"url","name":format!("item-{index}"),"url":format!("https://example.com/{index}")})).collect();
    let bytes = serde_json::to_vec(
        &serde_json::json!({"roots":{"bookmark_bar":{"type":"folder","children":children}}}),
    )?;
    std::fs::write(directory.join("Bookmarks"), bytes)?;
    Ok(())
}
