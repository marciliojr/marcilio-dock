use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;

use crate::platform;
use crate::wm::{self, ClientWindow};

/// Miniaturas numa janela de camada. Popover do GTK não mapeia em cima da dock.
///
/// A pré-visualização abre ao passar o mouse por um ícone com janelas abertas.
/// Ao sair do ícone, ela só fecha depois de uma pequena espera, para dar tempo
/// de levar o ponteiro até a própria pré-visualização.
#[derive(Clone)]
pub struct Flyout {
    window: gtk::Window,
    state: Rc<FlyoutState>,
}

struct FlyoutState {
    hide_source: RefCell<Option<glib::SourceId>>,
    overlays: RefCell<Rc<dyn Fn(bool)>>,
    overlay_open: Cell<bool>,
    /// Depois de um clique a pré-visualização fica fechada até o ponteiro
    /// sair do ícone, mesmo que o clique gere um novo "enter".
    suppressed: Cell<bool>,
}

/// Espera antes de fechar, ao sair do ícone ou da pré-visualização.
pub const HOVER_GRACE: Duration = Duration::from_millis(450);

/// Espaço entre a dock e a pré-visualização, o mesmo da pílula do título.
pub const PREVIEW_GAP: i32 = crate::ui::title::TITLE_GAP;

impl Flyout {
    pub fn new() -> Self {
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_resizable(false);
        window.add_css_class("dock-preview");
        window.set_hide_on_close(true);
        platform::init_preview(&window);
        let flyout = Self {
            window,
            state: Rc::new(FlyoutState {
                hide_source: RefCell::new(None),
                overlays: RefCell::new(Rc::new(|_| {})),
                overlay_open: Cell::new(false),
                suppressed: Cell::new(false),
            }),
        };
        let motion = gtk::EventControllerMotion::new();
        let enter = flyout.clone();
        motion.connect_enter(move |_, _, _| enter.cancel_hide());
        let leave = flyout.clone();
        motion.connect_leave(move |_| leave.schedule_hide());
        flyout.window.add_controller(motion);
        flyout
    }

    /// Avisa a dock quando a pré-visualização abre ou fecha (auto-ocultar).
    pub fn set_overlays(&self, overlays: Rc<dyn Fn(bool)>) {
        *self.state.overlays.borrow_mut() = overlays;
    }

    fn note_overlay(&self, open: bool) {
        if self.state.overlay_open.replace(open) != open {
            (self.state.overlays.borrow())(open);
        }
    }

    /// Fecha por causa de um clique e não reabre enquanto o ponteiro
    /// continuar no mesmo ícone.
    pub fn hide_after_click(&self) {
        self.hide();
        self.state.suppressed.set(true);
    }

    pub fn is_suppressed(&self) -> bool {
        self.state.suppressed.get()
    }

    /// O ponteiro saiu do ícone: o próximo hover pode abrir de novo.
    pub fn clear_suppressed(&self) {
        self.state.suppressed.set(false);
    }

    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    pub fn hide(&self) {
        self.cancel_hide();
        self.window.set_visible(false);
        // Solta as miniaturas (texturas das janelas) assim que fecha.
        self.window.set_child(None::<&gtk::Widget>);
        self.note_overlay(false);
        crate::memory::release_free_memory();
    }

    pub fn cancel_hide(&self) {
        if let Some(id) = self.state.hide_source.borrow_mut().take() {
            id.remove();
        }
    }

    /// Fecha depois da espera, a não ser que o ponteiro volte antes.
    pub fn schedule_hide(&self) {
        self.cancel_hide();
        if !self.is_visible() {
            return;
        }
        let later = self.clone();
        let id = glib::timeout_add_local(HOVER_GRACE, move || {
            later.state.hide_source.borrow_mut().take();
            later.hide();
            glib::ControlFlow::Break
        });
        *self.state.hide_source.borrow_mut() = Some(id);
    }

    /// Fecha e destrói a janela da pré-visualização (ao remover esta dock).
    pub fn destroy(&self) {
        self.cancel_hide();
        self.window.destroy();
    }

    pub fn showing(&self, content: &impl IsA<gtk::Widget>) -> bool {
        self.window.child().is_some_and(|child| child == content.clone().upcast())
    }

    pub fn show_at(
        &self,
        content: &impl IsA<gtk::Widget>,
        button: &impl IsA<gtk::Widget>,
        dock: &gtk::ApplicationWindow,
    ) {
        self.cancel_hide();
        platform::preview_on_same_monitor(&self.window, dock);
        self.window.set_child(Some(content));
        // Mede o tamanho natural do conteúdo em vez de confiar em
        // window.width(), que antes de mapear ainda é a largura antiga ou 0.
        let size = (preview_width(content, &self.window), preview_height(content, &self.window));
        let place = preview_place_for(button, dock, size);
        tracing::debug!(?place, "pré-visualização posicionada");
        platform::place_preview(&self.window, place.left, place.bottom);
        self.window.present();
        self.note_overlay(true);
        let window = self.window.clone();
        let content = content.clone().upcast::<gtk::Widget>();
        let button = button.clone().upcast::<gtk::Widget>();
        let dock = dock.clone();
        glib::timeout_add_local(Duration::from_millis(0), move || {
            if window.is_visible() {
                let size = (preview_width(&content, &window), preview_height(&content, &window));
                let place = preview_place_for(&button, &dock, size);
                platform::place_preview(&window, place.left, place.bottom);
            }
            glib::ControlFlow::Break
        });
    }
}

/// Largura que a pré-visualização vai ocupar: a natural do conteúdo (mais a
/// borda da janela), ou a largura alocada se já estiver mapeada e maior.
fn preview_width(content: &impl IsA<gtk::Widget>, window: &gtk::Window) -> i32 {
    let content = content.clone().upcast::<gtk::Widget>();
    let (_, natural, _, _) = content.measure(gtk::Orientation::Horizontal, -1);
    let allocated = if window.is_mapped() { window.width() } else { 0 };
    let border = 2; // borda de 1px de cada lado em window.dock-preview
    (natural + border).max(allocated).max(1)
}

/// Margem esquerda para centralizar uma pré-visualização de largura `width`
/// em center, sem passar das bordas da tela.
pub fn left_margin(center: i32, width: i32, output_width: i32) -> i32 {
    let width = width.max(1);
    (center - width / 2).clamp(4, (output_width - width - 4).max(4))
}


fn output_width(dock: &gtk::ApplicationWindow) -> i32 {
    dock.surface()
        .and_then(|surface| WidgetExt::display(dock).monitor_at_surface(&surface))
        .map(|monitor| monitor.geometry().width())
        .filter(|width| *width > 0)
        .unwrap_or_else(|| dock.width().max(1))
}

pub fn thumb_size(percent: u32) -> (i32, i32) {
    let percent = percent.max(1);
    (
        (200 * percent / 100) as i32,
        (112 * percent / 100) as i32,
    )
}

pub struct Card {
    pub widget: gtk::Box,
    pub shots: Vec<(gtk::Picture, String)>,
}

pub fn card(windows: &[ClientWindow], scale_percent: u32, on_pick: Rc<dyn Fn()>) -> Card {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mut shots = Vec::new();
    if windows.is_empty() {
        row.append(&gtk::Label::new(Some("Nenhuma janela")));
        return Card { widget: row, shots };
    }
    for window in windows {
        let (thumb, picture) = thumb(window, scale_percent, Rc::clone(&on_pick));
        shots.push((picture, window.id.clone()));
        row.append(&thumb);
    }

    let widget = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    widget.set_margin_top(6);
    widget.set_margin_bottom(6);
    widget.set_margin_start(6);
    widget.set_margin_end(6);
    if windows.len() > 2 {
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        let span = (680 * scale_percent.max(1) / 100) as i32;
        scroll.set_max_content_width(span.max(1));
        scroll.set_propagate_natural_width(true);
        scroll.set_child(Some(&row));
        widget.append(&scroll);
    } else {
        widget.append(&row);
    }
    Card { widget, shots }
}

pub fn load(shots: &[(gtk::Picture, String)], scale_percent: u32) {
    let (width, height) = thumb_size(scale_percent);
    for (picture, uuid) in shots {
        // Pixels reais da tela: em escala 2 a miniatura continua nítida.
        let factor = gtk::prelude::WidgetExt::scale_factor(picture).max(1);
        wm::load_thumbnail(uuid.clone(), picture, width * factor, height * factor);
    }
}

fn thumb(
    window: &ClientWindow,
    scale_percent: u32,
    on_pick: Rc<dyn Fn()>,
) -> (gtk::Widget, gtk::Picture) {
    let button = gtk::Button::new();
    button.add_css_class("preview-card");
    // O título já aparece escrito embaixo da miniatura; sem dica nativa por cima.

    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_can_shrink(true);
    let (width, height) = thumb_size(scale_percent);
    // O GtkPicture pede como tamanho natural o tamanho real da captura
    // (a janela inteira). set_size_request só define o mínimo, então a
    // miniatura crescia até quase a tela toda. Um quadro de tamanho fixo
    // que não repassa o tamanho natural do filho mantém preview_scale.
    let frame = gtk::ScrolledWindow::new();
    frame.add_css_class("preview-thumb");
    frame.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
    frame.set_propagate_natural_width(false);
    frame.set_propagate_natural_height(false);
    frame.set_min_content_width(width);
    frame.set_max_content_width(width);
    frame.set_min_content_height(height);
    frame.set_max_content_height(height);
    frame.set_size_request(width, height);
    frame.set_halign(gtk::Align::Center);
    frame.set_child(Some(&picture));
    let caption = gtk::Label::new(Some(&clip(&window.title, 32)));
    caption.add_css_class("preview-title");
    caption.set_halign(gtk::Align::Center);
    column.append(&frame);
    column.append(&caption);
    button.set_child(Some(&column));

    // Clique em qualquer ponto do cartão (título, miniatura ou borda)
    // SEMPRE traz a janela para frente (e a desminimiza); nunca minimiza.
    // Antes usava alternar, então clicar no preview da janela já ativa a
    // minimizava, parecendo que o clique "não foi" para a janela.
    // O gesto age ao pressionar, então não depende de o botão ser solto
    // sobre o mesmo widget nem de foco.
    let picked = window.clone();
    let pick = Rc::clone(&on_pick);
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        tracing::info!(id = %picked.id, title = %picked.title, minimized = picked.minimized, "clique na pré-visualização: ativando janela");
        wm::activate(&picked);
        pick();
    });
    button.add_controller(click);

    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&button));

    // Botão fechar no canto superior esquerdo do cartão.
    let close = gtk::Button::with_label("×");
    close.add_css_class("preview-close");
    close.set_tooltip_text(Some("Fechar janela"));
    close.set_halign(gtk::Align::Start);
    close.set_valign(gtk::Align::Start);
    close.set_focusable(false);
    let closing = window.clone();
    let pick_close = Rc::clone(&on_pick);
    // Fraca: o botão fechar fica dentro do overlay; guardar o overlay aqui
    // criava um ciclo e o cartão nunca era liberado.
    let row = overlay.downgrade();
    close.connect_clicked(move |close_button| {
        tracing::info!(id = %closing.id, title = %closing.title, "fechar janela pela pré-visualização");
        wm::close_window(&closing);
        // Tira só este cartão; se era o último, fecha a pré-visualização.
        let Some(card) = row.upgrade().map(|row| row.upcast::<gtk::Widget>()) else {
            return;
        };
        let siblings = card
            .parent()
            .map(|parent| {
                let mut n = 0;
                let mut child = parent.first_child();
                while let Some(c) = child {
                    n += 1;
                    child = c.next_sibling();
                }
                n
            })
            .unwrap_or(1);
        if siblings <= 1 {
            pick_close();
        } else if let Some(parent) = card.parent().and_downcast::<gtk::Box>() {
            parent.remove(&card);
        }
        let _ = close_button;
    });
    overlay.add_overlay(&close);
    (overlay.upcast(), picture)
}

fn clip(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use super::{left_margin, thumb_size, PREVIEW_GAP};

    #[test]
    fn preview_sits_at_the_same_distance_as_the_title() {
        assert_eq!(PREVIEW_GAP, crate::ui::title::TITLE_GAP);
        // barra com topo em y=1000, monitor 1080: a base do preview fica
        // PREVIEW_GAP acima da dock, como a pílula do título
        let place = super::preview_place(
            crate::config::DockPosition::Bottom,
            (900, 1010, 50, 50),
            1000,
            (300, 150),
            (1920, 1080),
        );
        assert_eq!(place.bottom, 1080 - 1000 + PREVIEW_GAP);
    }

    #[test]
    fn wide_preview_of_several_windows_is_still_centered_when_it_fits() {
        // três janelas: preview largo, ícone no meio
        assert_eq!(left_margin(960, 700, 1920), 610);
        // preview mais largo que a tela fica preso na borda esquerda
        assert_eq!(left_margin(960, 2000, 1920), 4);
    }

    #[test]
    fn thumb_size_follows_preview_scale() {
        assert_eq!(thumb_size(100), (200, 112));
        assert_eq!(thumb_size(60), (120, 67));
        assert_eq!(thumb_size(200), (400, 224));
        // 0 esconde a pré-visualização; o tamanho nunca zera
        assert_eq!(thumb_size(0), (2, 1));
    }

    #[test]
    fn preview_is_centered_on_the_icon_inside_the_screen() {
        assert_eq!(left_margin(960, 240, 1920), 840);
        // perto da borda esquerda
        assert_eq!(left_margin(10, 240, 1920), 4);
        // perto da borda direita
        assert_eq!(left_margin(1910, 240, 1920), 1920 - 240 - 4);
        // antes de mapear a largura pode ser 0
        assert_eq!(left_margin(960, 0, 1920), 960);
    }
}

thread_local! {
    static POSITION: std::cell::Cell<crate::config::DockPosition> =
        const { std::cell::Cell::new(crate::config::DockPosition::Bottom) };
}

pub fn set_position(position: crate::config::DockPosition) {
    POSITION.with(|p| p.set(position));
}

pub fn position() -> crate::config::DockPosition {
    POSITION.with(|p| p.get())
}

/// Posição de um popup (pré-visualização ou menu) ancorado embaixo e à
/// esquerda: margens esquerda e inferior, presas dentro da tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupPlace {
    pub left: i32,
    pub bottom: i32,
}

/// Calcula onde fica o popup ao lado do ícone.
/// icon = (x, y, largura, altura) do ícone na tela; popup = (largura, altura);
/// output = (largura, altura) do monitor.
pub fn popup_place(
    position: crate::config::DockPosition,
    icon: (i32, i32, i32, i32),
    popup: (i32, i32),
    output: (i32, i32),
) -> PopupPlace {
    use crate::config::DockPosition;
    let (ix, iy, iw, ih) = icon;
    let (pw, ph) = (popup.0.max(1), popup.1.max(1));
    let (ow, oh) = output;
    let clamp = |v: i32, max: i32| v.clamp(4, (max - 4).max(4));
    match position {
        DockPosition::Bottom => PopupPlace {
            left: left_margin(ix + iw / 2, pw, ow),
            bottom: clamp(oh - iy + PREVIEW_GAP, oh - ph),
        },
        DockPosition::Left => PopupPlace {
            left: clamp(ix + iw + PREVIEW_GAP, ow - pw),
            bottom: clamp(oh - (iy + ih / 2) - ph / 2, oh - ph),
        },
        DockPosition::Right => PopupPlace {
            left: clamp(ix - PREVIEW_GAP - pw, ow - pw),
            bottom: clamp(oh - (iy + ih / 2) - ph / 2, oh - ph),
        },
    }
}

fn output_height(dock: &gtk::ApplicationWindow) -> i32 {
    dock.surface()
        .and_then(|surface| WidgetExt::display(dock).monitor_at_surface(&surface))
        .map(|monitor| monitor.geometry().height())
        .filter(|height| *height > 0)
        .unwrap_or_else(|| dock.height().max(1))
}

fn preview_height(content: &impl IsA<gtk::Widget>, window: &gtk::Window) -> i32 {
    let content = content.clone().upcast::<gtk::Widget>();
    let (_, natural, _, _) = content.measure(gtk::Orientation::Vertical, -1);
    natural.max(window.height()).max(1)
}

/// Retângulo do ícone na tela, conforme a borda em que a dock está.
pub fn icon_screen_rect(
    button: &impl gtk::prelude::IsA<gtk::Widget>,
    dock: &gtk::ApplicationWindow,
) -> ((i32, i32, i32, i32), (i32, i32)) {
    use crate::config::DockPosition;
    let output = (output_width(dock), output_height(dock));
    let surface = dock.surface();
    let dock_w = dock.width().max(surface.as_ref().map(|s| s.width()).unwrap_or(0));
    let dock_h = dock.height().max(surface.as_ref().map(|s| s.height()).unwrap_or(0));
    let Some(bounds) = button.compute_bounds(dock) else {
        return ((output.0 / 2, output.1 - dock_h, 0, 0), output);
    };
    let (bx, by, bw, bh) = (
        bounds.x() as i32,
        bounds.y() as i32,
        bounds.width() as i32,
        bounds.height() as i32,
    );
    let rect = match position() {
        DockPosition::Bottom => {
            let dock_x = (output.0 - dock_w).max(0) / 2;
            (dock_x + bx, output.1 - dock_h + by, bw, bh)
        }
        DockPosition::Left => {
            let dock_y = (output.1 - dock_h).max(0) / 2;
            (bx, dock_y + by, bw, bh)
        }
        DockPosition::Right => {
            let dock_y = (output.1 - dock_h).max(0) / 2;
            (output.0 - dock_w + bx, dock_y + by, bw, bh)
        }
    };
    (rect, output)
}

/// Posição do popup para este ícone, já considerando o tamanho do popup.
pub fn place_for(
    button: &impl gtk::prelude::IsA<gtk::Widget>,
    dock: &gtk::ApplicationWindow,
    popup: (i32, i32),
) -> PopupPlace {
    let (icon, output) = icon_screen_rect(button, dock);
    popup_place(position(), icon, popup, output)
}

/// Pré-visualização na mesma distância da dock que a pílula do título.
fn preview_place_for(
    button: &impl gtk::prelude::IsA<gtk::Widget>,
    dock: &gtk::ApplicationWindow,
    popup: (i32, i32),
) -> PopupPlace {
    let (icon, output) = icon_screen_rect(button, dock);
    let bar_top = dock_bar_top(dock, output.1).unwrap_or(icon.1);
    preview_place(position(), icon, bar_top, popup, output)
}

fn preview_place(
    position: crate::config::DockPosition,
    icon: (i32, i32, i32, i32),
    bar_top: i32,
    popup: (i32, i32),
    output: (i32, i32),
) -> PopupPlace {
    let mut place = popup_place(position, icon, popup, output);
    if position == crate::config::DockPosition::Bottom {
        let anchor = bar_top.min(icon.1);
        let (_, ph) = (popup.0.max(1), popup.1.max(1));
        let oh = output.1;
        place.bottom = (oh - anchor + PREVIEW_GAP).clamp(4, (oh - ph - 4).max(4));
    }
    place
}

fn dock_bar_top(dock: &gtk::ApplicationWindow, output_h: i32) -> Option<i32> {
    let bar = find_css(dock.upcast_ref(), "dock")?;
    let bounds = bar.compute_bounds(dock)?;
    let surface = dock.surface();
    let dock_h = dock
        .height()
        .max(surface.as_ref().map(|s| s.height()).unwrap_or(0));
    Some(output_h - dock_h + bounds.y() as i32)
}

fn find_css(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if widget.has_css_class(class) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_css(&current, class) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

#[cfg(test)]
mod popup_place_tests {
    use super::*;
    use crate::config::DockPosition;

    #[test]
    fn preview_follows_zoomed_icon_above_the_bar() {
        let place = super::preview_place(
            DockPosition::Bottom,
            (900, 990, 54, 54),
            1000,
            (300, 150),
            (1920, 1080),
        );
        assert_eq!(place.bottom, 1080 - 990 + PREVIEW_GAP);
    }

    #[test]
    fn bottom_popup_is_centered_above_icon_and_clamped() {
        let p = popup_place(DockPosition::Bottom, (900, 1000, 50, 50), (300, 150), (1920, 1080));
        assert_eq!(p.left, 925 - 150);
        assert_eq!(p.bottom, 1080 - 1000 + PREVIEW_GAP);
        let edge = popup_place(DockPosition::Bottom, (0, 1000, 50, 50), (300, 150), (1920, 1080));
        assert_eq!(edge.left, 4);
    }

    #[test]
    fn side_popups_open_inward_and_stay_on_screen() {
        let left = popup_place(DockPosition::Left, (10, 500, 60, 50), (300, 150), (1920, 1080));
        assert_eq!(left.left, 10 + 60 + PREVIEW_GAP);
        assert_eq!(left.bottom, 1080 - 525 - 75);
        let right = popup_place(DockPosition::Right, (1850, 500, 60, 50), (300, 150), (1920, 1080));
        assert_eq!(right.left, 1850 - PREVIEW_GAP - 300);
        // Perto do topo/rodapé o popup não sai da tela.
        let top = popup_place(DockPosition::Left, (10, 0, 60, 50), (300, 400), (1920, 1080));
        assert!(top.bottom + 400 <= 1080 - 4 + 1);
        let bottom = popup_place(DockPosition::Right, (1850, 1060, 60, 20), (300, 400), (1920, 1080));
        assert!(bottom.bottom >= 4);
    }
}
