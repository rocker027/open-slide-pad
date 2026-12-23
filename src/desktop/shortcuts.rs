use super::App;
use anyhow::{Context, Result};
use global_hotkey::{GlobalHotKeyManager, hotkey::HotKey};
use sliderust::{
    shortcut::{Shortcut, ShortcutRegistry},
    storage::SaveOutcome,
};

#[derive(Clone)]
pub struct NativeShortcuts(pub std::rc::Rc<GlobalHotKeyManager>);

pub fn hotkey(shortcut: &Shortcut) -> Result<HotKey> {
    shortcut.validate()?;
    shortcut.accelerator().parse().context("快捷鍵格式不支援")
}

impl ShortcutRegistry for NativeShortcuts {
    fn register(&mut self, shortcut: &Shortcut) -> Result<()> {
        self.0
            .register(hotkey(shortcut)?)
            .context("無法註冊快捷鍵，可能已被其他 App 或系統使用，請換一組")
    }

    fn unregister(&mut self, shortcut: &Shortcut) -> Result<()> {
        self.0
            .unregister(hotkey(shortcut)?)
            .context("無法釋放舊快捷鍵，請重新啟動 Open Slide Pad")
    }
}

impl App {
    pub(super) fn active_shortcut_id(&self) -> Option<u32> {
        self.shortcut_binding
            .active()
            .and_then(|shortcut| hotkey(shortcut).ok())
            .map(|key| key.id())
    }

    pub(super) fn switch_shortcut_id(&self) -> Option<u32> {
        self.switch_binding
            .active()
            .and_then(|shortcut| hotkey(shortcut).ok())
            .map(|key| key.id())
    }

    pub(super) fn menu_switch(&self) -> Shortcut {
        let mut key = Shortcut {
            key: "KeyK".into(),
            ..Shortcut::default()
        };
        if self.settings.toggle_shortcut == key {
            key.key = "KeyJ".into();
        }
        key
    }

    pub(super) fn update_switch_menu(&mut self) {
        if let Err(error) = self.menu_labels.switch_key(
            &self.menu_switch(),
            self.settings.toggle_shortcut.conflicts_with_zoom(),
        ) {
            // 保留選單點選及全域快捷鍵，AppKit 的鍵盤對應失敗不能阻止開啟。
            self.switch_error = Some(format!("無法設定選單快捷鍵：{error:#}"));
        }
    }

    pub(super) fn set_switch_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        let mut settings = self.settings.clone();
        settings.switch_shortcut = shortcut.clone();
        let applied = settings.validate().and_then(|_| {
            let persist = || self.store.save(&settings);
            if let Some(shortcut) = &shortcut {
                self.switch_binding.apply(shortcut, persist)
            } else {
                self.switch_binding.clear(persist)
            }
        });
        match applied {
            Ok(applied) => {
                self.settings = settings;
                self.selection_save.clear();
                self.switch_error = match applied.save {
                    SaveOutcome::CommittedWithWarning(warning) => Some(warning),
                    SaveOutcome::Durable => applied.cleanup_warning,
                };
                match &self.switch_error {
                    Some(warning) => self.toast(warning),
                    None => self.notice("快速切換快捷鍵已更新"),
                }
                Ok(())
            }
            Err(error) => {
                let message = format!("未變更快捷鍵：{error:#}");
                self.switch_error = Some(message.clone());
                self.render()?;
                Err(anyhow::anyhow!(message))
            }
        }
    }

    pub(super) fn set_shortcut(&mut self, shortcut: Shortcut) -> Result<()> {
        anyhow::ensure!(
            !shortcut.conflicts_with_zoom() || shortcut == self.settings.toggle_shortcut,
            "此組合已保留給 App 或文字編輯，請加入其他修飾鍵"
        );
        let mut updated = self.settings.clone();
        updated.toggle_shortcut = shortcut.clone();
        let applied = updated.validate().and_then(|_| {
            self.shortcut_binding
                .apply(&shortcut, || self.store.save(&updated))
        });
        match applied {
            Ok(applied) => {
                self.settings = updated;
                self.selection_save.clear();
                let mut warnings = Vec::new();
                if let SaveOutcome::CommittedWithWarning(warning) = applied.save {
                    warnings.push(warning);
                }
                if let Some(warning) = applied.cleanup_warning {
                    warnings.push(warning);
                }
                self.shortcut_error = (!warnings.is_empty()).then(|| warnings.join("；"));
                self.update_switch_menu();
                self.update_shortcut_tooltip();
                match &self.shortcut_error {
                    Some(warning) => self.toast(warning),
                    None => self.notice("快捷鍵已套用，重新啟動後也會保留"),
                }
                Ok(())
            }
            Err(error) => {
                let message = format!("未變更快捷鍵：{error:#}");
                self.shortcut_error = Some(message.clone());
                self.render()?;
                Err(anyhow::anyhow!(message))
            }
        }
    }

    pub(super) fn update_shortcut_tooltip(&self) {
        let label = if self.shortcut_binding.active().is_some() {
            format!("Open Slide Pad · {}", self.settings.toggle_shortcut.label())
        } else {
            self.settings
                .language
                .text("Open Slide Pad · 快捷鍵未啟用，可從設定重新套用")
        };
        if let Err(error) = self._tray.set_tooltip(Some(label)) {
            eprintln!("無法更新選單列提示：{error}");
        }
    }
}
