mod dock;
mod icons;
mod menu;
pub(crate) mod minimize;
mod preview;
mod running;
mod settings;
mod stack;
mod style;
mod title;
mod tray;
mod press;
mod zoom;

use std::cell::RefCell;
use std::rc::Rc;

pub use dock::{build, DOCK_TITLE};

thread_local! {
    static OPEN_SETTINGS: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

pub fn register_open_settings(open: Rc<dyn Fn()>) {
    OPEN_SETTINGS.with(|slot| *slot.borrow_mut() = Some(open));
}

/// Abre "Personalizar a dock". Sem efeito se a dock ainda não montou a tela.
pub fn open_settings() {
    let open = OPEN_SETTINGS.with(|slot| slot.borrow().clone());
    if let Some(open) = open {
        open();
    }
}
