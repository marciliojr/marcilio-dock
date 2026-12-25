
use gtk::prelude::*;

use crate::config::DockPosition;
use crate::platform;

/// Espaço entre a borda da dock e a pílula do título.
pub const TITLE_GAP: i32 = 3;
/// Margem mínima até a borda do monitor.
const EDGE: i32 = 4;

/// Pílula com o nome do app, numa janela de camada própria, acima da dock
/// (ou ao lado, nas laterais). Uma só por dock, reaproveitada a cada hover.
#[derive(Clone)]
pub struct TitlePopup {
    window: gtk::Window,
    label: gtk::Label,
}

impl TitlePopup {
    pub fn new() -> Self {
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_resizable(false);
        window.set_focusable(false);
        window.set_can_target(false);
        window.add_css_class("dock-title-window");
        window.set_hide_on_close(true);
        let label = gtk::Label::new(None);
        label.add_css_class("dock-title");
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(48);
        window.set_child(Some(&label));
        platform::init_title(&window);
        // Não recebe o ponteiro: cliques e movimento passam direto.
        let mapped = window.downgrade();
        window.connect_map(move |_| {
            if let Some(window) = mapped.upgrade() {
                if let Some(surface) = window.surface() {
                    surface.set_input_region(Some(&gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(0, 0, 0, 0))));
                }
            }
        });
        Self {
            window,
            label,
        }
    }

    pub fn hide(&self) {
        if self.window.is_visible() {
            self.window.set_visible(false);
        }
    }

    pub fn destroy(&self) {
        self.hide();
        self.window.destroy();
    }

    /// Mostra `text` junto do botão `button` da dock `dock`.
    pub fn show_for(
        &self,
        text: &str,
        button: &gtk::Widget,
        dock: &gtk::ApplicationWindow,
        bar: &gtk::Widget,
    ) {
        if text.trim().is_empty() {
            self.hide();
            return;
        }
        self.label.set_text(text);
        platform::preview_on_same_monitor(&self.window, dock);
        let size = measure(&self.label);
        let place = place_for(button, dock, bar, size);
        platform::place_preview(&self.window, place.0, place.1);
        self.window.present();
        if let Some(surface) = self.window.surface() {
            surface.set_input_region(Some(&gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(0, 0, 0, 0))));
        }
    }

}

fn measure(label: &gtk::Label) -> (i32, i32) {
    let (_, w, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
    let (_, h, _, _) = label.measure(gtk::Orientation::Vertical, -1);
    // borda de 1px da janela
    (w.max(1) + 2, h.max(1) + 2)
}

fn place_for(
    button: &gtk::Widget,
    dock: &gtk::ApplicationWindow,
    bar: &gtk::Widget,
    pill: (i32, i32),
) -> (i32, i32) {
    let (icon, output) = super::preview::icon_screen_rect(button, dock);
    let position = super::preview::position();
    let bar_top = bar
        .compute_bounds(dock)
        .map(|b| {
            let surface = dock.surface();
            let dock_h = dock
                .height()
                .max(surface.as_ref().map(|s| s.height()).unwrap_or(0));
            output.1 - dock_h + b.y() as i32
        })
        .unwrap_or(icon.1);
    let place = title_place(position, icon, bar_top, pill, output);
    (place.0, place.1)
}

/// Calcula (margem esquerda, margem inferior) da pílula.
/// icon = (x, y, largura, altura) do ícone na tela; bar_top = topo da barra
/// na tela; pill = (largura, altura); output = (largura, altura) do monitor.
pub fn title_place(
    position: DockPosition,
    icon: (i32, i32, i32, i32),
    bar_top: i32,
    pill: (i32, i32),
    output: (i32, i32),
) -> (i32, i32) {
    let (ix, iy, iw, ih) = icon;
    let (pw, ph) = (pill.0.max(1), pill.1.max(1));
    let (ow, oh) = output;
    let clamp_x = |v: i32| v.clamp(EDGE, (ow - pw - EDGE).max(EDGE));
    let clamp_bottom = |v: i32| v.clamp(EDGE, (oh - ph - EDGE).max(EDGE));
    match position {
        // Centralizada sobre o ícone, logo acima da dock. Se o zoom sobe
        // além da barra, a pílula acompanha o topo do ícone para não cobri-lo.
        DockPosition::Bottom => {
            let anchor = bar_top.min(iy);
            (
                clamp_x(ix + iw / 2 - pw / 2),
                clamp_bottom(oh - anchor + TITLE_GAP),
            )
        }
        // Ao lado, para dentro da tela, centralizada na altura do ícone.
        DockPosition::Left => (
            clamp_x(ix + iw + TITLE_GAP),
            clamp_bottom(oh - (iy + ih / 2) - ph / 2),
        ),
        DockPosition::Right => (
            clamp_x(ix - TITLE_GAP - pw),
            clamp_bottom(oh - (iy + ih / 2) - ph / 2),
        ),
    }
}

/// Guarda o nome do app no botão e impede a dica nativa do GTK,
/// que apareceria junto da pílula.
pub fn set_title(widget: &impl IsA<gtk::Widget>, text: &str) {
    let widget = widget.as_ref();
    widget.set_tooltip_text(Some(text));
    widget.set_has_tooltip(false);
}

/// Título que o botão mostrava na dica nativa.
pub fn title_of(button: &gtk::Widget) -> Option<String> {
    button
        .tooltip_text()
        .map(|t| t.to_string())
        .filter(|t| !t.trim().is_empty())
}

/// Desliga as dicas nativas do GTK (que aparecem junto do ponteiro) em toda
/// a árvore da dock; o texto continua guardado para a pílula.
pub fn disable_native_tooltips(widget: &gtk::Widget) {
    widget.set_has_tooltip(false);
    let mut child = widget.first_child();
    while let Some(c) = child {
        disable_native_tooltips(&c);
        child = c.next_sibling();
    }
}

/// Botão de ícone da dock (ou da bandeja) sob o widget apontado.
pub fn icon_button_at(widget: Option<gtk::Widget>, root: &gtk::Widget) -> Option<gtk::Widget> {
    let mut current = widget;
    while let Some(w) = current {
        if w == *root {
            return None;
        }
        if w.is::<gtk::Button>()
            && (w.has_css_class("dock-app")
                || w.has_css_class("show-desktop")
                || w.has_css_class("dock-settings")
                || w.has_css_class("tray-status"))
        {
            return Some(w);
        }
        current = w.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottom_title_is_centered_over_icon_above_bar() {
        // ícone em x=900..950, barra com topo em y=1000, pílula 120x28
        let (left, bottom) = title_place(
            DockPosition::Bottom,
            (900, 1010, 50, 50),
            1000,
            (120, 28),
            (1920, 1080),
        );
        assert_eq!(left, 925 - 60);
        assert_eq!(bottom, 1080 - 1000 + TITLE_GAP);
    }

    #[test]
    fn bottom_title_follows_zoomed_icon_above_bar() {
        // ícone com zoom sobe até y=990, acima da barra em y=1000
        let (_, bottom) = title_place(
            DockPosition::Bottom,
            (900, 990, 54, 54),
            1000,
            (120, 28),
            (1920, 1080),
        );
        assert_eq!(bottom, 1080 - 990 + TITLE_GAP);
    }

    #[test]
    fn bottom_title_is_clamped_inside_monitor() {
        let (left, _) = title_place(DockPosition::Bottom, (0, 1010, 50, 50), 1000, (120, 28), (1920, 1080));
        assert_eq!(left, EDGE);
        let (left, _) = title_place(DockPosition::Bottom, (1880, 1010, 40, 50), 1000, (120, 28), (1920, 1080));
        assert_eq!(left, 1920 - 120 - EDGE);
    }

    #[test]
    fn side_titles_open_inward_and_stay_on_screen() {
        let (left, bottom) = title_place(DockPosition::Left, (10, 500, 60, 50), 20, (100, 28), (1920, 1080));
        assert_eq!(left, 10 + 60 + TITLE_GAP);
        assert_eq!(bottom, 1080 - 525 - 14);
        let (left, _) = title_place(DockPosition::Right, (1850, 500, 60, 50), 20, (100, 28), (1920, 1080));
        assert_eq!(left, 1850 - TITLE_GAP - 100);
        // ícone no topo e no rodapé: a pílula não sai da tela
        let (_, bottom) = title_place(DockPosition::Left, (10, 0, 60, 20), 0, (100, 28), (1920, 1080));
        assert!(bottom + 28 <= 1080 - EDGE);
        let (_, bottom) = title_place(DockPosition::Right, (1850, 1070, 60, 10), 0, (100, 28), (1920, 1080));
        assert!(bottom >= EDGE);
        // pílula larga demais na direita fica presa à borda esquerda
        let (left, _) = title_place(DockPosition::Right, (100, 500, 60, 50), 0, (300, 28), (320, 1080));
        assert_eq!(left, EDGE);
    }
}
