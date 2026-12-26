//! Menu do botão direito dos ícones da dock e o aviso "Adicionado à dock".
//!
//! O menu é uma janela de camada própria, como a pré-visualização, porque um
//! popover dentro da janela da dock fica cortado pela altura dela.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use crate::platform;

pub struct MenuItem {
    pub label: &'static str,
    pub enabled: bool,
    pub action: Rc<dyn Fn()>,
}

#[derive(Clone)]
pub struct ContextMenu {
    window: gtk::Window,
    dock: Rc<RefCell<Option<gtk::ApplicationWindow>>>,
    overlays: Rc<RefCell<Rc<dyn Fn(bool)>>>,
    counted: Rc<std::cell::Cell<bool>>,
}

impl ContextMenu {
    pub fn new() -> Self {
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_resizable(false);
        window.add_css_class("dock-menu-window");
        platform::init_menu(&window);
        let menu = Self {
            window,
            dock: Rc::new(RefCell::new(None)),
            overlays: Rc::new(RefCell::new(Rc::new(|_| {}))),
            counted: Rc::new(std::cell::Cell::new(false)),
        };
        let keys = gtk::EventControllerKey::new();
        let menu_keys = menu.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                menu_keys.hide();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        menu.window.add_controller(keys);
        // Clicar fora tira o foco da janela e fecha o menu.
        let menu_focus = menu.clone();
        menu.window.connect_is_active_notify(move |window| {
            if !window.is_active() && window.is_visible() {
                menu_focus.hide();
            }
        });
        menu
    }

    /// Mantém a dock auto-oculta aberta enquanto o menu aparece.
    pub fn set_overlays(&self, overlays: Rc<dyn Fn(bool)>) {
        *self.overlays.borrow_mut() = overlays;
    }

    fn note_overlay(&self, open: bool) {
        if self.counted.replace(open) != open {
            (self.overlays.borrow())(open);
        }
    }

    pub fn hide(&self) {
        crate::wm::blur::clear_window(&self.window);
        if self.window.is_visible() {
            self.window.set_visible(false);
        }
        self.note_overlay(false);
    }

    pub fn show_for(
        &self,
        anchor: &gtk::Button,
        dock: &gtk::ApplicationWindow,
        items: Vec<MenuItem>,
        blur: bool,
    ) {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list.add_css_class("dock-menu");
        for item in items {
            let button = gtk::Button::with_label(item.label);
            button.add_css_class("dock-menu-item");
            button.set_sensitive(item.enabled);
            button.set_has_frame(false);
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            let menu = self.clone();
            let action = Rc::clone(&item.action);
            button.connect_clicked(move |_| {
                menu.hide();
                let action = Rc::clone(&action);
                // Executa depois de fechar o menu, para o diálogo receber o foco.
                glib::idle_add_local_once(move || action());
            });
            list.append(&button);
        }
        self.window.set_child(Some(&list));
        *self.dock.borrow_mut() = Some(dock.clone());
        platform::preview_on_same_monitor(&self.window, dock);
        self.place_next_to(anchor, dock);
        self.window.present();
        self.note_overlay(true);
        let menu = self.clone();
        let anchor_later = anchor.downgrade();
        let dock_later = dock.downgrade();
        let list_later = list.downgrade();
        glib::timeout_add_local(Duration::from_millis(0), move || {
            if let (Some(anchor_later), Some(dock_later)) = (anchor_later.upgrade(), dock_later.upgrade()) {
                menu.place_next_to(&anchor_later, &dock_later);
            }
            if let Some(list_later) = list_later.upgrade() {
                crate::wm::blur::sync_widget(&menu.window, &list_later, blur);
            }
            menu.window.grab_focus();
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

#[derive(Clone)]
pub struct Toast {
    window: gtk::Window,
    generation: Rc<std::cell::Cell<u64>>,
}

impl Toast {
    pub fn new() -> Self {
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_resizable(false);
        window.add_css_class("dock-toast-window");
        platform::init_toast(&window);
        Self {
            window,
            generation: Rc::new(std::cell::Cell::new(0)),
        }
    }

    pub fn destroy(&self) {
        self.window.destroy();
    }

    /// Mostra um aviso curto logo acima da dock.
    pub fn show(&self, text: &str, dock: &gtk::ApplicationWindow) {
        let label = gtk::Label::new(Some(text));
        label.add_css_class("dock-toast");
        self.window.set_child(Some(&label));
        platform::preview_on_same_monitor(&self.window, dock);
        let output = dock
            .surface()
            .and_then(|surface| gtk::prelude::WidgetExt::display(dock).monitor_at_surface(&surface))
            .map(|monitor| monitor.geometry().width())
            .unwrap_or_else(|| dock.width().max(1));
        let bottom = dock.height().max(72) + 8;
        self.place(output / 2, bottom, output);
        self.window.present();
        let toast = self.clone();
        glib::timeout_add_local(Duration::from_millis(0), move || {
            toast.place(output / 2, bottom, output);
            glib::ControlFlow::Break
        });
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let toast = self.clone();
        glib::timeout_add_local(Duration::from_millis(1800), move || {
            if toast.generation.get() == generation {
                toast.window.set_visible(false);
            }
            glib::ControlFlow::Break
        });
    }

    fn place(&self, center: i32, bottom: i32, output: i32) {
        let left = crate::ui::preview::left_margin(center, self.window.width(), output);
        platform::place_preview(&self.window, left, bottom);
    }
}

/// Aviso do sistema, para a mensagem aparecer mesmo com a dock escondida.
pub fn notify(summary: &str, body: &str) {
    let summary = summary.to_string();
    let body = body.to_string();
    std::thread::spawn(move || {
        let result = zbus::block_on(async {
            let connection = zbus::Connection::session().await?;
            connection.call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    crate::identity::APP_NAME,
                    0u32,
                    crate::identity::APP_ID,
                    summary.as_str(),
                    body.as_str(),
                    Vec::<String>::new(),
                    std::collections::HashMap::<String, zbus::zvariant::OwnedVariant>::new(),
                    2500i32,
                ),
            )
            .await?;
            Ok::<(), zbus::Error>(())
        });
        if let Err(err) = result {
            tracing::warn!(%err, "não enviei a notificação");
        }
    });
}

/// Janela "Mudar ícone": arquivo de imagem ou nome do tema de ícones.
pub fn icon_dialog(
    app_name: &str,
    current: &str,
    on_apply: Rc<dyn Fn(String)>,
    on_reset: Rc<dyn Fn()>,
    overlays: Rc<dyn Fn(bool)>,
) {
    let window = gtk::Window::new();
    window.set_title(Some(&format!("Mudar ícone — {app_name}")));
    if let Some(app) = gtk::gio::Application::default().and_downcast::<gtk::Application>() {
        window.set_application(Some(&app));
    }
    window.add_css_class("settings-screen");
    window.set_default_width(380);
    window.set_resizable(false);
    overlays(true);
    let overlays_close = Rc::clone(&overlays);
    window.connect_destroy(move |_| overlays_close(false));

    let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
    root.add_css_class("settings-card");
    for setter in [
        gtk::Widget::set_margin_top,
        gtk::Widget::set_margin_bottom,
        gtk::Widget::set_margin_start,
        gtk::Widget::set_margin_end,
    ] {
        setter(root.upcast_ref::<gtk::Widget>(), 16);
    }

    let preview = gtk::Image::new();
    preview.set_pixel_size(64);
    set_preview(&preview, current);
    root.append(&preview);

    let file_button = gtk::Button::with_label("Escolher arquivo de imagem…");
    root.append(&file_button);

    let hint = gtk::Label::new(Some("Ou informe o nome de um ícone do tema:"));
    hint.set_halign(gtk::Align::Start);
    root.append(&hint);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("ex.: firefox, utilities-terminal"));
    if !crate::ui::icons::looks_like_path(current) {
        entry.set_text(current);
    }
    root.append(&entry);

    // Lista visual de ícones do tema, com busca.
    let icon_list = icon_grid(&entry);
    root.append(&icon_list);
    window.set_default_width(460);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let reset = gtk::Button::with_label("Restaurar padrão");
    let apply = gtk::Button::with_label("Aplicar");
    apply.add_css_class("suggested-action");
    buttons.append(&reset);
    buttons.append(&apply);
    root.append(&buttons);
    window.set_child(Some(&root));

    let entry_preview = entry.clone();
    let preview_changed = preview.clone();
    entry.connect_changed(move |_| set_preview(&preview_changed, entry_preview.text().trim()));

    let window_file = window.downgrade();
    let on_apply_file = Rc::clone(&on_apply);
    file_button.connect_clicked(move |_| {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Escolher imagem do ícone");
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Imagens (png, svg, webp, jpg, jpeg, ico)"));
        for suffix in ["png", "svg", "webp", "jpg", "jpeg", "ico"] {
            filter.add_suffix(suffix);
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        dialog.set_filters(Some(&filters));
        dialog.set_default_filter(Some(&filter));
        let on_apply = Rc::clone(&on_apply_file);
        let window_done = window_file.clone();
        dialog.open(window_file.upgrade().as_ref(), gio::Cancellable::NONE, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    on_apply(path.to_string_lossy().to_string());
                    if let Some(window_done) = window_done.upgrade() {
                        window_done.close();
                    }
                }
            }
        });
    });

    let window_apply = window.downgrade();
    let entry_apply = entry.clone();
    apply.connect_clicked(move |_| {
        let value = entry_apply.text().trim().to_string();
        if !value.is_empty() {
            on_apply(value);
        }
        if let Some(window_apply) = window_apply.upgrade() {
            window_apply.close();
        }
    });
    let window_entry = window.downgrade();
    entry.connect_activate(move |_| {
        if let Some(window_entry) = window_entry.upgrade() {
            window_entry.activate_default();
        }
    });
    window.set_default_widget(Some(&apply));

    let window_reset = window.downgrade();
    reset.connect_clicked(move |_| {
        on_reset();
        if let Some(window_reset) = window_reset.upgrade() {
            window_reset.close();
        }
    });

    window.present();
}


/// Ícones sugeridos primeiro (launcher, distribuições, grade de apps).
pub const CURATED_ICONS: [&str; 16] = [
    "fedora-logo-icon",
    "start-here",
    "start-here-kde",
    "start-here-symbolic",
    "view-app-grid-symbolic",
    "distributor-logo-fedora",
    "applications-all",
    "kde",
    "plasma",
    "applications-system",
    "applications-other",
    "view-grid-symbolic",
    "system-search",
    "folder",
    "utilities-terminal",
    "web-browser",
];

/// Máximo de ícones desenhados de uma vez, para a janela abrir rápido.
pub const ICON_BATCH: usize = 240;

/// Ordena e filtra nomes de ícones: os sugeridos primeiro, depois o resto em
/// ordem alfabética, só os que contêm o texto buscado (sem diferenciar
/// maiúsculas). Sem busca, mostra sugeridos + todos.
pub fn filter_icon_names(all: &[String], query: &str, curated: &[&str]) -> Vec<String> {
    let query = query.trim().to_lowercase();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let matches = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
    for name in curated {
        if all.iter().any(|n| n == name) && matches(name) && seen.insert(name.to_string()) {
            out.push(name.to_string());
        }
    }
    let mut rest: Vec<&String> = all.iter().filter(|n| !seen.contains(*n) && matches(n)).collect();
    rest.sort_by_key(|n| n.to_lowercase());
    for name in rest {
        if seen.insert(name.clone()) {
            out.push(name.clone());
        }
    }
    out
}

fn icon_grid(entry: &gtk::Entry) -> gtk::Box {
    let boxed = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Buscar ícone…"));
    boxed.append(&search);

    let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default().expect("display"));
    let all: Rc<Vec<String>> = Rc::new(theme.icon_names().iter().map(|s| s.to_string()).collect());

    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::Single);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(4);
    flow.set_max_children_per_line(6);
    flow.set_row_spacing(4);
    flow.set_column_spacing(4);
    flow.add_css_class("icon-picker");
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(260);
    scroll.set_child(Some(&flow));
    boxed.append(&scroll);
    let status = gtk::Label::new(None);
    status.set_halign(gtk::Align::Start);
    status.add_css_class("dim-label");
    boxed.append(&status);

    let fill = {
        let flow = flow.clone();
        let status = status.clone();
        let all = Rc::clone(&all);
        move |query: &str| {
            while let Some(child) = flow.first_child() {
                flow.remove(&child);
            }
            let names = filter_icon_names(&all, query, &CURATED_ICONS);
            for name in names.iter().take(ICON_BATCH) {
                let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let image = gtk::Image::from_icon_name(name);
                image.set_pixel_size(32);
                let label = gtk::Label::new(Some(name));
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_max_width_chars(12);
                label.add_css_class("icon-picker-name");
                cell.append(&image);
                cell.append(&label);
                cell.set_tooltip_text(Some(name));
                let child = gtk::FlowBoxChild::new();
                child.set_child(Some(&cell));
                child.set_widget_name(name);
                flow.insert(&child, -1);
            }
            status.set_text(&if names.len() > ICON_BATCH {
                format!("Mostrando {ICON_BATCH} de {} ícones. Use a busca para filtrar.", names.len())
            } else {
                format!("{} ícones", names.len())
            });
        }
    };
    let fill = Rc::new(fill);
    fill("");

    let fill_search = Rc::clone(&fill);
    search.connect_search_changed(move |s| fill_search(s.text().as_str()));

    // Um clique seleciona: coloca o nome no campo (que atualiza a prévia).
    let entry_pick = entry.clone();
    flow.connect_child_activated(move |_, child| {
        entry_pick.set_text(&child.widget_name());
    });
    let entry_sel = entry.clone();
    flow.connect_selected_children_changed(move |flow| {
        if let Some(child) = flow.selected_children().first() {
            entry_sel.set_text(&child.widget_name());
        }
    });
    boxed
}

fn set_preview(image: &gtk::Image, spec: &str) {
    if spec.is_empty() {
        image.set_icon_name(Some("image-missing"));
        return;
    }
    let path = crate::ui::icons::expand_path(spec);
    if path.is_file() {
        let px = image.pixel_size().max(16) * 2;
        match gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&path, px, px, true) {
            Ok(pixbuf) => image.set_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf))),
            Err(_) => image.set_from_file(Some(&path)),
        }
    } else {
        image.set_icon_name(Some(spec));
    }
}


#[cfg(test)]
mod icon_picker_tests {
    use super::*;

    fn names() -> Vec<String> {
        ["zeta", "applications-all", "Firefox", "start-here", "fedora-logo-icon", "firefox-beta"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn curated_icons_come_first_then_alphabetical() {
        let list = filter_icon_names(&names(), "", &CURATED_ICONS);
        assert_eq!(&list[..3], &["fedora-logo-icon", "start-here", "applications-all"]);
        assert_eq!(&list[3..], &["Firefox", "firefox-beta", "zeta"]);
    }

    #[test]
    fn search_filters_case_insensitively() {
        assert_eq!(filter_icon_names(&names(), "FIRE", &CURATED_ICONS), vec!["Firefox", "firefox-beta"]);
        assert_eq!(filter_icon_names(&names(), "  start ", &CURATED_ICONS), vec!["start-here"]);
        assert!(filter_icon_names(&names(), "nada-disso", &CURATED_ICONS).is_empty());
    }

    #[test]
    fn curated_icons_missing_from_theme_are_skipped() {
        let list = filter_icon_names(&["kde".to_string()], "", &CURATED_ICONS);
        assert_eq!(list, vec!["kde"]);
    }
}
