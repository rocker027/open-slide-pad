//! 網站圖示按來源共用，獨立於網站資料和使用者設定。
mod cache;
mod image;
mod network;
use super::{App, Event, browser::Source};
use objc2::{rc::Retained, rc::autoreleasepool};
use objc2_foundation::NSURLSessionDataTask;
use sliderust::model::{Pad, web_url};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tao::event_loop::EventLoopProxy;

const MAX_DOWNLOAD: usize = 256 * 1024;
const MAX_CONCURRENT: usize = 3;
const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
const CHATGPT: &str = "https://chatgpt.com";
const OPENAI_ICON: &[u8] = include_bytes!("../../resources/openai-favicon.png");

fn origin(address: &str) -> Option<String> {
    let url = web_url(address).ok()?;
    let url::Host::Domain(host) = url.host()? else {
        return None;
    };
    let valid = host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    if url.scheme() != "https"
        || url.port().is_some()
        || !valid
        || [
            "localhost",
            "local",
            "lan",
            "internal",
            "home.arpa",
            "test",
            "invalid",
            "onion",
        ]
        .iter()
        .any(|suffix| {
            host == *suffix || host.strip_suffix(suffix).is_some_and(|s| s.ends_with('.'))
        })
    {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

fn sources(pads: &[Pad]) -> HashSet<String> {
    pads.iter().filter_map(|p| origin(&p.url)).collect()
}

pub(super) struct Icons {
    path: PathBuf,
    saved: HashSet<String>,
    live: HashSet<String>,
    entries: HashMap<String, cache::Entry>,
    failures: HashMap<String, Instant>,
    queue: VecDeque<String>,
    // 已取消的工作仍占一格，收到完成事件才釋放，避免快速開關分頁時超出上限。
    active: HashMap<String, Option<Retained<NSURLSessionDataTask>>>,
    updates: RefCell<HashSet<String>>,
}

impl Icons {
    pub fn new(root: &Path, pads: &[Pad]) -> Self {
        let path = root.join("site-icons-v1.json");
        let saved = sources(pads);
        let entries = cache::load(&path, &saved).unwrap_or_default();
        Self {
            path,
            live: saved.clone(),
            saved,
            entries,
            failures: HashMap::new(),
            queue: VecDeque::new(),
            active: HashMap::new(),
            updates: RefCell::default(),
        }
    }

    pub fn sync(&mut self, pads: &[Pad], temporary: &[Pad]) {
        let saved = sources(pads);
        let mut live = saved.clone();
        live.extend(sources(temporary));
        if live == self.live && saved == self.saved {
            return;
        }
        let save = self
            .saved
            .symmetric_difference(&saved)
            .any(|site| self.entries.contains_key(site));
        self.updates
            .get_mut()
            .extend(live.difference(&self.live).cloned());
        self.updates.get_mut().retain(|site| live.contains(site));
        self.entries.retain(|site, _| live.contains(site));
        self.failures.retain(|site, _| live.contains(site));
        self.queue.retain(|site| live.contains(site));
        for (site, task) in &mut self.active {
            if !live.contains(site)
                && let Some(task) = task.take()
            {
                task.cancel();
            }
        }
        self.live = live;
        self.saved = saved;
        if save {
            self.persist();
        }
    }

    fn persist(&self) {
        // 圖示可隨時重建，不讓磁碟錯誤中斷導覽或影響 settings.json。
        let _ = cache::save(&self.path, &self.saved, &self.entries);
    }

    fn enqueue(&mut self, start: &str, loaded: &str, now: Instant) {
        let Some(site) = origin(loaded) else { return };
        if origin(start).as_ref() != Some(&site)
            || !self.live.contains(&site)
            || self.entries.get(&site).is_some_and(cache::Entry::fresh)
            || self
                .failures
                .get(&site)
                .is_some_and(|then| now.saturating_duration_since(*then) < RETRY_AFTER)
            || self.queue.contains(&site)
            || self.active.get(&site).is_some_and(Option::is_some)
        {
            return;
        }
        self.queue.push_back(site);
    }

    fn next(&mut self) -> Option<String> {
        if self.active.len() >= MAX_CONCURRENT {
            return None;
        }
        let i = self
            .queue
            .iter()
            .position(|site| !self.active.contains_key(site))?;
        self.queue.remove(i)
    }

    pub fn pump(&mut self, proxy: &EventLoopProxy<Event>) {
        while let Some(site) = self.next() {
            let sender = proxy.clone();
            let key = site.clone();
            let task = network::download(format!("{site}/favicon.ico"), move |body| {
                let png = autoreleasepool(|_| body.as_deref().and_then(image::normalize));
                let _ = sender.send_event(Event::SiteIcon { site: key, png });
            });
            self.active.insert(site, task);
        }
    }

    pub fn complete(&mut self, site: String, png: Option<String>) {
        if !matches!(self.active.remove(&site), Some(Some(_))) || !self.live.contains(&site) {
            return;
        }
        if let Some(png) = png {
            self.failures.remove(&site);
            self.entries.insert(site.clone(), cache::Entry::new(png));
            if self.saved.contains(&site) {
                self.persist();
            }
            self.updates.get_mut().insert(site);
        } else {
            self.failures.insert(site, Instant::now());
        }
    }

    pub fn replay(&mut self) {
        self.updates.get_mut().clone_from(&self.live);
    }

    // 面板先收到對應分頁再套用圖示。載入進度或標題變動時不重送圖片。
    pub fn append_updates(&self, script: &mut String) {
        for site in self.updates.borrow_mut().drain() {
            let png = self
                .entries
                .get(&site)
                .map(|entry| entry.png.clone())
                .or_else(|| {
                    (site == CHATGPT)
                        .then(|| image::normalize(OPENAI_ICON))
                        .flatten()
                });
            if let Some(png) = png {
                script.push_str(&format!(
                    ";window.setSiteIcon({},{})",
                    serde_json::json!(site),
                    serde_json::json!(png)
                ));
            }
        }
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        for task in self.active.values().flatten() {
            task.cancel();
        }
    }
}

impl App {
    pub(super) fn request_icon(&mut self, source: Source) {
        let Some((&id, pad)) = self
            .pads
            .iter()
            .find(|(_, p)| p.navigation.source() == source)
        else {
            return;
        };
        let start = if self.session.is_temporary(id) {
            &pad.address
        } else if let Some(saved) = self.settings.pads.iter().find(|p| p.id == id) {
            &saved.url
        } else {
            return;
        };
        self.icons.enqueue(start, &pad.address, Instant::now());
        self.icons.pump(&self.proxy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(id: u64, url: &str) -> Pad {
        Pad {
            id,
            title: "Fixture".into(),
            url: url.to_string(),
        }
    }

    #[test]
    fn discovery_is_lazy_same_origin_deduplicated_and_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let site = "https://docs.example.org";
        let other = "https://other.example.org";
        let saved = [pad(1, site), pad(2, other)];
        let mut icons = Icons::new(dir.path(), &saved);
        let now = Instant::now();
        assert_eq!(icons.next(), None);
        icons.enqueue(site, other, now);
        icons.enqueue(other, site, now);
        assert_eq!(icons.next(), None, "轉址不能代替另一個捷徑預取");
        icons.enqueue(site, &format!("{site}/private?secret=yes"), now);
        icons.enqueue(site, site, now);
        assert_eq!(icons.next().as_deref(), Some(site));
        assert_eq!(icons.next(), None);
        icons.failures.insert(site.into(), now);
        icons.enqueue(site, site, now);
        assert_eq!(icons.next(), None);
        icons.enqueue(site, site, now + RETRY_AFTER);
        for i in 0..MAX_CONCURRENT {
            icons.active.insert(i.to_string(), None);
        }
        assert_eq!(icons.next(), None);
        icons.active.clear();
        assert_eq!(icons.next().as_deref(), Some(site));
        icons.enqueue(other, other, now);
        icons.sync(&saved[..1], &[]);
        assert_eq!(icons.next(), None);
        icons.active.insert(other.into(), None);
        icons.sync(&saved, &[]);
        icons.complete(other.into(), Some("late".into()));
        assert!(!icons.entries.contains_key(other));
        assert!(!icons.path.exists());
    }

    #[test]
    fn temporary_cache_is_promoted_on_keep_and_replayed_without_network() {
        let dir = tempfile::tempdir().unwrap();
        let site = "https://docs.example.org";
        let temp = [pad(1, &format!("{site}/item?q=secret"))];
        let mut icons = Icons::new(dir.path(), &[]);
        icons.sync(&[], &temp);
        icons.entries.insert(
            site.into(),
            cache::Entry::new(image::normalize(OPENAI_ICON).unwrap()),
        );
        icons.persist();
        assert!(!icons.path.exists());
        icons.sync(&temp, &[]);
        let bytes = std::fs::read_to_string(&icons.path).unwrap();
        assert!(bytes.contains(site) && !bytes.contains("secret"));
        let mut restored = Icons::new(dir.path(), &temp);
        restored.enqueue(site, site, Instant::now());
        assert_eq!(restored.next(), None);
        restored.replay();
        let mut js = String::new();
        restored.append_updates(&mut js);
        assert!(js.contains("window.setSiteIcon") && js.contains("iVBORw0KGgo"));
        let length = js.len();
        restored.append_updates(&mut js);
        assert_eq!(js.len(), length);
        restored.sync(&[], &[]);
        assert_eq!(std::fs::read_to_string(&icons.path).unwrap(), "{}");
    }

    #[test]
    fn only_standard_https_sites_without_local_names() {
        assert_eq!(
            origin("https://ExAmPlE.org:443/private?page=secret#address").as_deref(),
            Some("https://example.org")
        );
        for address in [
            "http://example.org",
            "https://example.org:8080/",
            "https://user:pass@example.org",
            "file:///tmp/pass",
            "javascript:alert(1)",
            "https://localhost",
            "https://router",
            "https://app.localhost",
            "https://docs.home.arpa",
            "https://test.local",
            "https://office.internal",
            "https://box.lan",
            "https://127.1",
            "https://169.254.1.1",
            "https://[::1]",
            "https://[fe80::1]",
            "https://[::ffff:127.0.0.1]/",
            "https://2130706433",
            "https://x.local.",
            "https://-malformed.example.org",
            "https://docs..example.org",
        ] {
            assert_eq!(origin(address), None, "{address}");
        }
    }
}
