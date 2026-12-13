//! 匯入只在使用者按下按鈕後讀檔。背景工作與每一頁都綁定相同批次。
use super::{App, Event};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use sliderust::{
    bookmarks::{self, Bookmark},
    model::MAX_PADS,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

const PAGE_SIZE: usize = 120;

#[derive(Default)]
pub(super) struct ImportSession {
    batch: u32,
    cancel: Option<Arc<AtomicBool>>,
    gate: Arc<Mutex<()>>,
    pub candidates: Vec<Bookmark>,
    received: bool,
    sent: usize,
}

impl ImportSession {
    fn begin(&mut self) -> Result<(u32, Arc<AtomicBool>)> {
        self.clear();
        self.batch = self.batch.checked_add(1).context("識別碼已用盡")?;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        Ok((self.batch, cancel))
    }

    pub(super) fn clear(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.candidates = Vec::new();
        self.received = false;
        self.sent = 0;
    }

    pub(super) fn cancel(&mut self, batch: u32) {
        if self.active(batch) {
            self.clear();
        }
    }

    fn active(&self, batch: u32) -> bool {
        self.cancel.is_some() && self.batch == batch
    }

    fn accept(&mut self, batch: u32, result: Result<Vec<Bookmark>>) -> Result<bool> {
        if !self.active(batch) || self.received {
            return Ok(false);
        }
        self.candidates = result?;
        self.received = true;
        Ok(true)
    }

    pub(super) fn batch(&self) -> u32 {
        self.batch
    }

    pub(super) fn ready(&self) -> bool {
        self.received && self.sent == self.candidates.len()
    }

    fn select(&self, batch: u32, indices: &[usize]) -> Result<Vec<Bookmark>> {
        ensure!(
            self.active(batch) && self.ready() && !indices.is_empty() && indices.len() <= MAX_PADS,
            "候選清單已過期，請重新開啟匯入畫面"
        );
        bookmarks::select(&self.candidates, indices)
    }

    fn page(&mut self, batch: u32, offset: usize) -> Option<&[Bookmark]> {
        if !self.active(batch)
            || !self.received
            || offset != self.sent
            || (offset != 0 && self.ready())
        {
            return None;
        }
        self.sent = (offset + PAGE_SIZE).min(self.candidates.len());
        Some(&self.candidates[offset..self.sent])
    }
}

impl App {
    pub(super) fn show_import(&mut self) -> Result<()> {
        let root = match &self.chrome_root {
            Some(root) => root.clone(),
            None => bookmarks::chrome_root()?,
        };
        let (batch, cancel) = self.imports.begin()?;
        let gate = self.imports.gate.clone();
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("bookmarks".into())
            .spawn(move || {
                // 新工作等舊 JSON 解析釋放記憶體。取消不阻塞主執行緒。
                let _guard = gate.lock().unwrap_or_else(|poison| poison.into_inner());
                let cancelled = || cancel.load(Ordering::Relaxed);
                if cancelled() {
                    return;
                }
                let result = bookmarks::collect_cancellable(&root, cancelled);
                if !cancelled() {
                    let _ = proxy.send_event(Event::ImportLoaded(batch, result));
                }
            })
            .context("無法啟動書籤匯入")?;
        self.focus_chrome(&format!("window.beginImport({batch})"), true)
    }

    pub(super) fn import_loaded(
        &mut self,
        batch: u32,
        result: Result<Vec<Bookmark>>,
    ) -> Result<()> {
        match self.imports.accept(batch, result) {
            Ok(false) => Ok(()),
            Ok(true) => self.import_page(batch, 0),
            Err(error) => {
                self.imports.clear();
                self.chrome
                    .evaluate_script(&format!("window.failImport({batch})"))?;
                Err(error)
            }
        }
    }

    pub(super) fn import_page(&mut self, batch: u32, offset: usize) -> Result<()> {
        let Some(page) = self.imports.page(batch, offset) else {
            return Ok(());
        };
        let entries: Vec<_> = page
            .iter()
            .map(|bookmark| {
                json!({
                    "title": bookmark.title,
                    "url": bookmark.url,
                    "added": self.settings.pads.iter().any(|pad| pad.url == bookmark.url),
                })
            })
            .collect();
        let payload = json!({
            "batch": batch, "offset": offset, "entries": entries, "more": !self.imports.ready(),
            "remaining": MAX_PADS.saturating_sub(self.settings.pads.len()),
        });
        self.chrome
            .evaluate_script(&format!("window.receiveImport({payload})"))?;
        Ok(())
    }

    pub(super) fn import(&mut self, batch: u32, indices: &[usize]) -> Result<()> {
        let selected = self.imports.select(batch, indices)?;
        self.commit(self.settings.import(&selected)?)?;
        self.imports.clear();
        self.home = true;
        self.overlay = false;
        self.chrome.evaluate_script("window.closeOverlay()")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_worker_page_cancel_and_submit_cannot_reuse_indices() {
        let mut session = ImportSession::default();
        let (old, cancel) = session.begin().unwrap();
        let (new, _) = session.begin().unwrap();
        assert!(cancel.load(Ordering::Relaxed));
        let entry = Bookmark {
            title: "One".into(),
            url: "https://one.example/".into(),
        };
        assert!(!session.accept(old, Ok(vec![entry.clone()])).unwrap());
        assert!(session.page(new, 0).is_none());
        assert!(
            session
                .accept(new, Ok(vec![entry.clone(); PAGE_SIZE + 3]))
                .unwrap()
        );
        session.cancel(old);
        assert!(session.page(old, 0).is_none());
        assert!(session.page(new, PAGE_SIZE).is_none());
        assert_eq!(session.page(new, 0).unwrap().len(), PAGE_SIZE);
        assert!(session.page(new, 0).is_none());
        assert!(session.select(new, &[0]).is_err());
        assert_eq!(session.page(new, PAGE_SIZE).unwrap().len(), 3);
        assert!(session.select(old, &[0]).is_err());
        assert!(session.select(new, &[PAGE_SIZE + 3]).is_err());
        assert!(session.select(new, &[0; 21]).is_err());
        assert_eq!(session.select(new, &[0]).unwrap(), [entry]);
        session.clear();
        assert!(session.select(new, &[0]).is_err());
        assert!(!session.accept(new, Ok(vec![])).unwrap());
    }
}
