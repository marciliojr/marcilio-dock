pub mod blur;
pub(crate) mod capture;
mod kwin;
mod model;
mod plasma;
pub mod geometry_target;

pub use capture::{Frame, RawPixel};
pub use kwin::toggle_show_desktop;
pub use model::{layout_open_windows, primary_window, same_app, ClientWindow, DockItem};

pub fn start(on_update: impl Fn(Vec<ClientWindow>) + 'static) {
    plasma::start(on_update);
}

pub fn load_thumbnail(uuid: String, picture: &gtk::Picture, max_width: i32, max_height: i32) {
    capture::load_into(uuid, picture, max_width, max_height);
}

/// Ativa e desminimiza a janela (clique na pré-visualização).
pub fn activate(window: &ClientWindow) {
    plasma::activate(&window.id);
}

/// Pede para fechar a janela (botão fechar da pré-visualização).
pub fn close_window(window: &ClientWindow) {
    plasma::close(&window.id);
}

/// Minimiza a janela, sem ativá-la.
pub fn minimize(window: &ClientWindow) {
    plasma::minimize(&window.id);
}

/// Geometria absoluta da janela, em pixels do compositor.
pub fn geometry(window: &ClientWindow) -> Option<(i32, i32, u32, u32)> {
    plasma::geometry(&window.id)
}

/// Captura a janela para a animação de minimizar e restaurar.
pub fn capture_frame(uuid: &str) -> Option<Frame> {
    capture::grab(uuid)
}
