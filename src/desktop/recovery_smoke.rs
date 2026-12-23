//! 驗證首次載入、停止、連線失敗後，重新載入與回到原頁面都有效。
use super::{
    App, Event, browser, chrome::Command, native, pad::BrowserPad, sleep_smoke::Fixture, smoke,
    workspace_smoke::loaded,
};
use anyhow::{Context, Result, ensure};
use std::{
    io::Read,
    net::{TcpListener, TcpStream},
    sync::atomic::Ordering,
};
use tao::event_loop::ControlFlow;
use wry::WebViewExtMacOS;

const KEPT_TITLE: &str = "Kept draft";

pub(super) struct HeldServer {
    listener: TcpListener,
    held: Vec<TcpStream>,
}

impl HeldServer {
    pub(super) fn new() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            held: Vec::new(),
        })
    }

    pub(super) fn url(&self) -> Result<String> {
        Ok(format!("http://{}/", self.listener.local_addr()?))
    }

    pub(super) fn requested(&mut self) -> bool {
        if let Ok((stream, _)) = self.listener.accept()
            && stream.set_nonblocking(true).is_ok()
        {
            self.held.push(stream);
        }
        let mut request = [0; 2048];
        self.held.iter_mut().any(|stream| {
            stream
                .read(&mut request)
                .is_ok_and(|length| request[..length].starts_with(b"GET / "))
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum Stage {
    FirstLoad,
    FirstStop,
    FirstReload,
    FirstShown,
    Refused,
    Corrected,
    CorrectedStop,
    CorrectedReload,
    Origin,
    Generated,
    GeneratedReload,
    Drafting,
    Drafted,
    Unreachable,
    UnreachableAgain,
}

pub(super) struct Recovery {
    stage: Stage,
    server: HeldServer,
}

impl std::fmt::Debug for Recovery {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.stage.fmt(formatter)
    }
}

impl Recovery {
    pub(super) fn new() -> Result<Self> {
        Ok(Self {
            stage: Stage::FirstLoad,
            server: HeldServer::new()?,
        })
    }

    pub(super) fn poll(
        &mut self,
        app: &mut App,
        flow: &mut ControlFlow,
        fixture: &Fixture,
    ) -> Result<bool> {
        match self.stage {
            Stage::FirstLoad | Stage::FirstStop | Stage::FirstReload | Stage::FirstShown => {
                self.poll_first_load(app, flow, fixture)?;
            }
            Stage::Refused | Stage::Corrected | Stage::CorrectedStop | Stage::CorrectedReload => {
                self.poll_correction(app, flow)?
            }
            Stage::Origin | Stage::Generated | Stage::GeneratedReload => {
                self.poll_generated_page(app, flow)?;
            }
            Stage::Drafting | Stage::Drafted | Stage::Unreachable | Stage::UnreachableAgain => {
                return self.poll_kept_page(app, flow);
            }
        }
        Ok(false)
    }

    fn poll_first_load(
        &mut self,
        app: &mut App,
        flow: &mut ControlFlow,
        fixture: &Fixture,
    ) -> Result<()> {
        let requested = fixture.waiting.load(Ordering::Acquire);
        match self.stage {
            Stage::FirstLoad
                if requested && browser::current_url(&current_pad(app)?.view).is_some() =>
            {
                app.handle(Event::Command(Command::Stop {}), flow)?;
                fixture.waiting.store(false, Ordering::Release);
                self.stage = Stage::FirstStop;
            }
            Stage::FirstStop if !current_pad(app)?.loading() => {
                let recovered = !current_pad(app)?.painted && native::has_focus(&app.chrome);
                ensure!(recovered, "首次載入停止後，焦點沒有回到控制面板");
                app.handle(Event::Command(Command::Reload {}), flow)?;
                self.stage = Stage::FirstReload;
            }
            Stage::FirstReload if requested => {
                fixture.waiting.store(false, Ordering::Release);
                self.stage = Stage::FirstShown;
            }
            Stage::FirstShown if loaded(app) => {
                open_blocked_address(app, flow)?;
                self.stage = Stage::Refused;
            }
            _ => {}
        }
        Ok(())
    }

    fn poll_correction(&mut self, app: &mut App, flow: &mut ControlFlow) -> Result<()> {
        match self.stage {
            Stage::Refused if current_pad(app)?.load.failure().is_some() => {
                app.navigate(&self.server.url()?)?;
                self.stage = Stage::Corrected;
            }
            Stage::Corrected
                if current_pad(app)?.address == self.server.url()? && self.server.requested() =>
            {
                app.handle(Event::Command(Command::Stop {}), flow)?;
                self.stage = Stage::CorrectedStop;
            }
            Stage::CorrectedStop
                if browser::current_url(&current_pad(app)?.view).as_deref()
                    == Some("about:blank") =>
            {
                app.handle(Event::Command(Command::Reload {}), flow)?;
                self.stage = Stage::CorrectedReload;
            }
            Stage::CorrectedReload if self.server.requested() => {
                close_current(app, flow)?;
                self.stage = Stage::Origin;
            }
            _ => {}
        }
        Ok(())
    }

    fn poll_generated_page(&mut self, app: &mut App, flow: &mut ControlFlow) -> Result<()> {
        let generated = browser::current_url(&current_pad(app)?.view)
            .is_some_and(|address| address.starts_with("blob:"));
        match self.stage {
            Stage::Origin if loaded(app) => {
                current_pad(app)?.view.evaluate_script(
                    "location.href=URL.createObjectURL(new Blob(['<title>Generated</title>'],{type:'text/html'}))",
                )?;
                self.stage = Stage::Generated;
            }
            Stage::Generated if generated && !current_pad(app)?.loading() => {
                app.handle(Event::Command(Command::Reload {}), flow)?;
                self.stage = Stage::GeneratedReload;
            }
            Stage::GeneratedReload if !current_pad(app)?.loading() => {
                ensure!(generated, "重新載入時離開了網站產生的文件");
                app.handle(Event::Command(Command::Back {}), flow)?;
                self.stage = Stage::Drafting;
            }
            _ => {}
        }
        Ok(())
    }

    fn poll_kept_page(&mut self, app: &mut App, flow: &mut ControlFlow) -> Result<bool> {
        match self.stage {
            Stage::Drafting
                if loaded(app)
                    && current_pad(app)?.navigation.document().is_some()
                    && browser::current_url(&current_pad(app)?.view)
                        .is_some_and(|address| address.starts_with("http")) =>
            {
                current_pad(app)?
                    .view
                    .evaluate_script(&format!("document.title='{KEPT_TITLE}'"))?;
                self.stage = Stage::Drafted;
            }
            Stage::Drafted if current_pad(app)?.title == KEPT_TITLE => {
                app.navigate(&refused_address()?)?;
                self.stage = Stage::Unreachable;
            }
            Stage::Unreachable if current_pad(app)?.load.failure().is_some() => {
                verify_switch_to_failed_page(app, flow, &self.server)?;
                verify_return_to_page(app, flow, Command::DismissFailure {})?;
                app.navigate(&refused_address()?)?;
                self.stage = Stage::UnreachableAgain;
            }
            Stage::UnreachableAgain if current_pad(app)?.load.failure().is_some() => {
                verify_return_to_page(app, flow, Command::Back {})?;
                app.window.set_focus();
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }
}

fn verify_return_to_page(app: &mut App, flow: &mut ControlFlow, command: Command) -> Result<()> {
    ensure!(
        current_pad(app)?.can_dismiss() && native::has_focus(&app.chrome),
        "連線被拒後無法回到原頁面，或焦點沒有回到控制面板"
    );
    app.handle(Event::Command(command), flow)?;
    let pad = current_pad(app)?;
    // SAFETY: 測試在主執行緒讀取 Wry 持有的 WKWebView。
    let title = unsafe { pad.view.webview().title() }.map(|title| title.to_string());
    ensure!(
        loaded(app)
            && title.as_deref() == Some(KEPT_TITLE)
            && pad.navigation.document().is_some()
            && native::has_focus(&pad.view),
        "回到原頁面時重新載入、未顯示或遺失焦點"
    );
    Ok(())
}

fn verify_switch_to_failed_page(
    app: &mut App,
    flow: &mut ControlFlow,
    server: &HeldServer,
) -> Result<()> {
    let failed = app.current_id().context("目前分頁不存在")?;
    app.open_temporary(&server.url()?)?;
    app.sync_views()?;
    let pending = app.current_id().context("目前分頁不存在")?;
    ensure!(
        native::has_focus(&current_pad(app)?.view),
        "首次載入的頁面沒有先取得焦點"
    );
    app.handle(Event::Command(Command::Select { id: failed }), flow)?;
    ensure!(
        native::has_focus(&app.chrome),
        "切到載入失敗的網站後，焦點留在隱藏的網頁"
    );
    app.handle(Event::Command(Command::Remove { id: pending }), flow)
}

fn open_blocked_address(app: &mut App, flow: &mut ControlFlow) -> Result<()> {
    close_current(app, flow)?;
    app.open_temporary(smoke::UNREACHABLE)?;
    app.sync_views()
}

fn refused_address() -> Result<String> {
    let closed = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    Ok(format!("http://{closed}/"))
}

fn current_pad(app: &App) -> Result<&BrowserPad> {
    app.current_id()
        .and_then(|id| app.pads.get(&id))
        .context("目前分頁不存在")
}

fn close_current(app: &mut App, flow: &mut ControlFlow) -> Result<()> {
    let id = app.current_id().context("目前分頁不存在")?;
    app.handle(Event::Command(Command::Remove { id }), flow)
}
