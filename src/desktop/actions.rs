//! 原生選單與本機控制頁共用的命令分派。
use super::{App, Command, browser, tabs};
use anyhow::Result;
use sliderust::{
    load::LoadFailure,
    model::{Settings, Side},
    panel::OpenedBy,
};
use std::time::Instant;
use tao::event_loop::ControlFlow;
use wry::WebViewExtMacOS;

impl App {
    pub(super) fn command(&mut self, command: Command, flow: &mut ControlFlow) -> Result<()> {
        match command {
            Command::Ready {} => {
                self.chrome_ready = true;
                self.icons.replay();
                self.show_pending_selection()?;
            }
            Command::SetShortcut { shortcut } => self.set_shortcut(shortcut)?,
            Command::SetSwitchShortcut { shortcut } => self.set_switch_shortcut(Some(shortcut))?,
            Command::ClearSwitchShortcut {} => self.set_switch_shortcut(None)?,
            Command::Switcher {} => {
                self.focus_chrome(&format!("window.showSwitcher({})", !self.visible), true)?
            }
            Command::Previous {} => {
                if let Some(id) = self.session.previous {
                    self.select(id)?;
                    if !self.visible {
                        self.show(OpenedBy::Request)?;
                    }
                }
            }
            Command::SetSleep { minutes } => {
                self.commit(Settings {
                    sleep_after_minutes: minutes,
                    ..self.settings.clone()
                })?;
            }
            Command::SetSleepWhenHidden { enabled } => {
                self.commit(Settings {
                    sleep_when_hidden: enabled,
                    ..self.settings.clone()
                })?;
            }
            Command::SetLanguage { language } => {
                self.commit(Settings {
                    language,
                    ..self.settings.clone()
                })?;
                self.menu_labels.set_language(language);
                self.update_focus_menu();
                self.update_shortcut_tooltip();
            }
            Command::BeginResize {} => self.begin_pointer_resize(),
            Command::FullHeight {} => {
                self.commit(Settings {
                    height: None,
                    top_offset: 8.0,
                    ..self.settings.clone()
                })?;
                self.reposition()?;
            }
            Command::Add { address } => self.add_site(&address)?,
            Command::Remove { id } => self.remove_tab(id)?,
            Command::PadMenu { id } => self.tab_menu(id)?,
            Command::TabAction { id, operation } => self.tab_action(id, operation)?,
            Command::Select { id } => self.select(id)?,
            Command::SaveSite {
                id,
                title,
                preferences,
            } => {
                self.save_site(id, Some(&title), preferences)?;
                self.chrome
                    .evaluate_script("window.showSettings('sites')")?;
            }
            Command::Zoom { operation } => self.zoom(operation)?,
            Command::Move { id, position } => self.commit(self.settings.move_pad(id, position)?)?,
            Command::UndoRemove {} => self.undo_remove()?,
            Command::ShowImport {} => self.show_import()?,
            Command::Import { batch, indices } => self.import(batch, &indices)?,
            Command::ImportPage { batch, offset } => return self.import_page(batch, offset),
            Command::CancelImport { batch } => self.imports.cancel(batch),
            Command::FocusAddress {} => self.focus_chrome("window.focusAddress()", false)?,
            Command::NewPad {} => self.focus_chrome("window.showAddForm()", true)?,
            Command::ShowSettings {} => {
                self.refresh_login();
                self.focus_chrome("window.showSettings()", true)?;
            }
            Command::SetLogin { enabled } => self.configure_login(enabled)?,
            Command::OpenLoginSettings {} => self.show_login_settings()?,
            Command::AddService { service } => self.edit_service(service, true)?,
            Command::RemoveService { service } => self.edit_service(service, false)?,
            Command::ChooseService { token, service } => self.choose_service(token, service)?,
            Command::Lookup { token, service } => self.submit_lookup(token, service)?,
            Command::CancelLookup { token } => self.cancel_lookup(token),
            Command::SelectIndex { index } => {
                if let Some(pad) = self.settings.pads.get(index) {
                    self.select(pad.id)?;
                }
            }
            Command::Navigate { address } => self.navigate(&address)?,
            Command::Back {}
            | Command::Forward {}
            | Command::Reload {}
            | Command::Stop {}
            | Command::DismissFailure {} => self.navigation(command)?,
            Command::Home {} => {
                self.lookups.clear();
                self.imports.clear();
                self.home = true;
                self.overlay = false;
                self.chrome.evaluate_script("window.closeOverlay()")?;
            }
            Command::Hide {} => self.hide(),
            Command::Pin {} => {
                if self.focus.pin_once {
                    self.focus.pin_once = false;
                } else {
                    self.commit(Settings {
                        pinned: !self.settings.pinned,
                        ..self.settings.clone()
                    })?;
                }
                self.update_focus_menu();
            }
            Command::PinOnce {} => {
                if !self.settings.pinned {
                    if !self.visible {
                        self.show(OpenedBy::Request)?;
                    }
                    self.focus.pin_once = !self.focus.pin_once;
                    self.update_focus_menu();
                }
            }
            Command::PauseEdge {} => {
                self.focus.toggle_pause(Instant::now());
                self.reset_edge();
            }
            Command::Presentation {} => {
                self.focus.presenting = !self.focus.presenting;
                self.reset_edge();
            }
            Command::Overlay { open } => {
                if open {
                    self.refresh_login();
                }
                self.overlay = open;
                if !open && !self.home && self.visible {
                    self.sync_views()?;
                    if let Some(pad) = self.current_id().and_then(|id| self.pads.get(&id))
                        && pad.load.failure().is_none()
                    {
                        pad.view.focus()?;
                    }
                    return Ok(());
                }
            }
            Command::Side {} => {
                let side = if self.settings.side == Side::Right {
                    Side::Left
                } else {
                    Side::Right
                };
                self.commit(Settings {
                    side,
                    ..self.settings.clone()
                })?;
                self.reset_edge();
                self.reposition()?;
            }
            Command::Width { width } => {
                self.commit(Settings {
                    width,
                    ..self.settings.clone()
                })?;
                self.reposition()?;
            }
            Command::HotEdge {} => {
                self.commit(Settings {
                    hot_edge: !self.settings.hot_edge,
                    ..self.settings.clone()
                })?;
                self.reset_edge();
            }
            Command::External {} => {
                if let Some(id) = self.current_id() {
                    self.tab_action(id, tabs::TabAction::External)?;
                }
            }
            Command::Quit {} => self.request_quit(flow)?,
        }
        self.sync_views()
    }
    pub(super) fn focus_chrome(&mut self, script: &str, overlay: bool) -> Result<()> {
        // 先標記覆蓋畫面，避免只開啟設定時先重建已休眠的目前網站。
        self.overlay = overlay;
        if !self.visible {
            self.show(OpenedBy::Request)?;
        } else {
            self.sync_views()?;
        }
        self.window.set_focus();
        self.chrome.focus()?;
        self.chrome.evaluate_script(script)?;
        Ok(())
    }
    fn navigation(&mut self, command: Command) -> Result<()> {
        let Some(pad) = self.current_id().and_then(|id| self.pads.get_mut(&id)) else {
            return Ok(());
        };
        // 已在主執行緒，Wry 保持 WKWebView 的所有權。
        match command {
            Command::Back {} => unsafe {
                if pad.view.webview().goBack().is_some() {
                    pad.navigation.advance();
                    pad.pending = None;
                }
            },
            Command::Forward {} => unsafe {
                if pad.view.webview().goForward().is_some() {
                    pad.navigation.advance();
                    pad.pending = None;
                }
            },
            // 選單的「停止載入」隨時可按；沒有載入可停時（含錯誤畫面上）不可動到「重試」要用的網址。
            Command::Stop {} if pad.load.is_loading() => {
                unsafe { pad.view.webview().stopLoading() };
                pad.navigation.advance();
                pad.load.stopped();
                // 放棄的網址不可留著：之後若程序終止，「重試」應載入目前頁面而不是它。
                pad.pending = None;
            }
            Command::Stop {} => {}
            // 與畫面上按鈕的顯示條件相同：連不上、而且歷史裡找得到原頁面才生效。
            // 原頁面 commit 後失敗畫面才結束，這段期間仍顯示錯誤畫面。
            Command::DismissFailure {} => {
                if pad.load.failure() == Some(LoadFailure::Unreachable)
                    && browser::go_to_previous_page(&pad.view)
                {
                    pad.navigation.advance();
                    pad.pending = None;
                }
            }
            _ => pad.reload()?,
        }
        Ok(())
    }
}
