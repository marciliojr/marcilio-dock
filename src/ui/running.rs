use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;

use crate::config::InstanceMode;
use crate::ui::preview;
use crate::wm::{layout_open_windows, ClientWindow, DockItem};

struct Live {
    item: RefCell<DockItem>,
    preview_scale: u32,
    flyout: preview::Flyout,
    dock_window: gtk::glib::WeakRef<gtk::ApplicationWindow>,
    card: RefCell<Option<gtk::Widget>>,
}

thread_local! {
    static LIVES: RefCell<HashMap<usize, Rc<Live>>> = RefCell::new(HashMap::new());
}

fn button_key(button: &gtk::Button) -> usize {
    button.as_ptr() as usize
}

/// Solta o estado dos botões que a linha vai descartar.
pub fn forget_row(row: &gtk::Box) {
    let mut child = row.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if let Ok(button) = widget.downcast::<gtk::Button>() {
            LIVES.with(|lives| {
                lives.borrow_mut().remove(&button_key(&button));
            });
        }
        child = next;
    }
}

/// Atualiza título, foco e janelas sem recriar o botão.
pub fn sync(button: &gtk::Button, item: &DockItem) -> bool {
    let Some(live) = LIVES.with(|lives| lives.borrow().get(&button_key(button)).cloned()) else {
        return false;
    };
    *live.item.borrow_mut() = item.clone();
    if item.active() {
        button.add_css_class("active");
    } else {
        button.remove_css_class("active");
    }
    if item.minimized() {
        button.add_css_class("minimized");
    } else {
        button.remove_css_class("minimized");
    }
    crate::ui::title::set_title(button, &app_label(item));
    true
}

pub fn item_of(button: &gtk::Button) -> Option<DockItem> {
    LIVES.with(|lives| {
        lives
            .borrow()
            .get(&button_key(button))
            .map(|live| live.item.borrow().clone())
    })
}

pub fn rebuild(
    row: &gtk::Box,
    windows: &[ClientWindow],
    mode: InstanceMode,
    icon_size: i32,
    zoom_max: i32,
    preview_scale: u32,
    flyout: &preview::Flyout,
    dock_window: &gtk::ApplicationWindow,
    on_menu: &Rc<dyn Fn(&gtk::Button, DockItem)>,
) {
    forget_row(row);
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    for item in layout_open_windows(windows, mode) {
        let on_menu = Rc::clone(on_menu);
        row.append(&button_for(
            &item,
            icon_size,
            zoom_max,
            preview_scale,
            flyout,
            dock_window,
            Some(Rc::new(move |button: &gtk::Button| {
                if let Some(item) = item_of(button) {
                    on_menu(button, item);
                }
            })),
            None,
            true,
        ));
    }
}

pub fn open_button(
    item: &DockItem,
    icon_size: i32,
    zoom_max: i32,
    preview_scale: u32,
    flyout: &preview::Flyout,
    dock_window: &gtk::ApplicationWindow,
    on_right_click: Option<Rc<dyn Fn(&gtk::Button)>>,
    custom_icon: Option<&str>,
) -> gtk::Button {
    button_for(
        item,
        icon_size,
        zoom_max,
        preview_scale,
        flyout,
        dock_window,
        on_right_click,
        custom_icon,
        false,
    )
}

fn button_for(
    item: &DockItem,
    icon_size: i32,
    zoom_max: i32,
    preview_scale: u32,
    flyout: &preview::Flyout,
    dock_window: &gtk::ApplicationWindow,
    on_pin: Option<Rc<dyn Fn(&gtk::Button)>>,
    custom_icon: Option<&str>,
    middle_new_instance: bool,
) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("dock-app");
    if item.active() {
        button.add_css_class("active");
    }
    if item.minimized() {
        button.add_css_class("minimized");
    }
    crate::ui::title::set_title(&button, &app_label(item));
    let (face, icon) = face(item, icon_size, custom_icon);
    button.set_child(Some(&face));
    super::zoom::bind(&button, &icon, icon_size, zoom_max);

    let live = Rc::new(Live {
        item: RefCell::new(item.clone()),
        preview_scale,
        flyout: flyout.clone(),
        dock_window: dock_window.downgrade(),
        card: RefCell::new(None),
    });
    LIVES.with(|lives| {
        lives.borrow_mut().insert(button_key(&button), Rc::clone(&live));
    });

    // Clique: age direto na janela e fecha qualquer pré-visualização aberta.
    let live_click = Rc::clone(&live);
    let flyout_click = flyout.clone();
    let button_click = button.downgrade();
    button.connect_clicked(move |_| {
        flyout_click.hide_after_click();
        *live_click.card.borrow_mut() = None;
        let Some(button) = button_click.upgrade() else {
            return;
        };
        activate_item(&live_click.item.borrow(), &button);
    });

    if preview_scale > 0 {
        let motion = gtk::EventControllerMotion::new();
        let live_enter = Rc::clone(&live);
        // Referências fracas: o controlador pertence ao botão; se o handler
        // guardasse o botão, formava um ciclo e cada redesenho da dock
        // vazava o botão e o cartão de pré-visualização inteiro.
        let button_enter = button.downgrade();
        motion.connect_enter(move |_, _, _| {
            let Some(button_enter) = button_enter.upgrade() else {
                return;
            };
            let Some(dock_enter) = live_enter.dock_window.upgrade() else {
                return;
            };
            if live_enter.flyout.is_suppressed() {
                return;
            }
            live_enter.flyout.cancel_hide();
            if let Some(card) = live_enter.card.borrow().clone() {
                if live_enter.flyout.is_visible() && live_enter.flyout.showing(&card) {
                    return;
                }
            }
            let flyout_pick = live_enter.flyout.clone();
            let windows = live_enter.item.borrow().clients();
            let card = preview::card(&windows, live_enter.preview_scale, {
                Rc::new(move || flyout_pick.hide())
            });
            preview::load(&card.shots, live_enter.preview_scale);
            live_enter.flyout.show_at(&card.widget, &button_enter, &dock_enter);
            *live_enter.card.borrow_mut() = Some(card.widget.upcast());
        });
        let flyout_leave = flyout.clone();
        let live_leave = Rc::clone(&live);
        let button_leave = button.downgrade();
        motion.connect_leave(move |_| {
            // A miniatura fica só enquanto a pré-visualização pode reaparecer.
            let live_drop = Rc::clone(&live_leave);
            glib::timeout_add_local_once(preview::HOVER_GRACE + std::time::Duration::from_millis(50), move || {
                if !live_drop.flyout.is_visible() {
                    *live_drop.card.borrow_mut() = None;
                }
            });
            let Some(button_leave) = button_leave.upgrade() else {
                flyout_leave.schedule_hide();
                return;
            };
            // Ao clicar, a dock se redesenha e o botão antigo sai da janela,
            // gerando um "leave" mesmo com o ponteiro parado nele. Esse
            // "leave" não libera a pré-visualização fechada pelo clique.
            if button_leave.is_mapped() && button_leave.parent().is_some() {
                flyout_leave.clear_suppressed();
            }
            flyout_leave.schedule_hide();
        });
        button.add_controller(motion);
    }
    if let Some(on_pin) = on_pin {
        let pin = gtk::GestureClick::new();
        pin.set_button(3);
        pin.set_exclusive(true);
        pin.set_propagation_phase(gtk::PropagationPhase::Capture);
        let button_right = button.downgrade();
        pin.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if let Some(button_right) = button_right.upgrade() {
                on_pin(&button_right);
            }
        });
        button.add_controller(pin);
    }
    if middle_new_instance {
        let (exec, name, icon) = super::dock::new_instance_command(item);
        super::dock::wire_middle_click(&button, &exec, &name, &icon);
    }
    button
}

fn activate_item(item: &DockItem, button: &gtk::Button) {
    match item {
        DockItem::Single(window) => crate::ui::minimize::toggle(window, button),
        DockItem::Group { windows, .. } => {
            if let Some(window) = windows
                .iter()
                .find(|window| window.active)
                .or(windows.first())
            {
                crate::ui::minimize::toggle(window, button);
            }
        }
    }
}

fn app_label(item: &DockItem) -> String {
    let (app_id, themed, fallback) = match item {
        DockItem::Single(window) => (
            window.app_id.as_str(),
            window.icon.as_str(),
            window.title.clone(),
        ),
        DockItem::Group { app_id, windows } => {
            let themed = windows
                .first()
                .map(|window| window.icon.as_str())
                .unwrap_or("");
            (app_id.as_str(), themed, app_id.clone())
        }
    };
    super::icons::app_label(app_id, themed).unwrap_or(fallback)
}

fn face(
    item: &DockItem,
    icon_size: i32,
    custom_icon: Option<&str>,
) -> (gtk::Box, gtk::Image) {
    // Nas laterais, os pontinhos ficam ao lado do ícone, virados para a borda.
    let position = super::dock::current_position();
    let vertical = position.is_vertical();
    let column = gtk::Box::new(
        if vertical {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        },
        2,
    );
    column.set_halign(gtk::Align::Center);
    let (app_id, themed) = match item {
        DockItem::Single(window) => (window.app_id.as_str(), window.icon.as_str()),
        DockItem::Group { windows, .. } => windows
            .first()
            .map(|window| (window.app_id.as_str(), window.icon.as_str()))
            .unwrap_or(("", "")),
    };
    let image = match custom_icon {
        Some(icon) if !icon.trim().is_empty() => {
            super::icons::image_for_pinned(icon, themed, icon_size)
        }
        _ => super::icons::image_for(app_id, themed, icon_size),
    };
    let dots = indicators(item.count(), vertical);
    if position == crate::config::DockPosition::Left {
        column.append(&dots);
        column.append(&image);
    } else {
        column.append(&image);
        column.append(&dots);
    }
    (column, image)
}

fn indicators(count: usize, vertical: bool) -> gtk::Box {
    let row = gtk::Box::new(
        if vertical {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        },
        2,
    );
    if vertical {
        row.set_valign(gtk::Align::Center);
    } else {
        row.set_halign(gtk::Align::Center);
    }
    if count > 3 {
        let badge = gtk::Label::new(Some(&count.to_string()));
        badge.add_css_class("badge");
        row.append(&badge);
        return row;
    }
    for _ in 0..count.max(1) {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("dot");
        dot.set_size_request(4, 4);
        row.append(&dot);
    }
    row
}
