mod layer;
mod x11;

use gdk4_wayland::prelude::DisplayExtManual;
use gtk::prelude::*;

pub fn on_wayland(display: &gtk::gdk::Display) -> bool {
    matches!(display.backend(), gtk::gdk::Backend::Wayland)
}

pub fn init_shell(window: &gtk::ApplicationWindow, mode: crate::config::DockMode) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::init(window);
        layer::apply(window, mode);
    } else {
        x11::init(window);
    }
}

pub fn init_preview(window: &gtk::Window) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::init_preview(window);
    }
}

pub fn init_title(window: &gtk::Window) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::init_title(window);
    }
}

pub fn place_preview(window: &gtk::Window, left: i32, bottom: i32) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::place_preview(window, left, bottom);
    }
}

pub fn preview_on_same_monitor(preview: &gtk::Window, dock: &gtk::ApplicationWindow) {
    if !on_wayland(&WidgetExt::display(preview)) {
        return;
    }
    let Some(surface) = dock.surface() else {
        return;
    };
    let Some(monitor) = WidgetExt::display(dock).monitor_at_surface(&surface) else {
        return;
    };
    layer::on_monitor(preview, &monitor);
}

pub fn apply_mode(window: &gtk::ApplicationWindow, mode: crate::config::DockMode) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::apply(window, mode);
    }
}

/// Coloca a dock num monitor; None deixa o compositor escolher.
pub fn place_on_monitor(window: &gtk::ApplicationWindow, monitor: Option<&gtk::gdk::Monitor>) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::set_monitor(window, monitor);
    }
}

pub fn init_menu(window: &gtk::Window) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::init_menu(window);
    }
}

pub fn init_toast(window: &gtk::Window) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::init_toast(window);
    }
}

pub fn init_animation(window: &gtk::Window) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::init_animation(window);
    }
}

pub fn on_monitor(window: &gtk::Window, monitor: &gtk::gdk::Monitor) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::on_monitor(window, monitor);
    }
}

/// Reserva, no modo "Colada na borda", apenas a altura até o topo da barra.
pub fn reserve_bar(window: &gtk::ApplicationWindow, zone: i32) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::reserve_bar(window, zone);
    }
}

/// Ancora a dock na borda escolhida.
pub fn set_position(window: &gtk::ApplicationWindow, position: crate::config::DockPosition) {
    if on_wayland(&WidgetExt::display(window)) {
        layer::set_position(window, position);
    }
}
