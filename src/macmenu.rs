//! The native macOS menu bar (File, Edit, View, …), like GoLand's, built from
//! the same command tables as the in-window ☰ menu.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use eframe::egui::{self, Key, KeyboardShortcut};
use muda::accelerator::Accelerator;
use muda::{AboutMetadata, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use crate::commands::{self, Command};

pub struct NativeMenu {
    menu: Menu,
    commands: HashMap<String, Command>,
    /// Items whose shortcut has no ⌘; turned off while the terminal has focus.
    plain: Vec<(MenuItem, Accelerator)>,
    plain_enabled: bool,
    rx: Receiver<MenuEvent>,
}

/// `⌘⇧O` → "CMD+SHIFT+O" for muda; `None` for keys muda can't express.
fn accelerator(shortcut: &KeyboardShortcut) -> Option<Accelerator> {
    let m = shortcut.modifiers;
    let mut parts = Vec::new();
    if m.mac_cmd || m.command {
        parts.push("CMD".to_owned());
    }
    if m.ctrl {
        parts.push("CTRL".to_owned());
    }
    if m.alt {
        parts.push("ALT".to_owned());
    }
    if m.shift {
        parts.push("SHIFT".to_owned());
    }
    let key = match shortcut.logical_key {
        Key::ArrowUp => "ARROWUP".to_owned(),
        Key::ArrowDown => "ARROWDOWN".to_owned(),
        Key::ArrowLeft => "ARROWLEFT".to_owned(),
        Key::ArrowRight => "ARROWRIGHT".to_owned(),
        Key::OpenBracket => "[".to_owned(),
        Key::CloseBracket => "]".to_owned(),
        Key::Backtick => "`".to_owned(),
        Key::Plus => "=".to_owned(),
        Key::Equals => "=".to_owned(),
        Key::Minus => "-".to_owned(),
        Key::Comma => ",".to_owned(),
        Key::Slash => "/".to_owned(),
        Key::Backspace => "BACKSPACE".to_owned(),
        Key::Enter => "ENTER".to_owned(),
        Key::Space => "SPACE".to_owned(),
        k => {
            let name = k.name();
            if name.starts_with('F') && name.len() > 1 || name.len() == 1 {
                name.to_uppercase()
            } else {
                return None;
            }
        }
    };
    parts.push(key);
    parts.join("+").parse().ok()
}

impl NativeMenu {
    pub fn new(recent: &[PathBuf], ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let _ = tx.send(e);
            ctx.request_repaint();
        }));
        let mut this = Self { menu: Menu::new(), commands: HashMap::new(), plain: Vec::new(), plain_enabled: true, rx };
        this.rebuild(recent);
        this
    }

    fn item(&mut self, command: Command) -> MenuItem {
        let id = format!("cmd-{}", self.commands.len());
        // Editing shortcuts stay with the editor/terminal; ⌘C/⌘V etc. are not menu items.
        let editing = matches!(command, Command::CommentLine | Command::DuplicateLine | Command::DeleteLine);
        let accel = commands::shortcut_for(&command).filter(|_| !editing).and_then(|s| accelerator(&s));
        let item = MenuItem::with_id(id.clone(), command.title(), true, accel);
        if let (Some(a), Some(s)) = (accel, commands::shortcut_for(&command)) {
            // Disabled while the terminal has focus: plain keys, and ⌘K/⌘A (terminal actions in GoLand).
            if !(s.modifiers.mac_cmd || s.modifiers.command) || crate::terminal::owns_shortcut(&s) {
                self.plain.push((item.clone(), a));
            }
        }
        self.commands.insert(id, command);
        item
    }

    /// Rebuilds the menu bar (e.g. when the recent projects change).
    pub fn rebuild(&mut self, recent: &[PathBuf]) {
        self.commands.clear();
        self.plain.clear();
        let menu = Menu::new();

        let app = Submenu::new("SleepGo", true);
        let settings = self.item(Command::Settings);
        // Our own Quit (not NSApp's terminate:), so projects are saved and remembered first.
        let quit = self.item(Command::Exit);
        let about = PredefinedMenuItem::about(
            Some("About SleepGo"),
            Some(AboutMetadata { name: Some("SleepGo".into()), version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() }),
        );
        let _ = app.append_items(&[
            &about,
            &PredefinedMenuItem::separator(),
            &settings,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &quit,
        ]);
        let _ = menu.append(&app);

        for (title, entries) in commands::main_menu() {
            let sub = Submenu::new(title, true);
            for entry in entries {
                match entry {
                    Some(Command::Settings) => {}
                    Some(command) => {
                        let item = self.item(command);
                        let _ = sub.append(&item);
                    }
                    None => {
                        let _ = sub.append(&PredefinedMenuItem::separator());
                    }
                }
            }
            if title == "File" {
                let open_recent = Submenu::new("Open Recent", true);
                for path in recent {
                    let item = self.item(Command::OpenRecent(path.clone()));
                    let _ = open_recent.append(&item);
                }
                let _ = sub.append(&PredefinedMenuItem::separator());
                let _ = sub.append(&open_recent);
            }
            let _ = menu.append(&sub);
        }

        let window = Submenu::new("Window", true);
        let next = self.item(Command::NextProjectWindow);
        let previous = self.item(Command::PreviousProjectWindow);
        let move_tab = self.item(Command::MoveTabToNewWindow);
        let merge = self.item(Command::MergeAllWindows);
        let items: [&dyn IsMenuItem; 9] = [
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::fullscreen(None),
            &PredefinedMenuItem::separator(),
            &next,
            &previous,
            &PredefinedMenuItem::separator(),
            &move_tab,
            &merge,
            &PredefinedMenuItem::bring_all_to_front(None),
        ];
        let _ = window.append_items(&items);
        let _ = menu.append(&window);
        window.set_as_windows_menu_for_nsapp();

        menu.init_for_nsapp();
        self.menu = menu;
        self.plain_enabled = true;
    }

    /// Commands chosen from the menu bar since the last call.
    pub fn poll(&self) -> Vec<Command> {
        self.rx.try_iter().filter_map(|e| self.commands.get(e.id().as_ref()).cloned()).collect()
    }

    /// While the terminal has focus, ⌃/F-key shortcuts must reach the shell.
    pub fn set_plain_shortcuts(&mut self, enabled: bool) {
        if enabled == self.plain_enabled {
            return;
        }
        self.plain_enabled = enabled;
        for (item, accel) in &self.plain {
            item.set_accelerator(enabled.then_some(*accel)).ok();
        }
    }
}
