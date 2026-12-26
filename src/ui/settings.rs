use std::rc::Rc;

use gtk::prelude::*;

use crate::config::{self, CustomApp, PinnedApp, PinnedOrder, Config, DockMode, InstanceMode, MonitorChoice, MONITOR_ALL, MONITOR_AUTO};
use crate::state::Session;

pub fn attach(session: &Rc<Session>, on_changed: Rc<dyn Fn()>) -> Rc<dyn Fn()> {
    let screen = gtk::Window::new();
    screen.set_title(Some(crate::identity::APP_NAME));
    screen.set_icon_name(Some(crate::identity::ICON_NAME));
    screen.add_css_class("settings-screen");
    screen.set_default_width(420);
    screen.set_default_height(520);
    screen.set_hide_on_close(true);
    screen.connect_hide(|_| crate::memory::release_free_memory());
    screen.set_resizable(true);

    let screen_button = screen.clone();
    let session_button = Rc::clone(session);
    let changed_button = Rc::clone(&on_changed);
    Rc::new(move || present_screen(&screen_button, &session_button, &changed_button))
}

fn present_screen(screen: &gtk::Window, session: &Rc<Session>, on_changed: &Rc<dyn Fn()>) {
    // Sem GtkApplication a janela não entra na lista do app e, no Wayland,
    // pode abrir atrás das outras janelas ou não ser ativada.
    if screen.application().is_none() {
        if let Some(app) = gtk::gio::Application::default().and_downcast::<gtk::Application>() {
            screen.set_application(Some(&app));
        }
    }
    if !screen.is_visible() || screen.child().is_none() {
        rebuild_panel(screen, session, on_changed);
    }
    screen.set_visible(true);
    screen.unminimize();
    screen.present();
    tracing::info!(
        visible = screen.is_visible(),
        mapped = screen.is_mapped(),
        "tela Marcilio Dock aberta"
    );
}

// Aba ativa, preservada quando a tela é reconstruída.
thread_local! {
    static ACTIVE_TAB: std::cell::RefCell<String> = std::cell::RefCell::new("aparencia".to_string());
}

/// "Opacidade do contorno" só faz sentido quando existe contorno.
pub fn border_opacity_visible(border_width: u32) -> bool {
    border_width > 0
}

/// "Atraso ao ocultar" só vale no modo auto-ocultar.
pub fn delay_visible(mode: DockMode) -> bool {
    mode == DockMode::AutoHide
}

fn rebuild_panel(screen: &gtk::Window, session: &Rc<Session>, on_changed: &Rc<dyn Fn()>) {
    screen.set_child(Some(&panel(screen, session, on_changed)));
}

fn tab_page(content: &gtk::Box) -> gtk::ScrolledWindow {
    content.add_css_class("settings-card");
    for setter in [
        gtk::Widget::set_margin_top,
        gtk::Widget::set_margin_bottom,
        gtk::Widget::set_margin_start,
        gtk::Widget::set_margin_end,
    ] {
        setter(content.upcast_ref::<gtk::Widget>(), 16);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(content));
    scroll
}

/// Texto da aba Sobre: autor e tecnologias da Marcilio Dock.
fn about_page() -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.append(&heading("Sobre"));
    let author = gtk::Label::new(Some("Marcilio Junior"));
    author.add_css_class("heading");
    author.set_halign(gtk::Align::Start);
    page.append(&author);
    let text = gtk::Label::new(Some(
        "Marcilio Junior criou a Marcilio Dock.\n\n\
         A dock foi feita com estas tecnologias:\n\
         • Rust\n\
         • GTK 4\n\
         • gtk4-layer-shell\n\
         • Wayland\n\
         • KDE Plasma e KWin\n\
         • D-Bus",
    ));
    text.set_halign(gtk::Align::Start);
    text.set_xalign(0.0);
    text.set_wrap(true);
    text.set_selectable(true);
    page.append(&text);
    page
}

/// Reparte os filhos de `root` (em ordem) em Aparência | Apps e Atalhos |
/// Comportamento, usando os títulos de seção como divisórias.
fn build_tabs(root: &gtk::Box, path: &gtk::Label) -> gtk::Box {
    let aparencia = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let apps = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let comportamento = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let mut current = aparencia.clone();
    while let Some(child) = root.first_child() {
        if let Some(label) = child.downcast_ref::<gtk::Label>() {
            match label.text().as_str() {
                "Apps fixados" => current = apps.clone(),
                "Barra de status" | "Ícones da dock" | "Comportamento" if current != comportamento => {
                    current = comportamento.clone();
                }
                _ => {}
            }
        }
        root.remove(&child);
        current.append(&child);
    }
    comportamento.append(path);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_vexpand(true);
    stack.add_titled(&tab_page(&aparencia), Some("aparencia"), "Aparência");
    stack.add_titled(&tab_page(&apps), Some("apps"), "Apps e Atalhos");
    stack.add_titled(&tab_page(&comportamento), Some("comportamento"), "Comportamento");
    stack.add_titled(&tab_page(&about_page()), Some("sobre"), "Sobre");
    let saved = ACTIVE_TAB.with(|tab| tab.borrow().clone());
    if stack.child_by_name(&saved).is_some() {
        stack.set_visible_child_name(&saved);
    }
    stack.connect_visible_child_name_notify(|stack| {
        if let Some(name) = stack.visible_child_name() {
            ACTIVE_TAB.with(|tab| *tab.borrow_mut() = name.to_string());
        }
    });
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_halign(gtk::Align::Center);
    switcher.set_margin_top(12);
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&switcher);
    outer.append(&stack);
    outer
}

fn panel(screen: &gtk::Window, session: &Rc<Session>, on_changed: &Rc<dyn Fn()>) -> gtk::Box {
    let cfg = session.config.borrow().clone();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.add_css_class("settings-card");
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(16);
    root.set_margin_end(16);


    root.append(&heading("Aparência"));
    let preset_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let preset_label = gtk::Label::new(Some("Predefinição"));
    preset_label.set_halign(gtk::Align::Start);
    preset_label.set_hexpand(true);
    let presets = crate::config::DockPreset::ALL;
    let preset_names: Vec<&str> = presets.iter().map(|p| p.label()).collect();
    let preset_dropdown = gtk::DropDown::from_strings(&preset_names);
    let preset_index = presets
        .iter()
        .position(|p| *p == cfg.appearance.preset)
        .unwrap_or(0);
    preset_dropdown.set_selected(preset_index as u32);
    let screen_preset = screen.downgrade();
    let session_preset = Rc::clone(session);
    let changed_preset = Rc::clone(on_changed);
    preset_dropdown.connect_selected_notify(move |dropdown| {
        let Some(&preset) = presets.get(dropdown.selected() as usize) else {
            return;
        };
        if session_preset.config.borrow().appearance.preset == preset {
            return;
        }
        session_preset.edit(|cfg| {
            cfg.appearance.preset = preset;
            preset.apply_to(&mut cfg.appearance);
        });
        changed_preset();
        // Reconstrói a tela para os controles mostrarem os valores da predefinição.
        let screen = screen_preset.clone();
        let session = Rc::clone(&session_preset);
        let changed = Rc::clone(&changed_preset);
        glib::idle_add_local_once(move || {
            let Some(screen) = screen.upgrade() else {
                return;
            };
            rebuild_panel(&screen, &session, &changed);
        });
    });
    preset_row.append(&preset_label);
    preset_row.append(&preset_dropdown);
    root.append(&preset_row);
    if cfg.appearance.preset == crate::config::DockPreset::Custom {
        root.append(&background_color_row(&cfg, session, on_changed));
    }
    root.append(&spin_row(
        "Tamanho dos ícones",
        f64::from(cfg.appearance.icon_size),
        24.0,
        96.0,
        2.0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.icon_size = value as i32,
    ));

    root.append(&scale_row(
        "Tamanho geral da dock",
        f64::from(cfg.appearance.dock_scale),
        f64::from(crate::config::MIN_DOCK_SCALE),
        f64::from(crate::config::MAX_DOCK_SCALE),
        5.0,
        0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.dock_scale = value.round().max(0.0) as u32,
    ));
    let dock_scale_hint = gtk::Label::new(Some(
        "Porcentagem que aumenta ou diminui a dock inteira: ícones, zoom, espaçamentos e bandeja. 100 é o tamanho normal.",
    ));
    dock_scale_hint.add_css_class("hint");
    dock_scale_hint.set_halign(gtk::Align::Start);
    dock_scale_hint.set_wrap(true);
    root.append(&dock_scale_hint);

    root.append(&spin_row(
        "Tamanho máximo do zoom",
        f64::from(cfg.appearance.zoom_max),
        32.0,
        160.0,
        2.0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.zoom_max = value as i32,
    ));

    root.append(&spin_row(
        "Pré-visualização (%)",
        f64::from(cfg.appearance.preview_scale),
        0.0,
        200.0,
        10.0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.preview_scale = value as u32,
    ));
    let preview_hint = gtk::Label::new(Some(
        "Porcentagem do tamanho da miniatura. Zero esconde a pré-visualização.",
    ));
    preview_hint.add_css_class("hint");
    preview_hint.set_halign(gtk::Align::Start);
    preview_hint.set_wrap(true);
    root.append(&preview_hint);

    root.append(&scale_row(
        "Opacidade",
        f64::from(cfg.appearance.opacity),
        0.15,
        0.92,
        0.01,
        2,
        session,
        on_changed,
        |cfg, value| cfg.appearance.opacity = value as f32,
    ));
    root.append(&switch_row(
        "Efeito glass",
        cfg.appearance.blur,
        session,
        on_changed,
        |cfg, on| cfg.appearance.blur = on,
    ));
    let glass_hint = gtk::Label::new(Some(
        "Deixa a dock translúcida, com o fundo desfocado. Vale também nos temas predefinidos.",
    ));
    glass_hint.add_css_class("hint");
    glass_hint.set_halign(gtk::Align::Start);
    glass_hint.set_wrap(true);
    root.append(&glass_hint);

    root.append(&spin_row(
        "Raio dos cantos",
        f64::from(cfg.appearance.corner_radius),
        0.0,
        64.0,
        1.0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.corner_radius = value as u32,
    ));

    let border_row = spin_row(
        "Contorno da dock",
        f64::from(cfg.appearance.border_width),
        0.0,
        f64::from(config::MAX_BORDER_WIDTH),
        1.0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.border_width = value.max(0.0) as u32,
    );
    root.append(&border_row);
    let border_hint = gtk::Label::new(Some(
        "Espessura da linha em volta da dock, de 1 a 6 px. Zero deixa a dock sem contorno.",
    ));
    border_hint.add_css_class("hint");
    border_hint.set_halign(gtk::Align::Start);
    border_hint.set_wrap(true);
    root.append(&border_hint);
    let border_opacity_row = scale_row(
        "Opacidade do contorno",
        cfg.appearance.border_opacity,
        0.05,
        1.0,
        0.01,
        2,
        session,
        on_changed,
        |cfg, value| cfg.appearance.border_opacity = value,
    );
    border_opacity_row.set_visible(border_opacity_visible(cfg.appearance.border_width));
    root.append(&border_opacity_row);
    // Mostra "Opacidade do contorno" só quando há contorno.
    if let Some(spin) = border_row.last_child().and_downcast::<gtk::SpinButton>() {
        let target = border_opacity_row.downgrade();
        spin.connect_value_changed(move |spin| {
            if let Some(target) = target.upgrade() {
                target.set_visible(border_opacity_visible(spin.value().max(0.0) as u32));
            }
        });
    }

    root.append(&spin_row(
        "Margem inferior",
        f64::from(cfg.appearance.margin_bottom),
        0.0,
        128.0,
        1.0,
        session,
        on_changed,
        |cfg, value| cfg.appearance.margin_bottom = value as i32,
    ));

    root.append(&heading("Apps fixados"));
    root.append(&order_row(&cfg, session, on_changed));
    let order_hint = gtk::Label::new(Some(
        "No modo manual, clique num ícone fixado e arraste para a posição desejada na barra.",
    ));
    order_hint.add_css_class("hint");
    order_hint.set_halign(gtk::Align::Start);
    order_hint.set_wrap(true);
    root.append(&order_hint);
    if cfg.pinned_order == PinnedOrder::Manual {
        let add_sep = gtk::Button::with_label("Adicionar separador");
        add_sep.set_halign(gtk::Align::Start);
        let session_sep = Rc::clone(session);
        let changed_sep = Rc::clone(on_changed);
        add_sep.connect_clicked(move |_| {
            session_sep.edit(|cfg| cfg.pinned.push(PinnedApp::separator()));
            changed_sep();
        });
        root.append(&add_sep);
    }

    root.append(&heading("Atalhos"));
    let add_shortcut = gtk::Button::with_label("Adicionar atalho…");
    add_shortcut.set_halign(gtk::Align::Start);
    let session_shortcut = Rc::clone(session);
    let changed_shortcut = Rc::clone(on_changed);
    root.append(&add_shortcut);
    let shortcuts_list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let list_added = shortcuts_list.clone();
    add_shortcut.connect_clicked(move |button| {
        let list = list_added.clone();
        let session_refresh = Rc::clone(&session_shortcut);
        let changed_refresh = Rc::clone(&changed_shortcut);
        let after: Rc<dyn Fn()> = Rc::new(move || {
            changed_refresh();
            fill_shortcuts(&list, &session_refresh, &changed_refresh);
        });
        shortcut_dialog(button, &session_shortcut, &after, None);
    });
    root.append(&shortcuts_list);
    fill_shortcuts(&shortcuts_list, session, on_changed);
    let shortcut_hint = gtk::Label::new(Some(
        "Escolha um executável, script, AppImage ou arquivo .desktop e um ícone. O atalho entra no fim dos fixados.",
    ));
    shortcut_hint.add_css_class("hint");
    shortcut_hint.set_halign(gtk::Align::Start);
    shortcut_hint.set_wrap(true);
    root.append(&shortcut_hint);

    root.append(&heading("Pastas rápidas"));
    let add_folder = gtk::Button::with_label("Adicionar pasta…");
    add_folder.set_halign(gtk::Align::Start);
    root.append(&add_folder);
    let folders_list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    root.append(&folders_list);
    fill_folders_list(&folders_list, session, on_changed);
    let screen_folder = screen.downgrade();
    let list_folder = folders_list.downgrade();
    let session_folder = Rc::clone(session);
    let changed_folder = Rc::clone(on_changed);
    add_folder.connect_clicked(move |_| {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Escolher pasta rápida");
        let parent = screen_folder.upgrade();
        let list_w = list_folder.clone();
        let session_cb = Rc::clone(&session_folder);
        let changed_cb = Rc::clone(&changed_folder);
        dialog.select_folder(parent.as_ref(), gtk::gio::Cancellable::NONE, move |res| {
            let Ok(file) = res else {
                return;
            };
            let Some(path) = file.path() else {
                return;
            };
            let path_str = path.to_string_lossy().to_string();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| path_str.clone());
            session_cb.edit(|cfg| {
                if !cfg.pinned_folders.iter().any(|f| f.path == path_str) {
                    cfg.pinned_folders.push(crate::config::PinnedFolder {
                        name,
                        path: path_str,
                        icon: "folder".to_string(),
                    });
                }
            });
            changed_cb();
            if let Some(list) = list_w.upgrade() {
                fill_folders_list(&list, &session_cb, &changed_cb);
            }
        });
    });
    let folders_hint = gtk::Label::new(Some(
        "Clique na pasta na dock para ver os 15 arquivos modificados mais recentemente.",
    ));
    folders_hint.add_css_class("hint");
    folders_hint.set_halign(gtk::Align::Start);
    folders_hint.set_wrap(true);
    root.append(&folders_hint);

    root.append(&heading("Launcher"));
    let choices = crate::launcher::choices(&cfg.launcher.selected);
    let values: Vec<String> = choices.iter().map(|(id, _)| id.clone()).collect();
    let labels: Vec<&str> = choices.iter().map(|(_, name)| name.as_str()).collect();
    let launcher_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let launcher_label = gtk::Label::new(Some("Abrir com"));
    launcher_label.set_halign(gtk::Align::Start);
    launcher_label.set_hexpand(true);
    let dropdown = gtk::DropDown::from_strings(&labels);
    let current = crate::launcher::selection_id(&cfg.launcher.selected);
    let selected = values.iter().position(|id| *id == current).unwrap_or(0);
    dropdown.set_selected(selected as u32);
    let session_launcher = Rc::clone(session);
    let changed_launcher = Rc::clone(on_changed);
    dropdown.connect_selected_notify(move |dropdown| {
        let Some(value) = values.get(dropdown.selected() as usize) else {
            return;
        };
        let stored = session_launcher.config.borrow().launcher.selected.clone();
        if stored == *value || crate::launcher::selection_id(&stored) == *value {
            return;
        }
        let value = value.clone();
        session_launcher.edit(|cfg| cfg.launcher.selected = value);
        changed_launcher();
    });
    launcher_row.append(&launcher_label);
    launcher_row.append(&dropdown);
    root.append(&launcher_row);
    let launcher_hint = gtk::Label::new(Some(
        "O primeiro ícone da dock abre este lançador. A lista mostra o nome de cada um, inclusive o Kickoff do Fedora e o KRunner.",
    ));
    launcher_hint.add_css_class("hint");
    launcher_hint.set_halign(gtk::Align::Start);
    launcher_hint.set_wrap(true);
    root.append(&launcher_hint);
    let icon_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let saved_icon = cfg.launcher.icon.clone();
    let icon_preview = crate::ui::icons::launcher_image(&saved_icon, 32);
    icon_preview.set_pixel_size(32);
    let icon_button = gtk::Button::with_label("Mudar ícone…");
    icon_button.set_hexpand(true);
    let session_icon = Rc::clone(session);
    let changed_icon = Rc::clone(on_changed);
    icon_button.connect_clicked(move |_| {
        let saved = session_icon.config.borrow().launcher.icon.clone();
        let current = if saved.trim().is_empty() {
            crate::launcher::DEFAULT_ICON.to_string()
        } else {
            saved
        };
        let session_apply = Rc::clone(&session_icon);
        let changed_apply = Rc::clone(&changed_icon);
        let on_apply: Rc<dyn Fn(String)> = Rc::new(move |icon| {
            session_apply.edit(|cfg| cfg.launcher.icon = icon);
            changed_apply();
        });
        let session_reset = Rc::clone(&session_icon);
        let changed_reset = Rc::clone(&changed_icon);
        let on_reset: Rc<dyn Fn()> = Rc::new(move || {
            session_reset.edit(|cfg| cfg.launcher.icon = String::new());
            changed_reset();
        });
        crate::ui::menu::icon_dialog("Launcher", &current, on_apply, on_reset, Rc::new(|_| {}));
    });
    icon_row.append(&icon_preview);
    icon_row.append(&icon_button);
    root.append(&icon_row);

    root.append(&heading("Barra de status"));
    root.append(&switch_row(
        "Wi-Fi, som, bateria e relógio",
        cfg.tray.enabled,
        session,
        on_changed,
        |cfg, on| cfg.tray.enabled = on,
    ));
    let tray_hint = gtk::Label::new(Some("Desligado, essa faixa some da dock."));
    tray_hint.add_css_class("hint");
    tray_hint.set_halign(gtk::Align::Start);
    tray_hint.set_wrap(true);
    root.append(&tray_hint);

    root.append(&heading("Ícones da dock"));
    root.append(&switch_row(
        "Área de trabalho",
        cfg.behavior.show_desktop,
        session,
        on_changed,
        |cfg, on| cfg.behavior.show_desktop = on,
    ));
    root.append(&switch_row(
        "Botão de configuração",
        cfg.behavior.show_settings,
        session,
        on_changed,
        |cfg, on| cfg.behavior.show_settings = on,
    ));
    let icons_hint = gtk::Label::new(Some(
        "Desligado, o botão sai da dock. A tela continua no menu de aplicativos e no atalho Ctrl+Alt+O.",
    ));
    icons_hint.add_css_class("hint");
    icons_hint.set_halign(gtk::Align::Start);
    icons_hint.set_wrap(true);
    root.append(&icons_hint);

    root.append(&heading("Comportamento"));
    let (floating, autohide, dodge) = mode_radios(&cfg);
    root.append(&floating);
    root.append(&autohide);
    root.append(&dodge);
    wire_mode(&floating, session, on_changed, DockMode::Floating);
    wire_mode(&autohide, session, on_changed, DockMode::AutoHide);
    wire_mode(&dodge, session, on_changed, DockMode::Dodge);
    dodge.set_tooltip_text(Some(
        "Cola na borda inferior e reserva esse espaço para as janelas não cobrirem a dock.",
    ));

    let delay_row = spin_row(
        "Atraso ao ocultar",
        cfg.behavior.autohide_delay_ms as f64,
        50.0,
        5_000.0,
        50.0,
        session,
        on_changed,
        |cfg, value| cfg.behavior.autohide_delay_ms = value as u64,
    );
    delay_row.set_visible(delay_visible(cfg.behavior.mode));
    root.append(&delay_row);
    for radio in [&floating, &autohide, &dodge] {
        let target = delay_row.downgrade();
        let autohide_radio = autohide.clone();
        radio.connect_toggled(move |_| {
            if let Some(target) = target.upgrade() {
                target.set_visible(autohide_radio.is_active());
            }
        });
    }

    root.append(&heading("Janelas"));
    let (group, repeat) = instance_radios(&cfg);
    root.append(&group);
    root.append(&repeat);
    wire_instances(&group, session, on_changed, InstanceMode::Group);
    wire_instances(&repeat, session, on_changed, InstanceMode::Repeat);

    root.append(&heading("Animação ao minimizar"));
    let animations = crate::config::MinimizeAnimation::ALL;
    let animation_labels: Vec<&str> = animations.iter().map(|item| item.label()).collect();
    let animation_drop = gtk::DropDown::from_strings(&animation_labels);
    animation_drop.set_selected(
        animations
            .iter()
            .position(|item| *item == cfg.behavior.minimize_animation)
            .unwrap_or(0) as u32,
    );
    animation_drop.set_halign(gtk::Align::Fill);
    let session_animation = Rc::clone(session);
    let changed_animation = Rc::clone(on_changed);
    animation_drop.connect_selected_notify(move |dropdown| {
        let Some(&animation) = animations.get(dropdown.selected() as usize) else {
            return;
        };
        if session_animation.config.borrow().behavior.minimize_animation == animation {
            return;
        }
        session_animation.edit(|cfg| cfg.behavior.minimize_animation = animation);
        changed_animation();
    });
    root.append(&animation_drop);
    let animation_hint = gtk::Label::new(Some(
        "Genius dobra a janela até o ícone. Normal encolhe a janela até a dock. Desaparecer some com a janela no lugar.",
    ));
    animation_hint.add_css_class("hint");
    animation_hint.set_halign(gtk::Align::Start);
    animation_hint.set_wrap(true);
    root.append(&animation_hint);

    root.append(&heading("Monitor"));
    root.append(&monitor_row(&cfg, session, on_changed));
    let monitor_hint = gtk::Label::new(Some(
        "Automático deixa o sistema escolher. Todos os monitores mostra uma dock em cada tela.",
    ));
    monitor_hint.add_css_class("hint");
    monitor_hint.set_halign(gtk::Align::Start);
    monitor_hint.set_wrap(true);
    root.append(&monitor_hint);
    root.append(&heading("Posição da dock"));
    let positions = crate::config::DockPosition::ALL;
    let position_labels: Vec<&str> = positions.iter().map(|p| p.label()).collect();
    let position_drop = gtk::DropDown::from_strings(&position_labels);
    position_drop.set_selected(
        positions.iter().position(|p| *p == cfg.behavior.position).unwrap_or(0) as u32,
    );
    position_drop.set_halign(gtk::Align::Fill);
    let session_position = Rc::clone(session);
    let changed_position = Rc::clone(on_changed);
    position_drop.connect_selected_notify(move |dropdown| {
        let Some(&position) = positions.get(dropdown.selected() as usize) else {
            return;
        };
        if session_position.config.borrow().behavior.position == position {
            return;
        }
        session_position.edit(|cfg| cfg.behavior.position = position);
        changed_position();
    });
    root.append(&position_drop);
    let position_hint = gtk::Label::new(Some(
        "Inferior deixa a dock embaixo. Esquerda ou Direita deixa a dock em pé na lateral da tela.",
    ));
    position_hint.add_css_class("hint");
    position_hint.set_halign(gtk::Align::Start);
    position_hint.set_wrap(true);
    root.append(&position_hint);

    // Rodapé fixo: Restaurar padrões e Reiniciar dock lado a lado.
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.set_halign(gtk::Align::End);
    footer.set_margin_top(8);
    let reset = gtk::Button::with_label("Restaurar padrões");
    reset.set_tooltip_text(Some("Restaura a aparência padrão sem apagar seus apps fixados."));
    let session_reset = Rc::clone(session);
    let changed_reset = Rc::clone(on_changed);
    let screen_reset = screen.downgrade();
    reset.connect_clicked(move |_| {
        session_reset.edit(|cfg| cfg.appearance = crate::config::Appearance::default());
        changed_reset();
        let screen = screen_reset.clone();
        let session = Rc::clone(&session_reset);
        let changed = Rc::clone(&changed_reset);
        glib::idle_add_local_once(move || {
            if let Some(screen) = screen.upgrade() {
                rebuild_panel(&screen, &session, &changed);
            }
        });
    });
    footer.append(&reset);
        let restart = gtk::Button::with_label("Reiniciar dock");
    restart.set_halign(gtk::Align::Start);
    restart.set_tooltip_text(Some("Encerra a dock e abre de novo."));
    restart.connect_clicked(|button| {
        if !crate::restart::spawn_restarter() {
            return;
        }
        let app = button
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .and_then(|window| window.application())
            .or_else(|| gtk::gio::Application::default().and_downcast::<gtk::Application>());
        if let Some(app) = app {
            app.quit();
        } else {
            std::process::exit(0);
        }
    });
    footer.append(&restart);
    // Exportar / importar configurações: botões discretos à esquerda do rodapé.
    let io_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    io_row.set_margin_start(16);
    let export = gtk::Button::with_label("Exportar…");
    export.add_css_class("flat");
    export.set_tooltip_text(Some("Salva uma cópia do config.toml (apps fixados, atalhos e aparência)."));
    let import = gtk::Button::with_label("Importar…");
    import.add_css_class("flat");
    import.set_tooltip_text(Some("Restaura apps fixados, atalhos e aparência de um config.toml salvo."));
    let io_status = gtk::Label::new(None);
    io_status.add_css_class("hint");
    io_status.set_wrap(true);
    io_status.set_xalign(0.0);
    io_status.set_visible(false);
    io_status.set_margin_start(16);
    io_status.set_margin_end(16);
    {
        let screen_export = screen.downgrade();
        let session_export = Rc::clone(session);
        let status = io_status.downgrade();
        export.connect_clicked(move |_| {
            let Some(parent) = screen_export.upgrade() else { return };
            let dialog = gtk::FileDialog::new();
            dialog.set_title("Exportar configurações");
            dialog.set_initial_name(Some("marcilio-dock-config.toml"));
            dialog.set_filters(Some(&toml_filters()));
            let session = Rc::clone(&session_export);
            let status = status.clone();
            dialog.save(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
                let Ok(file) = result else { return };
                let Some(path) = file.path() else { return };
                let cfg = session.config.borrow().clone();
                let message = match crate::config::export_config(&cfg, &path) {
                    Ok(()) => {
                        tracing::info!(path = %path.display(), "configurações exportadas");
                        format!("Configurações exportadas para {}.", path.display())
                    }
                    Err(err) => {
                        tracing::warn!(%err, "falha ao exportar configurações");
                        format!("Não exportei: {err}")
                    }
                };
                if let Some(status) = status.upgrade() {
                    status.set_text(&message);
                    status.set_visible(true);
                }
            });
        });
    }
    {
        let screen_import = screen.downgrade();
        let session_import = Rc::clone(session);
        let changed_import = Rc::clone(on_changed);
        let status = io_status.downgrade();
        import.connect_clicked(move |_| {
            let Some(parent) = screen_import.upgrade() else { return };
            let dialog = gtk::FileDialog::new();
            dialog.set_title("Importar configurações");
            dialog.set_filters(Some(&toml_filters()));
            let screen = screen_import.clone();
            let session = Rc::clone(&session_import);
            let changed = Rc::clone(&changed_import);
            let status = status.clone();
            dialog.open(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
                let Ok(file) = result else { return };
                let Some(path) = file.path() else { return };
                // Valida antes de tocar na configuração atual.
                match crate::config::import_config(&path) {
                    Ok(imported) => {
                        session.edit(|cfg| *cfg = imported);
                        changed();
                        tracing::info!(path = %path.display(), "configurações importadas");
                        let screen = screen.clone();
                        let session = Rc::clone(&session);
                        let changed = Rc::clone(&changed);
                        glib::idle_add_local_once(move || {
                            if let Some(screen) = screen.upgrade() {
                                rebuild_panel(&screen, &session, &changed);
                            }
                        });
                    }
                    Err(err) => {
                        tracing::warn!(%err, path = %path.display(), "importação recusada");
                        if let Some(status) = status.upgrade() {
                            status.set_text(&format!("Não importei: {err}. Suas configurações não mudaram."));
                            status.set_visible(true);
                        }
                    }
                }
            });
        });
    }
    io_row.append(&export);
    io_row.append(&import);


    let path = gtk::Label::new(Some(&config::config_path().display().to_string()));
    path.add_css_class("hint");
    path.set_wrap(true);
    path.set_xalign(0.0);
    path.set_selectable(true);

    // Divide o conteúdo em três abas, mantendo a ordem atual.
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let tabs = build_tabs(&root, &path);
    outer.append(&tabs);
    footer.set_margin_bottom(12);
    footer.set_margin_end(16);
    io_row.set_margin_top(4);
    outer.append(&io_row);
    outer.append(&io_status);
    outer.append(&footer);
    outer
}

/// Valores do seletor: "auto", "all" e o conector de cada monitor conectado.
fn monitor_options(cfg: &Config) -> (Vec<String>, Vec<String>, u32) {
    let mut values = vec![MONITOR_AUTO.to_string(), MONITOR_ALL.to_string()];
    let mut labels = vec!["Automático".to_string(), "Todos os monitores".to_string()];
    if let Some(display) = gtk::gdk::Display::default() {
        let list = display.monitors();
        for i in 0..list.n_items() {
            let Some(name) = list
                .item(i)
                .and_downcast::<gtk::gdk::Monitor>()
                .and_then(|monitor| monitor.connector())
            else {
                continue;
            };
            values.push(name.to_string());
            labels.push(name.to_string());
        }
    }
    let current = match cfg.behavior.monitor_choice() {
        MonitorChoice::Auto => MONITOR_AUTO.to_string(),
        MonitorChoice::All => MONITOR_ALL.to_string(),
        MonitorChoice::Named(name) => name,
    };
    let selected = match values.iter().position(|value| *value == current) {
        Some(index) => index as u32,
        None => {
            // Monitor salvo mas desconectado: continua listado para não trocar sozinho.
            labels.push(format!("{current} (desconectado)"));
            values.push(current);
            (values.len() - 1) as u32
        }
    };
    (values, labels, selected)
}

fn monitor_row(
    cfg: &Config,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
) -> gtk::DropDown {
    let (values, labels, selected) = monitor_options(cfg);
    let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let dropdown = gtk::DropDown::from_strings(&label_refs);
    dropdown.set_selected(selected);
    dropdown.set_halign(gtk::Align::Fill);
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    dropdown.connect_selected_notify(move |dropdown| {
        let Some(value) = values.get(dropdown.selected() as usize) else {
            return;
        };
        if session.config.borrow().behavior.monitor == *value {
            return;
        }
        let value = value.clone();
        session.edit(|cfg| cfg.behavior.monitor = value);
        on_changed();
    });
    dropdown
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("section");
    label.set_halign(gtk::Align::Start);
    label
}

fn mode_radios(cfg: &Config) -> (gtk::CheckButton, gtk::CheckButton, gtk::CheckButton) {
    let floating = gtk::CheckButton::with_label("Flutuante");
    let autohide = gtk::CheckButton::with_label("Auto-ocultar");
    let dodge = gtk::CheckButton::with_label("Colada na borda");
    autohide.set_group(Some(&floating));
    dodge.set_group(Some(&floating));
    match cfg.behavior.mode {
        DockMode::Floating => floating.set_active(true),
        DockMode::AutoHide => autohide.set_active(true),
        DockMode::Dodge => dodge.set_active(true),
    }
    (floating, autohide, dodge)
}

fn instance_radios(cfg: &Config) -> (gtk::CheckButton, gtk::CheckButton) {
    let group = gtk::CheckButton::with_label("Agrupar no mesmo ícone");
    let repeat = gtk::CheckButton::with_label("Repetir um ícone por janela");
    repeat.set_group(Some(&group));
    match cfg.behavior.instances {
        InstanceMode::Group => group.set_active(true),
        InstanceMode::Repeat => repeat.set_active(true),
    }
    (group, repeat)
}

fn wire_mode(
    button: &gtk::CheckButton,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
    mode: DockMode,
) {
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    button.connect_toggled(move |button| {
        if !button.is_active() {
            return;
        }
        session.edit(|cfg| cfg.behavior.mode = mode);
        on_changed();
    });
}

fn wire_instances(
    button: &gtk::CheckButton,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
    mode: InstanceMode,
) {
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    button.connect_toggled(move |button| {
        if !button.is_active() {
            return;
        }
        session.edit(|cfg| cfg.behavior.instances = mode);
        on_changed();
    });
}

fn switch_row(
    label: &str,
    active: bool,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
    write: fn(&mut Config, bool),
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let text = gtk::Label::new(Some(label));
    text.set_halign(gtk::Align::Start);
    text.set_hexpand(true);
    let switch = gtk::Switch::new();
    switch.set_active(active);
    switch.set_valign(gtk::Align::Center);
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    switch.connect_active_notify(move |switch| {
        let on = switch.is_active();
        session.edit(|cfg| write(cfg, on));
        on_changed();
    });
    row.append(&text);
    row.append(&switch);
    row
}

fn scale_row(
    label: &str,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    digits: i32,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
    write: fn(&mut Config, f64),
) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let text = gtk::Label::new(Some(label));
    text.set_halign(gtk::Align::Start);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
    scale.set_value(value);
    scale.set_hexpand(true);
    scale.set_draw_value(true);
    scale.set_digits(digits);
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    scale.connect_value_changed(move |scale| {
        let value = scale.value();
        session.edit(|cfg| write(cfg, value));
        on_changed();
    });
    column.append(&text);
    column.append(&scale);
    column
}

fn spin_row(
    label: &str,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
    write: fn(&mut Config, f64),
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let text = gtk::Label::new(Some(label));
    text.set_halign(gtk::Align::Start);
    text.set_hexpand(true);
    let spin = gtk::SpinButton::with_range(min, max, step);
    spin.set_value(value);
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    spin.connect_value_changed(move |spin| {
        let value = spin.value();
        session.edit(|cfg| write(cfg, value));
        on_changed();
    });
    row.append(&text);
    row.append(&spin);
    row
}

fn order_row(cfg: &Config, session: &Rc<Session>, on_changed: &Rc<dyn Fn()>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = gtk::Label::new(Some("Ordem dos fixados"));
    label.set_halign(gtk::Align::Start);
    label.set_hexpand(true);
    let orders = [PinnedOrder::Manual, PinnedOrder::Name, PinnedOrder::Category];
    let dropdown = gtk::DropDown::from_strings(&[
        "Manual (arrastar na barra)",
        "Por nome (A–Z)",
        "Por categoria",
    ]);
    let selected = orders.iter().position(|o| *o == cfg.pinned_order).unwrap_or(0);
    dropdown.set_selected(selected as u32);
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    dropdown.connect_selected_notify(move |dropdown| {
        let Some(&order) = orders.get(dropdown.selected() as usize) else {
            return;
        };
        if session.config.borrow().pinned_order == order {
            return;
        }
        session.edit(|cfg| cfg.pinned_order = order);
        on_changed();
    });
    row.append(&label);
    row.append(&dropdown);
    row
}

fn fill_shortcuts(list: &gtk::Box, session: &Rc<Session>, on_changed: &Rc<dyn Fn()>) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let customs = session.config.borrow().custom_apps.clone();
    for custom in customs {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let icon = crate::ui::icons::image_for_pinned(&custom.icon, &custom.name, 24);
        let name = gtk::Label::new(Some(&format!("{} · {}", custom.name, custom.category)));
        name.set_halign(gtk::Align::Start);
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let remove = gtk::Button::with_label("Remover");
        let session_remove = Rc::clone(session);
        let changed_remove = Rc::clone(on_changed);
        let list_remove = list.clone();
        let id = custom.id.clone();
        remove.connect_clicked(move |_| {
            let id = id.clone();
            session_remove.edit(|cfg| {
                if let Some(pos) = cfg.custom_apps.iter().position(|c| c.id == id) {
                    let removed = cfg.custom_apps.remove(pos);
                    cfg.pinned
                        .retain(|p| !(p.exec == removed.exec && p.name == removed.name));
                }
            });
            changed_remove();
            let list = list_remove.clone();
            let session = Rc::clone(&session_remove);
            let changed = Rc::clone(&changed_remove);
            glib::idle_add_local_once(move || fill_shortcuts(&list, &session, &changed));
        });
        let edit = gtk::Button::with_label("Editar");
        edit.set_tooltip_text(Some("Edita o nome, o comando, o ícone ou a categoria."));
        let session_edit = Rc::clone(session);
        let changed_edit = Rc::clone(on_changed);
        let list_edit = list.downgrade();
        let editing = custom.clone();
        edit.connect_clicked(move |button| {
            let list = list_edit.clone();
            let session_refresh = Rc::clone(&session_edit);
            let changed_refresh = Rc::clone(&changed_edit);
            let after: Rc<dyn Fn()> = Rc::new(move || {
                changed_refresh();
                if let Some(list) = list.upgrade() {
                    fill_shortcuts(&list, &session_refresh, &changed_refresh);
                }
            });
            shortcut_dialog(button, &session_edit, &after, Some(editing.clone()));
        });
        row.append(&icon);
        row.append(&name);
        row.append(&edit);
        row.append(&remove);
        list.append(&row);
    }
}

fn field_row(label: &str, entry: &gtk::Entry, browse: Option<&gtk::Button>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let text = gtk::Label::new(Some(label));
    text.set_width_chars(11);
    text.set_xalign(0.0);
    entry.set_hexpand(true);
    row.append(&text);
    row.append(entry);
    if let Some(button) = browse {
        row.append(button);
    }
    row
}

fn pick_file(
    parent: &gtk::Window,
    title: &str,
    filter_name: &str,
    patterns: &[&str],
    entry: &gtk::Entry,
) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(title);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(filter_name));
    for pattern in patterns {
        filter.add_pattern(pattern);
    }
    let all = gtk::FileFilter::new();
    all.set_name(Some("Todos os arquivos"));
    all.add_pattern("*");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&all);
    dialog.set_filters(Some(&filters));
    let entry = entry.clone();
    dialog.open(Some(parent), gtk::gio::Cancellable::NONE, move |result| {
        if let Ok(file) = result {
            if let Some(path) = file.path() {
                entry.set_text(&path.to_string_lossy());
            }
        }
    });
}

fn shortcut_dialog(
    anchor: &gtk::Button,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
    editing: Option<CustomApp>,
) {
    let parent = anchor.root().and_downcast::<gtk::Window>();
    let dialog = gtk::Window::new();
    dialog.set_title(Some(if editing.is_some() {
        "Editar atalho"
    } else {
        "Adicionar atalho"
    }));
    dialog.add_css_class("settings-screen");
    dialog.set_default_width(520);
    dialog.set_modal(true);
    if let Some(parent) = &parent {
        dialog.set_transient_for(Some(parent));
    }
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("settings-card");
    card.set_margin_top(16);
    card.set_margin_bottom(16);
    card.set_margin_start(16);
    card.set_margin_end(16);

    let name = gtk::Entry::new();
    name.set_placeholder_text(Some("Nome do atalho"));
    let exec = gtk::Entry::new();
    exec.set_placeholder_text(Some("Caminho do executável, script, AppImage ou .desktop"));
    let icon = gtk::Entry::new();
    icon.set_placeholder_text(Some("Arquivo de imagem ou nome do tema"));

    let browse_exec = gtk::Button::with_label("Procurar…");
    let dialog_exec = dialog.downgrade();
    let exec_pick = exec.clone();
    browse_exec.connect_clicked(move |_| {
        let Some(dialog_exec) = dialog_exec.upgrade() else {
            return;
        };
        pick_file(
            &dialog_exec,
            "Escolher executável",
            "Programas e atalhos",
            &["*.desktop", "*.AppImage", "*.appimage", "*.sh"],
            &exec_pick,
        );
    });
    let browse_icon = gtk::Button::with_label("Procurar…");
    let dialog_icon = dialog.downgrade();
    let icon_pick = icon.clone();
    browse_icon.connect_clicked(move |_| {
        let Some(dialog_icon) = dialog_icon.upgrade() else {
            return;
        };
        pick_file(
            &dialog_icon,
            "Escolher ícone",
            "Imagens",
            &["*.png", "*.svg", "*.webp", "*.jpg", "*.jpeg", "*.ico"],
            &icon_pick,
        );
    });

    card.append(&field_row("Nome", &name, None));
    card.append(&field_row("Executável", &exec, Some(&browse_exec)));
    let icon_row = field_row("Ícone", &icon, Some(&browse_icon));
    let preview = gtk::Image::from_icon_name("application-x-executable");
    preview.set_pixel_size(32);
    icon_row.append(&preview);
    card.append(&icon_row);

    let update_preview = {
        let preview = preview.clone();
        move |spec: &str| {
            let image = crate::ui::icons::image_for_pinned(spec, "application-x-executable", 32);
            preview.set_paintable(image.paintable().as_ref());
            if image.paintable().is_none() {
                preview.set_icon_name(Some("application-x-executable"));
            }
        }
    };
    let update_icon = update_preview.clone();
    icon.connect_changed(move |entry| update_icon(&entry.text()));

    // Escolher um .desktop preenche nome e ícone quando estão vazios.
    let name_auto = name.clone();
    let icon_auto = icon.clone();
    exec.connect_changed(move |entry| {
        let path = entry.text().trim().to_string();
        if !path.ends_with(".desktop") {
            return;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let field = |key: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(key).map(|v| v.trim().to_string()))
        };
        if name_auto.text().trim().is_empty() {
            if let Some(value) = field("Name=") {
                name_auto.set_text(&value);
            }
        }
        if icon_auto.text().trim().is_empty() {
            if let Some(value) = field("Icon=") {
                icon_auto.set_text(&value);
            }
        }
    });

    let category = gtk::DropDown::from_strings(&crate::config::CATEGORY_BUCKETS);
    category.set_selected((crate::config::CATEGORY_BUCKETS.len() - 1) as u32);
    let cat_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let cat_label = gtk::Label::new(Some("Categoria"));
    cat_label.set_width_chars(11);
    cat_label.set_xalign(0.0);
    cat_row.append(&cat_label);
    cat_row.append(&category);
    card.append(&cat_row);

    let error = gtk::Label::new(None);
    error.add_css_class("hint");
    error.set_xalign(0.0);
    error.set_wrap(true);
    card.append(&error);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancelar");
    let save = gtk::Button::with_label(if editing.is_some() { "Salvar" } else { "Adicionar" });
    save.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&save);
    card.append(&buttons);
    dialog.set_child(Some(&card));

    let dialog_cancel = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog_cancel) = dialog_cancel.upgrade() {
            dialog_cancel.close();
        }
    });

        if let Some(existing) = &editing {
        exec.set_text(&existing.exec);
        name.set_text(&existing.name);
        icon.set_text(&existing.icon);
        if let Some(pos) = crate::config::CATEGORY_BUCKETS
            .iter()
            .position(|c| *c == existing.category)
        {
            category.set_selected(pos as u32);
        }
        update_preview(&existing.icon);
    }
    let editing_id = editing.as_ref().map(|c| c.id.clone());
    let session = Rc::clone(session);
    let on_changed = Rc::clone(on_changed);
    let dialog_save = dialog.downgrade();
    save.connect_clicked(move |_| {
        let mut exec_text = exec.text().trim().to_string();
        let mut name_text = name.text().trim().to_string();
        let mut icon_text = icon.text().trim().to_string();
        if exec_text.is_empty() {
            error.set_text("Escolha o executável.");
            return;
        }
        if exec_text.ends_with(".desktop") {
            if let Some((d_name, d_exec, d_icon)) = read_desktop(&exec_text) {
                exec_text = d_exec;
                if name_text.is_empty() {
                    name_text = d_name;
                }
                if icon_text.is_empty() {
                    icon_text = d_icon;
                }
            }
        } else if !exec_text.starts_with('"') && std::path::Path::new(&exec_text).is_file() {
            // Caminho com espaços vira um único argumento.
            if exec_text.contains(' ') {
                exec_text = format!("\"{exec_text}\"");
            }
        }
        if name_text.is_empty() {
            let base = exec_text.trim_matches('"');
            name_text = std::path::Path::new(base)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| base.to_string());
        }
        if icon_text.is_empty() {
            icon_text = "application-x-executable".to_string();
        }
        let category_text = crate::config::CATEGORY_BUCKETS
            .get(category.selected() as usize)
            .copied()
            .unwrap_or("Outros")
            .to_string();
        let (name_text, exec_text, icon_text) = (name_text, exec_text, icon_text);

    let editing_id = editing_id.clone();
        session.edit(|cfg| {
            if let Some(id) = &editing_id {
                update_custom_shortcut(cfg, id, &name_text, &exec_text, &icon_text, &category_text);
                return;
            }
            let id = unique_shortcut_id(cfg, &name_text);
            cfg.custom_apps.push(CustomApp {
                id,
                name: name_text.clone(),
                exec: exec_text.clone(),
                icon: icon_text.clone(),
                category: category_text.clone(),
            });
            if !cfg.pinned.iter().any(|p| p.exec == exec_text && p.name == name_text) {
                cfg.pinned.push(PinnedApp {
                    name: name_text.clone(),
                    icon: icon_text.clone(),
                    exec: exec_text.clone(),
                    separator: false,
                });
            }
        });
        on_changed();
        if let Some(dialog_save) = dialog_save.upgrade() {
            dialog_save.close();
        }
    });
    dialog.present();
}

fn unique_shortcut_id(cfg: &Config, name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    let base = format!("barra-atalho-{}", if slug.is_empty() { "atalho".into() } else { slug });
    let mut id = base.clone();
    let mut n = 2;
    while cfg.custom_apps.iter().any(|c| c.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Nome, comando e ícone de um arquivo .desktop.
fn read_desktop(path: &str) -> Option<(String, String, String)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let (mut name, mut exec, mut icon) = (String::new(), String::new(), String::new());
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = line.strip_prefix("Name=") {
            if name.is_empty() {
                name = v.trim().to_string();
            }
        } else if let Some(v) = line.strip_prefix("Exec=") {
            if exec.is_empty() {
                exec = v
                    .split_whitespace()
                    .filter(|p| !p.starts_with('%'))
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        } else if let Some(v) = line.strip_prefix("Icon=") {
            if icon.is_empty() {
                icon = v.trim().to_string();
            }
        }
    }
    if exec.is_empty() {
        return None;
    }
    Some((name, exec, icon))
}

/// Atualiza um atalho personalizado e o fixado correspondente, mantendo a
/// posição exata dele em pinned. Devolve true se o atalho existia.
pub fn update_custom_shortcut(
    cfg: &mut Config,
    id: &str,
    name: &str,
    exec: &str,
    icon: &str,
    category: &str,
) -> bool {
    let Some(pos) = cfg.custom_apps.iter().position(|c| c.id == id) else {
        return false;
    };
    let old = cfg.custom_apps[pos].clone();
    {
        let custom = &mut cfg.custom_apps[pos];
        custom.name = name.to_string();
        custom.exec = exec.to_string();
        custom.icon = icon.to_string();
        custom.category = category.to_string();
    }
    let matches: Vec<usize> = cfg
        .pinned
        .iter()
        .enumerate()
        .filter(|(_, p)| p.exec == old.exec && p.name == old.name)
        .map(|(i, _)| i)
        .collect();
    if matches.is_empty() {
        if !cfg.pinned.iter().any(|p| p.exec == exec && p.name == name) {
            cfg.pinned.push(PinnedApp {
                name: name.to_string(),
                icon: icon.to_string(),
                exec: exec.to_string(),
                separator: false,
            });
        }
    } else {
        for i in matches {
            let pinned = &mut cfg.pinned[i];
            pinned.name = name.to_string();
            pinned.exec = exec.to_string();
            pinned.icon = icon.to_string();
        }
    }
    true
}

#[cfg(test)]
mod ux_tests {
    use super::*;

    fn pinned(name: &str, exec: &str) -> PinnedApp {
        PinnedApp { name: name.into(), icon: name.to_lowercase(), exec: exec.into(), separator: false }
    }

    fn custom(id: &str, name: &str, exec: &str) -> CustomApp {
        CustomApp {
            id: id.into(),
            name: name.into(),
            exec: exec.into(),
            icon: name.to_lowercase(),
            category: "Outros".into(),
        }
    }

    #[test]
    fn editing_shortcut_updates_custom_and_pinned_in_place() {
        let mut cfg = Config::default();
        cfg.pinned = vec![
            pinned("Firefox", "firefox"),
            pinned("Atalho", "/opt/a"),
            pinned("Konsole", "konsole"),
        ];
        cfg.custom_apps = vec![custom("barra-atalho-atalho", "Atalho", "/opt/a")];
        assert!(update_custom_shortcut(
            &mut cfg,
            "barra-atalho-atalho",
            "Novo",
            "/opt/b",
            "novo-icone",
            "Internet"
        ));
        let c = &cfg.custom_apps[0];
        assert_eq!((c.id.as_str(), c.name.as_str(), c.exec.as_str()), ("barra-atalho-atalho", "Novo", "/opt/b"));
        assert_eq!((c.icon.as_str(), c.category.as_str()), ("novo-icone", "Internet"));
        let names: Vec<&str> = cfg.pinned.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Firefox", "Novo", "Konsole"]);
        assert_eq!(cfg.pinned[1].exec, "/opt/b");
        assert_eq!(cfg.pinned[1].icon, "novo-icone");
        assert!(!update_custom_shortcut(&mut cfg, "inexistente", "x", "y", "z", "Outros"));
    }

    #[test]
    fn reset_appearance_keeps_pinned_and_custom_apps() {
        let mut cfg = Config::default();
        cfg.appearance.icon_size = 64;
        cfg.appearance.border_width = 0;
        cfg.appearance.opacity = 0.2;
        cfg.pinned = vec![pinned("Firefox", "firefox"), pinned("Atalho", "/opt/a")];
        cfg.custom_apps = vec![custom("barra-atalho-atalho", "Atalho", "/opt/a")];
        cfg.behavior.mode = DockMode::AutoHide;
        let before = cfg.clone();
        cfg.appearance = crate::config::Appearance::default();
        assert_eq!(cfg.appearance, crate::config::Appearance::default());
        assert_eq!(cfg.pinned, before.pinned);
        assert_eq!(cfg.custom_apps, before.custom_apps);
        assert_eq!(cfg.behavior, before.behavior);
        assert_eq!(cfg.launcher, before.launcher);
        assert_eq!(cfg.tray, before.tray);
    }

    #[test]
    fn conditional_visibility() {
        assert!(!border_opacity_visible(0));
        assert!(border_opacity_visible(1));
        assert!(delay_visible(DockMode::AutoHide));
        assert!(!delay_visible(DockMode::Floating));
        assert!(!delay_visible(DockMode::Dodge));
    }
}

fn toml_filters() -> gtk::gio::ListStore {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Configuração TOML"));
    filter.add_pattern("*.toml");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters
}

fn background_color_row(
    cfg: &Config,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = gtk::Label::new(Some("Cor de fundo"));
    label.set_halign(gtk::Align::Start);
    label.set_hexpand(true);

    let dialog = gtk::ColorDialog::new();
    dialog.set_with_alpha(false);
    let button = gtk::ColorDialogButton::new(Some(dialog));
    let (r, g, b) = crate::config::parse_hex_rgb(&cfg.appearance.background_color)
        .unwrap_or((28, 28, 32));
    button.set_rgba(&gtk::gdk::RGBA::new(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ));

    let session_color = Rc::clone(session);
    let changed_color = Rc::clone(on_changed);
    button.connect_rgba_notify(move |btn| {
        let rgba = btn.rgba();
        let hex = format!(
            "#{:02x}{:02x}{:02x}",
            (rgba.red().clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba.green().clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba.blue().clamp(0.0, 1.0) * 255.0).round() as u8,
        );
        if session_color.config.borrow().appearance.background_color == hex {
            return;
        }
        session_color.edit(|cfg| cfg.appearance.background_color = hex);
        changed_color();
    });

    row.append(&label);
    row.append(&button);
    row
}

fn fill_folders_list(
    list: &gtk::Box,
    session: &Rc<Session>,
    on_changed: &Rc<dyn Fn()>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let folders = session.config.borrow().pinned_folders.clone();
    for (idx, folder) in folders.into_iter().enumerate() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = gtk::Label::new(Some(&format!("{}  ({})", folder.name, folder.path)));
        text.set_halign(gtk::Align::Start);
        text.set_hexpand(true);
        text.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let remove = gtk::Button::with_label("Remover");
        let list_w = list.downgrade();
        let session_rm = Rc::clone(session);
        let changed_rm = Rc::clone(on_changed);
        remove.connect_clicked(move |_| {
            session_rm.edit(|cfg| {
                if idx < cfg.pinned_folders.len() {
                    cfg.pinned_folders.remove(idx);
                }
            });
            changed_rm();
            if let Some(list) = list_w.upgrade() {
                fill_folders_list(&list, &session_rm, &changed_rm);
            }
        });
        row.append(&text);
        row.append(&remove);
        list.append(&row);
    }
}
