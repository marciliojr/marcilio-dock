//! Popup de pastas rápidas (Stacks): lista os arquivos mais recentes da pasta
//! sem bloquear a thread da interface, usando o mesmo tema e blur da dock.

use std::cell::Cell;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gtk::prelude::*;

use crate::config::PinnedFolder;
use crate::platform;

pub const MAX_ENTRIES: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub modified: SystemTime,
}

/// Lista até `limit` itens não ocultos dentro de `dir`, ordenados do mais
/// recente ao mais antigo (desempate por nome).
pub fn list_recent_entries(dir: &Path, limit: usize) -> Vec<FolderEntry> {
    if limit == 0 {
        return Vec::new();
    }
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in read.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let meta = item.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let modified = meta
            .and_then(|m| m.modified().ok())
            .unwrap_or(UNIX_EPOCH);
        entries.push(FolderEntry {
            name,
            path,
            is_dir,
            modified,
        });
    }
    entries.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries.truncate(limit);
    entries
}

pub fn open_path(path: &Path) {
    let _ = Command::new("xdg-open").arg(path).spawn();
}

fn clip(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

#[derive(Clone)]
pub struct FolderStack {
    window: gtk::Window,
    overlays: Rc<RefCell<Rc<dyn Fn(bool)>>>,
    counted: Rc<Cell<bool>>,
    generation: Rc<Cell<u64>>,
}

impl FolderStack {
    pub fn new() -> Self {
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_resizable(false);
        window.add_css_class("dock-menu-window");
        platform::init_menu(&window);
        let stack = Self {
            window,
            overlays: Rc::new(RefCell::new(Rc::new(|_| {}))),
            counted: Rc::new(Cell::new(false)),
            generation: Rc::new(Cell::new(0)),
        };
        let keys = gtk::EventControllerKey::new();
        let weak_win = stack.window.downgrade();
        let stack_keys = stack.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape && weak_win.upgrade().is_some() {
                stack_keys.hide();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        stack.window.add_controller(keys);

        let stack_focus = stack.clone();
        stack.window.connect_is_active_notify(move |window| {
            if !window.is_active() && window.is_visible() {
                stack_focus.hide();
            }
        });
        stack
    }

    pub fn set_overlays(&self, overlays: Rc<dyn Fn(bool)>) {
        *self.overlays.borrow_mut() = overlays;
    }

    fn note_overlay(&self, open: bool) {
        if self.counted.replace(open) != open {
            (self.overlays.borrow())(open);
        }
    }

    pub fn hide(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        crate::wm::blur::clear_window(&self.window);
        if self.window.is_visible() {
            self.window.set_visible(false);
        }
        self.window.set_child(None::<&gtk::Widget>);
        self.note_overlay(false);
        crate::memory::release_free_memory();
    }

    pub fn destroy(&self) {
        self.hide();
        self.window.destroy();
    }

    pub fn show_for(
        &self,
        anchor: &gtk::Button,
        dock: &gtk::ApplicationWindow,
        folder: &PinnedFolder,
        blur: bool,
    ) {
        let gen = self.generation.get().wrapping_add(1);
        self.generation.set(gen);

        let dir_path = crate::ui::icons::expand_path(&folder.path);
        let dir_for_thread = dir_path.clone();
        let folder_name = folder.name.clone();
        let stack = self.clone();
        let anchor_weak = anchor.downgrade();
        let dock_weak = dock.downgrade();
        let (tx, rx) = futures_channel::oneshot::channel();

        let _ = std::thread::Builder::new()
            .name("dock-stack".into())
            .spawn(move || {
                let entries = list_recent_entries(&dir_for_thread, MAX_ENTRIES);
                let _ = tx.send(entries);
            });

        glib::MainContext::default().spawn_local(async move {
            let Ok(entries) = rx.await else {
                return;
            };
            if stack.generation.get() != gen {
                return;
            }
            let (Some(anchor), Some(dock)) = (anchor_weak.upgrade(), dock_weak.upgrade()) else {
                return;
            };
            stack.present_entries(&anchor, &dock, &folder_name, &dir_path, entries, blur);
        });
    }

    fn present_entries(
        &self,
        anchor: &gtk::Button,
        dock: &gtk::ApplicationWindow,
        folder_name: &str,
        dir_path: &Path,
        entries: Vec<FolderEntry>,
        blur: bool,
    ) {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
        root.add_css_class("dock-menu");
        root.add_css_class("dock-stack");

        let header = gtk::Label::new(Some(&clip(folder_name, 30)));
        header.add_css_class("dock-stack-title");
        header.set_xalign(0.0);
        root.append(&header);

        let sep_top = gtk::Separator::new(gtk::Orientation::Horizontal);
        root.append(&sep_top);

        if entries.is_empty() {
            let empty = gtk::Label::new(Some("Pasta vazia"));
            empty.add_css_class("dock-stack-empty");
            empty.set_xalign(0.0);
            root.append(&empty);
        } else {
            for entry in entries {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let icon_name = if entry.is_dir { "folder" } else { "text-x-generic" };
                let icon = gtk::Image::from_icon_name(icon_name);
                icon.set_pixel_size(16);
                let label = gtk::Label::new(Some(&clip(&entry.name, 34)));
                label.set_xalign(0.0);
                row.append(&icon);
                row.append(&label);

                let button = gtk::Button::new();
                button.add_css_class("dock-menu-item");
                button.add_css_class("dock-stack-item");
                button.set_has_frame(false);
                button.set_child(Some(&row));

                let stack_click = self.clone();
                let target = entry.path.clone();
                button.connect_clicked(move |_| {
                    stack_click.hide();
                    open_path(&target);
                });
                root.append(&button);
            }
        }

        let sep_bottom = gtk::Separator::new(gtk::Orientation::Horizontal);
        root.append(&sep_bottom);

        let open_dir = gtk::Button::with_label("Abrir pasta");
        open_dir.add_css_class("dock-menu-item");
        open_dir.set_has_frame(false);
        if let Some(label) = open_dir.child().and_downcast::<gtk::Label>() {
            label.set_xalign(0.0);
        }
        let stack_open = self.clone();
        let dir_owned = dir_path.to_path_buf();
        open_dir.connect_clicked(move |_| {
            stack_open.hide();
            open_path(&dir_owned);
        });
        root.append(&open_dir);

        self.window.set_child(Some(&root));
        platform::preview_on_same_monitor(&self.window, dock);
        self.place_next_to(anchor, dock);
        self.window.present();
        self.note_overlay(true);

        let stack_later = self.clone();
        let anchor_weak = anchor.downgrade();
        let dock_weak = dock.downgrade();
        let root_weak = root.downgrade();
        glib::timeout_add_local(Duration::from_millis(0), move || {
            if let (Some(anchor), Some(dock)) = (anchor_weak.upgrade(), dock_weak.upgrade()) {
                stack_later.place_next_to(&anchor, &dock);
            }
            if let Some(root) = root_weak.upgrade() {
                crate::wm::blur::sync_widget(&stack_later.window, &root, blur);
            }
            stack_later.window.grab_focus();
            glib::ControlFlow::Break
        });
    }

    fn place_next_to(&self, anchor: &gtk::Button, dock: &gtk::ApplicationWindow) {
        let size = match self.window.child() {
            Some(child) => {
                let (_, w, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
                let (_, h, _, _) = child.measure(gtk::Orientation::Vertical, -1);
                (w.max(self.window.width()) + 2, h.max(self.window.height()) + 2)
            }
            None => (self.window.width(), self.window.height()),
        };
        let place = crate::ui::preview::place_for(anchor, dock, size);
        platform::place_preview(&self.window, place.left, place.bottom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn lists_recent_non_hidden_entries_sorted_and_capped() {
        let dir = std::env::temp_dir().join(format!("marcilio-dock-stack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        fs::write(dir.join(".hidden"), b"x").unwrap();
        fs::write(dir.join("older.txt"), b"1").unwrap();
        thread::sleep(Duration::from_millis(15));
        fs::create_dir(dir.join("subfolder")).unwrap();
        thread::sleep(Duration::from_millis(15));
        fs::write(dir.join("newest.txt"), b"2").unwrap();

        let entries = list_recent_entries(&dir, 2);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "newest.txt");
        assert!(!entries[0].is_dir);
        assert_eq!(entries[1].name, "subfolder");
        assert!(entries[1].is_dir);
        assert!(!entries.iter().any(|e| e.name.starts_with('.')));

        let _ = fs::remove_dir_all(&dir);
    }
}
