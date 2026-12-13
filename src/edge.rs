//! 邊緣只在游標停止且面板收起後降低輪詢頻率，移動與停留使用原頻率。
use crate::{
    model::Side,
    panel::{Activity, Frame, POLL_TICK},
};
use std::time::{Duration, Instant};

const STILL_AFTER: Duration = Duration::from_secs(1);
const IDLE_TICK: Duration = Duration::from_millis(96);

pub fn outer_edge(screens: &[Frame], point: (f64, f64), side: Side) -> bool {
    screens.iter().any(|screen| {
        if !screen.at_edge(point, side) {
            return false;
        }
        let beyond = match side {
            Side::Left => screen.left - 0.5,
            Side::Right => screen.left + screen.width + 0.5,
        };
        !screens
            .iter()
            .any(|other| other.contains((beyond, point.1)))
    })
}

#[derive(Default)]
pub struct EdgeSchedule {
    last: Option<(f64, f64)>,
    moved: Option<Instant>,
    sampled: Option<Instant>,
}

impl EdgeSchedule {
    pub fn sample(&mut self, mouse: (f64, f64), now: Instant) {
        if self.last != Some(mouse) {
            self.last = Some(mouse);
            self.moved = Some(now);
        }
        self.sampled = Some(now);
    }

    pub fn next(
        &self,
        activity: Activity,
        now: Instant,
        dwell: Option<Instant>,
    ) -> Option<Instant> {
        let interval = activity.wake_interval()?;
        if activity.animating || activity.probing {
            return Some(now + interval);
        }
        Some(self.next_sample(activity, now, dwell))
    }

    /// AppKit 的重繪與視窗移動也會推進事件迴圈。取樣與動畫有各自的期限。
    pub fn next_sample(&self, activity: Activity, now: Instant, dwell: Option<Instant>) -> Instant {
        let still = self
            .moved
            .is_some_and(|moved| now.duration_since(moved) >= STILL_AFTER);
        let interval = if still && dwell.is_none() && !activity.visible {
            IDLE_TICK
        } else {
            POLL_TICK
        };
        let next = self.sampled.map_or(now, |sampled| sampled + interval);
        dwell.map_or(next, |deadline| deadline.min(next))
    }
}

#[derive(Default)]
pub struct FocusMode {
    pub pin_once: bool,
    pub presenting: bool,
    pub paused_until: Option<Instant>,
}

impl FocusMode {
    pub fn edge_enabled(&self, hot_edge: bool, now: Instant) -> bool {
        hot_edge && !self.presenting && self.paused_until.is_none_or(|until| now >= until)
    }

    pub fn toggle_pause(&mut self, now: Instant) {
        self.paused_until = self
            .paused_until
            .filter(|until| *until > now)
            .is_none()
            .then(|| now + Duration::from_secs(30 * 60));
    }

    pub fn expire(&mut self, now: Instant) -> bool {
        if self.paused_until.is_some_and(|until| now >= until) {
            self.paused_until = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_expiry_and_the_saved_setting_are_independent() {
        let now = Instant::now();
        let mut focus = FocusMode::default();
        focus.toggle_pause(now);
        assert!(!focus.edge_enabled(true, now));
        focus.presenting = true;
        assert!(!focus.expire(now + Duration::from_secs(1799)));
        assert!(focus.expire(now + Duration::from_secs(1800)));
        assert!(!focus.edge_enabled(true, now + Duration::from_secs(1800)));
        focus.presenting = false;
        assert!(!focus.edge_enabled(false, now));
        assert!(focus.edge_enabled(true, now));
        focus.toggle_pause(now);
        focus.toggle_pause(now);
        assert!(focus.edge_enabled(true, now));
    }
}
