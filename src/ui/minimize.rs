//! Animação ao minimizar e ao restaurar uma janela pela dock.
//!
//! A janela real some na hora. A dock desenha a captura até o ícone, ou de
//! volta para o lugar da janela.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;

use crate::config::MinimizeAnimation;
use crate::platform;
use crate::wm::{self, ClientWindow};

const GENIUS_MS: u64 = 460;
const NORMAL_MS: u64 = 280;
const FADE_MS: u64 = 220;

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    fn lerp(self, other: Self, t: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
            w: self.w + (other.w - self.w) * t,
            h: self.h + (other.h - self.h) * t,
        }
    }
}

thread_local! {
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static KIND: Cell<MinimizeAnimation> = const { Cell::new(MinimizeAnimation::Genius) };
}

pub fn set_kind(kind: MinimizeAnimation) {
    KIND.with(|slot| slot.set(kind));
}

fn kind() -> MinimizeAnimation {
    KIND.with(Cell::get)
}

/// Clique na dock: minimiza a janela ativa, ou traz de volta a minimizada.
pub fn toggle(window: &ClientWindow, button: &gtk::Button) {
    if window.minimized || !window.active {
        restore(window, button);
    } else {
        minimize(window, button);
    }
}

pub fn minimize(window: &ClientWindow, button: &gtk::Button) {
    play(window, button, false);
}

pub fn restore(window: &ClientWindow, button: &gtk::Button) {
    play(window, button, true);
}

fn play(window: &ClientWindow, button: &gtk::Button, restoring: bool) {
    if BUSY.with(Cell::get) {
        return;
    }
    let Some(target) = icon_rect(button) else {
        tracing::warn!("animação: não achei o ícone da dock");
        finish(window, restoring);
        return;
    };
    let Some(monitor) = button
        .native()
        .and_then(|native| native.surface())
        .and_then(|surface| gtk::gdk::Display::default()?.monitor_at_surface(&surface))
    else {
        tracing::warn!("animação: não achei o monitor da dock");
        finish(window, restoring);
        return;
    };
    tracing::info!(
        restoring,
        icon_x = target.x,
        icon_y = target.y,
        "animação de janela pedida"
    );
    if kind() == MinimizeAnimation::Genius {
        // No modo Genius quem anima é a Lâmpada Mágica do KWin, em direção
        // ao ícone informado por set_minimized_geometry. Sem captura nem
        // janela extra por cima.
        if let (Some(rect), Some(surface)) = (icon_geometry(button), dock_surface(button)) {
            crate::wm::geometry_target::set(&window.id, &surface, rect);
        }
        finish(&window, restoring);
        return;
    }
    BUSY.with(|busy| busy.set(true));
    let uuid = window.id.clone();
    let window = window.clone();
    let fallback = window.clone();
    let kind = kind();
    let monitor_geom = monitor.geometry();
    let connector = monitor.connector().map(|name| name.to_string());
    let spawned = std::thread::Builder::new()
        .name("dock-minimize".into())
        .spawn(move || {
            let frame = wm::capture_frame(&uuid);
            tracing::info!(captured = frame.is_some(), "captura da janela para a animação");
            let window_rect = window_rect(&window, &monitor_geom);
            glib::MainContext::default().invoke(move || {
                if !restoring {
                    wm::minimize(&window);
                }
                let Some(frame) = frame.and_then(cairo_surface) else {
                    if restoring {
                        wm::activate(&window);
                    }
                    BUSY.with(|busy| busy.set(false));
                    return;
                };
                let Some(monitor) = monitor_by_connector(connector.as_deref()) else {
                    if restoring {
                        wm::activate(&window);
                    }
                    BUSY.with(|busy| busy.set(false));
                    return;
                };
                show_animation(
                    &monitor,
                    frame,
                    if restoring { target } else { window_rect },
                    if restoring { window_rect } else { target },
                    kind,
                    restoring,
                    window,
                );
            });
        });
    if spawned.is_err() {
        BUSY.with(|busy| busy.set(false));
        finish(&fallback, restoring);
    }
}

fn monitor_by_connector(connector: Option<&str>) -> Option<gtk::gdk::Monitor> {
    let display = gtk::gdk::Display::default()?;
    let list = display.monitors();
    if let Some(connector) = connector {
        for i in 0..list.n_items() {
            let Some(monitor) = list.item(i).and_downcast::<gtk::gdk::Monitor>() else {
                continue;
            };
            if monitor.connector().as_deref() == Some(connector) {
                return Some(monitor);
            }
        }
    }
    list.item(0).and_downcast::<gtk::gdk::Monitor>()
}

fn finish(window: &ClientWindow, restoring: bool) {
    if restoring {
        wm::activate(window);
    } else {
        wm::minimize(window);
    }
}

fn show_animation(
    monitor: &gtk::gdk::Monitor,
    frame: gtk::cairo::ImageSurface,
    from: Rect,
    to: Rect,
    kind: MinimizeAnimation,
    restoring: bool,
    window: ClientWindow,
) {
    let overlay = gtk::Window::new();
    overlay.set_decorated(false);
    overlay.add_css_class("dock-animation");
    platform::init_animation(&overlay);
    platform::on_monitor(&overlay, monitor);
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    overlay.set_child(Some(&area));

    let progress = Rc::new(Cell::new(0.0));
    let frame = Rc::new(frame);
    let draw_progress = Rc::clone(&progress);
    let draw_frame = Rc::clone(&frame);
    area.set_draw_func(move |_, cr, _, _| {
        // A superfície da animação precisa começar transparente. Sem isso o
        // tema pinta um fundo opaco e a dobra vira um bloco cinza.
        let _ = cr.save();
        cr.set_operator(gtk::cairo::Operator::Source);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = cr.paint();
        let _ = cr.restore();
        paint(cr, &draw_frame, from, to, draw_progress.get(), kind, restoring);
    });

    overlay.present();
    // A animação cobre a tela, mas o clique continua passando para o que está atrás.
    if let Some(surface) = overlay.surface() {
        surface.set_input_region(Some(&gtk::cairo::Region::create_rectangle(
            &gtk::cairo::RectangleInt::new(0, 0, 0, 0),
        )));
    }
    let started = std::time::Instant::now();
    let duration = Duration::from_millis(match kind {
        MinimizeAnimation::Genius => GENIUS_MS,
        MinimizeAnimation::Normal => NORMAL_MS,
        MinimizeAnimation::Fade => FADE_MS,
    });
    let area_tick = area.clone();
    let overlay_done = overlay.clone();
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let t = (started.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
        progress.set(ease(t));
        area_tick.queue_draw();
        if t < 1.0 {
            return glib::ControlFlow::Continue;
        }
        if restoring {
            wm::activate(&window);
        }
        overlay_done.close();
        BUSY.with(|busy| busy.set(false));
        glib::ControlFlow::Break
    });
}

fn ease(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

fn paint(
    cr: &gtk::cairo::Context,
    frame: &gtk::cairo::ImageSurface,
    from: Rect,
    to: Rect,
    t: f64,
    kind: MinimizeAnimation,
    restoring: bool,
) {
    let _ = cr.save();
    match kind {
        MinimizeAnimation::Fade => {
            // Some e volta no lugar da janela, sem ir até o ícone.
            let place = if restoring { to } else { from };
            let alpha = if restoring { t } else { 1.0 - t };
            paint_scaled(cr, frame, place, alpha);
        }
        MinimizeAnimation::Normal => {
            let rect = from.lerp(to, t);
            let alpha = if restoring { 0.35 + 0.65 * t } else { 1.0 - 0.25 * t };
            paint_scaled(cr, frame, rect, alpha);
        }
        MinimizeAnimation::Genius => paint_genius(cr, frame, from, to, t, restoring),
    }
    let _ = cr.restore();
}

fn paint_scaled(cr: &gtk::cairo::Context, frame: &gtk::cairo::ImageSurface, rect: Rect, alpha: f64) {
    if rect.w < 1.0 || rect.h < 1.0 || alpha <= 0.01 {
        return;
    }
    let _ = cr.save();
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    cr.clip();
    cr.translate(rect.x, rect.y);
    cr.scale(
        rect.w / f64::from(frame.width().max(1)),
        rect.h / f64::from(frame.height().max(1)),
    );
    let _ = cr.set_source_surface(frame, 0.0, 0.0);
    cr.paint_with_alpha(alpha.clamp(0.0, 1.0)).ok();
    let _ = cr.restore();
}

/// Dobra a janela em fatias, no estilo Genius: a borda perto da dock
/// é puxada primeiro e o restante afunila até o ícone.
fn paint_genius(
    cr: &gtk::cairo::Context,
    frame: &gtk::cairo::ImageSurface,
    from: Rect,
    to: Rect,
    t: f64,
    restoring: bool,
) {
    let src_w = f64::from(frame.width().max(1));
    let src_h = f64::from(frame.height().max(1));
    let window = if restoring { to } else { from };
    let icon = if restoring { from } else { to };
    let steps = window.h.clamp(80.0, 220.0) as i32;
    let toward_bottom = icon.y + icon.h * 0.5 >= window.y + window.h * 0.5;
    // Cada borda anda com o próprio atraso. A fatia é o trapézio entre duas
    // bordas, senão a dobra vira um pente de retângulos.
    let mut edges = Vec::with_capacity(steps as usize + 1);
    for i in 0..=steps {
        let local = f64::from(i) / f64::from(steps);
        edges.push(genius_edge(
            local,
            t,
            window,
            icon,
            toward_bottom,
            restoring,
        ));
    }
    for i in 0..steps {
        let (y0, cx0, w0) = edges[i as usize];
        let (y1, cx1, w1) = edges[i as usize + 1];
        let left0 = cx0 - w0 * 0.5;
        let right0 = cx0 + w0 * 0.5;
        let left1 = cx1 - w1 * 0.5;
        let right1 = cx1 + w1 * 0.5;
        let min_x = left0.min(right0).min(left1).min(right1);
        let max_x = left0.max(right0).max(left1).max(right1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        let dest_w = (max_x - min_x).max(1.0);
        let dest_h = (max_y - min_y).max(1.0);
        let src_y = src_h * f64::from(i) / f64::from(steps);
        let src_slice_h = (src_h / f64::from(steps)).max(1.0);
        let _ = cr.save();
        cr.move_to(left0, y0);
        cr.line_to(right0, y0);
        cr.line_to(right1, y1);
        cr.line_to(left1, y1);
        cr.close_path();
        cr.clip();
        cr.translate(min_x, min_y);
        cr.scale(dest_w / src_w, dest_h / src_slice_h);
        let _ = cr.set_source_surface(frame, 0.0, -src_y);
        cr.paint().ok();
        let _ = cr.restore();
    }
}

/// Posição e largura de uma borda da dobra. `along` 0 é a janela, 1 é o ícone.
fn genius_edge(
    local: f64,
    t: f64,
    window: Rect,
    icon: Rect,
    toward_bottom: bool,
    restoring: bool,
) -> (f64, f64, f64) {
    let lead = genius_lead(local, toward_bottom, restoring);
    let p = genius_slice_t(t, lead);
    // Na volta a fatia sai do ícone e chega na janela.
    let along = if restoring { 1.0 - p } else { p };
    let window_y = window.y + window.h * local;
    let icon_y = icon.y + icon.h * local;
    let y = window_y + (icon_y - window_y) * along;
    let pinch = along * along;
    let w = window.w + (icon.w - window.w) * pinch;
    let window_cx = window.x + window.w * 0.5;
    let icon_cx = icon.x + icon.w * 0.5;
    let cx = window_cx + (icon_cx - window_cx) * along;
    (y, cx, w)
}

/// Fração de atraso da fatia. `lead` 1 anda primeiro.
fn genius_lead(local: f64, toward_bottom: bool, restoring: bool) -> f64 {
    let near_dock = if toward_bottom { local } else { 1.0 - local };
    if restoring {
        1.0 - near_dock
    } else {
        near_dock
    }
}

fn genius_slice_t(t: f64, lead: f64) -> f64 {
    let delay = 0.58 * (1.0 - lead);
    let span = (1.0_f64 - 0.58).max(0.05);
    let raw = ((t - delay) / span).clamp(0.0, 1.0);
    raw * raw * (3.0 - 2.0 * raw)
}

fn cairo_surface(frame: wm::Frame) -> Option<gtk::cairo::ImageSurface> {
    let width = frame.width;
    let height = frame.height;
    let stride = frame.stride;
    if width < 2 || height < 2 {
        return None;
    }
    let mut surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, width, height).ok()?;
    let dest_stride = surface.stride();
    {
        let mut data = surface.data().ok()?;
        for y in 0..height {
            let src_row = (y * stride) as usize;
            let dst_row = (y * dest_stride) as usize;
            for x in 0..width {
                let src = src_row + (x as usize) * 4;
                let dst = dst_row + (x as usize) * 4;
                if src + 3 >= frame.pixels.len() || dst + 3 >= data.len() {
                    continue;
                }
                let (b, g, r, a) = match frame.pixel {
                    wm::RawPixel::Bgra | wm::RawPixel::BgraPremultiplied => (
                        frame.pixels[src],
                        frame.pixels[src + 1],
                        frame.pixels[src + 2],
                        frame.pixels[src + 3],
                    ),
                    wm::RawPixel::Rgba | wm::RawPixel::RgbaPremultiplied => (
                        frame.pixels[src + 2],
                        frame.pixels[src + 1],
                        frame.pixels[src],
                        frame.pixels[src + 3],
                    ),
                };
                data[dst] = b;
                data[dst + 1] = g;
                data[dst + 2] = r;
                data[dst + 3] = a;
            }
        }
    }
    Some(surface)
}

fn window_rect(window: &ClientWindow, monitor: &gtk::gdk::Rectangle) -> Rect {
    if let Some((x, y, w, h)) = wm::geometry(window) {
        tracing::info!(x, y, w, h, "geometria da janela na animação");
        return Rect {
            x: f64::from(x - monitor.x()),
            y: f64::from(y - monitor.y()),
            w: f64::from(w),
            h: f64::from(h),
        };
    }
    tracing::warn!("animação: geometria da janela indisponível");
    Rect {
        x: f64::from(monitor.width()) * 0.18,
        y: f64::from(monitor.height()) * 0.12,
        w: f64::from(monitor.width()) * 0.64,
        h: f64::from(monitor.height()) * 0.64,
    }
}

fn dock_surface(button: &gtk::Button) -> Option<gtk::gdk::Surface> {
    button.native().and_then(|native| native.surface())
}

/// Retângulo do ícone dentro da superfície da dock, para o KWin.
fn icon_geometry(button: &gtk::Button) -> Option<(i32, i32, i32, i32)> {
    let window = button.root()?.downcast::<gtk::Window>().ok()?;
    let bounds = button.compute_bounds(&window)?;
    Some((
        bounds.x().round() as i32,
        bounds.y().round() as i32,
        bounds.width().round() as i32,
        bounds.height().round() as i32,
    ))
}

fn icon_rect(button: &gtk::Button) -> Option<Rect> {
    let window = button.root()?.downcast::<gtk::Window>().ok()?;
    let bounds = button.compute_bounds(&window)?;
    let monitor = window
        .surface()
        .and_then(|surface| gtk::gdk::Display::default()?.monitor_at_surface(&surface))?;
    let geom = monitor.geometry();
    let win_w = window.width().max(1);
    let win_h = window.height().max(1);
    let (origin_x, origin_y) = dock_origin(&geom, win_w, win_h);
    Some(Rect {
        x: origin_x + f64::from(bounds.x()),
        y: origin_y + f64::from(bounds.y()),
        w: f64::from(bounds.width()).max(8.0),
        h: f64::from(bounds.height()).max(8.0),
    })
}

fn dock_origin(monitor: &gtk::gdk::Rectangle, win_w: i32, win_h: i32) -> (f64, f64) {
    use crate::config::DockPosition;
    match minimize_position() {
        DockPosition::Left => (0.0, f64::from((monitor.height() - win_h) / 2)),
        DockPosition::Right => (
            f64::from(monitor.width() - win_w),
            f64::from((monitor.height() - win_h) / 2),
        ),
        DockPosition::Bottom => (
            f64::from((monitor.width() - win_w) / 2),
            f64::from(monitor.height() - win_h),
        ),
    }
}

// Guarda a posição atual para o cálculo do ícone, atualizada pela dock.
thread_local! {
    static POSITION: RefCell<crate::config::DockPosition> =
        const { RefCell::new(crate::config::DockPosition::Bottom) };
}

pub fn set_position(position: crate::config::DockPosition) {
    POSITION.with(|slot| *slot.borrow_mut() = position);
}

fn minimize_position() -> crate::config::DockPosition {
    POSITION.with(|slot| *slot.borrow())
}

#[cfg(test)]
mod tests {
    use super::Rect;

    #[test]
    fn genius_pulls_the_dock_edge_first() {
        assert!(super::genius_lead(1.0, true, false) > super::genius_lead(0.0, true, false));
        assert!(super::genius_slice_t(0.3, 1.0) > super::genius_slice_t(0.3, 0.0));
        assert_eq!(super::genius_slice_t(0.0, 1.0), 0.0);
        assert_eq!(super::genius_slice_t(1.0, 0.0), 1.0);
    }

    #[test]
    fn genius_restore_starts_at_the_icon_and_ends_at_the_window() {
        let window = Rect {
            x: 100.0,
            y: 80.0,
            w: 800.0,
            h: 600.0,
        };
        let icon = Rect {
            x: 460.0,
            y: 980.0,
            w: 48.0,
            h: 48.0,
        };
        let start = super::genius_edge(0.5, 0.0, window, icon, true, true);
        let end = super::genius_edge(0.5, 1.0, window, icon, true, true);
        assert!((start.2 - icon.w).abs() < 0.01, "largura inicial {}", start.2);
        assert!((end.2 - window.w).abs() < 0.01, "largura final {}", end.2);
        assert!(start.0 > window.y + window.h, "a volta começa no ícone");
        assert!((end.0 - (window.y + window.h * 0.5)).abs() < 0.01);
        // No meio da volta o topo já abriu e a base ainda está estreita na dock.
        let top = super::genius_edge(0.0, 0.45, window, icon, true, true);
        let bottom = super::genius_edge(1.0, 0.45, window, icon, true, true);
        assert!(top.2 > bottom.2, "topo {} base {}", top.2, bottom.2);
    }

    #[test]
    fn lerp_reaches_the_icon_at_the_end() {
        let from = Rect {
            x: 100.0,
            y: 80.0,
            w: 800.0,
            h: 600.0,
        };
        let to = Rect {
            x: 40.0,
            y: 980.0,
            w: 48.0,
            h: 48.0,
        };
        let mid = from.lerp(to, 0.0);
        assert_eq!((mid.x, mid.w), (100.0, 800.0));
        let end = from.lerp(to, 1.0);
        assert_eq!((end.x, end.y, end.w, end.h), (40.0, 980.0, 48.0, 48.0));
    }
}
