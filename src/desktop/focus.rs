//! 暫時固定與簡報狀態只活在行程內。長期停用邊緣沿用既有的 hot_edge 設定。
use super::{App, native};
use anyhow::Result;
use sliderust::{
    edge::{EdgeSchedule, FocusMode, outer_edge},
    panel::{Activity, Frame, OpenedBy},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Pointer {
    pub schedule: EdgeSchedule,
    screens: Vec<Frame>,
    checked: Option<Instant>,
}

impl Pointer {
    fn at_edge(&mut self, now: Instant, mouse: (f64, f64), side: sliderust::model::Side) -> bool {
        if self
            .checked
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(1))
        {
            self.screens = native::screens()
                .into_iter()
                .map(|(full, _)| full)
                .collect();
            self.checked = Some(now);
        }
        outer_edge(&self.screens, mouse, side)
    }
}

impl App {
    pub(super) fn activity(&self, now: Instant) -> Activity {
        Activity {
            probing: self.smoke,
            animating: self.animation.is_some()
                || self.pointer_resize.is_some()
                || self.resize_origin.is_some(),
            visible: self.visible,
            hot_edge: self.focus.edge_enabled(self.settings.hot_edge, now),
        }
    }

    pub(super) fn update_focus_menu(&self) {
        self.menu_labels.set_focus(
            self.settings.language,
            self.settings.hot_edge,
            self.settings.pinned,
            &self.focus,
        );
    }

    pub(super) fn update_pointer(&mut self, now: Instant) -> Result<()> {
        if self.focus.expire(now) {
            self.update_focus_menu();
            self.render()?;
        }
        let activity = self.activity(now);
        if (!activity.visible && !activity.hot_edge)
            || self
                .pointer
                .schedule
                .next_sample(activity, now, self.edge.deadline())
                > now
        {
            return Ok(());
        }
        let mouse = native::mouse();
        let mouse = self
            .standby
            .as_mut()
            .map_or(mouse, |probe| probe.sample(now, mouse));
        self.pointer.schedule.sample(mouse, now);
        let at_edge = self.pointer.at_edge(now, mouse, self.settings.side);
        if self.edge.update(at_edge && activity.hot_edge, now) && !self.visible {
            // 觸發前再查一次實際配置，避免插拔外接螢幕後短暫沿用過期邊界。
            self.pointer.checked = None;
            if self.pointer.at_edge(now, mouse, self.settings.side) {
                if let Some(probe) = &mut self.standby {
                    probe.opened(now);
                }
                self.show_at(OpenedBy::Edge, mouse)?;
            }
        }
        if self.visible && !self.smoke && self.animation.is_none() {
            let held = self.settings.pinned || self.focus.pin_once || self.overlay;
            if self
                .auto_hide
                .update(self.frame.contains(mouse), at_edge, held, now)
            {
                self.hide();
            }
        }
        Ok(())
    }

    pub(super) fn reset_edge(&mut self) {
        self.edge = Default::default();
        self.pointer = Pointer::default();
        self.update_focus_menu();
    }
}

pub(super) fn focus_labels(focus: &FocusMode, hot_edge: bool) -> [(&'static str, &'static str); 4] {
    [
        (
            "pause_edge",
            if focus.paused_until.is_some() {
                "恢復邊緣感應"
            } else {
                "暫停邊緣感應 30 分鐘"
            },
        ),
        (
            "hot_edge",
            if hot_edge {
                "僅用快捷鍵或選單列開啟"
            } else {
                "啟用邊緣開啟"
            },
        ),
        (
            "pin_once",
            if focus.pin_once {
                "取消本次固定"
            } else {
                "只固定到下次收合"
            },
        ),
        (
            "presentation",
            if focus.presenting {
                "結束簡報模式"
            } else {
                "簡報模式：暫停邊緣感應"
            },
        ),
    ]
}
