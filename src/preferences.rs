//! 個別網站偏好以永久 ID 索引。舊版保留不認識的頂層欄位，Pad 結構不變。
use crate::model::{SLEEP_MINUTES, Settings};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SitePreferences {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sleep: Option<u16>,
}

impl SitePreferences {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.width.is_none_or(|pt| (360..=960).contains(&pt)),
            "側欄寬度超出範圍"
        );
        ensure!(
            self.zoom.is_none_or(|scale| (50..=200).contains(&scale)),
            "縮放比例須為 50% 至 200%"
        );
        ensure!(
            self.sleep
                .is_none_or(|minutes| SLEEP_MINUTES.contains(&minutes)),
            "休眠時間不支援"
        );
        Ok(())
    }
}

impl Settings {
    pub fn site(&self, id: u64) -> SitePreferences {
        self.site_preferences.get(&id).copied().unwrap_or_default()
    }

    pub fn with_site(&self, id: u64, preferences: SitePreferences) -> Result<Self> {
        ensure!(self.pads.iter().any(|pad| pad.id == id), "網站不存在");
        preferences.validate()?;
        let mut updated = self.clone();
        if preferences == SitePreferences::default() {
            updated.site_preferences.remove(&id);
        } else {
            updated.site_preferences.insert(id, preferences);
        }
        Ok(updated)
    }

    pub fn panel_width(&self, id: Option<u64>) -> f64 {
        id.and_then(|id| self.site(id).width)
            .map_or(self.width, f64::from)
    }

    pub fn resized(&self, id: Option<u64>, width: f64) -> Result<Self> {
        ensure!((360.0..=960.0).contains(&width), "側欄寬度超出範圍");
        if let Some(id) = id
            && self.site(id).width.is_some()
        {
            return self.with_site(
                id,
                SitePreferences {
                    width: Some(width.round() as u16),
                    ..self.site(id)
                },
            );
        }
        Ok(Self {
            width,
            ..self.clone()
        })
    }

    pub fn sleep_minutes(&self, id: u64) -> u16 {
        if self.sleep_after_minutes == 0 {
            return 0;
        }
        self.site(id).sleep.unwrap_or(self.sleep_after_minutes)
    }
}

/// 只合併「最後使用的常用網站」。不排入設定副本，寫入時永遠取當前值。
#[derive(Default)]
pub struct SelectionSave {
    first: Option<Instant>,
    deadline: Option<Instant>,
}

impl SelectionSave {
    pub fn select(&mut self, settings: &mut Settings, id: u64, now: Instant) -> Result<()> {
        ensure!(settings.pads.iter().any(|p| p.id == id), "網站不存在");
        if settings.active != Some(id) {
            settings.active = Some(id);
            let first = *self.first.get_or_insert(now);
            self.deadline =
                Some((now + Duration::from_millis(350)).min(first + Duration::from_secs(2)));
        }
        Ok(())
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_a_site_keeps_the_default_for_home_other_sites_and_temporary_tabs() {
        let settings = Settings::default()
            .add("a.test")
            .unwrap()
            .add("b.test")
            .unwrap();
        let custom = settings
            .with_site(
                1,
                SitePreferences {
                    width: Some(800),
                    ..Default::default()
                },
            )
            .unwrap();
        let resized = custom.resized(Some(1), 721.9).unwrap();
        assert_eq!(resized.panel_width(Some(1)), 722.);
        for id in [None, Some(2), Some(900)] {
            assert_eq!(resized.panel_width(id), settings.width);
        }
        let defaults = resized.resized(Some(2), 640.).unwrap();
        assert_eq!(defaults.panel_width(Some(1)), 722.);
        assert_eq!(defaults.panel_width(None), 640.);
        assert!(defaults.resized(Some(1), f64::NAN).is_err());
        assert!(defaults.resized(Some(1), 1300.).is_err());
    }

    #[test]
    fn coalescing_is_bounded_and_only_applies_to_real_selections() {
        let now = Instant::now();
        let mut settings = Settings::default()
            .add("a.test")
            .unwrap()
            .add("b.test")
            .unwrap();
        let mut writes = SelectionSave::default();
        writes.select(&mut settings, 2, now).unwrap();
        assert_eq!(writes.deadline(), None);
        for i in 0..20 {
            writes
                .select(
                    &mut settings,
                    1 + i % 2,
                    now + Duration::from_millis(100 * i),
                )
                .unwrap();
        }
        assert_eq!(settings.active, Some(2));
        assert_eq!(writes.deadline(), Some(now + Duration::from_secs(2)));
        writes.clear();
        assert!(writes.select(&mut settings, 3, now).is_err());
        assert_eq!(writes.deadline(), None);
        assert_eq!(settings.active, Some(2));
    }

    #[test]
    fn preferences_apply_by_id_and_never_override_global_sleep_disable() {
        let settings = Settings::default()
            .add("a.test")
            .unwrap()
            .add("b.test")
            .unwrap();
        let pref = SitePreferences {
            zoom: Some(85),
            width: Some(700),
            sleep: Some(30),
        };
        let mut settings = settings.with_site(2, pref).unwrap().move_pad(2, 0).unwrap();
        assert_eq!(settings.sleep_minutes(2), 30);
        assert_eq!(settings.sleep_minutes(1), 15);
        settings.sleep_after_minutes = 0;
        assert_eq!(settings.sleep_minutes(2), 0);
        assert_eq!(settings.site(2), pref);
        let encoded = serde_json::to_value(&settings).unwrap();
        assert_eq!(encoded["pads"][0].as_object().unwrap().len(), 3);
        assert_eq!(encoded["site_preferences"]["2"]["width"], 700);
        let restored: Settings = serde_json::from_value(encoded).unwrap();
        assert_eq!(restored, settings);
        assert_eq!(
            restored.remove(2).unwrap().site(2),
            SitePreferences::default()
        );
        assert!(settings.with_site(3, pref).is_err());
    }
}
