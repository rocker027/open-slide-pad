//! 常用網站的縮放、寬度與休眠。臨時頁只有本次縮放，不會建立設定項目。
use super::App;
use anyhow::{Context, Result};
use sliderust::preferences::SitePreferences;
use std::time::Instant;

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zoom {
    In,
    Out,
    Reset,
}

impl Zoom {
    fn apply(self, percent: u16) -> u16 {
        match self {
            Self::In => (percent + 10).min(200),
            Self::Out => percent.saturating_sub(10).max(50),
            Self::Reset => 100,
        }
    }
}

impl App {
    pub(super) fn width_site(&self) -> Option<u64> {
        if self.home { None } else { self.current_id() }
    }

    pub(super) fn update_width(&mut self) -> Result<()> {
        if self.resize_origin.is_some() || !self.visible {
            return Ok(());
        }
        let desired = self.screen.panel(
            self.settings.panel_width(self.width_site()),
            self.settings.height,
            self.settings.top_offset,
            self.settings.side,
        );
        if (desired.width - self.frame.width).abs() > 0.5 {
            self.reposition()?;
        }
        Ok(())
    }

    fn apply_zoom(&self, id: u64, percent: u16) -> Result<()> {
        if let Some(pad) = self.pads.get(&id) {
            pad.view.zoom(f64::from(percent) / 100.)?;
        }
        Ok(())
    }

    pub(super) fn save_site(
        &mut self,
        id: u64,
        title: Option<&str>,
        preferences: SitePreferences,
    ) -> Result<()> {
        let mut updated = self.settings.with_site(id, preferences)?;
        if let Some(title) = title {
            updated = updated.rename(id, title)?;
        }
        let before = self.session.zoom(&self.settings, id);
        let after = preferences.zoom.unwrap_or(100);
        if before != after {
            self.apply_zoom(id, after)?;
        }
        if let Err(error) = self.commit(updated) {
            if before != after {
                self.apply_zoom(id, before)?;
            }
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn zoom(&mut self, operation: Zoom) -> Result<()> {
        if self.home || self.overlay {
            return Ok(());
        }
        let id = self.current_id().context("網站不存在")?;
        let before = self.session.zoom(&self.settings, id);
        let percent = operation.apply(before);
        if percent != before {
            if self.session.is_temporary(id) {
                self.apply_zoom(id, percent)?;
                self.session.zoom_temporary(id, percent)?;
            } else {
                let preferences = SitePreferences {
                    zoom: (percent != 100).then_some(percent),
                    ..self.settings.site(id)
                };
                self.save_site(id, None, preferences)?;
            }
        }
        self.notice(&format!("{}%", percent));
        Ok(())
    }

    pub(super) fn pause_sleep(&mut self, id: u64) -> Result<()> {
        let pad = self.pads.get_mut(&id).context("網站尚未開啟或已休眠")?;
        let now = Instant::now();
        let pause = !pad.sleep.paused(now);
        pad.sleep.pause(now, pause);
        self.notice(if pause {
            "已暫停此分頁休眠 30 分鐘"
        } else {
            "已恢復分頁休眠"
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_zoom_clamps_and_resets() {
        assert_eq!(Zoom::In.apply(199), 200);
        assert_eq!(Zoom::Out.apply(50), 50);
        assert_eq!(Zoom::Out.apply(95), 85);
        assert_eq!(Zoom::Reset.apply(85), 100);
    }
}
