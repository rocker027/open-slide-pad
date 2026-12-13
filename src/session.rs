//! 本次執行的分頁與選取狀態。只把使用者明確保留的連結送進 Settings。
use crate::model::{MAX_JS_ID, Pad, Settings, web_url};
use crate::preferences::SitePreferences;
use anyhow::{Context, Result, ensure};

pub const MAX_TEMPORARY: usize = 5;

#[derive(Default, Clone)]
pub struct Session {
    pub temporary: Vec<Pad>,
    selected: Option<u64>,
    pub previous: Option<u64>,
    issued: u64,
    zoom: std::collections::BTreeMap<u64, u16>,
}

impl Session {
    pub fn current(&self, settings: &Settings) -> Option<u64> {
        self.selected.or(settings.active)
    }

    pub fn find<'a>(&'a self, settings: &'a Settings, id: u64) -> Option<&'a Pad> {
        self.temporary
            .iter()
            .chain(&settings.pads)
            .find(|p| p.id == id)
    }

    pub fn is_temporary(&self, id: u64) -> bool {
        self.temporary.iter().any(|p| p.id == id)
    }

    pub fn open(&mut self, settings: &Settings, address: &str) -> Result<u64> {
        ensure!(
            self.temporary.len() < MAX_TEMPORARY,
            "已有 5 個臨時分頁，請先關閉或保留一個"
        );
        let url = web_url(address)?;
        let title = url
            .host_str()
            .context("網址格式不正確")?
            .chars()
            .take(80)
            .collect();
        // 臨時 ID 從 JS Number 可精確表示的最大整數往下發，不消耗 next_id。
        let id = loop {
            let id = MAX_JS_ID.checked_sub(self.issued).context("識別碼已用盡")?;
            ensure!(id > 0, "識別碼已用盡");
            self.issued += 1;
            if self.find(settings, id).is_none() && id != settings.next_id {
                break id;
            }
        };
        self.temporary.push(Pad {
            id,
            title,
            url: url.to_string(),
        });
        self.select(id, self.current(settings));
        Ok(id)
    }

    /// 常用網站由 Settings.active 保存。臨時選取與切回上一站只留在這個結構。
    pub fn select(&mut self, id: u64, before: Option<u64>) {
        if Some(id) != before {
            self.previous = before;
        }
        self.selected = self.is_temporary(id).then_some(id);
    }

    pub fn zoom(&self, settings: &Settings, id: u64) -> u16 {
        self.zoom
            .get(&id)
            .copied()
            .or_else(|| settings.site(id).zoom)
            .unwrap_or(100)
    }

    pub fn zoom_temporary(&mut self, id: u64, percent: u16) -> Result<()> {
        ensure!(self.is_temporary(id), "網站不存在");
        ensure!((50..=200).contains(&percent), "縮放比例須為 50% 至 200%");
        self.zoom.insert(id, percent);
        Ok(())
    }

    /// 建立待寫入的設定副本，成功寫入後才交由 promote 轉換實際分頁。
    pub fn keep(&self, settings: &Settings, id: u64, address: &str) -> Result<Settings> {
        ensure!(self.is_temporary(id), "網站不存在");
        web_url(address)?;
        let mut next = settings.add(address)?;
        let zoom = self.zoom(settings, id);
        if zoom != 100 {
            next = next.with_site(
                settings.next_id,
                SitePreferences {
                    zoom: Some(zoom),
                    ..Default::default()
                },
            )?;
        }
        if self.selected != Some(id) && settings.active.is_some() {
            next.active = settings.active;
        }
        self.check_ids(&next)?;
        Ok(next)
    }

    /// 結束時一次儲存，任何網址失效或容量不足都不能先寫入其中幾個。
    pub fn keep_all(&self, settings: &Settings, addresses: &[String]) -> Result<Settings> {
        ensure!(addresses.len() == self.temporary.len(), "網站不存在");
        self.temporary
            .iter()
            .zip(addresses)
            .try_fold(settings.clone(), |next, (pad, address)| {
                self.keep(&next, pad.id, address)
            })
    }

    pub fn promote(&mut self, id: u64, saved_id: u64) {
        let selected = self.selected;
        let previous = self.previous;
        self.remove(id);
        self.selected = selected.filter(|selected| *selected != id);
        self.previous = previous.map(|prior| if prior == id { saved_id } else { prior });
    }

    pub fn remove(&mut self, id: u64) -> Option<(Pad, usize)> {
        self.zoom.remove(&id);
        if self.previous == Some(id) {
            self.previous = None;
        }
        let position = self.temporary.iter().position(|p| p.id == id)?;
        let removed = self.temporary.remove(position);
        if self.selected == Some(id) {
            self.selected = self
                .previous
                .take()
                .filter(|prior| self.is_temporary(*prior));
        }
        Some((removed, position))
    }

    pub fn restore(&mut self, settings: &Settings, pad: Pad, position: usize) -> Result<()> {
        ensure!(
            self.temporary.len() < MAX_TEMPORARY,
            "已有 5 個臨時分頁，請先關閉或保留一個"
        );
        ensure!(self.find(settings, pad.id).is_none(), "網站識別碼不正確");
        let id = pad.id;
        let before = self.current(settings);
        self.temporary
            .insert(position.min(self.temporary.len()), pad);
        self.select(id, before);
        Ok(())
    }

    pub fn check_ids(&self, settings: &Settings) -> Result<()> {
        ensure!(
            !settings.pads.iter().any(|pad| self.is_temporary(pad.id)),
            "網站識別碼不正確"
        );
        Ok(())
    }

    pub fn close(&mut self, settings: &Settings, id: u64) -> Option<(Pad, usize)> {
        let removed = self.remove(id);
        if self.current(settings).is_none() {
            self.selected = self.temporary.last().map(|p| p.id);
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::SettingsStore;

    #[test]
    fn temporary_selection_never_enters_settings_even_on_unrelated_saves() {
        let mut settings = Settings::default().add("example.org").unwrap();
        let mut session = Session::default();
        let id = session
            .open(&settings, "https://docs.test/?q=private")
            .unwrap();
        let root = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(root.path()).unwrap();
        settings.width = 730.;
        settings.pinned = true;
        settings.language = crate::i18n::Language::TraditionalChinese;
        store.save(&settings).unwrap();
        assert_eq!(session.current(&settings), Some(id));
        let reopened = store.load().unwrap();
        assert_eq!(reopened.active, Some(1));
        assert_eq!(reopened.next_id, 2);
        assert_eq!(reopened.pads[0].url, "https://example.org/");
        assert!(
            !serde_json::to_string(&reopened)
                .unwrap()
                .contains("private")
        );
    }

    #[test]
    fn keeping_all_preserves_selection_zoom_and_uses_only_confirmed_urls() {
        let mut settings = Settings::default().add("example.org").unwrap();
        let mut session = Session::default();
        let a = session.open(&settings, "https://a.test/").unwrap();
        let b = session.open(&settings, "https://b.test/").unwrap();
        session.select(a, Some(b));
        session.zoom_temporary(a, 85).unwrap();
        let urls = [
            "https://a.test/current".into(),
            "https://b.test/current".into(),
        ];
        let kept = session.keep_all(&settings, &urls).unwrap();
        assert_eq!(kept.active, Some(2));
        assert_eq!(kept.pads[1].url, urls[0]);
        assert_eq!(kept.pads[2].url, urls[1]);
        assert_eq!(kept.site(2).zoom, Some(85));
        assert_eq!(kept.site(3), SitePreferences::default());
        assert!(session.keep_all(&settings, &urls[..1]).is_err());
        assert!(
            session
                .keep_all(&settings, &[urls[0].clone(), "file:///tmp".into()])
                .is_err()
        );
        session.select(1, Some(a));
        assert_eq!(session.keep_all(&settings, &urls).unwrap().active, Some(1));
        while settings.pads.len() < 19 {
            settings = settings.add("example.com").unwrap();
        }
        assert!(session.keep_all(&settings, &urls).is_err());
        assert_eq!(settings.next_id, 20);
        assert_eq!(session.temporary.len(), 2);
    }

    #[test]
    fn keeping_an_active_or_previous_tab_preserves_switch_history() {
        let mut settings = Settings::default().add("a.test").unwrap();
        let mut session = Session::default();
        let id = session.open(&settings, "https://b.test/").unwrap();
        session.zoom_temporary(id, 85).unwrap();
        assert_eq!(session.zoom(&settings, id), 85);
        settings = settings.add("b.test").unwrap();
        session.promote(id, 2);
        assert_eq!(session.previous, Some(1));
        assert_eq!(session.current(&settings), Some(2));
        assert_eq!(session.zoom(&settings, id), 100);
        let id = session.open(&settings, "https://c.test/").unwrap();
        let other = session.open(&settings, "https://d.test/").unwrap();
        session.promote(id, 3);
        assert_eq!(session.previous, Some(3));
        assert_eq!(session.current(&settings), Some(other));
    }

    #[test]
    fn capacity_url_validation_and_restore_do_not_evict_or_reuse_tabs() {
        let mut settings = Settings::default();
        for n in 0..20 {
            settings = settings.add(&format!("s{n}.example")).unwrap();
        }
        let mut tabs = Session::default();
        for address in [
            "about:blank",
            "data:,x",
            "https://x:y@site.test",
            "https://site.test/\n",
        ] {
            assert!(tabs.open(&settings, address).is_err());
        }
        for _ in 0..MAX_TEMPORARY {
            tabs.open(&settings, "https://site.test/").unwrap();
        }
        let current = tabs.current(&settings).unwrap();
        assert!(tabs.open(&settings, "https://other.test/").is_err());
        assert_eq!(tabs.current(&settings), Some(current));
        let (pad, position) = tabs.close(&settings, current).unwrap();
        assert_ne!(tabs.current(&settings), Some(current));
        let new_id = tabs.open(&settings, "https://other.test/").unwrap();
        assert_ne!(new_id, current);
        assert!(tabs.restore(&settings, pad.clone(), position).is_err());
        tabs.close(&settings, new_id);
        tabs.restore(&settings, pad, position).unwrap();
        assert_eq!(tabs.current(&settings), Some(current));
        assert!(settings.add("extra.test").is_err());
        assert!(tabs.check_ids(&settings).is_ok());
    }

    #[test]
    fn closing_a_background_tab_does_not_change_the_selection() {
        let settings = Settings::default().add("example.org").unwrap();
        let mut session = Session::default();
        let a = session.open(&settings, "https://docs.test/a").unwrap();
        let b = session.open(&settings, "https://docs.test/b").unwrap();
        session.close(&settings, a);
        assert_eq!(session.current(&settings), Some(b));
        session.close(&settings, b);
        assert_eq!(session.current(&settings), settings.active);
        assert!(session.previous.is_none());
    }
}
