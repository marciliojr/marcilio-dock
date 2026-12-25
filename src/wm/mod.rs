mod capture;
mod kwin;
mod model;
mod plasma;

pub use kwin::toggle_show_desktop;
pub use model::{layout_open_windows, primary_window, same_app, ClientWindow, DockItem};

pub fn start(on_update: impl Fn(Vec<ClientWindow>) + 'static) {
    plasma::start(on_update);
}

pub fn activate_or_minimize(window: &ClientWindow) {
    plasma::toggle(&window.id);
}

pub fn load_thumbnail(uuid: String, picture: &gtk::Picture) {
    capture::load_into(uuid, picture);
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
