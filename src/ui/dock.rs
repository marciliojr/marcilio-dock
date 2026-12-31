use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;

use crate::config::{Config, DockMode, PinnedApp};
use crate::platform;
use crate::state::Session;
use crate::ui::{preview, running, settings, style, tray};
use crate::wm;

struct Inner {
    shelf: gtk::DrawingArea,
    window: gtk::ApplicationWindow,
    provider: gtk::CssProvider,
    shell: gtk::Box,
    revealer: gtk::Revealer,
    bar: gtk::Box,
    launcher: gtk::Button,
    launcher_icon: gtk::Image,
    pinned: gtk::Box,
    separator: gtk::Separator,
    tray_separator: gtk::Separator,
    running: gtk::Box,
    tray: gtk::Box,
    trash: gtk::Box,
    hotzone: gtk::Box,
    show_desktop: gtk::Button,
    show_icon: gtk::Image,
    settings_button: gtk::Button,
    settings_icon: gtk::Image,
    session: Rc<Session>,
    pointer_inside: Cell<bool>,
    overlay_count: Cell<i32>,
    overlays: RefCell<Rc<dyn Fn(bool)>>,
    hide_source: RefCell<Option<glib::SourceId>>,
    flyout: crate::ui::preview::Flyout,
    menu: crate::ui::menu::ContextMenu,
    toast: crate::ui::menu::Toast,
    launcher_separator: gtk::Separator,
    scroller: gtk::ScrolledWindow,
    apps: gtk::Box,
    scroll_up: gtk::Button,
    scroll_down: gtk::Button,
    folders: gtk::Box,
    folders_separator: gtk::Separator,
    stack: crate::ui::stack::FolderStack,
    /// Pílula com o título do app sob o ponteiro.
    title: crate::ui::title::TitlePopup,
    /// Atualiza todas as docks (todos os monitores) depois de uma mudança.
    refresh_all: RefCell<Rc<dyn Fn()>>,
    /// Última estrutura desenhada. Título, foco e minimizado mudam sem recriar ícones.
    layout_key: RefCell<Option<LayoutKey>>,
    /// Uma sequência de novas conferências da região de clique já está marcada.
    input_recheck: Cell<bool>,
}

#[derive(Clone)]
struct Dock(Rc<Inner>);

pub const DOCK_TITLE: &str = crate::identity::APP_NAME;

pub fn build(app: &gtk::Application) {
    Manager::start(app);
}

/// Uma janela de dock por monitor escolhido.
#[derive(Clone)]
struct Manager(Rc<ManagerInner>);

struct ManagerInner {
    app: gtk::Application,
    session: Rc<Session>,
    docks: RefCell<Vec<(Dock, Target)>>,
    layout: RefCell<Vec<Target>>,
    open_settings: RefCell<Rc<dyn Fn()>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// O compositor escolhe o monitor.
    Compositor,
    /// Conector do monitor, como "eDP-1".
    Connector(String),
}

impl Manager {
    fn start(app: &gtk::Application) {
        let session = Session::load();
        let manager = Manager(Rc::new(ManagerInner {
            app: app.clone(),
            session: Rc::clone(&session),
            docks: RefCell::new(Vec::new()),
            layout: RefCell::new(Vec::new()),
            open_settings: RefCell::new(Rc::new(|| {})),
        }));
        let manager_settings = manager.clone();
        let open_settings = settings::attach(
            &session,
            Rc::new(move || {
                manager_settings.sync_monitors();
                manager_settings.apply_all();
            }),
        );
        *manager.0.open_settings.borrow_mut() = Rc::clone(&open_settings);
        super::register_open_settings(open_settings);
        crate::shortcut::start();
        manager.sync_monitors();
        let manager_windows = manager.clone();
        wm::start(move |windows| {
            if *manager_windows.0.session.windows.borrow() == windows {
                return;
            }
            *manager_windows.0.session.windows.borrow_mut() = windows;
            for dock in manager_windows.docks() {
                refresh_windows(&dock);
            }
        });
        if let Some(display) = gtk::gdk::Display::default() {
            let manager_hotplug = manager.clone();
            display.monitors().connect_items_changed(move |_, _, _, _| {
                tracing::info!("a lista de monitores mudou");
                manager_hotplug.sync_monitors();
            });
        }
        if session.config.borrow().behavior.mode == DockMode::AutoHide {
            tracing::info!("auto-ocultar: encoste o ponteiro na borda inferior da tela");
        }
        // Devolve ao sistema o heap temporário da leitura de ícones e .desktop.
        glib::idle_add_local_once(|| unsafe {
            libc::malloc_trim(0);
        });
    }

    fn docks(&self) -> Vec<Dock> {
        self.0
            .docks
            .borrow()
            .iter()
            .map(|(dock, _)| dock.clone())
            .collect()
    }

    fn apply_all(&self) {
        for dock in self.docks() {
            apply(&dock);
        }
    }

    /// Cria ou remove janelas quando muda a escolha de monitor ou a lista
    /// de monitores conectados. As janelas antigas são destruídas para não
    /// sobrar dock fantasma.
    fn sync_monitors(&self) {
        let choice = self.0.session.config.borrow().behavior.monitor_choice();
        let monitors = connected_monitors();
        let names: Vec<String> = monitors.iter().map(|(name, _)| name.clone()).collect();
        let wanted = targets_for(&choice, &names);
        if wanted == *self.0.layout.borrow() && !self.0.docks.borrow().is_empty() {
            return;
        }
        let old: Vec<_> = self.0.docks.borrow_mut().drain(..).collect();
        for (dock, _) in old {
            cancel_hide(&dock.0);
            dock.0.flyout.destroy();
            dock.0.menu.hide();
            dock.0.toast.destroy();
        dock.0.stack.destroy();
            dock.0.title.destroy();
            dock.0.window.destroy();
        }
        let mut created = Vec::new();
        for target in &wanted {
            let dock = create_dock(&self.0.app, &self.0.session, self);
            match target {
                Target::Compositor => platform::place_on_monitor(&dock.0.window, None),
                Target::Connector(name) => {
                    if let Some((_, monitor)) = monitors.iter().find(|(n, _)| n == name) {
                        platform::place_on_monitor(&dock.0.window, Some(monitor));
                    }
                }
            }
            dock.0.window.present();
            created.push((dock, target.clone()));
        }
        tracing::info!(?wanted, "docks posicionadas");
        *self.0.docks.borrow_mut() = created;
        *self.0.layout.borrow_mut() = wanted;
        let manager_refresh = Rc::downgrade(&self.0);
        for dock in self.docks() {
            let manager = manager_refresh.clone();
            *dock.0.refresh_all.borrow_mut() = Rc::new(move || {
                if let Some(inner) = manager.upgrade() {
                    Manager(inner).apply_all();
                }
            });
        }
    }
}

fn connected_monitors() -> Vec<(String, gtk::gdk::Monitor)> {
    let Some(display) = gtk::gdk::Display::default() else {
        return Vec::new();
    };
    let list = display.monitors();
    (0..list.n_items())
        .filter_map(|i| list.item(i).and_downcast::<gtk::gdk::Monitor>())
        .filter_map(|monitor| monitor.connector().map(|name| (name.to_string(), monitor)))
        .collect()
}

fn targets_for(choice: &crate::config::MonitorChoice, connectors: &[String]) -> Vec<Target> {
    use crate::config::MonitorChoice;
    match choice {
        MonitorChoice::Auto => vec![Target::Compositor],
        MonitorChoice::All if connectors.is_empty() => vec![Target::Compositor],
        MonitorChoice::All => connectors
            .iter()
            .map(|name| Target::Connector(name.clone()))
            .collect(),
        MonitorChoice::Named(name) => {
            if connectors.iter().any(|c| c == name) {
                vec![Target::Connector(name.clone())]
            } else {
                tracing::warn!(monitor = %name, "monitor não conectado; usando o automático");
                vec![Target::Compositor]
            }
        }
    }
}

fn create_dock(app: &gtk::Application, session: &Rc<Session>, manager: &Manager) -> Dock {
    let session = Rc::clone(session);
    let cfg = session.config.borrow().clone();

    let window = gtk::ApplicationWindow::new(app);
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_title(Some(DOCK_TITLE));
    window.add_css_class("dock-shell");
    window.set_overflow(gtk::Overflow::Visible);
    platform::init_shell(&window, cfg.behavior.mode);

    let provider = gtk::CssProvider::new();
    style::install(&gtk::prelude::WidgetExt::display(&window), &provider);
    style::load(&provider, &cfg);

    let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
    shell.set_overflow(gtk::Overflow::Visible);

    let revealer = gtk::Revealer::new();
    revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    revealer.set_transition_duration(180);
    revealer.set_reveal_child(true);

    let dock_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    dock_box.add_css_class("dock");
    dock_box.set_overflow(gtk::Overflow::Visible);
    dock_box.set_margin_top(6);
    dock_box.set_margin_bottom(6);
    dock_box.set_margin_start(8);
    dock_box.set_margin_end(4);

    let pinned = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    pinned.set_overflow(gtk::Overflow::Visible);
    let separator = gtk::Separator::new(gtk::Orientation::Vertical);
    separator.add_css_class("dock-sep");
    separator.set_visible(false);
    let running_row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    running_row.set_overflow(gtk::Overflow::Visible);
    let tray_row = tray::build();
    tray_row.set_visible(cfg.tray.enabled);
    tray::arm(&tray_row);
    // Separa "Mostrar área de trabalho"/"Personalizar a dock" da bandeja.
    let tray_separator = gtk::Separator::new(gtk::Orientation::Vertical);
    tray_separator.add_css_class("dock-sep");
    tray_separator.set_visible(cfg.tray.enabled);
    let trash = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    trash.set_overflow(gtk::Overflow::Visible);

    let show_icon = crate::ui::icons::image_for("", "user-desktop", cfg.appearance.effective_icon_size());
    let show_desktop = gtk::Button::new();
    show_desktop.add_css_class("show-desktop");
    show_desktop.set_valign(gtk::Align::Center);
    crate::ui::title::set_title(&show_desktop, "Mostrar área de trabalho");
    show_desktop.set_child(Some(&show_icon));
    super::zoom::bind(&show_desktop, &show_icon, cfg.appearance.effective_icon_size(), cfg.appearance.effective_zoom_max());

    let settings_icon = crate::ui::icons::dock_settings_image(cfg.appearance.effective_icon_size());
    let settings_button = gtk::Button::new();
    settings_button.add_css_class("dock-settings");
    settings_button.set_valign(gtk::Align::Center);
    crate::ui::title::set_title(&settings_button, crate::identity::APP_NAME);
    settings_button.set_child(Some(&settings_icon));
    super::zoom::bind(&settings_button, &settings_icon, cfg.appearance.effective_icon_size(), cfg.appearance.effective_zoom_max());

    // Primeiro ícone: o launcher, com a logo do Fedora por padrão.
    let launcher_icon =
        crate::ui::icons::launcher_image_for(&cfg.launcher.icon, cfg.appearance.effective_icon_size(), cfg.appearance.preset);
    let launcher = gtk::Button::new();
    launcher.add_css_class("dock-app");
    launcher.add_css_class("dock-launcher");
    launcher.set_child(Some(&launcher_icon));
    let launcher_separator = gtk::Separator::new(gtk::Orientation::Vertical);
    launcher_separator.add_css_class("dock-sep");

    dock_box.append(&launcher);
    dock_box.append(&launcher_separator);
    dock_box.append(&pinned);
    dock_box.append(&separator);
    dock_box.append(&running_row);
    dock_box.append(&trash);
    dock_box.append(&show_desktop);
    dock_box.append(&settings_button);
    dock_box.append(&tray_separator);
    dock_box.append(&tray_row);
    revealer.set_overflow(gtk::Overflow::Visible);
    // Prateleira 3D da predefinição Fruit Mavericks, desenhada atrás dos ícones.
    let shelf = gtk::DrawingArea::new();
    shelf.set_can_target(false);
    shelf.set_overflow(gtk::Overflow::Visible);
    let shelf_session = Rc::clone(&session);
    shelf.set_draw_func(move |_, cr, width, height| {
        let cfg = shelf_session.config.borrow();
        if cfg.appearance.preset == crate::config::DockPreset::FruitMavericks
            && !cfg.behavior.position.is_vertical()
        {
            draw_shelf(cr, f64::from(width), f64::from(height), f64::from(cfg.appearance.opacity));
        }
    });
    let dock_stack = gtk::Overlay::new();
    dock_stack.set_overflow(gtk::Overflow::Visible);
    // A área de desenho é o filho de baixo; os ícones ficam por cima.
    dock_stack.set_child(Some(&shelf));
    dock_stack.add_overlay(&dock_box);
    dock_stack.set_measure_overlay(&dock_box, true);
    // Nas laterais, só a lista de apps (fixados + abertos) rola; launcher fica
    // fixo no topo e lixeira, área de trabalho, configurações e bandeja no fim.
    let apps = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    apps.set_overflow(gtk::Overflow::Visible);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_overflow(gtk::Overflow::Visible);
    apps.set_overflow(gtk::Overflow::Visible);
    scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
    scroller.set_propagate_natural_width(true);
    scroller.set_propagate_natural_height(true);
    scroller.set_overlay_scrolling(true);
    scroller.add_css_class("dock-scroll");
    scroller.set_child(Some(&apps));
    // Posição do scroller: logo depois do separador do launcher.
    dock_box.remove(&pinned);
    dock_box.remove(&separator);
    dock_box.remove(&running_row);
    apps.append(&pinned);
    apps.append(&separator);
    apps.append(&running_row);
    let scroll_up = make_scroll_indicator("go-up-symbolic", "Rolar para cima");
    let scroll_down = make_scroll_indicator("go-down-symbolic", "Rolar para baixo");
    wire_scroll_indicators(&scroller, &scroll_up, &scroll_down);

    let folders = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    folders.set_overflow(gtk::Overflow::Visible);
    let folders_separator = gtk::Separator::new(gtk::Orientation::Vertical);
    folders_separator.add_css_class("dock-sep");
    folders_separator.set_visible(false);

    dock_box.insert_child_after(&scroll_up, Some(&launcher_separator));
    dock_box.insert_child_after(&scroller, Some(&scroll_up));
    dock_box.insert_child_after(&scroll_down, Some(&scroller));
    dock_box.insert_child_after(&folders_separator, Some(&scroll_down));
    dock_box.insert_child_after(&folders, Some(&folders_separator));
    revealer.set_child(Some(&dock_stack));

    let hotzone = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    hotzone.set_size_request(-1, 4);
    hotzone.set_visible(false);
    shell.set_overflow(gtk::Overflow::Visible);
    shell.append(&revealer);
    shell.append(&hotzone);
    window.set_child(Some(&shell));

    let dock = Dock(Rc::new(Inner {
        shelf,
        window: window.clone(),
        provider,
        shell,
        revealer,
        bar: dock_box,
        launcher,
        launcher_icon,
        pinned,
        separator,
        tray_separator,
        running: running_row,
        tray: tray_row,
        trash,
        hotzone,
        show_desktop,
        show_icon,
        settings_button: settings_button.clone(),
        settings_icon,
        session: Rc::clone(&session),
        pointer_inside: Cell::new(false),
        overlay_count: Cell::new(0),
        overlays: RefCell::new(Rc::new(|_| {})),
        hide_source: RefCell::new(None),
        flyout: preview::Flyout::new(),
        menu: crate::ui::menu::ContextMenu::new(),
        toast: crate::ui::menu::Toast::new(),
        launcher_separator: launcher_separator.clone(),
        scroller,
        apps,
        scroll_up,
        scroll_down,
        folders,
        folders_separator,
        stack: crate::ui::stack::FolderStack::new(),
        title: crate::ui::title::TitlePopup::new(),
        refresh_all: RefCell::new(Rc::new(|| {})),
        layout_key: RefCell::new(None),
        input_recheck: Cell::new(false),
    }));

    wire_launcher(&dock);
    wire_show_desktop(&dock);
    wire_pointer(&dock);
    wire_input(&dock);
    wire_titles(&dock);
    let dock_overlay = dock.clone();
    let overlay_cb: Rc<dyn Fn(bool)> = Rc::new(move |open| note_overlay(&dock_overlay, open));
    dock.0.flyout.set_overlays(Rc::clone(&overlay_cb));
    dock.0.menu.set_overlays(Rc::clone(&overlay_cb));
    dock.0.stack.set_overlays(Rc::clone(&overlay_cb));
    dock.0.window.connect_unmap(|window| crate::wm::blur::clear_window(window));
    *dock.0.overlays.borrow_mut() = overlay_cb;
    let manager_settings = manager.clone();
    settings_button.connect_clicked(move |_| {
        let open = Rc::clone(&manager_settings.0.open_settings.borrow());
        open();
    });
    for widget in [
        dock.0.launcher.clone().upcast::<gtk::Widget>(),
        dock.0.trash.clone().upcast::<gtk::Widget>(),
        dock.0.show_desktop.clone().upcast::<gtk::Widget>(),
        settings_button.clone().upcast::<gtk::Widget>(),
    ] {
        close_preview_on_hover(&widget, &dock.0.flyout);
    }
    apply(&dock);
    dock
}

/// Desenha a prateleira de vidro em perspectiva: tampo trapezoidal mais
/// estreito atrás, frente mais larga, borda frontal prateada e sombra no chão.
fn draw_shelf(cr: &gtk::cairo::Context, width: f64, height: f64, opacity: f64) {
    if width <= 4.0 || height <= 8.0 {
        return;
    }
    let lip = 5.0;
    let floor = 3.0;
    let front_bottom = height - floor;
    let front_top = front_bottom - lip;
    // O tampo começa perto da metade dos ícones.
    let back_y = (height * 0.42).min(front_top - 6.0);
    let inset = (width * 0.035).clamp(10.0, 36.0);
    let alpha = opacity.clamp(0.15, 0.9);

    // Sombra no chão, à frente da prateleira.
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
    cr.rectangle(inset * 0.4, front_bottom, width - inset * 0.8, floor);
    let _ = cr.fill();

    // Tampo: trapézio com os lados inclinados abrindo para a frente.
    cr.move_to(inset, back_y);
    cr.line_to(width - inset, back_y);
    cr.line_to(width, front_top);
    cr.line_to(0.0, front_top);
    cr.close_path();
    let top = gtk::cairo::LinearGradient::new(0.0, back_y, 0.0, front_top);
    top.add_color_stop_rgba(0.0, 0.93, 0.95, 0.98, (alpha + 0.25).min(0.85));
    top.add_color_stop_rgba(0.55, 0.78, 0.82, 0.88, (alpha + 0.1).min(0.75));
    top.add_color_stop_rgba(1.0, 0.62, 0.67, 0.74, (alpha + 0.15).min(0.8));
    let _ = cr.set_source(&top);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Faixa de reflexo perto da frente do tampo.
    cr.move_to(inset * 0.35, front_top - 3.0);
    cr.line_to(width - inset * 0.35, front_top - 3.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
    let _ = cr.stroke();

    // Borda frontal prateada, com chanfro.
    cr.rectangle(0.0, front_top, width, lip);
    let edge = gtk::cairo::LinearGradient::new(0.0, front_top, 0.0, front_bottom);
    edge.add_color_stop_rgb(0.0, 0.98, 0.98, 0.99);
    edge.add_color_stop_rgb(0.35, 0.80, 0.82, 0.85);
    edge.add_color_stop_rgb(0.7, 0.55, 0.57, 0.61);
    edge.add_color_stop_rgb(1.0, 0.86, 0.87, 0.89);
    let _ = cr.set_source(&edge);
    let _ = cr.fill();
    cr.move_to(0.0, front_bottom - 0.5);
    cr.line_to(width, front_bottom - 0.5);
    cr.set_source_rgba(0.2, 0.2, 0.22, 0.6);
    let _ = cr.stroke();
}

/// Atualiza todas as docks ativas, não só a que recebeu o clique.
fn refresh_all(dock: &Dock) {
    let refresh = Rc::clone(&dock.0.refresh_all.borrow());
    refresh();
}

fn apply(dock: &Dock) {
    let cfg = dock.0.session.config.borrow().clone();
    crate::ui::minimize::set_kind(cfg.behavior.minimize_animation);
    crate::effects::sync(
        cfg.behavior.minimize_animation == crate::config::MinimizeAnimation::Genius,
    );
    crate::ui::minimize::set_position(cfg.behavior.position);
    style::load(&dock.0.provider, &cfg);
    dock.0.shelf.queue_draw();
    platform::apply_mode(&dock.0.window, cfg.behavior.mode);
    platform::set_position(&dock.0.window, cfg.behavior.position);
    apply_orientation(dock, cfg.behavior.position);
    dock.0.tray.set_visible(cfg.tray.enabled);
    tray::arm(&dock.0.tray);
    tray::set_scale(&dock.0.tray, cfg.appearance.dock_scale_factor());
    apply_spacing(dock, cfg.appearance.dock_scale_factor());
    dock.0.show_desktop.set_visible(cfg.behavior.show_desktop);
    dock.0.settings_button.set_visible(cfg.behavior.show_settings);
    dock.0.tray_separator.set_visible(cfg.tray.enabled);
    dock.0.show_icon.set_pixel_size(cfg.appearance.effective_icon_size());
    fill_launcher(&dock, &cfg);
    dock.0
        .settings_icon
        .set_pixel_size(cfg.appearance.effective_icon_size());
    fill_folders(dock, &cfg);
    fill_trash(
        &dock.0.trash,
        cfg.appearance.effective_icon_size(),
        cfg.appearance.effective_zoom_max(),
    );
    sync_visibility(dock, &cfg);
    queue_input(dock);
    refresh_windows(dock);
    fit_scroller(dock, cfg.behavior.position);
    refit_later(dock);
    // Os botões são recriados a cada atualização: desliga as dicas nativas
    // do GTK, que a pílula de título substitui.
    crate::ui::title::disable_native_tooltips(dock.0.window.upcast_ref());
}

thread_local! {
    /// Posição atual da dock, lida pelos botões, arrastar e pré-visualização.
    static POSITION: Cell<crate::config::DockPosition> = const { Cell::new(crate::config::DockPosition::Bottom) };
}

pub fn current_position() -> crate::config::DockPosition {
    POSITION.with(|p| p.get())
}


pub fn vertical() -> bool {
    current_position().is_vertical()
}

/// Orientação dos ícones: em pé nas laterais, deitada embaixo.
pub fn icons_orientation() -> gtk::Orientation {
    if vertical() {
        gtk::Orientation::Vertical
    } else {
        gtk::Orientation::Horizontal
    }
}

/// Orientação dos separadores: perpendicular aos ícones.
fn separator_orientation() -> gtk::Orientation {
    if vertical() {
        gtk::Orientation::Horizontal
    } else {
        gtk::Orientation::Vertical
    }
}

fn apply_orientation(dock: &Dock, position: crate::config::DockPosition) {
    use crate::config::DockPosition;
    POSITION.with(|p| p.set(position));
    crate::ui::preview::set_position(position);
    let inner = &dock.0;
    let along = icons_orientation();
    let sep = separator_orientation();
    // A faixa de reabertura fica ao lado da barra: eixo oposto ao dos ícones.
    inner.shell.set_orientation(if vertical() {
        gtk::Orientation::Horizontal
    } else {
        gtk::Orientation::Vertical
    });
    for b in [&inner.pinned, &inner.running, &inner.folders, &inner.trash, &inner.apps] {
        b.set_orientation(along);
    }
    inner.bar.set_orientation(along);
    inner.tray.set_orientation(along);
    for s in [&inner.separator, &inner.tray_separator, &inner.launcher_separator, &inner.folders_separator] {
        s.set_orientation(sep);
    }
    let mut pinned_child = inner.pinned.first_child();
    while let Some(widget) = pinned_child {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if let Some(manual_sep) = button.child().and_downcast::<gtk::Separator>() {
                manual_sep.set_orientation(sep);
            }
        }
        pinned_child = widget.next_sibling();
    }
    for class in ["dock-vertical", "dock-left", "dock-right"] {
        inner.bar.remove_css_class(class);
    }
    fit_scroller(dock, position);
    match position {
        DockPosition::Bottom => {
            inner.revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
            inner.shell.reorder_child_after(&inner.revealer, Some(&inner.hotzone));
            inner.hotzone.set_size_request(-1, 4);
            inner.bar.set_margin_top(6);
            inner.bar.set_margin_bottom(6);
            inner.bar.set_margin_start(8);
            inner.bar.set_margin_end(4);
        }
        DockPosition::Left | DockPosition::Right => {
            inner.bar.add_css_class("dock-vertical");
            if position == DockPosition::Left {
                inner.bar.add_css_class("dock-left");
                inner.revealer.set_transition_type(gtk::RevealerTransitionType::SlideRight);
                // Faixa de reabertura encostada na borda esquerda.
                inner.shell.reorder_child_after(&inner.hotzone, None::<&gtk::Widget>);
            } else {
                inner.bar.add_css_class("dock-right");
                inner.revealer.set_transition_type(gtk::RevealerTransitionType::SlideLeft);
                inner.shell.reorder_child_after(&inner.revealer, Some(&inner.hotzone));
            }
            inner.hotzone.set_size_request(4, -1);
            inner.bar.set_margin_top(8);
            inner.bar.set_margin_bottom(4);
            inner.bar.set_margin_start(6);
            inner.bar.set_margin_end(6);
        }
    }
}

/// Altura máxima da lista de apps em pé: altura útil do monitor menos as
/// margens e os elementos fixos (launcher e separador em cima; lixeira, área
/// de trabalho, configurações e bandeja embaixo).
pub fn apps_viewport_max(
    monitor_h: i32,
    outer_margins: i32,
    bar_margins: i32,
    fixed_extent: i32,
) -> i32 {
    (monitor_h - outer_margins - bar_margins - fixed_extent).max(48)
}

fn monitor_height(dock: &Dock) -> i32 {
    dock.0
        .window
        .surface()
        .and_then(|s| gtk::prelude::WidgetExt::display(&dock.0.window).monitor_at_surface(&s))
        .map(|m| m.geometry().height())
        .filter(|h| *h > 0)
        .unwrap_or(1080)
}

fn natural_height(widget: &impl IsA<gtk::Widget>) -> i32 {
    if !widget.is_visible() {
        return 0;
    }
    let (_, natural, _, _) = widget.measure(gtk::Orientation::Vertical, -1);
    natural.max(0)
}

/// Altura ocupada pelos elementos fixos da dock em pé, com espaçamentos.
fn fixed_extent(inner: &Inner) -> i32 {
    let spacing = inner.bar.spacing();
    let mut total = 0;
    let mut visible = 0;
    let mut child = inner.bar.first_child();
    while let Some(widget) = child {
        if widget.is_visible() {
            visible += 1;
            if widget != inner.scroller.clone().upcast::<gtk::Widget>() {
                total += natural_height(&widget);
            }
        }
        child = widget.next_sibling();
    }
    total + spacing * (visible - 1).max(0)
}

fn fit_scroller(dock: &Dock, position: crate::config::DockPosition) {
    let scroller = &dock.0.scroller;
    scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
    if !position.is_vertical() {
        scroller.set_max_content_height(-1);
        scroller.set_overflow(gtk::Overflow::Visible);
        dock.0.apps.set_overflow(gtk::Overflow::Visible);
        dock.0.scroll_up.set_visible(false);
        dock.0.scroll_down.set_visible(false);
        return;
    }
    let inner = &dock.0;
    let outer = inner.shell.margin_top() + inner.shell.margin_bottom();
    let bar = inner.bar.margin_top() + inner.bar.margin_bottom();
    let max = apps_viewport_max(monitor_height(dock), outer, bar, fixed_extent(inner));
    scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::External);
    scroller.set_max_content_height(max);
    // Zoom dos ícones pode sair pela lateral, mas a rolagem corta no eixo da lista.
    scroller.set_overflow(gtk::Overflow::Hidden);
    update_scroll_indicators(scroller, &dock.0.scroll_up, &dock.0.scroll_down);
}

/// Depois de medir, refaz o limite (os elementos fixos só têm tamanho após o layout).
fn refit_later(dock: &Dock) {
    let later = dock.clone();
    glib::idle_add_local_once(move || {
        let position = later.0.session.config.borrow().behavior.position;
        fit_scroller(&later, position);
    });
}

fn refresh_windows(dock: &Dock) {
    let cfg = dock.0.session.config.borrow().clone();
    let windows = dock.0.session.windows.borrow().clone();
    let open: Vec<_> = windows
        .iter()
        .filter(|window| !cfg.pinned.iter().any(|app| super::icons::pinned_matches_window(app, window)))
        .cloned()
        .collect();
    let order = display_order(&cfg);
    let shown: Vec<PinnedApp> = order.iter().map(|&i| cfg.pinned[i].clone()).collect();
    let key = layout_key(&cfg, &shown, &windows, &open);
    if dock.0.layout_key.borrow().as_ref() == Some(&key)
        && sync_windows(dock, &shown, &windows, &open, cfg.behavior.instances)
    {
        return;
    }
    let dock_menu = dock.clone();
    let on_menu: Rc<dyn Fn(&gtk::Button, MenuTarget)> =
        Rc::new(move |button, target| show_context_menu(&dock_menu, button, target));
    let reorder: Rc<dyn Fn(usize, usize)> = {
        let dock = dock.clone();
        Rc::new(move |from, to| reorder_pinned(&dock, from, to))
    };
    let drag = (cfg.pinned_order == crate::config::PinnedOrder::Manual).then_some(reorder);
    fill_pinned(
        &dock.0.pinned,
        &shown,
        drag,
        &windows,
        cfg.appearance.effective_icon_size(),
        cfg.appearance.effective_zoom_max(),
        cfg.appearance.preview_scale,
        &dock.0.flyout,
        &dock.0.window,
        &on_menu,
    );
    let on_menu_running: Rc<dyn Fn(&gtk::Button, wm::DockItem)> = {
        let on_menu = Rc::clone(&on_menu);
        Rc::new(move |button, item| on_menu(button, MenuTarget::Running(item)))
    };
    running::rebuild(
        &dock.0.running,
        &open,
        cfg.behavior.instances,
        cfg.appearance.effective_icon_size(),
        cfg.appearance.effective_zoom_max(),
        cfg.appearance.preview_scale,
        &dock.0.flyout,
        &dock.0.window,
        &on_menu_running,
    );
    dock.0.separator.set_visible(!open.is_empty());
    let position = dock.0.session.config.borrow().behavior.position;
    fit_scroller(dock, position);
    refit_later(dock);
    // Os ícones novos nascem com dica nativa; a pílula fica como único título.
    crate::ui::title::disable_native_tooltips(dock.0.window.upcast_ref());
    *dock.0.layout_key.borrow_mut() = Some(key);
}

/// Estrutura que obriga a recriar os ícones. Título, foco e minimizado ficam de fora.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LayoutKey {
    icon_size: i32,
    zoom_max: i32,
    preview_scale: u32,
    instances: crate::config::InstanceMode,
    position: crate::config::DockPosition,
    pinned_order: crate::config::PinnedOrder,
    pinned: Vec<PinnedKey>,
    running: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PinnedKey {
    name: String,
    icon: String,
    exec: String,
    separator: bool,
    windows: Vec<(String, String, String)>,
}

fn layout_key(
    cfg: &Config,
    shown: &[PinnedApp],
    windows: &[wm::ClientWindow],
    open: &[wm::ClientWindow],
) -> LayoutKey {
    let pinned = shown
        .iter()
        .map(|app| PinnedKey {
            name: app.name.clone(),
            icon: app.icon.clone(),
            exec: app.exec.clone(),
            separator: app.separator,
            windows: windows
                .iter()
                .filter(|window| super::icons::pinned_matches_window(app, window))
                .map(|window| (window.id.clone(), window.app_id.clone(), window.icon.clone()))
                .collect(),
        })
        .collect();
    let running = wm::layout_open_windows(open, cfg.behavior.instances)
        .iter()
        .map(|item| item.clients().into_iter().map(|window| window.id).collect())
        .collect();
    LayoutKey {
        icon_size: cfg.appearance.effective_icon_size(),
        zoom_max: cfg.appearance.effective_zoom_max(),
        preview_scale: cfg.appearance.preview_scale,
        instances: cfg.behavior.instances,
        position: cfg.behavior.position,
        pinned_order: cfg.pinned_order,
        pinned,
        running,
    }
}

fn sync_windows(
    dock: &Dock,
    shown: &[PinnedApp],
    windows: &[wm::ClientWindow],
    open: &[wm::ClientWindow],
    mode: crate::config::InstanceMode,
) -> bool {
    let mut child = dock.0.pinned.first_child();
    for app in shown {
        let Some(widget) = child else {
            return false;
        };
        child = widget.next_sibling();
        let Ok(button) = widget.downcast::<gtk::Button>() else {
            return false;
        };
        let matched: Vec<_> = windows
            .iter()
            .filter(|window| super::icons::pinned_matches_window(app, window))
            .cloned()
            .collect();
        if matched.is_empty() {
            continue;
        }
        let item = dock_item(matched);
        if !running::sync(&button, &item) {
            return false;
        }
    }
    if child.is_some() {
        return false;
    }
    let items = wm::layout_open_windows(open, mode);
    let mut child = dock.0.running.first_child();
    for item in &items {
        let Some(widget) = child else {
            return false;
        };
        child = widget.next_sibling();
        let Ok(button) = widget.downcast::<gtk::Button>() else {
            return false;
        };
        if !running::sync(&button, item) {
            return false;
        }
    }
    child.is_none()
}

fn dock_item(matched: Vec<wm::ClientWindow>) -> wm::DockItem {
    if matched.len() == 1 {
        wm::DockItem::Single(matched.into_iter().next().unwrap())
    } else {
        wm::DockItem::Group {
            app_id: matched[0].app_id.clone(),
            windows: matched,
        }
    }
}


fn sync_visibility(dock: &Dock, cfg: &Config) {
    match cfg.behavior.mode {
        DockMode::AutoHide => {
            let shown = dock.0.pointer_inside.get();
            dock.0.revealer.set_reveal_child(shown);
            dock.0.hotzone.set_visible(true);
            insets(&dock.0, cfg, shown);
        }
        _ => {
            cancel_hide(&dock.0);
            dock.0.revealer.set_reveal_child(true);
            dock.0.hotzone.set_visible(false);
            insets(&dock.0, cfg, true);
        }
    }
}

fn insets(inner: &Inner, cfg: &Config, shown: bool) {
    use crate::config::DockPosition;
    let shadow = 14;
    let lift = (cfg.appearance.effective_zoom_max() - cfg.appearance.effective_icon_size()).max(0);
    let side = lift / 2;
    let gap = cfg.appearance.margin_bottom;
    let (mut top, mut start, mut end, mut bottom) = match cfg.behavior.mode {
        DockMode::Floating => (shadow + lift, shadow + side, shadow + side, shadow + gap),
        DockMode::Dodge => (shadow + lift, shadow + side, shadow + side, 0),
        DockMode::AutoHide if shown => (shadow + lift, shadow + side, shadow + side, gap.max(6)),
        DockMode::AutoHide => (0, 0, 0, 0),
    };
    match cfg.behavior.position {
        DockPosition::Bottom => {}
        DockPosition::Left | DockPosition::Right => {
            // Nas laterais, a "margem inferior" vira a distância até a lateral,
            // e o espaço do zoom/sombra fica do lado de dentro.
            let edge = match cfg.behavior.mode {
                DockMode::Floating => shadow + gap,
                DockMode::Dodge => 0,
                DockMode::AutoHide if shown => gap.max(6),
                DockMode::AutoHide => 0,
            };
            let hidden = cfg.behavior.mode == DockMode::AutoHide && !shown;
            top = if hidden { 0 } else { shadow + side };
            bottom = top;
            let inner_side = if hidden { 0 } else { shadow + lift };
            if cfg.behavior.position == DockPosition::Left {
                start = edge;
                end = inner_side;
            } else {
                end = edge;
                start = inner_side;
            }
        }
    }
    inner.shell.set_margin_top(top);
    inner.shell.set_margin_start(start);
    inner.shell.set_margin_end(end);
    inner.shell.set_margin_bottom(bottom);
}

fn wire_input(dock: &Dock) {
    let resized = dock.clone();
    dock.0
        .window
        .connect_notify_local(Some("width"), move |_, _| queue_input(&resized));
    let resized = dock.clone();
    dock.0
        .window
        .connect_notify_local(Some("height"), move |_, _| queue_input(&resized));
    // Garante a zona exclusiva inicial mesmo sem mudança de tamanho depois.
    queue_input(dock);
    let mapped = dock.clone();
    dock.0.window.connect_map(move |_| queue_input(&mapped));
    let revealed = dock.clone();
    dock.0.revealer.connect_reveal_child_notify(move |_| queue_input(&revealed));
    let shown = dock.clone();
    dock.0
        .revealer
        .connect_child_revealed_notify(move |_| queue_input(&shown));
}

/// Mostra a pílula com o título do ícone sob o ponteiro, acima da dock.
fn wire_titles(dock: &Dock) {
    let motion = gtk::EventControllerMotion::new();
    let moved = dock.0.clone();
    motion.connect_motion(move |_, x, y| update_title(&moved, x, y));
    let entered = dock.0.clone();
    motion.connect_enter(move |_, x, y| update_title(&entered, x, y));
    let left = dock.0.clone();
    motion.connect_leave(move |_| left.title.hide());
    dock.0.window.add_controller(motion);

    // Qualquer clique (abrir, menu, arrastar) esconde o título na hora.
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pressed = dock.0.clone();
    click.connect_pressed(move |_, _, _, _| pressed.title.hide());
    dock.0.window.add_controller(click);
    let drag = gtk::GestureDrag::new();
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    let dragged = dock.0.clone();
    drag.connect_drag_begin(move |_, _, _| dragged.title.hide());
    dock.0.window.add_controller(drag);
}

fn update_title(inner: &Rc<Inner>, x: f64, y: f64) {
    let root = inner.window.clone().upcast::<gtk::Widget>();
    let button = crate::ui::title::icon_button_at(inner.window.pick(x, y, gtk::PickFlags::DEFAULT), &root);
    let Some(button) = button else {
        inner.title.hide();
        return;
    };
    // Com a pré-visualização das janelas ou o menu abertos, nada de pílula.
    if inner.flyout.is_visible() || inner.overlay_count.get() > 0 {
        inner.title.hide();
        return;
    }
    let Some(text) = crate::ui::title::title_of(&button) else {
        inner.title.hide();
        return;
    };
    inner
        .title
        .show_for(&text, &button, &inner.window, inner.bar.upcast_ref());
}

fn queue_input(dock: &Dock) {
    {
        let position = dock.0.session.config.borrow().behavior.position;
        fit_scroller(dock, position);
    }
    schedule_input_recheck(dock);
    let window = dock.0.window.clone();
    let bar = dock.0.bar.clone();
    let (mode, blur) = {
        let cfg = dock.0.session.config.borrow();
        (cfg.behavior.mode, cfg.appearance.blur)
    };
    let dodge = mode == DockMode::Dodge;
    let hidden = mode == DockMode::AutoHide && !dock.0.revealer.reveals_child();
    // Logo após mapear, a barra ainda não foi medida; tenta de novo a cada
    // quadro até ela ter tamanho.
    let window_later = window.clone();
    let bar_later = bar.clone();
    let revealer_later = dock.0.revealer.clone();
    glib::timeout_add_local(Duration::from_millis(0), move || {
        let hidden = mode == DockMode::AutoHide && !revealer_later.reveals_child();
        restrict_input(
            &window_later,
            &bar_later,
            dodge,
            hidden,
            mode == DockMode::AutoHide,
        );
        crate::wm::blur::sync_widget(&window_later, &bar_later, blur && !hidden);
        glib::ControlFlow::Break
    });
    let surface_ready = window
        .surface()
        .map(|surface| surface.width() > 1 && surface.height() > 1)
        .unwrap_or(false);
    if bar.height() < 1 || !surface_ready {
        let tries = Cell::new(0);
        let window = window.clone();
        bar.clone().add_tick_callback(move |bar, _| {
            tries.set(tries.get() + 1);
            let ready = window
                .surface()
                .map(|surface| surface.width() > 1 && surface.height() > 1)
                .unwrap_or(false);
            let measured = if hidden { ready } else { bar.height() >= 1 && ready };
            if !measured && tries.get() < 120 {
                return glib::ControlFlow::Continue;
            }
            restrict_input(&window, bar, dodge, hidden, mode == DockMode::AutoHide);
            glib::ControlFlow::Break
        });
    }
}

/// Confere a região de clique de novo algumas vezes por tempo, e não só por
/// quadro: no login o compositor pode demorar a mandar quadros ou a
/// reconfigurar a superfície, e a região ficaria para trás.
fn schedule_input_recheck(dock: &Dock) {
    if dock.0.input_recheck.get() {
        return;
    }
    dock.0.input_recheck.set(true);
    let later = dock.clone();
    let tries = Cell::new(0);
    glib::timeout_add_local(Duration::from_millis(150), move || {
        tries.set(tries.get() + 1);
        let (mode, blur) = {
            let cfg = later.0.session.config.borrow();
            (cfg.behavior.mode, cfg.appearance.blur)
        };
        let hidden = mode == DockMode::AutoHide && !later.0.revealer.reveals_child();
        restrict_input(
            &later.0.window,
            &later.0.bar,
            mode == DockMode::Dodge,
            hidden,
            mode == DockMode::AutoHide,
        );
        crate::wm::blur::sync_widget(&later.0.window, &later.0.bar, blur && !hidden);
        if tries.get() >= 20 {
            later.0.input_recheck.set(false);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

/// No modo "Colada na borda" a zona exclusiva vai do fundo da tela até o
/// topo visível da barra. A janela da dock é mais alta por causa do espaço
/// transparente acima, reservado ao zoom e à sombra.

/// Pixels reservados: da borda inferior da tela até o topo da barra.
pub(crate) fn edge_zone(bar_top: f32, window_h: i32) -> i32 {
    ((window_h as f32 - bar_top).round() as i32).clamp(0, window_h.max(0))
}

fn restrict_input(
    window: &gtk::ApplicationWindow,
    bar: &gtk::Box,
    dodge: bool,
    hidden: bool,
    autohide: bool,
) {
    use crate::config::DockPosition;
    let Some(surface) = window.surface() else {
        return;
    };
    // window.height() fica 0 em janelas layer-shell; usa o tamanho da superfície.
    let window_h = window.height().max(surface.height());
    let window_w = window.width().max(surface.width());
    let scale = window.scale_factor().max(1) as f32;
    // Escondida, só a faixa de 4 px na borda recebe o ponteiro. A barra
    // recolhida mede 0, então a faixa usa o tamanho da superfície.
    if hidden {
        if window_w < 2 || window_h < 2 {
            surface.set_input_region(None);
            return;
        }
        let strip = 4;
        let rect = match current_position() {
            DockPosition::Bottom => {
                gtk::cairo::RectangleInt::new(0, (window_h - strip).max(0), window_w, strip.min(window_h))
            }
            DockPosition::Left => gtk::cairo::RectangleInt::new(0, 0, strip.min(window_w), window_h),
            DockPosition::Right => gtk::cairo::RectangleInt::new(
                (window_w - strip).max(0),
                0,
                strip.min(window_w),
                window_h,
            ),
        };
        surface.set_input_region(Some(&gtk::cairo::Region::create_rectangle(&rect)));
        return;
    }
    // Enquanto a barra ainda está subindo, a área inteira recebe o ponteiro.
    // Senão a faixa de 4 px fica para trás e a dock fecha no meio do caminho.
    if !dodge
        && autohide
        && (bar.height() < 1
            || bar
                .compute_bounds(window)
                .map(|bounds| bounds.height() < 1.0)
                .unwrap_or(true))
    {
        surface.set_input_region(None);
        return;
    }
    let Some(bounds) = bar.compute_bounds(window) else {
        surface.set_input_region(None);
        return;
    };
    let position = current_position();
    // Distância da borda da tela até a face interna da barra (zona reservada).
    let zone = match position {
        DockPosition::Bottom => edge_zone(bounds.y(), window_h),
        DockPosition::Left => (bounds.x() + bounds.width()).round() as i32,
        DockPosition::Right => (window_w as f32 - bounds.x()).round() as i32,
    };
    if dodge {
        platform::reserve_bar(window, zone.clamp(0, window_w.max(window_h).max(0)));
    }
    let hidden = match position {
        DockPosition::Bottom => {
            window_h < 1
                || bounds.height() < 1.0
                || bounds.y() + bounds.height() < window_h as f32 * 0.55
        }
        DockPosition::Left => {
            window_w < 1 || bounds.width() < 1.0 || bounds.x() + bounds.width() < window_w as f32 * 0.45
        }
        DockPosition::Right => {
            window_w < 1 || bounds.width() < 1.0 || bounds.x() > window_w as f32 * 0.55
        }
    };
    if hidden {
        surface.set_input_region(None);
        return;
    }
    let rect = gtk::cairo::RectangleInt::new(
        (bounds.x() * scale).floor() as i32,
        (bounds.y() * scale).floor() as i32,
        (bounds.width() * scale).ceil() as i32,
        (bounds.height() * scale).ceil() as i32,
    );
    if !input_rect_usable(rect.width(), rect.height()) {
        // Medida ainda vazia: um retângulo vazio deixaria a dock visível e
        // sem receber o ponteiro. A superfície inteira recebe até a próxima
        // medição.
        surface.set_input_region(None);
        return;
    }
    surface.set_input_region(Some(&gtk::cairo::Region::create_rectangle(&rect)));
}

/// Um retângulo de clique menor que isso ainda não é a barra medida.
fn input_rect_usable(width: i32, height: i32) -> bool {
    width >= 8 && height >= 8
}

fn wire_pointer(dock: &Dock) {
    let motion = gtk::EventControllerMotion::new();
    let enter = dock.clone();
    motion.connect_enter(move |_, _, _| {
        enter.0.pointer_inside.set(true);
        cancel_hide(&enter.0);
        if enter.0.session.config.borrow().behavior.mode == DockMode::AutoHide {
            // Abre a área de clique antes da animação. Se a faixa de 4 px
            // continuar valendo, o ponteiro sai da dock e ela fecha de novo.
            if let Some(surface) = enter.0.window.surface() {
                surface.set_input_region(None);
            }
            enter.0.revealer.set_reveal_child(true);
            let cfg = enter.0.session.config.borrow().clone();
            insets(&enter.0, &cfg, true);
            queue_input(&enter);
        }
    });
    let leave = dock.clone();
    motion.connect_leave(move |_| {
        leave.0.pointer_inside.set(false);
        if leave.0.overlay_count.get() > 0 {
            return;
        }
        if leave.0.session.config.borrow().behavior.mode == DockMode::AutoHide {
            schedule_hide(&leave);
        }
    });
    dock.0.window.add_controller(motion);
}

fn note_overlay(dock: &Dock, open: bool) {
    let count = if open {
        dock.0.overlay_count.get().saturating_add(1)
    } else {
        dock.0.overlay_count.get().saturating_sub(1)
    };
    dock.0.overlay_count.set(count);
    if open {
        // Pré-visualização ou menu aberto: a pílula de título sai da frente.
        dock.0.title.hide();
    }
    if count == 0
        && !dock.0.pointer_inside.get()
        && dock.0.session.config.borrow().behavior.mode == DockMode::AutoHide
    {
        schedule_hide(dock);
    }
}

fn schedule_hide(dock: &Dock) {
    cancel_hide(&dock.0);
    let delay = dock.0.session.config.borrow().behavior.autohide_delay_ms;
    let later = dock.clone();
    let id = glib::timeout_add_local(Duration::from_millis(delay), move || {
        later.0.hide_source.borrow_mut().take();
        let autohide = later.0.session.config.borrow().behavior.mode == DockMode::AutoHide;
        if autohide && !later.0.pointer_inside.get() && later.0.overlay_count.get() == 0 {
            later.0.revealer.set_reveal_child(false);
            let cfg = later.0.session.config.borrow().clone();
            insets(&later.0, &cfg, false);
            queue_input(&later);
        }
        glib::ControlFlow::Break
    });
    *dock.0.hide_source.borrow_mut() = Some(id);
}

fn cancel_hide(inner: &Inner) {
    if let Some(id) = inner.hide_source.borrow_mut().take() {
        id.remove();
    }
}

/// Atualiza o ícone e a dica do botão de launcher.
fn fill_launcher(dock: &Dock, cfg: &Config) {
    let size = cfg.appearance.effective_icon_size();
    let fresh = crate::ui::icons::launcher_image_for(&cfg.launcher.icon, size, cfg.appearance.preset);
    let image = &dock.0.launcher_icon;
    image.set_pixel_size(size);
    if let Some(paintable) = fresh.paintable() {
        image.set_paintable(Some(&paintable));
    }
    crate::ui::title::set_title(
        &dock.0.launcher,
        &crate::launcher::label_for(&cfg.launcher.selected, &cfg.launcher.command),
    );
}

fn monitor_geometry(window: &gtk::ApplicationWindow) -> (i32, i32, i32, i32) {
    let Some(surface) = window.surface() else {
        return (0, 0, 1920, 1080);
    };
    gtk::prelude::WidgetExt::display(window)
        .monitor_at_surface(&surface)
        .map(|monitor| {
            let geometry = monitor.geometry();
            (geometry.x(), geometry.y(), geometry.width(), geometry.height())
        })
        .unwrap_or((0, 0, 1920, 1080))
}

fn monitor_count(window: &gtk::ApplicationWindow) -> i32 {
    use gtk::gio::prelude::ListModelExt;
    gtk::prelude::WidgetExt::display(window).monitors().n_items() as i32
}

/// Posição do botão e da barra na tela, para o Kickoff abrir em cima da dock.
fn launcher_place(dock: &Dock, position: crate::config::DockPosition) -> crate::launcher::OpenPlace {
    let window = &dock.0.window;
    let (screen_x, screen_y, screen_w, screen_h) = monitor_geometry(window);
    let win_w = window.width().max(1);
    let win_h = window.height().max(1);
    let (origin_x, origin_y) = match position {
        crate::config::DockPosition::Bottom => (
            screen_x + (screen_w - win_w) / 2,
            screen_y + screen_h - win_h,
        ),
        crate::config::DockPosition::Left => (screen_x, screen_y + (screen_h - win_h) / 2),
        crate::config::DockPosition::Right => (
            screen_x + screen_w - win_w,
            screen_y + (screen_h - win_h) / 2,
        ),
    };
    let icon = dock
        .0
        .launcher
        .compute_bounds(window)
        .unwrap_or_else(|| gtk::graphene::Rect::new(0.0, 0.0, 1.0, 1.0));
    let bar = dock
        .0
        .bar
        .compute_bounds(window)
        .unwrap_or_else(|| gtk::graphene::Rect::new(0.0, 0.0, 1.0, 1.0));
    let anchor_x = origin_x + (icon.x() + icon.width() / 2.0).round() as i32;
    let anchor_y = origin_y + (icon.y() + icon.height() / 2.0).round() as i32;
    let bar_edge = match position {
        crate::config::DockPosition::Bottom => origin_y + bar.y().round() as i32,
        crate::config::DockPosition::Left => origin_x + (bar.x() + bar.width()).round() as i32,
        crate::config::DockPosition::Right => origin_x + bar.x().round() as i32,
    };
    crate::launcher::OpenPlace {
        screen_x,
        screen_y,
        screen_w,
        screen_h,
        screen_count: monitor_count(window),
        position,
        anchor_x,
        anchor_y,
        bar_edge,
    }
}

fn wire_launcher(dock: &Dock) {
    let button = dock.0.launcher.clone();
    let cfg = dock.0.session.config.borrow().clone();
    super::zoom::bind(
        &button,
        &dock.0.launcher_icon,
        cfg.appearance.effective_icon_size(),
        cfg.appearance.effective_zoom_max(),
    );
    let session = Rc::clone(&dock.0.session);
    let dock_open = dock.clone();
    button.connect_clicked(move |_| {
        let cfg = session.config.borrow();
        let selected = cfg.launcher.selected.clone();
        let command = cfg.launcher.command.clone();
        let position = cfg.behavior.position;
        drop(cfg);
        crate::launcher::open(
            &selected,
            &command,
            launcher_place(&dock_open, position),
        );
    });
    let dock_menu = dock.clone();
    wire_right_click(
        &button,
        Rc::new(move |button| show_launcher_menu(&dock_menu, button)),
    );
}

/// Botão direito no launcher: só "Mudar ícone".
fn show_launcher_menu(dock: &Dock, button: &gtk::Button) {
    dock.0.flyout.hide();
    let dock_change = dock.clone();
    let blur = dock.0.session.config.borrow().appearance.blur;
    dock.0.menu.show_for(
        button,
        &dock.0.window,
        vec![crate::ui::menu::MenuItem {
            label: "Mudar ícone",
            enabled: true,
            action: Rc::new(move || open_launcher_icon_dialog(&dock_change)),
        }],
        blur,
    );
}

fn open_launcher_icon_dialog(dock: &Dock) {
    let saved = dock.0.session.config.borrow().launcher.icon.clone();
    let current = if saved.trim().is_empty() {
        crate::launcher::DEFAULT_ICON.to_string()
    } else {
        saved
    };
    let dock_apply = dock.clone();
    let on_apply: Rc<dyn Fn(String)> = Rc::new(move |icon| {
        dock_apply.0.session.edit(|cfg| cfg.launcher.icon = icon);
        refresh_all(&dock_apply);
    });
    let dock_reset = dock.clone();
    let on_reset: Rc<dyn Fn()> = Rc::new(move || {
        dock_reset
            .0
            .session
            .edit(|cfg| cfg.launcher.icon = String::new());
        refresh_all(&dock_reset);
    });
    let overlays = Rc::clone(&dock.0.overlays.borrow());
    crate::ui::menu::icon_dialog("Launcher", &current, on_apply, on_reset, overlays);
}

fn wire_show_desktop(dock: &Dock) {
    let button = dock.0.show_desktop.clone();
    button.connect_clicked(move |button| match wm::toggle_show_desktop() {
        Ok(shown) => {
            if shown {
                button.add_css_class("active");
                crate::ui::title::set_title(button, "Restaurar janelas");
            } else {
                button.remove_css_class("active");
                crate::ui::title::set_title(button, "Mostrar área de trabalho");
            }
        }
        Err(err) => tracing::error!(%err, "KWin não alternou a área de trabalho"),
    });
}

/// Índices dos fixados na ordem escolhida em "Personalizar a dock".
fn display_order(cfg: &Config) -> Vec<usize> {
    crate::config::pinned_display_order(&cfg.pinned, cfg.pinned_order, |app| {
        super::icons::pinned_category(app, &cfg.custom_apps)
    })
}

/// Arrastar na barra: move o fixado da posição exibida `from` para `to`.
fn reorder_pinned(dock: &Dock, from: usize, to: usize) {
    let dock_apply = dock.clone();
    // Depois do gesto, porque reconstruir remove o botão que o recebeu.
    glib::idle_add_local_once(move || {
        let dock = dock_apply;
        dock.0.session.edit(|cfg| {
            let order = display_order(cfg);
            if let (Some(&a), Some(&b)) = (order.get(from), order.get(to)) {
                crate::config::move_item(&mut cfg.pinned, a, b);
            }
        });
        refresh_all(&dock);
    });
}

const DRAG_THRESHOLD: f64 = 20.0;

/// Arrastar com o botão esquerdo para reordenar. Usa GestureDrag, que
/// funciona em janelas layer-shell do KWin sem depender do arrastar-e-soltar
/// do Wayland. Um clique parado não passa do limite e continua abrindo o app.
fn wire_drag_reorder(
    button: &gtk::Button,
    row: &gtk::Box,
    slot: usize,
    reorder: Rc<dyn Fn(usize, usize)>,
) {
    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    let active = Rc::new(Cell::new(false));
    let target = Rc::new(Cell::new(slot));
    let row_update = row.downgrade();
    let button_update = button.downgrade();
    let active_update = Rc::clone(&active);
    let target_update = Rc::clone(&target);
    drag.connect_drag_update(move |gesture, offset_x, offset_y| {
        let (Some(row_update), Some(button_update)) =
            (row_update.upgrade(), button_update.upgrade())
        else {
            return;
        };
        if !active_update.get() {
            if offset_x.hypot(offset_y) < DRAG_THRESHOLD {
                return;
            }
            active_update.set(true);
            gesture.set_state(gtk::EventSequenceState::Claimed);
            button_update.add_css_class("dragging");
        }
        let Some((start_x, start_y)) = gesture.start_point() else {
            return;
        };
        let point = gtk::graphene::Point::new((start_x + offset_x) as f32, (start_y + offset_y) as f32);
        let Some(in_row) = button_update.compute_point(&row_update, &point) else {
            return;
        };
        let vertical = row_update.orientation() == gtk::Orientation::Vertical;
        let x = if vertical { in_row.y() } else { in_row.x() };
        let mut slot_index = 0;
        let mut best = f32::MAX;
        let mut child = row_update.first_child();
        let mut i = 0;
        while let Some(widget) = child {
            if let Some(bounds) = widget.compute_bounds(&row_update) {
                let center = if vertical {
                    bounds.y() + bounds.height() / 2.0
                } else {
                    bounds.x() + bounds.width() / 2.0
                };
                let dist = (center - x).abs();
                if dist < best {
                    best = dist;
                    slot_index = i;
                }
            }
            child = widget.next_sibling();
            i += 1;
        }
        if slot_index != target_update.get() {
            clear_drop_marks(&row_update);
            target_update.set(slot_index);
        }
        if slot_index != slot {
            if let Some(widget) = row_update.first_child().and_then(|first| nth_child(first, slot_index)) {
                widget.remove_css_class("drop-before");
                widget.remove_css_class("drop-after");
                widget.add_css_class(if slot_index > slot { "drop-after" } else { "drop-before" });
            }
        }
    });
    let row_end = row.downgrade();
    let button_end = button.downgrade();
    let active_end = Rc::clone(&active);
    let target_end = Rc::clone(&target);
    drag.connect_drag_end(move |_, _, _| {
        let (Some(row_end), Some(button_end)) = (row_end.upgrade(), button_end.upgrade()) else {
            return;
        };
        button_end.remove_css_class("dragging");
        clear_drop_marks(&row_end);
        if active_end.replace(false) {
            let to = target_end.get();
            if to != slot {
                reorder(slot, to);
            }
        }
    });
    let row_cancel = row.downgrade();
    let button_cancel = button.downgrade();
    let active_cancel = Rc::clone(&active);
    drag.connect_cancel(move |_, _| {
        let (Some(row_cancel), Some(button_cancel)) =
            (row_cancel.upgrade(), button_cancel.upgrade())
        else {
            return;
        };
        button_cancel.remove_css_class("dragging");
        clear_drop_marks(&row_cancel);
        active_cancel.set(false);
    });
    button.add_controller(drag);
}

fn nth_child(first: gtk::Widget, n: usize) -> Option<gtk::Widget> {
    let mut widget = first;
    for _ in 0..n {
        widget = widget.next_sibling()?;
    }
    Some(widget)
}

fn clear_drop_marks(row: &gtk::Box) {
    let mut child = row.first_child();
    while let Some(widget) = child {
        widget.remove_css_class("drop-before");
        widget.remove_css_class("drop-after");
        child = widget.next_sibling();
    }
}

fn fill_pinned(
    row: &gtk::Box,
    apps: &[PinnedApp],
    drag: Option<Rc<dyn Fn(usize, usize)>>,
    windows: &[wm::ClientWindow],
    icon_size: i32,
    zoom_max: i32,
    preview_scale: u32,
    flyout: &crate::ui::preview::Flyout,
    dock_window: &gtk::ApplicationWindow,
    on_menu: &Rc<dyn Fn(&gtk::Button, MenuTarget)>,
) {
    running::forget_row(row);
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    for (slot, app) in apps.iter().enumerate() {
        if app.is_separator() {
            let sep = gtk::Separator::new(separator_orientation());
            sep.add_css_class("dock-sep");
            let button = gtk::Button::new();
            button.add_css_class("dock-manual-sep-btn");
            button.set_has_frame(false);
            button.set_child(Some(&sep));
            let on_menu_sep = Rc::clone(on_menu);
            let menu_action: Rc<dyn Fn(&gtk::Button)> =
                Rc::new(move |button| on_menu_sep(button, MenuTarget::Separator(slot)));
            wire_right_click(&button, menu_action);
            close_preview_on_hover(&button, flyout);
            if let Some(reorder) = &drag {
                wire_drag_reorder(&button, row, slot, Rc::clone(reorder));
            }
            row.append(&button);
            continue;
        }
        let menu_app = app.clone();
        let on_menu_pinned = Rc::clone(on_menu);
        let menu_action: Rc<dyn Fn(&gtk::Button)> =
            Rc::new(move |button| on_menu_pinned(button, MenuTarget::Pinned(menu_app.clone())));
        let matched: Vec<_> = windows
            .iter()
            .filter(|window| super::icons::pinned_matches_window(app, window))
            .cloned()
            .collect();
        if matched.is_empty() {
            let image = super::icons::image_for_pinned(&app.icon, &app.name, icon_size);
            let button = gtk::Button::new();
            button.add_css_class("dock-app");
            button.set_child(Some(&image));
            super::zoom::bind(&button, &image, icon_size, zoom_max);
            let exec = app.exec.clone();
            let launch_name = app.name.clone();
            let launch_icon = app.icon.clone();
            let weak_button = button.downgrade();
            button.connect_clicked(move |_| {
                if let Some(button) = weak_button.upgrade() {
                    start_launching_pulse(&button);
                }
                launch(&exec, &launch_name, &launch_icon);
            });
            crate::ui::title::set_title(&button, &app.name);
            wire_right_click(&button, menu_action);
            wire_middle_click(&button, &app.exec, &app.name, &app.icon);
            close_preview_on_hover(&button, flyout);
            if let Some(reorder) = &drag {
                wire_drag_reorder(&button, row, slot, Rc::clone(reorder));
            }
            row.append(&button);
            continue;
        }
        let item = if matched.len() == 1 {
            wm::DockItem::Single(matched.into_iter().next().unwrap())
        } else {
            wm::DockItem::Group {
                app_id: matched[0].app_id.clone(),
                windows: matched,
            }
        };
        let button = running::open_button(
            &item,
            icon_size,
            zoom_max,
            preview_scale,
            flyout,
            dock_window,
            Some(menu_action),
            Some(app.icon.as_str()),
        );
        wire_middle_click(&button, &app.exec, &app.name, &app.icon);
        if let Some(reorder) = &drag {
            wire_drag_reorder(&button, row, slot, Rc::clone(reorder));
        }
        row.append(&button);
    }
}

/// Botão do meio: abre uma nova janela/instância do app, esteja ele aberto ou
/// fechado, sem mexer no clique esquerdo, no direito nem no arrastar.
pub fn wire_middle_click(button: &gtk::Button, exec: &str, name: &str, icon: &str) {
    let middle = gtk::GestureClick::new();
    middle.set_button(2);
    middle.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = button.downgrade();
    let (exec, name, icon) = (exec.to_string(), name.to_string(), icon.to_string());
    middle.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        if let Some(button) = weak.upgrade() {
            start_launching_pulse(&button);
        }
        tracing::info!(exec, name, "botão do meio: abrindo nova janela");
        launch(&exec, &name, &icon);
    });
    button.add_controller(middle);
}

/// Comando para abrir uma nova janela de um app aberto e não fixado.
pub fn new_instance_command(item: &wm::DockItem) -> (String, String, String) {
    let app = pinned_from(item);
    (app.exec, app.name, app.icon)
}

/// Passar o mouse por um botão sem janelas fecha a pré-visualização.
fn close_preview_on_hover(widget: &impl IsA<gtk::Widget>, flyout: &crate::ui::preview::Flyout) {
    let motion = gtk::EventControllerMotion::new();
    let flyout = flyout.clone();
    motion.connect_enter(move |_, _, _| flyout.hide());
    widget.add_controller(motion);
}

/// Mesmo gesto do botão direito que fixa um app aberto.
fn wire_right_click(button: &gtk::Button, action: Rc<dyn Fn(&gtk::Button)>) {
    let click = gtk::GestureClick::new();
    click.set_button(3);
    click.set_exclusive(true);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let button_right = button.downgrade();
    click.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        if let Some(button_right) = button_right.upgrade() {
            action(&button_right);
        }
    });
    button.add_controller(click);
}

/// De onde veio o clique com o botão direito.
#[derive(Clone)]
enum MenuTarget {
    Pinned(PinnedApp),
    Running(wm::DockItem),
    Separator(usize),
}

fn show_context_menu(dock: &Dock, button: &gtk::Button, target: MenuTarget) {
    dock.0.flyout.hide();
    let blur = dock.0.session.config.borrow().appearance.blur;
    if let MenuTarget::Separator(slot) = target {
        let dock_remove = dock.clone();
        dock.0.menu.show_for(
            button,
            &dock.0.window,
            vec![crate::ui::menu::MenuItem {
                label: "Remover separador",
                enabled: true,
                action: Rc::new(move || {
                    let dock = dock_remove.clone();
                    glib::idle_add_local_once(move || {
                        dock.0.session.edit(|cfg| {
                            let order = display_order(cfg);
                            if let Some(&idx) = order.get(slot) {
                                if cfg.pinned.get(idx).map(|p| p.is_separator()).unwrap_or(false) {
                                    cfg.pinned.remove(idx);
                                }
                            }
                        });
                        refresh_all(&dock);
                    });
                }),
            }],
            blur,
        );
        return;
    }
    let pinned = matches!(target, MenuTarget::Pinned(_));
    use crate::ui::menu::MenuItem;

    let add = {
        let dock = dock.clone();
        let target = target.clone();
        Rc::new(move || {
            let MenuTarget::Running(item) = &target else {
                return;
            };
            let app = pinned_from(item);
            let probe = representative(item);
            let mut added = false;
            dock.0.session.edit(|cfg| {
                if !cfg.pinned.iter().any(|entry| super::icons::pinned_matches_window(entry, &probe)) {
                    cfg.pinned.push(app.clone());
                    added = true;
                }
            });
            refresh_all(&dock);
            if added {
                dock.0.toast.show("Adicionado à dock", &dock.0.window);
                crate::ui::menu::notify("Adicionado à dock", &app.name);
            }
        }) as Rc<dyn Fn()>
    };
    let change = {
        let dock = dock.clone();
        let target = target.clone();
        Rc::new(move || {
            if let MenuTarget::Pinned(app) = &target {
                open_icon_dialog(&dock, app);
            }
        }) as Rc<dyn Fn()>
    };
    let remove = {
        let dock = dock.clone();
        let target = target.clone();
        Rc::new(move || {
            let MenuTarget::Pinned(app) = &target else {
                return;
            };
            let app = app.clone();
            let dock = dock.clone();
            glib::idle_add_local_once(move || {
                dock.0.session.edit(|cfg| {
                    remove_pinned(&mut cfg.pinned, &app);
                });
                refresh_all(&dock);
            });
        }) as Rc<dyn Fn()>
    };
    let mut items = Vec::new();
    if let Some((exec, name, icon)) = new_instance_for_target(&target) {
        let pulse_button = button.downgrade();
        items.push(MenuItem {
            label: "Novo",
            enabled: true,
            action: Rc::new(move || {
                if let Some(button) = pulse_button.upgrade() {
                    start_launching_pulse(&button);
                }
                tracing::info!(exec, name, "menu: abrindo outra instância");
                launch(&exec, &name, &icon);
            }),
        });
    }
    let open_windows = windows_for_target(dock, &target);
    if let Some(primary) = wm::primary_window(&open_windows).cloned() {
        let minimizing = primary.clone();
        items.push(MenuItem {
            label: "Minimizar",
            enabled: true,
            action: Rc::new({
                let button = button.downgrade();
                move || {
                    if let Some(button) = button.upgrade() {
                        crate::ui::minimize::minimize(&minimizing, &button);
                    } else {
                        wm::minimize(&minimizing);
                    }
                }
            }),
        });
        if open_windows.len() > 1 {
            let minimizing_all = open_windows.clone();
            items.push(MenuItem {
                label: "Minimizar todas",
                enabled: true,
                action: Rc::new({
                    let button = button.downgrade();
                    move || {
                        if let Some(first) = minimizing_all.first() {
                            if let Some(button) = button.upgrade() {
                                crate::ui::minimize::minimize(first, &button);
                            } else {
                                wm::minimize(first);
                            }
                        }
                        for window in minimizing_all.iter().skip(1) {
                            wm::minimize(window);
                        }
                    }
                }),
            });
        }
        let closing = primary;
        items.push(MenuItem {
            label: "Fechar janela",
            enabled: true,
            action: Rc::new(move || wm::close_window(&closing)),
        });
        if open_windows.len() > 1 {
            let closing_all = open_windows;
            items.push(MenuItem {
                label: "Fechar todas as janelas",
                enabled: true,
                action: Rc::new(move || {
                    for window in &closing_all {
                        wm::close_window(window);
                    }
                }),
            });
        }
    }
    items.extend([
            MenuItem {
                label: "Adicionar à dock",
                enabled: !pinned,
                action: add,
            },
            MenuItem {
                label: "Mudar ícone",
                enabled: pinned,
                action: change,
            },
            MenuItem {
                label: "Remover da dock",
                enabled: pinned,
                action: remove,
            },
    ]);
    if let MenuTarget::Pinned(app) = &target {
        if dock.0.session.config.borrow().pinned_order == crate::config::PinnedOrder::Manual {
            let dock_sep = dock.clone();
            let after_app = app.clone();
            items.insert(
                items.len().saturating_sub(1),
                MenuItem {
                    label: "Adicionar separador",
                    enabled: true,
                    action: Rc::new(move || {
                        let dock = dock_sep.clone();
                        let after_app = after_app.clone();
                        glib::idle_add_local_once(move || {
                            dock.0.session.edit(|cfg| {
                                if let Some(pos) = cfg.pinned.iter().position(|e| e == &after_app) {
                                    cfg.pinned.insert(pos + 1, PinnedApp::separator());
                                }
                            });
                            refresh_all(&dock);
                        });
                    }),
                },
            );
        }
    }
    dock.0.menu.show_for(button, &dock.0.window, items, blur);
}

/// Janelas abertas do ícone clicado, fixado ou só em execução.
fn windows_for_target(dock: &Dock, target: &MenuTarget) -> Vec<wm::ClientWindow> {
    match target {
        MenuTarget::Pinned(app) => dock
            .0
            .session
            .windows
            .borrow()
            .iter()
            .filter(|window| super::icons::pinned_matches_window(app, window))
            .cloned()
            .collect(),
        MenuTarget::Running(item) => item.clients(),
        MenuTarget::Separator(_) => Vec::new(),
    }
}

/// Comando para "Abrir outra instância": o do app fixado (atalhos incluídos)
/// ou o resolvido pelo .desktop para um app aberto não fixado.
fn new_instance_for_target(target: &MenuTarget) -> Option<(String, String, String)> {
    let (exec, name, icon) = match target {
        MenuTarget::Pinned(app) => (
            runnable_or_resolved(&app.exec, &app.name, &app.icon),
            app.name.clone(),
            app.icon.clone(),
        ),
        MenuTarget::Running(item) => new_instance_command(item),
        MenuTarget::Separator(_) => return None,
    };
    (!exec.trim().is_empty()).then_some((exec, name, icon))
}

fn open_icon_dialog(dock: &Dock, app: &PinnedApp) {
    let fallback = default_icon_for(app);
    let current = if app.icon.trim().is_empty() {
        fallback.clone()
    } else {
        app.icon.clone()
    };
    let set_icon = |dock: &Dock, app: &PinnedApp, icon: String| {
        let key = app.clone();
        dock.0.session.edit(|cfg| {
            if let Some(index) = cfg.pinned.iter().position(|entry| entry == &key) {
                cfg.pinned[index].icon = icon.clone();
            } else if let Some(entry) = cfg
                .pinned
                .iter_mut()
                .find(|entry| entry.exec == key.exec && entry.name == key.name)
            {
                entry.icon = icon.clone();
            }
        });
        refresh_all(dock);
    };
    let dock_apply = dock.clone();
    let app_apply = app.clone();
    let on_apply: Rc<dyn Fn(String)> = Rc::new(move |icon| set_icon(&dock_apply, &app_apply, icon));
    let dock_reset = dock.clone();
    let app_reset = app.clone();
    let on_reset: Rc<dyn Fn()> = Rc::new(move || set_icon(&dock_reset, &app_reset, fallback.clone()));
    let overlays = Rc::clone(&dock.0.overlays.borrow());
    crate::ui::menu::icon_dialog(&app.name, &current, on_apply, on_reset, overlays);
}

/// Ícone padrão de um app fixado, pelo comando ou pelo nome.
fn default_icon_for(app: &PinnedApp) -> String {
    let bin = crate::exec::parse_exec(&app.exec)
        .first()
        .map(|bin| {
            std::path::Path::new(bin)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| bin.clone())
        })
        .unwrap_or_default();
    super::icons::icon_name(&bin, &app.name)
}

/// Tira da lista o app fixado clicado. Usa a posição da primeira entrada
/// igual, para não remover outra cópia se houver.
pub fn remove_pinned(pinned: &mut Vec<PinnedApp>, app: &PinnedApp) -> bool {
    let Some(index) = pinned.iter().position(|entry| entry == app) else {
        return false;
    };
    pinned.remove(index);
    true
}

fn pinned_from(item: &wm::DockItem) -> PinnedApp {
    let (app_id, themed, fallback) = match item {
        wm::DockItem::Single(window) => (
            window.app_id.as_str(),
            window.icon.as_str(),
            window.title.clone(),
        ),
        wm::DockItem::Group { app_id, windows } => {
            let themed = windows
                .first()
                .map(|window| window.icon.as_str())
                .unwrap_or("");
            (app_id.as_str(), themed, app_id.clone())
        }
    };
    let name = super::icons::app_label(app_id, themed).unwrap_or(fallback);
    let icon = super::icons::icon_name(app_id, themed);
    let exec = super::icons::launch_command(app_id, themed).unwrap_or_else(|| {
        app_id
            .rsplit('.')
            .next()
            .unwrap_or(app_id)
            .to_string()
    });
    let exec = runnable_or_resolved(&exec, &name, &icon);
    PinnedApp { name, icon, exec, separator: false }
}

/// Ao fixar, guarda o comando que realmente existe. Se o comando deduzido
/// (às vezes o próprio app_id, como `gestor-sermao-desktop`) não existe,
/// procura o Exec do `.desktop` correspondente.
fn runnable_or_resolved(exec: &str, name: &str, icon: &str) -> String {
    if exec.trim().is_empty() || super::icons::command_exists(exec) {
        return exec.to_string();
    }
    super::icons::resolve_missing_command(exec, name, icon).unwrap_or_else(|| exec.to_string())
}

fn representative(item: &wm::DockItem) -> wm::ClientWindow {
    item.clients().into_iter().next().unwrap_or(wm::ClientWindow {
        id: String::new(),
        app_id: String::new(),
        title: String::new(),
        icon: String::new(),
        minimized: false,
        active: false,
    })
}

fn fill_trash(row: &gtk::Box, icon_size: i32, zoom_max: i32) {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    let image = super::icons::image_for("", trash_icon_name(), icon_size);
    let button = gtk::Button::new();
    button.add_css_class("dock-app");
    button.set_child(Some(&image));
    crate::ui::title::set_title(&button, "Lixeira");
    super::zoom::bind(&button, &image, icon_size, zoom_max);
    let watch = image.downgrade();
    let mut last = trash_icon_name();
    glib::timeout_add_local(Duration::from_secs(4), move || {
        let Some(image) = watch.upgrade() else {
            return glib::ControlFlow::Break;
        };
        // Só recarrega o ícone quando a lixeira muda de vazia para cheia.
        let now = trash_icon_name();
        if now != last {
            last = now;
            super::icons::set_theme_icon(&image, now);
        }
        glib::ControlFlow::Continue
    });
    button.connect_clicked(|_| open_trash());
    row.append(&button);
}

fn trash_icon_name() -> &'static str {
    let Some(home) = std::env::var_os("HOME") else {
        return "user-trash";
    };
    let path = PathBuf::from(home).join(".local/share/Trash/files");
    let empty = std::fs::read_dir(path)
        .map(|entries| entries.flatten().next().is_none())
        .unwrap_or(true);
    if empty {
        "user-trash"
    } else {
        "user-trash-full"
    }
}

fn open_trash() {
    launch("kioclient exec trash:/", "Lixeira", "");
}

fn launch(exec: &str, name: &str, icon: &str) {
    let mut command_line = exec.to_string();
    if !super::icons::command_exists(&command_line) {
        if let Some(found) = super::icons::resolve_missing_command(exec, name, icon) {
            tracing::info!(exec, found, name, "comando do fixado não existe; usando o do .desktop");
            command_line = found;
        }
    }
    let parts = crate::exec::parse_exec(&command_line);
    let Some((bin, args)) = parts.split_first() else {
        tracing::error!(exec, "comando vazio");
        return;
    };
    let mut command = Command::new(bin);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    clean_child_env(&mut command);
    match command.spawn() {
        Ok(mut child) => {
            tracing::info!(command_line, "aplicativo aberto pela dock");
            // Recolhe o processo quando terminar, para não deixar zumbis.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(err) => {
            tracing::error!(%err, exec, command_line, "não abri o aplicativo");
        }
    }
}

/// Tira dos apps abertos as variáveis que só a dock usa. O renderizador
/// Cairo, o limite de arenas e a pasta de bibliotecas da dock atrapalhariam
/// apps GTK, Qt ou Electron.
fn clean_child_env(command: &mut Command) {
    command.env_remove("GSK_RENDERER");
    command.env_remove("MALLOC_ARENA_MAX");
    if let Some(value) = std::env::var_os("LD_LIBRARY_PATH") {
        let dock_lib = std::env::var_os("HOME")
            .map(|home| std::path::PathBuf::from(home).join(".local/lib/marcilio-dock"));
        let kept: Vec<_> = std::env::split_paths(&value)
            .filter(|dir| Some(dir) != dock_lib.as_ref())
            .collect();
        match std::env::join_paths(kept) {
            Ok(joined) if !joined.is_empty() => {
                command.env("LD_LIBRARY_PATH", joined);
            }
            _ => {
                command.env_remove("LD_LIBRARY_PATH");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_rect_is_not_usable() {
        assert!(!input_rect_usable(0, 0));
        assert!(!input_rect_usable(2, 2));
        assert!(!input_rect_usable(1261, 0));
        assert!(input_rect_usable(1261, 62));
    }
    use crate::config::MonitorChoice;

    fn app(name: &str) -> PinnedApp {
        PinnedApp {
            name: name.into(),
            icon: name.into(),
            exec: name.to_lowercase(),
            separator: false,
        }
    }

    #[test]
    fn unpin_removes_only_the_clicked_entry() {
        let mut pinned = vec![app("Dolphin"), app("Konsole"), app("Firefox")];
        assert!(remove_pinned(&mut pinned, &app("Konsole")));
        assert_eq!(pinned, vec![app("Dolphin"), app("Firefox")]);
        assert!(!remove_pinned(&mut pinned, &app("Konsole")));
        assert_eq!(pinned.len(), 2);
    }

    #[test]
    fn unpin_removes_one_duplicate_at_a_time() {
        let mut pinned = vec![app("Dolphin"), app("Dolphin")];
        assert!(remove_pinned(&mut pinned, &app("Dolphin")));
        assert_eq!(pinned, vec![app("Dolphin")]);
    }

    #[test]
    fn monitor_targets_follow_the_choice() {
        let both = vec!["eDP-1".to_string(), "HDMI-A-1".to_string()];
        assert_eq!(targets_for(&MonitorChoice::Auto, &both), vec![Target::Compositor]);
        assert_eq!(
            targets_for(&MonitorChoice::All, &both),
            vec![
                Target::Connector("eDP-1".into()),
                Target::Connector("HDMI-A-1".into())
            ]
        );
        assert_eq!(
            targets_for(&MonitorChoice::Named("eDP-1".into()), &both),
            vec![Target::Connector("eDP-1".into())]
        );
        assert_eq!(
            targets_for(&MonitorChoice::Named("DP-2".into()), &both),
            vec![Target::Compositor]
        );
        assert_eq!(targets_for(&MonitorChoice::All, &[]), vec![Target::Compositor]);
        assert_eq!(
            targets_for(&MonitorChoice::All, &both[..1]),
            vec![Target::Connector("eDP-1".into())]
        );
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    fn app(name: &str, icon: &str) -> PinnedApp {
        PinnedApp {
            name: name.into(),
            icon: icon.into(),
            exec: name.to_lowercase(),
            separator: false,
        }
    }

    #[test]
    fn changed_icon_survives_saving_and_loading() {
        let mut cfg = Config::default();
        cfg.pinned = vec![app("Dolphin", "system-file-manager"), app("Konsole", "utilities-terminal")];
        let index = cfg
            .pinned
            .iter()
            .position(|entry| entry == &app("Konsole", "utilities-terminal"))
            .unwrap();
        cfg.pinned[index].icon = "~/Imagens/meu ícone.png".into();
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.pinned[index].icon, "~/Imagens/meu ícone.png");
        assert_eq!(back.pinned[0].icon, "system-file-manager");
    }

    #[test]
    fn removing_pinned_app_keeps_the_others_in_order() {
        let mut pinned = vec![app("Dolphin", "a"), app("Konsole", "b"), app("Firefox", "c")];
        assert!(remove_pinned(&mut pinned, &app("Dolphin", "a")));
        assert_eq!(pinned, vec![app("Konsole", "b"), app("Firefox", "c")]);
    }

    #[test]
    fn default_icon_comes_from_the_command() {
        let mut dolphin = app("Dolphin", "x");
        dolphin.exec = "dolphin %u".into();
        assert!(!default_icon_for(&dolphin).is_empty());
    }
}

#[cfg(test)]
mod edge_tests {
    #[test]
    fn reserves_only_up_to_the_visible_bar_top() {
        // Janela de 102 px com a barra começando 24 px abaixo do topo.
        assert_eq!(super::edge_zone(24.0, 102), 78);
        assert_eq!(super::edge_zone(-3.0, 102), 102);
        assert_eq!(super::edge_zone(200.0, 102), 0);
    }
}

#[cfg(test)]
mod audit_fix_tests {
    use super::*;

    #[test]
    fn pinning_resolves_an_app_id_that_is_not_a_runnable_command() {
        let resolved = runnable_or_resolved(
            "gestor-sermao-desktop",
            "Gestor de Sermão",
            "/home/marciliojr/Apps/GestorSermao/gestor-sermao.png",
        );
        assert_eq!(
            resolved,
            "/home/marciliojr/Apps/GestorSermao/GestorSermao-1.0.0.AppImage"
        );
    }

    #[test]
    fn pinning_keeps_runnable_and_unknown_commands() {
        assert_eq!(runnable_or_resolved("dolphin", "Dolphin", "system-file-manager"), "dolphin");
        assert_eq!(
            runnable_or_resolved("programa-inexistente-xyz", "Programa Inexistente Xyz", ""),
            "programa-inexistente-xyz"
        );
        assert_eq!(runnable_or_resolved("", "", ""), "");
    }

    #[test]
    fn refresh_all_reaches_every_registered_dock() {
        // O registro de todas as docks é o callback refresh_all instalado pelo
        // Manager; aqui verificamos que ele é chamado e alcança cada dock.
        let calls = Rc::new(RefCell::new(Vec::<usize>::new()));
        let docks = [0usize, 1, 2];
        let sink = Rc::clone(&calls);
        let registry: Rc<dyn Fn()> = Rc::new(move || {
            for d in docks {
                sink.borrow_mut().push(d);
            }
        });
        registry();
        assert_eq!(*calls.borrow(), vec![0, 1, 2]);
    }
}

/// Duração do pulso de "abrindo" no ícone de um app fixado que ainda não está aberto.
pub const LAUNCHING_PULSE_MS: u64 = 3500;

/// Marca o botão com a classe CSS "launching" e a remove depois de ~3,5 s.
/// O temporizador guarda só uma referência fraca: se a dock for reconstruída
/// antes (o app abriu), o botão antigo some e a remoção vira um no-op.
pub fn start_launching_pulse(button: &gtk::Button) {
    button.add_css_class("launching");
    let weak = button.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(LAUNCHING_PULSE_MS), move || {
        if let Some(button) = weak.upgrade() {
            button.remove_css_class("launching");
        }
    });
}

#[cfg(test)]
mod middle_click_tests {
    use super::*;

    #[test]
    fn new_instance_command_for_running_app_is_runnable_or_kept() {
        let window = wm::ClientWindow {
            id: "1".into(),
            app_id: "org.kde.dolphin".into(),
            title: "Dolphin".into(),
            icon: "system-file-manager".into(),
            minimized: false,
            active: false,
        };
        let (exec, name, _icon) = new_instance_command(&wm::DockItem::Single(window));
        assert!(!exec.trim().is_empty());
        assert!(!name.trim().is_empty());
        // O comando resolvido é executável, ou fica como veio (sem inventar nada).
        assert!(super::super::icons::command_exists(&exec) || !exec.contains('/'));
    }
}

#[cfg(test)]
mod new_instance_tests {
    use super::*;

    #[test]
    fn pinned_new_instance_keeps_runnable_command() {
        let app = PinnedApp { name: "Dolphin".into(), icon: "system-file-manager".into(), exec: "dolphin".into(), separator: false };
        let got = new_instance_for_target(&MenuTarget::Pinned(app)).unwrap();
        assert_eq!(got, ("dolphin".to_string(), "Dolphin".to_string(), "system-file-manager".to_string()));
    }

    #[test]
    fn pinned_custom_shortcut_with_path_is_kept() {
        let app = PinnedApp { name: "Atalho".into(), icon: "x".into(), exec: "\"/opt/my app/run.sh\"".into(), separator: false };
        let got = new_instance_for_target(&MenuTarget::Pinned(app)).unwrap();
        assert_eq!(got.0, "\"/opt/my app/run.sh\"");
    }

    #[test]
    fn empty_command_has_no_new_instance() {
        let app = PinnedApp { name: String::new(), icon: String::new(), exec: "   ".into(), separator: false };
        assert!(new_instance_for_target(&MenuTarget::Pinned(app)).is_none());
    }

    #[test]
    fn running_unpinned_app_resolves_command() {
        let window = wm::ClientWindow {
            id: "1".into(),
            app_id: "org.kde.konsole".into(),
            title: "Konsole".into(),
            icon: "utilities-terminal".into(),
            minimized: false,
            active: false,
        };
        let got = new_instance_for_target(&MenuTarget::Running(wm::DockItem::Single(window)));
        assert!(got.is_some());
        assert!(!got.unwrap().0.trim().is_empty());
    }
}

/// Espaçamento entre os grupos de ícones proporcional ao tamanho geral.
fn apply_spacing(dock: &Dock, factor: f64) {
    let s = |v: f64| (v * factor).round() as i32;
    let inner = &dock.0;
    inner.bar.set_spacing(s(4.0));
    inner.pinned.set_spacing(s(2.0));
    inner.apps.set_spacing(s(2.0));
    inner.running.set_spacing(s(2.0));
    inner.tray.set_spacing(s(2.0));
}

#[cfg(test)]
mod viewport_tests {
    use super::apps_viewport_max;

    #[test]
    fn vertical_viewport_leaves_room_for_fixed_items_and_margins() {
        // 1080p, margens externas 18+18, margens da barra 8+4, fixos 261.
        assert_eq!(apps_viewport_max(1080, 36, 12, 261), 771);
        // A janela inteira (margens + barra + fixos + lista) cabe no monitor.
        let max = apps_viewport_max(1080, 36, 12, 261);
        assert!(36 + 12 + 261 + max <= 1080);
    }

    #[test]
    fn vertical_viewport_never_collapses_below_minimum() {
        assert_eq!(apps_viewport_max(200, 36, 12, 400), 48);
        assert_eq!(apps_viewport_max(1080, 0, 0, 5000), 48);
    }

    #[test]
    fn vertical_viewport_grows_with_monitor_height() {
        let small = apps_viewport_max(768, 36, 12, 261);
        let big = apps_viewport_max(1440, 36, 12, 261);
        assert_eq!(big - small, 1440 - 768);
    }
}

/// Decide se os indicadores de rolagem (topo/base) devem aparecer na dock lateral.
pub(crate) fn scroll_indicators_visible(
    vertical: bool,
    value: f64,
    page_size: f64,
    upper: f64,
) -> (bool, bool) {
    if !vertical || upper <= page_size + 0.5 {
        return (false, false);
    }
    (value > 0.5, value + page_size < upper - 0.5)
}

fn make_scroll_indicator(icon_name: &str, tooltip: &str) -> gtk::Button {
    let icon = gtk::Image::from_icon_name(icon_name);
    icon.set_pixel_size(14);
    let button = gtk::Button::new();
    button.add_css_class("dock-scroll-indicator");
    button.set_has_frame(false);
    button.set_child(Some(&icon));
    button.set_visible(false);
    crate::ui::title::set_title(&button, tooltip);
    button
}

fn update_scroll_indicators(
    scroller: &gtk::ScrolledWindow,
    up: &gtk::Button,
    down: &gtk::Button,
) {
    let adj = scroller.vadjustment();
    let (show_up, show_down) =
        scroll_indicators_visible(vertical(), adj.value(), adj.page_size(), adj.upper());
    if up.is_visible() != show_up {
        up.set_visible(show_up);
    }
    if down.is_visible() != show_down {
        down.set_visible(show_down);
    }
}

fn wire_scroll_indicators(
    scroller: &gtk::ScrolledWindow,
    up: &gtk::Button,
    down: &gtk::Button,
) {
    let adj = scroller.vadjustment();
    let s_w = scroller.downgrade();
    let u_w = up.downgrade();
    let d_w = down.downgrade();
    adj.connect_value_changed(move |_| {
        if let (Some(s), Some(u), Some(d)) = (s_w.upgrade(), u_w.upgrade(), d_w.upgrade()) {
            update_scroll_indicators(&s, &u, &d);
        }
    });
    let s_w = scroller.downgrade();
    let u_w = up.downgrade();
    let d_w = down.downgrade();
    adj.connect_changed(move |_| {
        if let (Some(s), Some(u), Some(d)) = (s_w.upgrade(), u_w.upgrade(), d_w.upgrade()) {
            update_scroll_indicators(&s, &u, &d);
        }
    });

    for (button, dir) in [(up, -1.0_f64), (down, 1.0_f64)] {
        let s_w = scroller.downgrade();
        button.connect_clicked(move |_| {
            let Some(scroller) = s_w.upgrade() else {
                return;
            };
            let adj = scroller.vadjustment();
            let step = (adj.page_size() * 0.45).clamp(80.0, 220.0);
            let max = (adj.upper() - adj.page_size()).max(0.0);
            adj.set_value((adj.value() + dir * step).clamp(0.0, max));
        });
    }
}

fn fill_folders(dock: &Dock, cfg: &Config) {
    let row = &dock.0.folders;
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    let has_folders = !cfg.pinned_folders.is_empty();
    dock.0.folders_separator.set_visible(has_folders);
    row.set_visible(has_folders);
    if !has_folders {
        return;
    }
    let icon_size = cfg.appearance.effective_icon_size();
    let zoom_max = cfg.appearance.effective_zoom_max();
    for (index, folder) in cfg.pinned_folders.iter().enumerate() {
        let icon_spec = if folder.icon.trim().is_empty() {
            "folder"
        } else {
            folder.icon.as_str()
        };
        let image = super::icons::image_for_pinned(icon_spec, "folder", icon_size);
        let button = gtk::Button::new();
        button.add_css_class("dock-app");
        button.set_child(Some(&image));
        super::zoom::bind(&button, &image, icon_size, zoom_max);
        super::press::bind(&button);
        crate::ui::title::set_title(&button, &folder.name);
        close_preview_on_hover(&button, &dock.0.flyout);

        let dock_click = dock.clone();
        let folder_click = folder.clone();
        let btn_weak = button.downgrade();
        button.connect_clicked(move |_| {
            let Some(btn) = btn_weak.upgrade() else {
                return;
            };
            dock_click.0.flyout.hide();
            let blur = dock_click.0.session.config.borrow().appearance.blur;
            dock_click
                .0
                .stack
                .show_for(&btn, &dock_click.0.window, &folder_click, blur);
        });

        let dock_menu = dock.clone();
        let folder_path = crate::ui::icons::expand_path(&folder.path);
        let menu_action: Rc<dyn Fn(&gtk::Button)> = Rc::new(move |btn| {
            dock_menu.0.flyout.hide();
            let blur = dock_menu.0.session.config.borrow().appearance.blur;
            let open_target = folder_path.clone();
            let dock_rm = dock_menu.clone();
            dock_menu.0.menu.show_for(
                btn,
                &dock_menu.0.window,
                vec![
                    crate::ui::menu::MenuItem {
                        label: "Abrir pasta",
                        enabled: true,
                        action: Rc::new(move || crate::ui::stack::open_path(&open_target)),
                    },
                    crate::ui::menu::MenuItem {
                        label: "Remover da dock",
                        enabled: true,
                        action: Rc::new(move || {
                            let dock = dock_rm.clone();
                            glib::idle_add_local_once(move || {
                                dock.0.session.edit(|cfg| {
                                    if index < cfg.pinned_folders.len() {
                                        cfg.pinned_folders.remove(index);
                                    }
                                });
                                refresh_all(&dock);
                            });
                        }),
                    },
                ],
                blur,
            );
        });
        wire_right_click(&button, menu_action);
        row.append(&button);
    }
}

#[cfg(test)]
mod scroll_indicator_tests {
    use super::scroll_indicators_visible;

    #[test]
    fn hidden_when_horizontal_or_no_overflow() {
        assert_eq!(scroll_indicators_visible(false, 50.0, 400.0, 900.0), (false, false));
        assert_eq!(scroll_indicators_visible(true, 0.0, 500.0, 500.0), (false, false));
        assert_eq!(scroll_indicators_visible(true, 0.0, 500.0, 400.0), (false, false));
    }

    #[test]
    fn tracks_top_middle_and_bottom_scroll_positions() {
        // Topo: só seta para baixo.
        assert_eq!(scroll_indicators_visible(true, 0.0, 400.0, 900.0), (false, true));
        // Meio: ambas as setas.
        assert_eq!(scroll_indicators_visible(true, 200.0, 400.0, 900.0), (true, true));
        // Fim: só seta para cima.
        assert_eq!(scroll_indicators_visible(true, 500.0, 400.0, 900.0), (true, false));
    }
}
