//! 選字只在程序記憶體內預覽。送出時只接受同一筆預覽的識別碼與服務編號。
use crate::model::web_url;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

pub const MAX_SELECTION_BYTES: usize = 1800;
pub const MAX_SERVICES: usize = 8;
const MARKER: &str = "{query}";
const INVALID: &str = "請使用 HTTPS 網址，並將 {query} 填入單一查詢參數";
const EXPIRED: &str = "預覽已失效，請重新選取文字";

fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}')
        || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}')
}

pub fn validate_text(text: &str) -> Result<()> {
    ensure!(
        text.len() <= MAX_SELECTION_BYTES
            && !text.trim().is_empty()
            && !text.chars().any(invisible),
        "選字需為單行文字，最多 1800 位元組，不可含控制字元"
    );
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookupService {
    pub name: String,
    pub template: String,
}

impl LookupService {
    fn destination(&self) -> Result<Url> {
        ensure!(
            self.template.len() <= 1024 && self.template.starts_with("https://"),
            INVALID
        );
        let template = self.template.as_str();
        let authority = template[8..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default();
        ensure!(
            !authority.is_empty()
                && !authority.contains(['@', '%'])
                && !template.contains(['#', '\\'])
                && !template.chars().any(|c| invisible(c) || c.is_whitespace())
                && template.matches(MARKER).count() == 1
                && !template.replace(MARKER, "").contains(['{', '}']),
            INVALID
        );
        let (_, raw_query) = template.split_once('?').context(INVALID)?;
        let key = raw_query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(k, v)| (v == MARKER).then_some(k))
            .context(INVALID)?;
        ensure!(
            !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')),
            INVALID
        );
        for (i, byte) in template.bytes().enumerate() {
            if byte == b'%' {
                let hex = template.as_bytes().get(i + 1..i + 3).context(INVALID)?;
                ensure!(hex.iter().all(u8::is_ascii_hexdigit), INVALID);
            }
        }
        for (k, v) in url::form_urlencoded::parse(template.as_bytes()) {
            ensure!(!k.chars().chain(v.chars()).any(invisible), INVALID);
        }
        let url = web_url(template).map_err(|_| anyhow::anyhow!(INVALID))?;
        ensure!(
            url.scheme() == "https"
                && url.as_str().len() + 3 * MAX_SELECTION_BYTES <= 8192 + MARKER.len()
                && url.query_pairs().filter(|(k, _)| k == key).count() == 1,
            INVALID
        );
        Ok(url)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.is_empty()
                && self.name.trim() == self.name
                && self.name.chars().count() <= 48
                && !self.name.chars().any(invisible),
            "服務名稱須為 1 至 48 個字，不可含控制字元"
        );
        self.destination()?;
        Ok(())
    }

    pub fn build(&self, text: &str) -> Result<Url> {
        validate_text(text)?;
        let base = self.destination()?;
        let encoded: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
        let result = web_url(&self.template.replacen(MARKER, &encoded, 1))?;
        ensure!(
            result.origin() == base.origin()
                && result.path() == base.path()
                && result.fragment().is_none(),
            INVALID
        );
        web_url(result.as_str())?;
        Ok(result)
    }
}

pub fn validate_services(services: &[LookupService]) -> Result<()> {
    ensure!(services.len() <= MAX_SERVICES, "最多新增 8 個查詢服務");
    let mut names = HashSet::new();
    let mut templates = HashSet::new();
    for service in services {
        service.validate()?;
        ensure!(
            names.insert(service.name.to_lowercase()) && templates.insert(&service.template),
            "此服務名稱或網址已存在"
        );
    }
    Ok(())
}

fn destinations(custom: &[LookupService]) -> Vec<LookupService> {
    [
        ("DuckDuckGo", "https://duckduckgo.com/?q={query}"),
        (
            "Google Translate",
            "https://translate.google.com/?sl=auto&tl=zh-TW&text={query}&op=translate",
        ),
        (
            "MDN",
            "https://developer.mozilla.org/en-US/search?q={query}",
        ),
    ]
    .into_iter()
    .map(|(name, template)| LookupService {
        name: name.into(),
        template: template.into(),
    })
    .chain(custom.iter().cloned())
    .collect()
}

#[derive(Clone, Serialize)]
pub struct Preview {
    pub token: u32,
    pub service: usize,
    pub host: String,
    pub text: String,
    pub names: Vec<String>,
}

struct Request {
    first: u32,
    preview: Preview,
    services: Vec<LookupService>,
    destination: String,
}

#[derive(Default)]
pub struct PendingLookup {
    nonce: u32,
    request: Option<Request>,
}

impl PendingLookup {
    pub fn begin(&mut self, text: String, custom: &[LookupService]) -> Result<Preview> {
        self.clear();
        validate_services(custom)?;
        validate_text(&text)?;
        let services = destinations(custom);
        let names = services.iter().map(|s| s.name.clone()).collect();
        let token = self.nonce.checked_add(1).context(EXPIRED)?;
        let mut request = Request {
            first: token,
            services,
            destination: String::new(),
            preview: Preview {
                token,
                service: 0,
                host: String::new(),
                text,
                names,
            },
        };
        let preview = request.assign(0, token)?;
        self.nonce = token;
        self.request = Some(request);
        Ok(preview)
    }

    pub fn choose(&mut self, token: u32, service: usize) -> Result<Preview> {
        let request = self
            .request
            .as_mut()
            .filter(|r| r.preview.token == token)
            .context(EXPIRED)?;
        let nonce = self.nonce.checked_add(1).context(EXPIRED)?;
        let preview = request.assign(service, nonce)?;
        self.nonce = nonce;
        Ok(preview)
    }

    pub fn confirm(&mut self, token: u32, service: usize) -> Result<String> {
        ensure!(
            self.request
                .as_ref()
                .is_some_and(|r| r.preview.token == token && r.preview.service == service),
            EXPIRED
        );
        Ok(self.request.take().context(EXPIRED)?.destination)
    }

    pub fn cancel(&mut self, token: u32) {
        // 改選請求送出後可立刻關閉。舊預覽只能取消同一段選字。
        if self
            .request
            .as_ref()
            .is_some_and(|r| (r.first..=r.preview.token).contains(&token))
        {
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        self.request = None;
    }
}

impl Request {
    fn assign(&mut self, service: usize, token: u32) -> Result<Preview> {
        let url = self
            .services
            .get(service)
            .context(EXPIRED)?
            .build(&self.preview.text)?;
        self.preview.token = token;
        self.preview.service = service;
        self.preview.host = url.origin().ascii_serialization();
        self.destination = url.into();
        Ok(self.preview.clone())
    }
}
