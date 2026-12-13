//! 登入項目由 macOS 管理。只在使用者操作時註冊，狀態每次從系統讀回。
use anyhow::{Context, Result, ensure};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSBundle, NSError};
use serde::Serialize;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    #[default]
    Unavailable,
    Off,
    On,
    Approval,
    NotFound,
}

impl Status {
    fn decode(value: isize) -> Self {
        match value {
            0 => Self::Off,
            1 => Self::On,
            2 => Self::Approval,
            3 => Self::NotFound,
            _ => Self::Unavailable,
        }
    }

    fn can_change(self, enabled: bool) -> bool {
        matches!(
            (self, enabled),
            (Self::Off, true) | (Self::On | Self::Approval, false)
        )
    }
}

fn available_class() -> Option<&'static AnyClass> {
    AnyClass::get(c"SMAppService")
}

fn main_service() -> Option<Retained<AnyObject>> {
    let bundle = NSBundle::mainBundle();
    if bundle.bundleIdentifier()?.to_string() != "app.sliderust.desktop"
        || !bundle.bundlePath().to_string().ends_with(".app")
    {
        return None;
    }
    let class = available_class()?;
    // SAFETY: SMAppService.h 的 class property mainAppService 回傳 SMAppService *。
    unsafe { msg_send![class, mainAppService] }
}

fn status(service: &AnyObject) -> Status {
    // SAFETY: service 僅來自 main_service，status 的回傳值為 NSInteger。
    Status::decode(unsafe { msg_send![service, status] })
}

pub(super) fn system_status() -> Status {
    main_service().as_deref().map(status).unwrap_or_default()
}

impl super::App {
    pub(super) fn refresh_login(&mut self) -> bool {
        if self.smoke || self.standby.is_some() {
            return false;
        }
        let before = self.login_status;
        self.login_status = system_status();
        before != self.login_status
    }

    pub(super) fn configure_login(&mut self, enabled: bool) -> Result<()> {
        ensure!(
            !self.smoke && self.standby.is_none(),
            "此版本無法設定登入時啟動"
        );
        if self.refresh_login() {
            self.render()?;
        }
        ensure!(
            self.login_status.can_change(enabled),
            "登入項目狀態已變更，請重新開啟設定"
        );
        let service = main_service().context("此版本無法設定登入時啟動")?;
        // SAFETY: 兩個方法都是 BOOL 方法，最後一個 NSError ** 由 objc2 處理。
        let result: Result<(), Retained<NSError>> = unsafe {
            if enabled {
                msg_send![&*service, registerAndReturnError: _]
            } else {
                msg_send![&*service, unregisterAndReturnError: _]
            }
        };
        self.refresh_login();
        self.render()?;
        result.map_err(|error| {
            anyhow::anyhow!("無法變更登入項目：{}", error.localizedDescription())
        })?;
        Ok(())
    }

    pub(super) fn show_login_settings(&self) -> Result<()> {
        ensure!(
            self.login_status == Status::Approval && !self.smoke && self.standby.is_none(),
            "此版本無法設定登入時啟動"
        );
        let class = available_class().context("此版本無法設定登入時啟動")?;
        // SAFETY: SMAppService 的無引數類別方法，只開啟系統設定。
        let _: () = unsafe { msg_send![class, openSystemSettingsLoginItems] };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_is_read_back_instead_of_assuming_registration_is_approved() {
        for (raw, expected) in [
            (0, Status::Off),
            (1, Status::On),
            (2, Status::Approval),
            (3, Status::NotFound),
            (4, Status::Unavailable),
        ] {
            assert_eq!(Status::decode(raw), expected);
        }
        for value in [Status::Unavailable, Status::NotFound] {
            assert!(!value.can_change(true) && !value.can_change(false));
        }
        assert!(Status::Off.can_change(true));
        assert!(!Status::On.can_change(true));
        assert!(Status::Approval.can_change(false));
        assert!(!Status::Approval.can_change(true));
    }

    #[test]
    fn framework_exposes_the_main_application_service() {
        assert!(available_class().is_some());
        assert!(main_service().is_none(), "測試執行檔不得設定登入項目");
    }
}
