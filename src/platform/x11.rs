use gtk::prelude::*;

pub fn init(window: &gtk::ApplicationWindow) {
    window.set_decorated(false);
    tracing::info!(
        "sessão X11: layer-shell não se aplica. A dock abre sem decoração; \
         o tipo _NET_WM_WINDOW_TYPE_DOCK e o blur _KDE_NET_WM_BLUR_BEHIND_REGION \
         ficam para o fallback completo"
    );
}
