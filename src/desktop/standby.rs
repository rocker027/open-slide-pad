//! 量測使用原生事件迴圈，僅將取樣座標換成可重現的路徑。
//! 不移動實體滑鼠、不讀取個人網站、不註冊快捷鍵。
use anyhow::{Context, Result};
use sliderust::panel::Frame;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    Motion,
    Off,
    Cross,
    Cycles,
    Pinned,
}

pub(super) struct Probe {
    mode: Mode,
    pub end: Instant,
    start: Instant,
    polls: usize,
    target: (f64, f64),
    opened: Vec<u128>,
    shown: Vec<u128>,
    closed: usize,
    motion: Option<Instant>,
}

impl Probe {
    pub fn new(arguments: &[String]) -> Result<Option<Self>> {
        let Some(index) = arguments.iter().position(|a| a == "--standby-smoke-test") else {
            return Ok(None);
        };
        let mode = match arguments.get(index + 1).map(String::as_str) {
            Some("idle") => Mode::Idle,
            Some("motion") => Mode::Motion,
            Some("off") => Mode::Off,
            Some("cross") => Mode::Cross,
            Some("cycles") => Mode::Cycles,
            Some("pinned") => Mode::Pinned,
            _ => anyhow::bail!("量測模式不正確"),
        };
        let start = Instant::now() + Duration::from_secs(5);
        let seconds = if matches!(mode, Mode::Cross | Mode::Cycles) {
            16
        } else {
            60
        };
        Ok(Some(Self {
            mode,
            end: start + Duration::from_secs(seconds),
            start,
            polls: 0,
            target: (300., 200.),
            opened: vec![],
            shown: vec![],
            closed: 0,
            motion: (mode == Mode::Cycles).then_some(start),
        }))
    }

    pub fn next_motion(&self, now: Instant) -> Option<Instant> {
        self.motion.filter(|at| *at > now)
    }

    pub fn moved(&mut self, now: Instant) -> bool {
        let Some(at) = self.motion.filter(|at| *at <= now) else {
            return false;
        };
        self.motion = Some(at + Duration::from_secs(2));
        true
    }

    pub fn enabled(&self) -> bool {
        self.mode != Mode::Off
    }

    pub fn pinned(&self) -> bool {
        self.mode == Mode::Pinned
    }

    pub fn prepare(&mut self, screens: &[Frame]) -> Result<()> {
        if self.mode == Mode::Cross {
            self.target = seam(screens).context("跨螢幕量測需要左右相鄰的螢幕")?;
        } else if self.mode == Mode::Cycles {
            let right = screens
                .iter()
                .max_by(|a, b| (a.left + a.width).total_cmp(&(b.left + b.width)))
                .context("找不到螢幕")?;
            self.target = (
                right.left + right.width - 1.,
                right.bottom + right.height * 0.5,
            );
        }
        Ok(())
    }

    pub fn sample(&mut self, now: Instant, actual: (f64, f64)) -> (f64, f64) {
        std::hint::black_box(actual);
        if now >= self.start && now < self.end {
            self.polls += 1;
        }
        let (x, y) = self.target;
        let time = now.saturating_duration_since(self.start).as_millis();
        match self.mode {
            Mode::Motion => (x + (self.polls % 160) as f64, y),
            // 每半秒來回跨越相鄰螢幕，先停在接縫超過 180ms，再移到另一側。
            Mode::Cross => (
                x + [-80., -1., 1., 80., 1., -1.][((time / 300) % 6) as usize],
                y,
            ),
            Mode::Cycles if now >= self.start && time % 2000 < 550 => (x, y),
            Mode::Cycles => {
                // 交替測量游標靜止後與移動中的反應時間。
                let offset = if (time / 2000).is_multiple_of(2) {
                    (self.polls % 100) as f64
                } else {
                    0.
                };
                (x - 700. - offset, y)
            }
            _ => (x, y),
        }
    }

    pub fn opened(&mut self, now: Instant) {
        self.opened
            .push(now.saturating_duration_since(self.start).as_millis() % 2000);
    }

    pub fn animated(&mut self, now: Instant, opening: bool) {
        if opening {
            self.shown
                .push(now.saturating_duration_since(self.start).as_millis() % 2000);
        } else {
            self.closed += 1;
        }
    }

    pub fn finish(&self) -> bool {
        let seconds = (self.end - self.start).as_secs();
        println!("STANDBY seconds={seconds} polls={}", self.polls);
        if matches!(self.mode, Mode::Cross | Mode::Cycles) {
            println!(
                "EDGE {}",
                serde_json::json!({
                    "trigger_ms":self.opened, "visible_ms":self.shown,"closed":self.closed
                })
            );
        }
        if self.mode == Mode::Cycles {
            self.opened.len() == 8
                && self.shown.len() == 8
                && self.closed == 8
                && self.opened.iter().all(|ms| *ms >= 180)
        } else {
            self.opened.is_empty()
        }
    }
}

fn seam(screens: &[Frame]) -> Option<(f64, f64)> {
    screens.iter().find_map(|a| {
        screens.iter().find_map(|b| {
            let bottom = a.bottom.max(b.bottom);
            let top = (a.bottom + a.height).min(b.bottom + b.height);
            ((a.left + a.width - b.left).abs() < 0.5 && top > bottom)
                .then_some((b.left, (bottom + top) / 2.))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn travel_requires_a_real_shared_vertical_edge() {
        let main = Frame {
            width: 1440.,
            height: 900.,
            ..Default::default()
        };
        let mut second = Frame {
            left: 1440.,
            bottom: 260.,
            ..main
        };
        assert_eq!(seam(&[second, main]), Some((1440., 580.)));
        second.bottom = 900.;
        assert_eq!(seam(&[main, second]), None);
        assert_eq!(seam(&[main]), None);
    }
}
