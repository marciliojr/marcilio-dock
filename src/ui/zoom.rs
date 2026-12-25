use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

/// Tempo característico da animação: ~95% do caminho em 3·TAU ≈ 100 ms.
const TAU: f64 = 0.034;

struct Anim {
    provider: gtk::CssProvider,
    scale: Cell<f64>,
    goal: Cell<f64>,
    last: Cell<i64>,
    ticking: Cell<bool>,
}

/// Cresce o ícone com uma aproximação exponencial rápida, por transform,
/// sem mudar o tamanho da dock a cada quadro.
pub fn enabled(rest: i32, zoom: i32) -> bool {
    rest > 0 && zoom > rest
}

pub fn bind(button: &gtk::Button, image: &gtk::Image, rest: i32, zoom: i32) {
    image.set_pixel_size(rest);
    // Todos os ícones da dock passam por aqui: animação de clique.
    super::press::bind(button);
    if !enabled(rest, zoom) {
        return;
    }
    button.set_overflow(gtk::Overflow::Visible);
    image.set_overflow(gtk::Overflow::Visible);
    image.add_css_class("dock-zoom-img");

    // Um provedor de CSS por ícone: cada quadro da animação reestiliza só
    // esse ícone, em vez de recarregar uma folha global com todos os ícones
    // das duas docks (o que deixava o zoom lento e pesado).
    let provider = gtk::CssProvider::new();
    #[allow(deprecated)]
    image
        .style_context()
        .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2);
    set_scale(&provider, 1.0);

    let target = zoom as f64 / rest as f64;
    let state = Rc::new(Anim {
        provider,
        scale: Cell::new(1.0),
        goal: Cell::new(1.0),
        last: Cell::new(0),
        ticking: Cell::new(false),
    });

    let hover = gtk::EventControllerMotion::new();
    {
        let state = Rc::clone(&state);
        let image = image.clone();
        hover.connect_enter(move |_, _, _| {
            state.goal.set(target);
            kick(&image, &state);
        });
    }
    {
        let state = Rc::clone(&state);
        let image = image.clone();
        hover.connect_leave(move |_| {
            state.goal.set(1.0);
            kick(&image, &state);
        });
    }
    button.add_controller(hover);
}

fn set_scale(provider: &gtk::CssProvider, scale: f64) {
    provider.load_from_string(&format!("image {{ transform: scale({scale:.4}); }}"));
}

fn kick(image: &gtk::Image, state: &Rc<Anim>) {
    if state.ticking.get() {
        return;
    }
    state.ticking.set(true);
    state.last.set(0);
    let state = Rc::clone(state);
    image.add_tick_callback(move |_image, clock| {
        let now = clock.frame_time();
        let prev = state.last.replace(now);
        let dt = if prev == 0 {
            1.0 / 60.0
        } else {
            ((now - prev) as f64 / 1_000_000.0).clamp(1.0 / 240.0, 1.0 / 20.0)
        };
        let goal = state.goal.get();
        let mut scale = approach(state.scale.get(), goal, dt);
        let done = (goal - scale).abs() < 0.003;
        if done {
            scale = goal;
        }
        state.scale.set(scale);
        set_scale(&state.provider, scale);
        if done {
            state.ticking.set(false);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

/// Aproximação exponencial independente da taxa de quadros.
pub(crate) fn approach(pos: f64, goal: f64, dt: f64) -> f64 {
    pos + (goal - pos) * (1.0 - (-dt / TAU).exp())
}

#[cfg(test)]
mod tests {
    use super::approach;

    #[test]
    fn reaches_zoom_quickly_without_overshoot() {
        let goal = 54.0 / 44.0;
        let mut pos = 1.0;
        let mut t90 = None;
        for frame in 1..=12 {
            pos = approach(pos, goal, 1.0 / 60.0);
            assert!(pos <= goal + 1e-9, "passou do alvo: {pos}");
            if t90.is_none() && (pos - 1.0) / (goal - 1.0) >= 0.9 {
                t90 = Some(frame);
            }
        }
        assert!(t90.is_some_and(|f| f <= 6), "90% demorou {t90:?} quadros");
        assert!((pos - goal).abs() < 0.003, "não chegou: {pos}");
    }
}
