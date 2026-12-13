//! 原生測試各自擁有狀態。離開測試後不再讓關閉事件重跑最後一個階段。
use super::{App, sleep_smoke, smoke, workspace_smoke};
use anyhow::{Context, Result, ensure};
use std::path::Path;
use tao::event_loop::ControlFlow;

/// 驗證在建立 fixture、設定目錄和 AppKit 之前完成，誤用既有資料夾時零寫入。
pub(super) fn check_directory(args: &[String], root: Option<&Path>) -> Result<()> {
    let mut probes = args
        .iter()
        .filter(|arg| arg.starts_with("--") && arg.ends_with("smoke-test"));
    let Some(mode) = probes.next() else {
        return Ok(());
    };
    ensure!(
        matches!(
            mode.as_str(),
            "--smoke-test"
                | "--sleep-smoke-test"
                | "--workspace-smoke-test"
                | "--standby-smoke-test"
        ) && probes.next().is_none()
            && args.iter().filter(|arg| *arg == "--data-dir").count() == 1,
        "請指定單一測試模式與獨立 --data-dir"
    );
    let path = root.context("smoke test 必須指定獨立 --data-dir")?;
    ensure!(
        !path.as_os_str().is_empty()
            && !path.is_symlink()
            && (!path.try_exists()? || path.is_dir() && std::fs::read_dir(path)?.next().is_none()),
        "原生測試與量測必須使用空白的暫存目錄"
    );
    Ok(())
}

pub(super) enum Probe {
    General(Box<smoke::Probe>),
    Sleep(Box<sleep_smoke::Probe>),
    Workspace(Box<workspace_smoke::Probe>),
}

impl Probe {
    pub fn new(args: &[String]) -> Result<Option<Self>> {
        if args.iter().any(|arg| arg == "--workspace-smoke-test") {
            Ok(Some(Self::Workspace(Box::new(
                workspace_smoke::Probe::new()?,
            ))))
        } else if args.iter().any(|arg| arg == "--sleep-smoke-test") {
            Ok(Some(Self::Sleep(Box::new(sleep_smoke::Probe::new()?))))
        } else if args.iter().any(|arg| arg == "--smoke-test") {
            Ok(Some(Self::General(Box::default())))
        } else {
            Ok(None)
        }
    }

    pub fn address(&self) -> &str {
        match self {
            Self::General(_) => "https://example.com",
            Self::Sleep(probe) => probe.address(),
            Self::Workspace(probe) => probe.address(),
        }
    }

    pub fn receive(&mut self, name: &'static str, passed: bool) {
        match self {
            Self::General(probe) => probe.receive(name, passed),
            Self::Sleep(probe) => probe.receive(name, passed),
            Self::Workspace(probe) => probe.receive(name, passed),
        }
    }

    pub fn poll(&mut self, app: &mut App, flow: &mut ControlFlow) -> Result<()> {
        match self {
            Self::General(probe) => probe.poll(app, flow),
            Self::Sleep(probe) => probe.poll(app, flow),
            Self::Workspace(probe) => probe.poll(app, flow),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_require_an_explicit_empty_directory_before_setup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let file = path.join("settings.json");
        let mut args = vec![
            "--workspace-smoke-test".into(),
            "--data-dir".into(),
            path.display().to_string(),
        ];
        assert!(check_directory(&args, None).is_err());
        check_directory(&args, Some(path)).unwrap();
        args.push("--sleep-smoke-test".into());
        assert!(check_directory(&args, Some(path)).is_err());
        args.pop();
        std::fs::write(&file, b"private").unwrap();
        for mode in [
            "--workspace-smoke-test",
            "--sleep-smoke-test",
            "--smoke-test",
            "--standby-smoke-test",
        ] {
            args[0] = mode.into();
            assert!(check_directory(&args, Some(path)).is_err());
        }
        assert_eq!(std::fs::read(file).unwrap(), b"private");
        assert_eq!(std::fs::read_dir(path).unwrap().count(), 1);
        check_directory(&[], None).unwrap();
    }
}
