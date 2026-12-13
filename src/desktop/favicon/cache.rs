//! 可丟棄的快取，與 settings.json 分開。磁碟只保存常用網站的來源和重繪後的小圖。
use super::{image, origin};
use objc2::AnyThread;
use objc2_foundation::{NSData, NSDataBase64DecodingOptions, NSString};
use serde::{Deserialize, Serialize};
use sliderust::model::MAX_PADS;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_FILE: u64 = 700 * 1024;
const MAX_AGE: u64 = 7 * 24 * 60 * 60;

#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    pub png: String,
    updated: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Entry {
    pub fn new(png: String) -> Self {
        Self {
            png,
            updated: now(),
        }
    }

    pub fn fresh(&self) -> bool {
        now()
            .checked_sub(self.updated)
            .is_some_and(|age| age < MAX_AGE)
    }

    // 快取檔也可能損毀。只准解碼小圖，重新驗證並編碼，絕不直接插入控制頁。
    fn validated(mut self) -> Option<Self> {
        if self.png.len() > 32768 || !self.png.starts_with("iVBORw0KGgo") {
            return None;
        }
        let decoded = NSData::initWithBase64EncodedString_options(
            NSData::alloc(),
            &NSString::from_str(&self.png),
            NSDataBase64DecodingOptions::empty(),
        )?;
        self.png = image::normalize(&decoded.to_vec())?;
        Some(self)
    }
}

pub(super) fn load(path: &Path, saved: &HashSet<String>) -> Option<HashMap<String, Entry>> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }
    let entries: HashMap<String, Entry> = serde_json::from_slice(&bytes).ok()?;
    if entries.len() > MAX_PADS {
        return None;
    }
    Some(
        entries
            .into_iter()
            .filter(|(site, _)| saved.contains(site) && origin(site).as_ref() == Some(site))
            .filter_map(|(site, entry)| Some((site, entry.validated()?)))
            .collect(),
    )
}

pub(super) fn save(
    path: &Path,
    saved: &HashSet<String>,
    entries: &HashMap<String, Entry>,
) -> io::Result<()> {
    let selected: HashMap<_, _> = entries
        .iter()
        .filter(|(site, _)| saved.contains(*site))
        .collect();
    if selected.is_empty() && !path.exists() {
        return Ok(());
    }
    let bytes = serde_json::to_vec(&selected)?;
    if bytes.len() as u64 > MAX_FILE || selected.len() > MAX_PADS {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    file.write_all(&bytes)?;
    file.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn bounded_private_cache_never_keeps_temporary_or_removed_sites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icons.json");
        let site = "https://docs.example.org".to_string();
        let saved = HashSet::from([site.clone()]);
        let png = image::normalize(super::super::OPENAI_ICON).unwrap();
        let entries = HashMap::from([
            (site.clone(), Entry::new(png.clone())),
            ("https://other.example.org".into(), Entry::new(png)),
        ]);
        save(&path, &saved, &entries).unwrap();
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .contains("other.example.org")
        );
        let restored = load(&path, &saved).unwrap();
        assert_eq!(restored.len(), 1);
        assert!(restored[&site].fresh());
        assert!(load(&path, &HashSet::new()).unwrap().is_empty());
        save(&path, &HashSet::new(), &entries).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        let bad = serde_json::json!({site:{"png":"iVBORw0KGgoAAAB","updated":1}});
        fs::write(&path, bad.to_string()).unwrap();
        assert!(load(&path, &saved).unwrap().is_empty());
        fs::write(&path, b"{").unwrap();
        assert!(load(&path, &saved).is_none());
        File::create(&path).unwrap().set_len(MAX_FILE + 1).unwrap();
        assert!(load(&path, &saved).is_none());
        assert!(
            !Entry {
                png: String::new(),
                updated: u64::MAX
            }
            .fresh()
        );
    }
}
