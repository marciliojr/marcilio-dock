use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::config::DockMode;

pub fn init(window: &impl LayerShell) {
    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_namespace(Some("marcilio-dock"));
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, false);
    window.set_anchor(Edge::Right, false);
    window.set_anchor(Edge::Top, false);
    window.set_margin(Edge::Bottom, 0);
    window.set_exclusive_zone(0);
}

pub fn init_preview(window: &impl LayerShell) {
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("marcilio-dock-preview"));
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, false);
    window.set_anchor(Edge::Top, false);
    // -1 ignora a faixa reservada pela dock. Com 0 o compositor sobe a
    // pré-visualização acima dessa faixa e a margem inferior a afasta de novo.
    window.set_exclusive_zone(-1);
}

pub fn init_title(window: &impl LayerShell) {
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("marcilio-dock-title"));
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, false);
    window.set_anchor(Edge::Top, false);
    // -1 ignora a faixa reservada pela dock. Com 0 o compositor sobe a
    // pílula acima dessa faixa e a margem inferior a afasta de novo.
    window.set_exclusive_zone(-1);
}

pub fn on_monitor(window: &impl LayerShell, monitor: &gtk::gdk::Monitor) {
    if window.is_layer_window() {
        window.set_monitor(Some(monitor));
    }
}

pub fn place_preview(window: &impl LayerShell, left: i32, bottom: i32) {
    if !window.is_layer_window() {
        return;
    }
    window.set_margin(Edge::Left, left.max(0));
    window.set_margin(Edge::Bottom, bottom.max(0));
    window.set_margin(Edge::Right, 0);
    window.set_margin(Edge::Top, 0);
}

pub fn apply(window: &impl LayerShell, mode: DockMode) {
    if !window.is_layer_window() {
        return;
    }
    window.set_anchor(Edge::Bottom, true);
    window.set_margin(Edge::Bottom, 0);
    match mode {
        // Reserva a faixa inferior inteira: janela maximizada para acima da dock.
        // A zona exclusiva é calculada pela altura visível da barra
        // (ver reserve_bar), não pela janela inteira, que inclui o espaço
        // transparente acima da dock para o zoom e a sombra.
        DockMode::Dodge => {
            window.set_layer(Layer::Top);
        }
        // Flutuante desenha por cima do conteúdo, acima do painel do Plasma.
        DockMode::Floating => {
            window.set_layer(Layer::Top);
            window.set_exclusive_zone(0);
        }
        // Auto-ocultar: a zona exclusiva 0 deixa o compositor empurrar a
        // superficie para cima da area reservada pelo painel, e a faixa de
        // 4 px que reabre a dock fica atrás do painel. Com -1 a dock ignora
        // as zonas exclusivas e encosta na borda real da tela; Overlay a
        // mantem acima do painel, para receber o ponteiro.
        DockMode::AutoHide => {
            window.set_layer(Layer::Overlay);
            window.set_exclusive_zone(-1);
        }
    }
}

pub fn set_monitor(window: &impl LayerShell, monitor: Option<&gtk::gdk::Monitor>) {
    if window.is_layer_window() {
        window.set_monitor(monitor);
    }
}

pub fn init_menu(window: &impl LayerShell) {
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("marcilio-dock-menu"));
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, false);
    window.set_anchor(Edge::Top, false);
    window.set_exclusive_zone(0);
}

pub fn init_animation(window: &impl LayerShell) {
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("marcilio-dock-animation"));
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(Edge::Top, true);
    window.set_exclusive_zone(-1);
}

pub fn init_toast(window: &impl LayerShell) {
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("marcilio-dock-toast"));
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, false);
    window.set_anchor(Edge::Top, false);
    window.set_exclusive_zone(0);
}

/// Modo "Colada na borda": reserva só a faixa do fundo da tela até o topo
/// visível da barra, para as janelas encostarem na dock.
pub fn reserve_bar(window: &impl LayerShell, zone: i32) {
    if !window.is_layer_window() {
        return;
    }
    let zone = zone.max(0);
    if window.exclusive_zone() != zone || window.auto_exclusive_zone_is_enabled() {
        window.set_exclusive_zone(zone);
    }
}

/// Ancora a dock na borda escolhida (inferior, esquerda ou direita).
pub fn set_position(window: &impl LayerShell, position: crate::config::DockPosition) {
    use crate::config::DockPosition;
    if !window.is_layer_window() {
        return;
    }
    window.set_anchor(Edge::Bottom, position == DockPosition::Bottom);
    window.set_anchor(Edge::Left, position == DockPosition::Left);
    window.set_anchor(Edge::Right, position == DockPosition::Right);
    window.set_anchor(Edge::Top, false);
    for edge in [Edge::Bottom, Edge::Left, Edge::Right, Edge::Top] {
        window.set_margin(edge, 0);
    }
}
