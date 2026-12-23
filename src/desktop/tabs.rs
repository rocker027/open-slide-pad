//! 分頁操作以點擊的 ID 為準，不會把網頁導覽、搜尋或彈窗當成收藏編輯。
use super::{App, browser, menus, native};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sliderust::model::{MAX_PADS, Pad, normalize_address, web_url};
use sliderust::preferences::SitePreferences;
use std::time::Instant;
use tao::event_loop::ControlFlow;

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TabAction {
    Start,
    SetStart,
    Keep,
    Copy,
    External,
    PauseSleep,
    Edit,
}

#[derive(Clone)]
pub(super) struct Removed {
    pub pad: Pad,
    position: usize,
    temporary: bool,
    preferences: SitePreferences,
}

impl App {
    pub(super) fn temporary_info(&self) -> Vec<Pad> {
        self.session
            .temporary
            .iter()
            .map(|entry| {
                let (title, address) = if let Some(live) = self.pads.get(&entry.id) {
                    (&live.title, &live.address)
                } else if let Some(sleeping) = self.sleeping.get(&entry.id) {
                    (&sleeping.title, &sleeping.address)
                } else {
                    return entry.clone();
                };
                Pad {
                    id: entry.id,
                    title: if title.is_empty() {
                        entry.title.clone()
                    } else {
                        title.clone()
                    },
                    url: address.clone(),
                }
            })
            .collect()
    }

    pub(super) fn current_id(&self) -> Option<u64> {
        self.session.current(&self.settings)
    }

    pub(super) fn tab(&self, id: u64) -> Result<&Pad> {
        self.session.find(&self.settings, id).context("網站不存在")
    }

    fn show_selected(&mut self) -> Result<()> {
        self.imports.clear();
        self.lookups.clear();
        self.home = false;
        self.overlay = false;
        self.page_focus = true;
        self.chrome.evaluate_script("window.closeOverlay()")?;
        Ok(())
    }

    pub(super) fn add_site(&mut self, input: &str) -> Result<()> {
        let before = self.current_id();
        let updated = self.settings.add(input)?;
        let id = updated.active.context("網站不存在")?;
        self.commit(updated)?;
        self.session.select(id, before);
        self.show_selected()
    }

    pub(super) fn open_temporary(&mut self, address: &str) -> Result<()> {
        let mut next = self.session.clone();
        let id = next.open(&self.settings, address)?;
        let before = std::mem::replace(&mut self.session, next);
        if let Err(error) = self.wake_pad(id) {
            self.session = before;
            return Err(error);
        }
        self.show_selected()
    }

    pub(super) fn select(&mut self, id: u64) -> Result<()> {
        self.tab(id)?;
        let before = self.current_id();
        self.session.select(id, before);
        if !self.session.is_temporary(id) && self.settings.active != Some(id) {
            self.selection_save
                .select(&mut self.settings, id, Instant::now())?;
        }
        self.show_selected()
    }

    pub(super) fn remove_tab(&mut self, id: u64) -> Result<()> {
        let removed = if self.session.is_temporary(id) {
            let zoom = self.session.zoom(&self.settings, id);
            let address = self.current_url(id).ok();
            let (mut pad, position) = self
                .session
                .close(&self.settings, id)
                .context("網站不存在")?;
            if let Some(address) = address {
                pad.url = address;
            }
            Removed {
                pad,
                position,
                temporary: true,
                preferences: SitePreferences {
                    zoom: Some(zoom),
                    ..Default::default()
                },
            }
        } else {
            let position = self
                .settings
                .pads
                .iter()
                .position(|p| p.id == id)
                .context("網站不存在")?;
            let pad = self.settings.pads[position].clone();
            let preferences = self.settings.site(id);
            self.commit(self.settings.remove(id)?)?;
            self.session.close(&self.settings, id);
            Removed {
                pad,
                position,
                temporary: false,
                preferences,
            }
        };
        self.last_removed = Some(removed);
        self.pads.remove(&id);
        self.sleeping.remove(&id);
        if self.current_id().is_none() {
            self.home = true;
        }
        Ok(())
    }

    pub(super) fn undo_remove(&mut self) -> Result<()> {
        let Some(removed) = self.last_removed.clone() else {
            return Ok(());
        };
        let before = self.current_id();
        if removed.temporary {
            let id = removed.pad.id;
            self.session
                .restore(&self.settings, removed.pad, removed.position)?;
            if let Some(zoom) = removed.preferences.zoom {
                self.session.zoom_temporary(id, zoom)?;
            }
        } else {
            let id = removed.pad.id;
            self.commit(
                self.settings
                    .restore_pad(removed.pad, removed.position)?
                    .with_site(id, removed.preferences)?,
            )?;
            self.session.select(id, before);
        }
        self.last_removed = None;
        self.show_selected()
    }

    pub(super) fn navigate(&mut self, input: &str) -> Result<()> {
        let address = normalize_address(input)?;
        if self.home {
            return self.open_temporary(&address);
        }
        let id = self.current_id().context("網站不存在")?;
        self.visit(id, address)
    }

    fn visit(&mut self, id: u64, address: String) -> Result<()> {
        self.pads
            .get_mut(&id)
            .context("網站不存在")?
            .visit(address)?;
        self.page_focus = true;
        Ok(())
    }

    pub(super) fn current_url(&self, id: u64) -> Result<String> {
        let entry = self.tab(id)?;
        let address = if let Some(live) = self.pads.get(&id) {
            ensure!(
                live.load.failure().is_none() && !live.loading(),
                "網頁尚未有可開啟的網址"
            );
            browser::current_url(&live.view).context("網頁尚未有可開啟的網址")?
        } else if let Some(snapshot) = self.sleeping.get(&id) {
            snapshot.address.clone()
        } else {
            entry.url.clone()
        };
        Ok(web_url(&address)?.to_string())
    }

    pub(super) fn tab_menu(&self, id: u64) -> Result<()> {
        self.tab(id)?;
        menus::show_pad_menu(
            &self.window,
            id,
            self.settings.language,
            menus::TabMenu {
                temporary: self.session.is_temporary(id),
                ready: self.current_url(id).is_ok(),
                capacity: self.settings.pads.len() < MAX_PADS,
                paused: self
                    .pads
                    .get(&id)
                    .filter(|_| self.settings.sleep_minutes(id) != 0)
                    .map(|pad| pad.sleep.paused(Instant::now())),
            },
        )
    }

    pub(super) fn tab_action(&mut self, id: u64, operation: TabAction) -> Result<()> {
        if operation == TabAction::PauseSleep {
            return self.pause_sleep(id);
        }
        if operation == TabAction::Edit {
            self.tab(id)?;
            ensure!(!self.session.is_temporary(id), "網站不存在");
            return self.focus_chrome(&format!("window.editSite({id})"), true);
        }
        if operation == TabAction::Start {
            ensure!(!self.session.is_temporary(id), "網站不存在");
            let target = self.tab(id)?.url.clone();
            let first_visit = !self.pads.contains_key(&id) && !self.sleeping.contains_key(&id);
            self.select(id)?;
            self.sync_views()?;
            if first_visit {
                return Ok(());
            }
            return self.visit(id, target);
        }
        let address = self.current_url(id)?;
        match operation {
            TabAction::Keep => self.keep(id, &address)?,
            TabAction::SetStart => self.set_start(id, address)?,
            TabAction::Copy => {
                native::copy_link(&address)?;
                self.notice("已複製連結");
            }
            TabAction::External => open_external(&address)?,
            TabAction::Start | TabAction::Edit | TabAction::PauseSleep => unreachable!(),
        }
        Ok(())
    }

    fn keep(&mut self, id: u64, address: &str) -> Result<()> {
        let saved_id = self.settings.next_id;
        self.commit(self.session.keep(&self.settings, id, address)?)?;
        self.session.promote(id, saved_id);
        // 沿用 WebView 和 view_id，保留捲動、表單和仍在排隊的事件。
        if let Some(pad) = self.pads.remove(&id) {
            self.pads.insert(saved_id, pad);
        }
        if let Some(pad) = self.sleeping.remove(&id) {
            self.sleeping.insert(saved_id, pad);
        }
        self.notice("已加入常用網站");
        Ok(())
    }

    fn set_start(&mut self, id: u64, address: String) -> Result<()> {
        let mut updated = self.settings.clone();
        let entry = updated
            .pads
            .iter_mut()
            .find(|pad| pad.id == id)
            .context("網站不存在")?;
        if !native::confirm_start(self.settings.language, &address) {
            return Ok(());
        }
        entry.url = address;
        self.commit(updated)?;
        // 網頁已在目前分頁載入，變更捷徑不會再有一次導覽完成通知。
        if let Some(source) = self.pads.get(&id).and_then(|pad| pad.navigation.document()) {
            self.icons.sync(&self.settings.pads, &self.temporary_info());
            self.request_icon(source);
        }
        self.notice("已更新起始網址");
        Ok(())
    }

    pub(super) fn request_quit(&mut self, flow: &mut ControlFlow) -> Result<()> {
        if !self.session.temporary.is_empty() && !self.smoke {
            let urls: Result<Vec<_>> = self
                .session
                .temporary
                .iter()
                .map(|p| self.current_url(p.id))
                .collect();
            let ready = urls
                .as_ref()
                .ok()
                .filter(|items| items.len() + self.settings.pads.len() <= MAX_PADS);
            match native::confirm_quit(self.settings.language, ready.map(Vec::as_slice)) {
                native::QuitChoice::Cancel => return Ok(()),
                native::QuitChoice::Keep => {
                    self.commit(self.session.keep_all(&self.settings, &urls?)?)?;
                }
                native::QuitChoice::Discard => {}
            }
        }
        self.flush_selection();
        *flow = ControlFlow::Exit;
        Ok(())
    }
}

fn open_external(address: &str) -> Result<()> {
    web_url(address)?;
    ensure!(
        std::process::Command::new("/usr/bin/open")
            .arg(address)
            .status()?
            .success(),
        "無法開啟預設瀏覽器"
    );
    Ok(())
}
