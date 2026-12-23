mod actions;
mod bookmark_import;
mod browser;
mod chrome;
mod favicon;
mod focus;
mod login;
mod menus;
mod native;
mod pad;
mod probes;
mod recovery_smoke;
mod resize;
mod services;
mod shortcuts;
mod site;
mod sleep;
mod sleep_smoke;
mod smoke;
mod standby;
mod status_icon;
mod tabs;
mod workspace_smoke;

use anyhow::{Context, Result};
use chrome::Command;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use pad::{BrowserPad, NavigationUpdate};
use serde_json::json;
use sliderust::{
    bookmarks::Bookmark,
    load::LoadFailure,
    model::{Settings, web_url},
    panel::{Animation, AutoHide, EdgeTrigger, Frame, OpenedBy, POLL_TICK, slide},
    session::Session,
    shortcut::ShortcutBinding,
    storage::{SaveOutcome, SettingsStore},
    user_agent::safari_user_agent,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    event::{Event as TaoEvent, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::macos::{ActivationPolicy, EventLoopExtMacOS},
    window::{Window, WindowBuilder},
};
use tray_icon::{TrayIcon, menu::Menu};
use wry::{WebView, WebViewExtMacOS};

const NAVIGATION_TICK: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub enum Event {
    Command(Command),
    Toggle,
    Shortcut(u32),
    Quit,
    Title(browser::Source, String),
    Load(browser::Source, bool, String),
    SiteIcon { site: String, png: Option<String> },
    Crashed(u64),
    Popup(browser::Source, String),
    ImportLoaded(u32, Result<Vec<Bookmark>>),
    Selection(Option<String>),
    PointerMoved,
    SmokeResult(&'static str, bool),
}

struct App {
    // WebViews 必須比宿主 Window 更早釋放。
    chrome: WebView,
    pads: HashMap<u64, BrowserPad>,
    sleeping: HashMap<u64, sleep::SleepingPad>,
    next_view_id: u64,
    window: Window,
    settings: Settings,
    store: SettingsStore,
    icons: favicon::Icons,
    /// smoke 專用的 Chrome 根目錄；None 表示按下匯入時才解析真實目錄。
    chrome_root: Option<PathBuf>,
    imports: bookmark_import::ImportSession,
    proxy: EventLoopProxy<Event>,
    frame: Frame,
    screen: Frame,
    visible: bool,
    home: bool,
    overlay: bool,
    auto_hide: AutoHide,
    animation: Option<Animation>,
    edge: EdgeTrigger,
    pointer: focus::Pointer,
    focus: sliderust::edge::FocusMode,
    smoke: bool,
    chrome_ready: bool,
    page_loaded: bool,
    page_focus: bool,
    probe: Option<probes::Probe>,
    standby: Option<standby::Probe>,
    navigation_checked: Instant,
    selection_save: sliderust::preferences::SelectionSave,
    session: Session,
    last_removed: Option<tabs::Removed>,
    _tray: TrayIcon,
    _menu: Menu,
    menu_labels: menus::Labels,
    login_status: login::Status,
    lookups: services::Lookups,
    _provider: Option<objc2::rc::Retained<services::SelectionProvider>>,
    shortcut_binding: ShortcutBinding<shortcuts::NativeShortcuts>,
    shortcut_error: Option<String>,
    switch_binding: ShortcutBinding<shortcuts::NativeShortcuts>,
    switch_error: Option<String>,
    resize_origin: Option<Frame>,
    pointer_resize: Option<resize::PointerResize>,
    user_agent: String,
}

pub fn run() -> Result<()> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let data_dir = arguments
        .windows(2)
        .find(|args| args[0] == "--data-dir")
        .map(|args| PathBuf::from(&args[1]));
    probes::check_directory(&arguments, data_dir.as_deref())?;
    let mut standby = standby::Probe::new(&arguments)?;
    let mut probe = probes::Probe::new(&arguments)?;
    let smoke = probe.is_some();
    // 沿用既有資料目錄識別碼，讓品牌更名後保留使用者設定。
    let root = data_dir.unwrap_or(
        directories::ProjectDirs::from("app", "sliderust", "SlideRust")
            .context("找不到使用者資料目錄")?
            .data_dir()
            .to_owned(),
    );
    let store = SettingsStore::open(&root)?;
    // smoke 不能碰真正的 Chrome 資料，書籤 fixture 放在獨立資料目錄底下。
    let chrome_root = (smoke || standby.is_some()).then(|| root.join("chrome"));
    let mut event_loop = EventLoopBuilder::<Event>::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory);
    // tao 必須是第一個建立 NSApplication 的人，否則之後拿到的不是它的子類。
    // 載入失敗的對話框會用到 NSApplication，所以要排在事件迴圈建立之後。
    let Some(mut settings) = load_settings(&store, smoke)? else {
        return Ok(());
    };
    if let Some(probe) = &mut standby {
        let screens = native::screens()
            .into_iter()
            .map(|s| s.0)
            .collect::<Vec<_>>();
        probe.prepare(&screens)?;
        settings.hot_edge = probe.enabled();
        settings.pinned = probe.pinned();
    }
    if let Some(probe) = &probe {
        settings = Settings::default().add(probe.address())?;
    }
    let proxy = event_loop.create_proxy();
    let mut app: Option<App> = None;
    let mut initial_store = Some(store);
    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + POLL_TICK);
        if let TaoEvent::NewEvents(StartCause::Init) = event {
            match App::new(
                target,
                proxy.clone(),
                initial_store.take().expect("僅初始化一次"),
                chrome_root.clone(),
                smoke,
                settings.clone(),
                standby.take(),
            ) {
                Ok(mut created) => {
                    created.probe = probe.take();
                    app = Some(created);
                }
                Err(error) => {
                    eprintln!("Open Slide Pad：{error:#}");
                    if !smoke {
                        report_error(&format!("{error:#}"));
                    }
                    *flow = ControlFlow::ExitWithCode(1);
                }
            }
        }
        if let Some(app) = &mut app {
            let outcome = match event {
                TaoEvent::UserEvent(message) => app.handle(message, flow),
                TaoEvent::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => {
                    app.hide();
                    Ok(())
                }
                TaoEvent::WindowEvent {
                    event: WindowEvent::Resized(_),
                    ..
                } => app.window_resized(),
                TaoEvent::WindowEvent {
                    event: WindowEvent::Focused(true),
                    ..
                } if app.overlay => {
                    if app.refresh_login() {
                        app.render()
                    } else {
                        Ok(())
                    }
                }
                TaoEvent::LoopDestroyed => {
                    app.flush_selection();
                    Ok(())
                }
                TaoEvent::MainEventsCleared => app.tick(flow),
                _ => Ok(()),
            };
            if let Err(error) = outcome {
                eprintln!("Open Slide Pad：{error:#}");
                app.toast(&format!("{error:#}"));
            }
            // 結束中的狀態不可被覆蓋，否則程序不會退出。
            if !matches!(*flow, ControlFlow::Exit | ControlFlow::ExitWithCode(_)) {
                *flow = app.next_wake();
            }
        }
    });
}

impl App {
    fn new(
        target: &tao::event_loop::EventLoopWindowTarget<Event>,
        proxy: EventLoopProxy<Event>,
        store: SettingsStore,
        chrome_root: Option<PathBuf>,
        smoke: bool,
        settings: Settings,
        standby: Option<standby::Probe>,
    ) -> Result<Self> {
        let window = WindowBuilder::new()
            .with_title("Open Slide Pad")
            .with_decorations(false)
            .with_resizable(true)
            .with_visible(false)
            .with_always_on_top(true)
            .with_transparent(true)
            .with_visible_on_all_workspaces(true)
            .build(target)?;
        native::round_corners(&window);
        let chrome = chrome::build(&window, proxy.clone(), smoke || standby.is_some())?;
        let (tray, menu, menu_labels) = menus::build(proxy.clone(), settings.language)?;
        let registry = shortcuts::NativeShortcuts(std::rc::Rc::new(GlobalHotKeyManager::new()?));
        let mut shortcut_binding = ShortcutBinding::new(registry.clone());
        let mut switch_binding = ShortcutBinding::new(registry);
        let switch_error = settings
            .switch_shortcut
            .as_ref()
            .filter(|_| standby.is_none())
            .and_then(|key| {
                switch_binding
                    .apply(key, || Ok(SaveOutcome::Durable))
                    .err()
                    .map(|error| format!("快捷鍵尚未啟用：{error:#}"))
            });
        let shortcut_error = if standby.is_some() {
            None
        } else {
            shortcut_binding
                .apply(&settings.toggle_shortcut, || Ok(SaveOutcome::Durable))
                .err()
                .map(|error| format!("快捷鍵尚未啟用：{error:#}"))
        };
        let hotkey_proxy = proxy.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed {
                let _ = hotkey_proxy.send_event(Event::Shortcut(event.id));
            }
        }));
        let mut app = Self {
            chrome,
            pads: HashMap::new(),
            sleeping: HashMap::new(),
            next_view_id: 1,
            window,
            home: settings.pads.is_empty(),
            icons: favicon::Icons::new(store.data_dir(), &settings.pads),
            settings,
            store,
            chrome_root,
            imports: bookmark_import::ImportSession::default(),
            lookups: Default::default(),
            _provider: (!smoke && standby.is_none())
                .then(|| services::SelectionProvider::register(proxy.clone())),
            proxy,
            frame: Frame::default(),
            screen: Frame::default(),
            visible: false,
            overlay: false,
            auto_hide: AutoHide::default(),
            animation: None,
            edge: EdgeTrigger::default(),
            pointer: Default::default(),
            focus: Default::default(),
            smoke,
            chrome_ready: false,
            page_loaded: false,
            page_focus: false,
            probe: None,
            standby,
            navigation_checked: Instant::now(),
            selection_save: Default::default(),
            session: Session::default(),
            last_removed: None,
            _tray: tray,
            _menu: menu,
            menu_labels,
            login_status: Default::default(),
            shortcut_binding,
            shortcut_error,
            switch_binding,
            switch_error,
            resize_origin: None,
            pointer_resize: None,
            user_agent: safari_user_agent(native::safari_version().as_deref()),
        };
        app.update_switch_menu();
        app.update_shortcut_tooltip();
        app.update_focus_menu();
        if app.standby.is_none() {
            app.show(OpenedBy::Request)?;
        } else {
            eprintln!("STANDBY_START displays={}", native::screens().len());
            if app.standby.as_ref().is_some_and(standby::Probe::pinned) {
                app.show(OpenedBy::Request)?;
            }
        }
        Ok(app)
    }

    /// 收起且 hot edge 关闭时，只在后台休眠到期时唤醒；动画与拖曳期间提高频率。
    fn next_wake(&self) -> ControlFlow {
        let now = Instant::now();
        let activity_wake =
            self.pointer
                .schedule
                .next(self.activity(now), now, self.pointer_deadline());
        activity_wake
            .into_iter()
            .chain(self.navigation_deadline())
            .chain(
                self.standby
                    .as_ref()
                    .and_then(|probe| probe.next_motion(now)),
            )
            .chain(self.animation.as_ref().map(|a| a.next_frame))
            .chain(self.sleep_wake(now))
            .chain(self.focus.paused_until)
            .chain(self.selection_save.deadline())
            .chain(self.standby.as_ref().map(|probe| probe.end))
            .min()
            .map_or(ControlFlow::Wait, ControlFlow::WaitUntil)
    }

    fn navigation_deadline(&self) -> Option<Instant> {
        let resizing = self.pointer_resize.is_some() || self.resize_origin.is_some();
        (self.visible && !resizing).then(|| self.navigation_checked + NAVIGATION_TICK)
    }

    fn show(&mut self, by: OpenedBy) -> Result<()> {
        self.show_at(by, native::mouse())
    }

    fn show_at(&mut self, by: OpenedBy, mouse: (f64, f64)) -> Result<()> {
        let screens = native::screens();
        let (_, work) = screens
            .iter()
            .find(|(full, _)| full.contains(mouse))
            .or(screens.first())
            .context("找不到螢幕")?;
        self.screen = *work;
        let previous = self.frame;
        self.reposition()?;
        if self.frame != previous {
            self.animation = None;
        }
        self.visible = true;
        self.auto_hide.opened(by);
        if self.animation.is_none() {
            native::opacity(&self.window, 0.0);
        }
        self.window.set_visible(true);
        // 碰到邊緣只顯示、不啟用 App：使用者可能正在別的 App 打字，點進面板才取得鍵盤焦點。
        if by == OpenedBy::Request {
            self.window.set_focus();
        }
        let prepared = self.sync_views().and_then(|()| self.render());
        self.animate(true);
        prepared
    }
    fn animate(&mut self, opening: bool) {
        self.animation = Some(Animation::redirect(
            self.animation.as_ref(),
            opening,
            Instant::now(),
        ));
    }
    fn hide(&mut self) {
        if self.resize_origin.is_some() || native::is_live_resize(&self.window) {
            return;
        }
        self.visible = false;
        self.lookups.clear();
        self.focus.pin_once = false;
        self.update_focus_menu();
        self.imports.clear();
        self.update_sleep_timers(Instant::now());
        self.animate(false);
        native::return_focus(&self.window);
        self.overlay = false;
        self.edge.reset_until_leave();
        let _ = self.chrome.evaluate_script("window.closeOverlay()");
    }
    fn reposition(&mut self) -> Result<()> {
        self.resize_limits();
        let target = self.screen.panel(
            self.settings.panel_width(self.width_site()),
            self.settings.height,
            self.settings.top_offset,
            self.settings.side,
        );
        let sliding = self.animation.is_some() && self.frame == target;
        self.frame = target;
        if !sliding {
            native::set_frame(&self.window, target);
        }
        self.layout()
    }
    // 新建頁面與調整尺寸時都以實際內容區為準，避免螢幕縮放與取整造成邊界偏差。
    fn content_size(&self) -> tao::dpi::LogicalSize<f64> {
        self.window
            .inner_size()
            .to_logical(self.window.scale_factor())
    }
    fn layout(&mut self) -> Result<()> {
        let size = self.content_size();
        self.chrome.set_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
            size: wry::dpi::LogicalSize::new(size.width, size.height).into(),
        })?;
        if let Some(pad) = self.current_id().and_then(|id| self.pads.get_mut(&id)) {
            pad.fit(size)?;
        }
        Ok(())
    }
    fn focus_selected_page(&mut self) -> Result<bool> {
        if !std::mem::take(&mut self.page_focus) || self.home || self.overlay {
            return Ok(false);
        }
        if let Some(pad) = self.current_id().and_then(|id| self.pads.get(&id))
            && pad.load.failure().is_none()
        {
            pad.view.focus()?;
            return Ok(true);
        }
        Ok(false)
    }
    fn reclaim_focus(&self) -> Result<()> {
        if let Some(pad) = self.current_id().and_then(|id| self.pads.get(&id))
            && !pad.presentable()
            && !pad.load.is_loading()
            && native::has_focus(&pad.view)
        {
            self.chrome.focus()?;
        }
        Ok(())
    }
    fn shown_id(&self) -> Option<u64> {
        self.current_id()
            .filter(|_| !self.home && !self.overlay)
            .filter(|id| self.pads.get(id).is_some_and(BrowserPad::presentable))
    }
    fn commit(&mut self, settings: Settings) -> Result<()> {
        self.session.check_ids(&settings)?;
        let saved = self.store.save(&settings)?;
        for (id, pad) in &mut self.pads {
            if settings.sleep_minutes(*id) != self.settings.sleep_minutes(*id) {
                pad.sleep.reset_retry();
            }
        }
        self.settings = settings;
        self.selection_save.clear();
        if let SaveOutcome::CommittedWithWarning(warning) = saved {
            eprintln!("Open Slide Pad：{warning}");
            self.toast(&warning);
        }
        Ok(())
    }
    fn flush_selection(&mut self) {
        if self.selection_save.deadline().is_none() {
            return;
        }
        self.selection_save.clear();
        if let Err(error) = self.commit(self.settings.clone()) {
            self.toast(&format!("已切換網站，但無法保存選取狀態：{error:#}"));
        }
    }
    fn toast(&self, message: &str) {
        chrome::toast(&self.chrome, &self.settings.language.text(message), false);
    }
    fn notice(&self, message: &str) {
        chrome::toast(&self.chrome, &self.settings.language.text(message), true);
    }
    fn sync_views(&mut self) -> Result<()> {
        self.icons.sync(&self.settings.pads, &self.temporary_info());
        self.update_width()?;
        if !self.home
            && !self.overlay
            && let Some(id) = self.current_id()
            && self.keeps_pad_awake(id)
            && !self.pads.contains_key(&id)
        {
            self.wake_pad(id)?;
        }
        self.update_sleep_timers(Instant::now());
        let lost_focus = self.show_selected_page()?;
        if !self.focus_selected_page()? && lost_focus {
            self.chrome.focus()?;
        }
        self.reclaim_focus()
    }
    fn show_selected_page(&mut self) -> Result<bool> {
        let (current, shown, size) = (self.current_id(), self.shown_id(), self.content_size());
        let mut lost_focus = false;
        for (id, pad) in &mut self.pads {
            let visible = shown == Some(*id);
            // 失敗畫面畫在控制面板上；原生網頁視圖永遠蓋在 HTML 上面，所以要先藏起來。
            if visible {
                pad.fit(size)?;
            }
            let awaits_first_paint = current == Some(*id) && pad.view.webview().isHidden();
            lost_focus |= !visible && !awaits_first_paint && native::has_focus(&pad.view);
            pad.view.set_visible(visible)?;
        }
        Ok(lost_focus)
    }
    fn render(&self) -> Result<()> {
        let active = self.current_id().and_then(|id| self.pads.get(&id));
        let failure = active.and_then(|pad| pad.load.failure());
        let payload = json!({
            "settings": self.settings.without_unknown_fields(),
            "shortcut_label": self.settings.toggle_shortcut.label(),
            "switch_label": self.switch_binding.active().map(|key|key.label()),
            "switch_local": self.menu_switch().label(),
            "login_status": self.login_status,
            "switch_error": self.switch_error.as_ref().map(|error| self.settings.language.text(error)),
            "previous": self.session.previous,
            "shortcut_active": self.shortcut_binding.active().is_some(),
            "shortcut_error": self.shortcut_error.as_ref().map(|error| self.settings.language.text(error)),
            "home": self.home,
            "panel_width": self.frame.width,
            "pin_once": self.focus.pin_once,
            "edge_enabled": self.focus.edge_enabled(self.settings.hot_edge,Instant::now()),
            "current_id": self.current_id(),
            "temporary": self.temporary_info(),
            "undo_title": self.last_removed.as_ref().map(|removed| &removed.pad.title),
            "sleeping": self.sleeping.keys().collect::<Vec<_>>(),
            "opened": self.pads.keys().collect::<Vec<_>>(),
            "title": active.map(|pad| &pad.title),
            "address": active.map(|pad| failure.and(pad.pending.as_ref()).unwrap_or(&pad.address)),
            "loading": active.is_some_and(|pad| pad.load.is_loading()),
            "painted": active.is_none_or(|pad| pad.painted),
            "progress": active.map_or(0.0, |pad| pad.progress),
            "dismissible": active.is_some_and(BrowserPad::can_dismiss),
            "failure": failure.map(|failure| match failure {
                LoadFailure::Unreachable => "unreachable",
                LoadFailure::Crashed => "crashed",
            }),
            "back": active.is_some_and(|pad| pad.keeps_page() || unsafe { pad.view.webview().canGoBack() }),
            "forward": active.is_some_and(|pad| unsafe { pad.view.webview().canGoForward() }),
        });
        let mut script = format!("window.render({payload})");
        if self.chrome_ready {
            self.icons.append_updates(&mut script);
        }
        self.chrome.evaluate_script(&script)?;
        Ok(())
    }
    fn handle(&mut self, event: Event, flow: &mut ControlFlow) -> Result<()> {
        match event {
            Event::Shortcut(id) => {
                if self.switch_shortcut_id() == Some(id) {
                    return self.handle(Event::Command(Command::Switcher {}), flow);
                }
                if self.active_shortcut_id() == Some(id) {
                    return self.handle(Event::Toggle, flow);
                }
            }
            Event::Toggle => {
                if self.visible {
                    self.hide();
                } else {
                    self.show(OpenedBy::Request)?;
                }
            }
            Event::Command(command) => self.command(command, flow)?,
            Event::Title(source, title) => {
                let Some(pad) = self.live_view_mut(source) else {
                    return Ok(());
                };
                if pad.title == title {
                    return Ok(());
                }
                pad.title = title;
                // 背景頁面的標題保留到切換時才顯示，不重送整份面板狀態。
                let active = self.current_id().and_then(|id| self.pads.get(&id));
                if self.home
                    || !self.visible
                    || active.is_none_or(|pad| pad.navigation.source() != source)
                {
                    return Ok(());
                }
            }
            Event::Load(source, finished, address) => {
                let mut loaded = false;
                if let Some(pad) = self.live_view_mut(source) {
                    let first_paint = pad.paint(&address);
                    if !pad.accepts_load(&address, finished) {
                        if first_paint {
                            self.sync_views()?;
                            self.render()?;
                        }
                        return Ok(());
                    }
                    // 首次載入失敗時 WebKit 會改為 commit about:blank 並回報完成；
                    // 那不是 App 要求的頁面，不能算載入成功，交給輪詢判定失敗。
                    if web_url(&address).is_ok() {
                        if finished {
                            pad.load.finished();
                            pad.sleep.reset_retry();
                            loaded = true;
                        } else {
                            pad.load.committed();
                        }
                        pad.pending = None;
                        pad.address = address;
                    }
                    self.page_loaded |= finished;
                }
                // 有內容可顯示了：失敗畫面結束，把原生網頁視圖放回來。
                self.sync_views()?;
                if loaded {
                    self.request_icon(source);
                }
            }
            Event::SiteIcon { site, png } => {
                self.icons.complete(site, png);
                self.icons.pump(&self.proxy);
                if self.chrome_ready {
                    let mut script = String::new();
                    self.icons.append_updates(&mut script);
                    if !script.is_empty() {
                        self.chrome.evaluate_script(&script)?;
                    }
                }
                return Ok(());
            }
            Event::Crashed(id) => {
                if let Some(pad) = self.pads.values_mut().find(|pad| pad.view_id() == id) {
                    pad.navigation.advance();
                    pad.load.crashed();
                }
                self.sync_views()?;
            }
            Event::Popup(source, address) => {
                if self.live_view_mut(source).is_some() {
                    self.open_temporary(&address)?;
                    self.sync_views()?;
                }
            }
            Event::Selection(text) => self.receive_selection(text)?,
            Event::PointerMoved => {
                self.pointer.wake(Instant::now());
                return Ok(());
            }
            Event::ImportLoaded(batch, result) => return self.import_loaded(batch, result),
            Event::SmokeResult(name, passed) => {
                if let Some(probe) = &mut self.probe {
                    probe.receive(name, passed);
                }
            }
            Event::Quit => self.request_quit(flow)?,
        }
        self.render()
    }
    fn tick(&mut self, flow: &mut ControlFlow) -> Result<()> {
        if self.poll_resize()? {
            return Ok(());
        }
        let now = Instant::now();
        if let Some(probe) = &self.standby
            && now >= probe.end
        {
            *flow = if probe.finish() {
                ControlFlow::Exit
            } else {
                ControlFlow::ExitWithCode(1)
            };
            return Ok(());
        }
        if self
            .selection_save
            .deadline()
            .is_some_and(|deadline| now >= deadline)
        {
            self.flush_selection();
        }
        if self.visible && now.duration_since(self.navigation_checked) >= NAVIGATION_TICK {
            self.navigation_checked = now;
            if let Some(pad) = self.current_id().and_then(|id| self.pads.get_mut(&id)) {
                let update = pad.refresh_navigation();
                if update == NavigationUpdate::Visibility {
                    self.sync_views()?;
                }
                if update != NavigationUpdate::None {
                    self.reclaim_focus()?;
                    self.render()?;
                }
            }
        }
        if let Some(mut probe) = self.probe.take() {
            if let Err(error) = probe.poll(self, flow) {
                eprintln!("SMOKE FAILED：{error:#}");
                *flow = ControlFlow::ExitWithCode(1);
            }
            if matches!(*flow, ControlFlow::ExitWithCode(_)) {
                return Ok(());
            }
            self.probe = Some(probe);
        }
        if self.sleep_background(now)? {
            self.render()?;
        }
        if let Some((progress, opening)) = self.animation.as_mut().and_then(|a| a.frame(now)) {
            let (offset, opacity) = slide(
                if opening { progress } else { 1.0 - progress },
                self.settings.side,
                native::reduce_motion(),
            );
            native::animate_frame(&self.window, self.frame, offset, opacity);
            if progress >= 1.0 {
                self.animation = None;
                if let Some(probe) = &mut self.standby {
                    probe.animated(now, opening);
                }
                if !opening {
                    self.window.set_visible(false);
                }
            }
        }
        self.update_pointer(now)
    }
}

/// 設定無法載入時由使用者決定：結束（回傳 None，原檔不動），或把原檔改名備份後以預設值啟動。
/// smoke 不顯示對話框，直接回報錯誤。
fn load_settings(store: &SettingsStore, smoke: bool) -> Result<Option<Settings>> {
    let error = match store.load() {
        Ok(settings) => return Ok(Some(settings)),
        Err(error) => error,
    };
    if smoke {
        return Err(error);
    }
    eprintln!("Open Slide Pad：{error:#}");
    if !native::confirm_reset(&format!("{error:#}")) {
        return Ok(None);
    }
    let backup = store.quarantine()?;
    eprintln!("Open Slide Pad：原設定已備份至 {}", backup.display());
    store.load().map(Some)
}

pub fn report_error(message: &str) {
    native::alert(message);
}
