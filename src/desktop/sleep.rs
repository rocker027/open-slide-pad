//! 保存原生会话快照，释放后台 WebView；快照只留在本次进程内。
use super::{App, browser, pad::BrowserPad};
use anyhow::{Context, Result};
use objc2::{rc::Retained, runtime::AnyObject};
use sliderust::{
    load::LoadWatch,
    model::web_url,
    sleep::{SleepTimer, keep_awake},
};
use std::time::Instant;
use wry::WebViewExtMacOS;

pub(super) struct SleepingPad {
    state: Retained<AnyObject>,
    pub(super) address: String,
    pub(super) title: String,
}

impl App {
    pub(super) fn keeps_pad_awake(&self, id: u64) -> bool {
        keep_awake(
            self.current_id() == Some(id),
            self.visible,
            self.settings.sleep_when_hidden,
        )
    }

    pub(super) fn update_sleep_timers(&mut self, now: Instant) {
        let active = self.current_id();
        for (id, pad) in &mut self.pads {
            pad.sleep.update(
                keep_awake(
                    active == Some(*id),
                    self.visible,
                    self.settings.sleep_when_hidden,
                ),
                now,
            );
        }
    }

    pub(super) fn live_view_mut(&mut self, source: browser::Source) -> Option<&mut BrowserPad> {
        self.pads
            .values_mut()
            .find(|pad| pad.navigation.source() == source)
    }

    pub(super) fn wake_pad(&mut self, id: u64) -> Result<()> {
        let saved = self.tab(id)?;
        let sleeping = self.sleeping.get(&id);
        let address = sleeping.map_or(&saved.url, |pad| &pad.address).clone();
        let title = sleeping.map_or(&saved.title, |pad| &pad.title).clone();
        let view_id = self.next_view_id;
        let navigation = browser::Navigation::new(view_id);
        self.next_view_id = view_id.checked_add(1).context("網頁識別碼已用盡")?;
        let size = self.content_size();
        let view = browser::build(
            &self.window,
            browser::Page {
                address: sleeping.is_none().then_some(address.as_str()),
                navigation: navigation.clone(),
            },
            self.proxy.clone(),
            size.width,
            size.height,
            self.smoke || self.standby.is_some(),
            &self.user_agent,
        )?;
        if let Some(sleeping) = sleeping {
            // state 只可能来自同一进程的 interactionState，未经序列化或外部输入。
            unsafe { view.webview().setInteractionState(Some(&sleeping.state)) };
        }
        let zoom = self.session.zoom(&self.settings, id);
        if zoom != 100 {
            view.zoom(f64::from(zoom) / 100.)?;
        }
        self.pads.insert(
            id,
            BrowserPad {
                view,
                navigation,
                sleep: SleepTimer::default(),
                title,
                address: address.clone(),
                pending: Some(address),
                load: LoadWatch::requested(),
                progress: 0.0,
                history: (false, false),
                painted: false,
                size,
            },
        );
        self.sleeping.remove(&id);
        Ok(())
    }

    pub(super) fn sleep_wake(&self, now: Instant) -> Option<Instant> {
        self.pads
            .iter()
            .filter(|(id, _)| !self.keeps_pad_awake(**id))
            .filter_map(|(id, pad)| pad.sleep.next_check(self.settings.sleep_minutes(*id), now))
            .min()
    }

    pub(super) fn sleep_background(&mut self, now: Instant) -> Result<bool> {
        let mut snapshots = Vec::new();
        let selected = self.current_id();
        for (id, pad) in &mut self.pads {
            if keep_awake(
                selected == Some(*id),
                self.visible,
                self.settings.sleep_when_hidden,
            ) || !pad.sleep.begin_check(self.settings.sleep_minutes(*id), now)
                || pad.load.failure().is_some()
            {
                continue;
            }
            let native = pad.view.webview();
            // 不終止正在載入的頁面。沒有可恢復快照時保留原 WebView。
            // SAFETY: 主執行緒讀取仍由 Wry 持有的 WebView。
            if pad.loading() {
                continue;
            }
            let Some(address) = browser::current_url(&pad.view).filter(|url| web_url(url).is_ok())
            else {
                continue;
            };
            let Some(state) = (unsafe { native.interactionState() }) else {
                continue;
            };
            snapshots.push((
                *id,
                SleepingPad {
                    state,
                    address,
                    title: pad.title.clone(),
                },
            ));
        }
        let changed = !snapshots.is_empty();
        for (id, snapshot) in snapshots {
            self.sleeping.insert(id, snapshot);
            self.pads.remove(&id);
        }
        Ok(changed)
    }
}
