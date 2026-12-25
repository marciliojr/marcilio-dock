use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;

/// Classe aplicada ao botão enquanto ele parece "apertado".
pub const PRESSED_CLASS: &str = "pressed";
/// Tempo mínimo visível do aperto, para um clique muito rápido ainda aparecer.
pub const MIN_PRESS: Duration = Duration::from_millis(130);

/// Quanto falta para soltar o botão sem que o aperto passe despercebido.
pub fn release_delay(held: Duration) -> Duration {
    MIN_PRESS.saturating_sub(held)
}

/// Animação tátil de clique. O aperto encolhe o BOTÃO por CSS
/// (`button.pressed`), enquanto o zoom de hover transforma só a imagem
/// dentro dele, então os dois se multiplicam sem disputar o mesmo transform.
/// Sem timers nem quadros enquanto ninguém clica.
pub fn bind(button: &gtk::Button) {
    let click = gtk::GestureClick::new();
    click.set_button(0); // observa todos os botões, sem disputar com o clique
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let pressed_at: Rc<RefCell<Option<Instant>>> = Rc::new(RefCell::new(None));

    {
        let pending = Rc::clone(&pending);
        let pressed_at = Rc::clone(&pressed_at);
        click.connect_pressed(move |gesture, _, _, _| {
            if gesture.current_button() != 1 {
                return;
            }
            let Some(widget) = gesture.widget() else { return };
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            widget.add_css_class(PRESSED_CLASS);
            *pressed_at.borrow_mut() = Some(Instant::now());
        });
    }
    let release = {
        let pending = Rc::clone(&pending);
        let pressed_at = Rc::clone(&pressed_at);
        move |gesture: &gtk::GestureClick| {
            let Some(widget) = gesture.widget() else { return };
            let Some(at) = pressed_at.borrow_mut().take() else {
                widget.remove_css_class(PRESSED_CLASS);
                return;
            };
            let delay = release_delay(at.elapsed());
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            if delay.is_zero() {
                widget.remove_css_class(PRESSED_CLASS);
                return;
            }
            let pending_done = Rc::clone(&pending);
            let target = widget.clone();
            let id = glib::timeout_add_local_once(delay, move || {
                pending_done.borrow_mut().take();
                target.remove_css_class(PRESSED_CLASS);
            });
            *pending.borrow_mut() = Some(id);
        }
    };
    {
        let release = release.clone();
        click.connect_released(move |gesture, _, _, _| release(gesture));
    }
    // Arrastar para reordenar (ou o gesto ser cancelado) solta o aperto.
    click.connect_cancel(move |gesture, _| release(gesture));
    button.add_controller(click);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_tap_keeps_press_visible_for_minimum_time() {
        assert_eq!(release_delay(Duration::from_millis(20)), Duration::from_millis(110));
        assert_eq!(release_delay(Duration::from_millis(130)), Duration::ZERO);
        assert_eq!(release_delay(Duration::from_millis(900)), Duration::ZERO);
    }
}
