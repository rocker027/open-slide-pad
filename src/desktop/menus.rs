use super::{Event, chrome::Command, site::Zoom, status_icon, tabs::TabAction};
use anyhow::{Context, Result};
use sliderust::i18n::Language;
use tao::{event_loop::EventLoopProxy, platform::macos::WindowExtMacOS, window::Window};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{
        ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
        accelerator::{Accelerator, Code, Modifiers},
    },
};

const TAB_ACTIONS: &[(&str, &str, TabAction)] = &[
    ("start", "回到起始頁", TabAction::Start),
    ("set_start", "設為起始頁", TabAction::SetStart),
    ("keep", "保留為常用網站", TabAction::Keep),
    ("copy_link", "複製目前連結", TabAction::Copy),
    ("open_link", "在預設瀏覽器開啟", TabAction::External),
    ("edit", "網站設定⋯", TabAction::Edit),
    ("pause_sleep", "暫停休眠 30 分鐘", TabAction::PauseSleep),
];

pub struct TabMenu {
    pub temporary: bool,
    pub ready: bool,
    pub capacity: bool,
    pub paused: Option<bool>,
}

pub fn show_pad_menu(window: &Window, id: u64, language: Language, state: TabMenu) -> Result<()> {
    let TabMenu {
        temporary,
        ready,
        capacity,
        paused,
    } = state;
    let menu = Menu::new();
    for &(key, name, action) in TAB_ACTIONS {
        let available = match action {
            TabAction::Start | TabAction::Edit => !temporary,
            TabAction::PauseSleep => paused.is_some(),
            TabAction::SetStart => !temporary && ready,
            TabAction::Keep => temporary && ready && capacity,
            _ => ready,
        };
        if available {
            let name = if action == TabAction::PauseSleep && paused == Some(true) {
                "恢復分頁休眠"
            } else {
                name
            };
            menu.append(&MenuItem::with_id(
                format!("{key}_pad_{id}"),
                language.text(name),
                true,
                None,
            ))?;
        }
    }
    if !menu.items().is_empty() {
        menu.append(&PredefinedMenuItem::separator())?;
    }
    let title = if temporary {
        "關閉分頁"
    } else {
        "從側欄移除"
    };
    menu.append(&MenuItem::with_id(
        format!("close_pad_{id}"),
        language.text(title),
        true,
        None,
    ))?;
    // SAFETY: 視窗在主執行緒同步顯示選單，直到追蹤結束都保持存活。
    unsafe { menu.show_context_menu_for_nsview(window.ns_view(), None) };
    Ok(())
}

fn pad_command(key: &str) -> Option<Command> {
    let (prefix, number) = key.rsplit_once("_pad_")?;
    let id = number.parse().ok()?;
    let &(_, _, operation) = TAB_ACTIONS.iter().find(|(key, _, _)| *key == prefix)?;
    Some(Command::TabAction { id, operation })
}

pub fn close_pad_command(menu_id: &str) -> Option<Command> {
    menu_id
        .strip_prefix("close_pad_")?
        .parse::<u64>()
        .ok()
        .map(|id| Command::Remove { id })
}

#[derive(Default)]
pub struct Labels {
    items: Vec<(MenuItem, String)>,
    submenus: Vec<(Submenu, String)>,
    predefined: Vec<(PredefinedMenuItem, String)>,
}

impl Labels {
    fn item(
        &mut self,
        id: impl AsRef<str>,
        title: impl AsRef<str>,
        accelerator: Option<Accelerator>,
    ) -> MenuItem {
        let item = MenuItem::with_id(id.as_ref(), title.as_ref(), true, accelerator);
        self.items.push((item.clone(), title.as_ref().to_owned()));
        item
    }

    fn submenu(&mut self, title: &str) -> Submenu {
        let menu = Submenu::new(title, true);
        self.submenus.push((menu.clone(), title.to_owned()));
        menu
    }

    fn predefined(&mut self, item: PredefinedMenuItem, title: &str) -> PredefinedMenuItem {
        self.predefined.push((item.clone(), title.to_owned()));
        item
    }

    /// AppKit 以按住 Shift 後產生的字元比對選單。muda 的 Code 只能表達未按 Shift 的字元。
    pub fn switch_key(&self, key: &sliderust::shortcut::Shortcut, legacy_zoom: bool) -> Result<()> {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSApplication, NSEventModifierFlags as Flags};
        use objc2_foundation::NSString;
        let mtm = MainThreadMarker::new().context("原生選單不存在")?;
        let menu = NSApplication::sharedApplication(mtm)
            .mainMenu()
            .context("原生選單不存在")?;
        for (item, _) in &self.items {
            let (equivalent, shift) = match item.id().0.as_str() {
                "switcher" => (if key.key == "KeyJ" { "J" } else { "K" }, true),
                "previous" => ("{", true),
                "zoom_plus" => ("+", true),
                "zoom_reset" => (if legacy_zoom { "" } else { "0" }, false),
                _ => continue,
            };
            let title = NSString::from_str(&item.text());
            let native = menu
                .itemArray()
                .iter()
                .filter_map(|parent| parent.submenu())
                .find_map(|group| group.itemWithTitle(&title))
                .context("原生選單不存在")?;
            native.setKeyEquivalent(&NSString::from_str(equivalent));
            native.setKeyEquivalentModifierMask(if shift {
                Flags::Command | Flags::Shift
            } else {
                Flags::Command
            });
        }
        Ok(())
    }

    pub fn set_focus(
        &self,
        language: Language,
        hot_edge: bool,
        pinned: bool,
        focus: &sliderust::edge::FocusMode,
    ) {
        for (id, source) in super::focus::focus_labels(focus, hot_edge) {
            if let Some((item, _)) = self.items.iter().find(|(item, _)| item.id().0 == id) {
                item.set_text(language.text(source));
                item.set_enabled(match id {
                    "pin_once" => !pinned,
                    "pause_edge" => focus.paused_until.is_some() || (hot_edge && !focus.presenting),
                    _ => true,
                });
            }
        }
    }

    pub fn set_language(&self, language: Language) {
        // 只更新標題，保留原生選單物件、快捷鍵與事件處理器。
        for (item, source) in &self.items {
            item.set_text(language.text(source));
        }
        for (menu, source) in &self.submenus {
            menu.set_text(language.text(source));
        }
        for (item, source) in &self.predefined {
            item.set_text(language.text(source));
        }
    }
}

pub fn build(proxy: EventLoopProxy<Event>, language: Language) -> Result<(TrayIcon, Menu, Labels)> {
    let mut labels = Labels::default();
    let shortcut = |key| Some(Accelerator::new(Some(Modifiers::SUPER), key));
    let toggle = labels.item("toggle", "顯示／收合 Open Slide Pad", None);
    let quit = labels.item("quit", "結束 Open Slide Pad", None);
    let tray_menu = Menu::with_items(&[
        &toggle,
        &labels.item("tray_switcher", "快速切換⋯", None),
        &PredefinedMenuItem::separator(),
    ])?;
    for (id, source) in super::focus::focus_labels(&Default::default(), true) {
        tray_menu.append(&labels.item(id, source, None))?;
    }
    tray_menu.append_items(&[
        &PredefinedMenuItem::separator(),
        &labels.item("tray_settings", "設定⋯", None),
        &quit,
    ])?;
    // 左鍵直接顯示／收合，右鍵才開選單；最常做的動作不必先經過選單。
    let tray = TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(
            status_icon::rgba(),
            status_icon::SIZE,
            status_icon::SIZE,
        )?)
        .with_icon_as_template(true)
        .with_menu_on_left_click(false)
        .with_tooltip("Open Slide Pad")
        .with_menu(Box::new(tray_menu))
        .build()?;
    let tray_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        // 按下與放開各回報一次，只在放開時切換。
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tray_proxy.send_event(Event::Toggle);
        }
    }));

    let app_menu = Menu::new();
    let app_submenu = Submenu::new("Open Slide Pad", true);
    app_submenu.append_items(&[
        &labels.predefined(
            PredefinedMenuItem::about(Some("關於 Open Slide Pad"), None),
            "關於 Open Slide Pad",
        ),
        &labels.item("settings", "設定⋯", shortcut(Code::Comma)),
        &PredefinedMenuItem::separator(),
        &labels.item("app_quit", "結束 Open Slide Pad", shortcut(Code::KeyQ)),
    ])?;

    let file = labels.submenu("檔案");
    file.append_items(&[
        &labels.item("new_pad", "新增網站⋯", shortcut(Code::KeyT)),
        &labels.item("hide", "收合側欄", shortcut(Code::KeyW)),
    ])?;

    let edit = labels.submenu("編輯");
    edit.append_items(&[
        &labels.predefined(PredefinedMenuItem::undo(Some("復原")), "復原"),
        &labels.predefined(PredefinedMenuItem::redo(Some("重做")), "重做"),
        &PredefinedMenuItem::separator(),
        &labels.predefined(PredefinedMenuItem::cut(Some("剪下")), "剪下"),
        &labels.predefined(PredefinedMenuItem::copy(Some("複製")), "複製"),
        &labels.predefined(PredefinedMenuItem::paste(Some("貼上")), "貼上"),
        &labels.predefined(PredefinedMenuItem::select_all(Some("全選")), "全選"),
    ])?;

    let browse = labels.submenu("瀏覽");
    browse.append_items(&[
        &labels.item("focus_address", "輸入網址", shortcut(Code::KeyL)),
        &PredefinedMenuItem::separator(),
        &labels.item("back", "上一頁", shortcut(Code::BracketLeft)),
        &labels.item("forward", "下一頁", shortcut(Code::BracketRight)),
        &labels.item("reload", "重新載入", shortcut(Code::KeyR)),
        &labels.item("stop", "停止載入", shortcut(Code::Period)),
        &PredefinedMenuItem::separator(),
        &labels.item("zoom_in", "放大網頁", shortcut(Code::Equal)),
        &labels.item(
            "zoom_plus",
            "放大網頁（加號）",
            Some(Accelerator::new(
                Some(Modifiers::SUPER | Modifiers::SHIFT),
                Code::Equal,
            )),
        ),
        &labels.item("zoom_out", "縮小網頁", shortcut(Code::Minus)),
        &labels.item("zoom_reset", "原始大小", shortcut(Code::Digit0)),
    ])?;

    let sites = labels.submenu("網站");
    sites.append_items(&[
        &labels.item("switcher", "快速切換⋯", None),
        &labels.item(
            "previous",
            "切回上一個分頁",
            Some(Accelerator::new(
                Some(Modifiers::SUPER | Modifiers::SHIFT),
                Code::BracketLeft,
            )),
        ),
        &PredefinedMenuItem::separator(),
    ])?;
    for (index, key) in [
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ]
    .into_iter()
    .enumerate()
    {
        sites.append(&labels.item(
            format!("select_pad_{index}"),
            format!("第 {} 個網站", index + 1),
            shortcut(key),
        ))?;
    }

    // 主選單讓遠端 child WebView 聚焦時仍能收到應用程式快捷鍵。
    app_menu.append_items(&[&app_submenu, &file, &edit, &browse, &sites])?;
    labels.set_language(language);
    app_menu.init_for_nsapp();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let message = match event.id.0.as_str() {
            "toggle" => Some(Event::Toggle),
            "quit" | "app_quit" => Some(Event::Quit),
            "new_pad" => Some(Event::Command(Command::NewPad {})),
            "tray_switcher" | "switcher" => Some(Event::Command(Command::Switcher {})),
            "previous" => Some(Event::Command(Command::Previous {})),
            "hide" => Some(Event::Command(Command::Hide {})),
            "settings" | "tray_settings" => Some(Event::Command(Command::ShowSettings {})),
            "pause_edge" => Some(Event::Command(Command::PauseEdge {})),
            "pin_once" => Some(Event::Command(Command::PinOnce {})),
            "hot_edge" => Some(Event::Command(Command::HotEdge {})),
            "presentation" => Some(Event::Command(Command::Presentation {})),
            "focus_address" => Some(Event::Command(Command::FocusAddress {})),
            "back" => Some(Event::Command(Command::Back {})),
            "forward" => Some(Event::Command(Command::Forward {})),
            "reload" => Some(Event::Command(Command::Reload {})),
            "stop" => Some(Event::Command(Command::Stop {})),
            "zoom_in" | "zoom_plus" => Some(Event::Command(Command::Zoom {
                operation: Zoom::In,
            })),
            "zoom_out" => Some(Event::Command(Command::Zoom {
                operation: Zoom::Out,
            })),
            "zoom_reset" => Some(Event::Command(Command::Zoom {
                operation: Zoom::Reset,
            })),
            id => close_pad_command(id)
                .or_else(|| pad_command(id))
                .map(Event::Command)
                .or_else(|| {
                    id.strip_prefix("select_pad_")
                        .and_then(|index| index.parse::<usize>().ok())
                        .filter(|index| *index < 9)
                        .map(|index| Event::Command(Command::SelectIndex { index }))
                }),
        };
        if let Some(message) = message {
            let _ = proxy.send_event(message);
        }
    }));
    Ok((tray, app_menu, labels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_actions_can_target_a_tab() {
        for &(prefix, _, expected) in TAB_ACTIONS {
            assert!(
                matches!(pad_command(&format!("{prefix}_pad_45")), Some(Command::TabAction{id:45, operation}) if operation == expected)
            );
        }
        for key in [
            "evil_pad_1",
            "keep_pad_-1",
            "set_start_pad_2_bad",
            "copy_link_pad_",
        ] {
            assert!(pad_command(key).is_none());
        }
    }

    #[test]
    fn close_menu_targets_the_clicked_pad_without_using_the_active_pad() {
        assert!(matches!(
            close_pad_command("close_pad_42"),
            Some(Command::Remove { id: 42 })
        ));
        for id in [
            "close_pad_",
            "close_pad_invalid",
            "select_pad_0",
            "close_pad_18446744073709551616",
        ] {
            assert!(close_pad_command(id).is_none(), "{id}");
        }
    }
}
