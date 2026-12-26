//! Desfoque nativo do KWin via `org_kde_kwin_blur_manager`.
//!
//! Usa a mesma conexão Wayland do GTK para anexar/remover a região de blur
//! na `wl_surface` da dock, do menu do botão direito e das pastas rápidas.
//! Se o compositor não anunciar o protocolo, degrada em silêncio.

use std::cell::RefCell;
use std::collections::HashMap;

use gtk::prelude::*;
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::protocol::{
    wl_compositor::WlCompositor,
    wl_region::WlRegion,
    wl_registry,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

#[allow(dead_code, non_upper_case_globals, unused_imports)]
mod proto {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/blur.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("protocols/blur.xml");
}

use proto::org_kde_kwin_blur::OrgKdeKwinBlur;
use proto::org_kde_kwin_blur_manager::OrgKdeKwinBlurManager;

struct Bridge {
    connection: Connection,
    manager: OrgKdeKwinBlurManager,
    compositor: Option<WlCompositor>,
    blurs: HashMap<ObjectId, OrgKdeKwinBlur>,
    qh: QueueHandle<Registry>,
    _queue: wayland_client::EventQueue<Registry>,
}

enum State {
    Uninit,
    Unavailable,
    Ready(Bridge),
}

#[derive(Default)]
struct Registry {
    manager: Option<OrgKdeKwinBlurManager>,
    compositor: Option<WlCompositor>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Registry {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "org_kde_kwin_blur_manager" && state.manager.is_none() {
                state.manager = Some(registry.bind(name, version.min(1), qh, ()));
            } else if interface == "wl_compositor" && state.compositor.is_none() {
                state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
            }
        }
    }
}

impl Dispatch<OrgKdeKwinBlurManager, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &OrgKdeKwinBlurManager,
        _: <OrgKdeKwinBlurManager as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<OrgKdeKwinBlur, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &OrgKdeKwinBlur,
        _: <OrgKdeKwinBlur as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlCompositor, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &WlCompositor,
        _: <WlCompositor as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegion, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &WlRegion,
        _: <WlRegion as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

thread_local! {
    static BRIDGE: RefCell<State> = const { RefCell::new(State::Uninit) };
}

fn gtk_connection() -> Option<Connection> {
    use gdk4_wayland::prelude::*;
    let display = gtk::gdk::Display::default()?;
    let display = display.downcast::<gdk4_wayland::WaylandDisplay>().ok()?;
    let ptr = display.wl_display_raw()?;
    // SAFETY: o wl_display pertence ao GTK e permanece válido enquanto o display existir.
    let backend = unsafe { Backend::from_foreign_display(ptr.as_ptr().cast()) };
    Some(Connection::from_backend(backend))
}

fn connect() -> Option<Bridge> {
    let connection = gtk_connection()?;
    let mut queue = connection.new_event_queue::<Registry>();
    let qh = queue.handle();
    connection.display().get_registry(&qh, ());
    let mut registry = Registry::default();
    queue.roundtrip(&mut registry).ok()?;
    let manager = registry.manager.take()?;
    Some(Bridge {
        connection,
        manager,
        compositor: registry.compositor.take(),
        blurs: HashMap::new(),
        qh,
        _queue: queue,
    })
}

fn wl_surface_of(surface: &gtk::gdk::Surface) -> Option<WlSurface> {
    use gdk4_wayland::prelude::*;
    let surface = surface.downcast_ref::<gdk4_wayland::WaylandSurface>()?;
    surface.wl_surface()
}

fn with_bridge(f: impl FnOnce(&mut Bridge)) {
    BRIDGE.with(|slot| {
        let mut state = slot.borrow_mut();
        if matches!(*state, State::Uninit) {
            *state = match connect() {
                Some(bridge) => State::Ready(bridge),
                None => State::Unavailable,
            };
        }
        if let State::Ready(bridge) = &mut *state {
            f(bridge);
        }
    });
}

/// Calcula a região do widget `content` dentro da janela `window`.
fn widget_rect(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget> + IsA<gtk::Native>), content: &impl IsA<gtk::Widget>) -> Option<(i32, i32, i32, i32)> {
    let bounds = content.compute_bounds(window)?;
    let x = bounds.x().floor() as i32;
    let y = bounds.y().floor() as i32;
    let w = bounds.width().ceil() as i32;
    let h = bounds.height().ceil() as i32;
    if w > 0 && h > 0 {
        Some((x, y, w, h))
    } else {
        None
    }
}

/// Liga ou desliga o blur nativo do KWin na superfície de `window`,
/// limitado aos limites de `content` quando disponíveis.
pub fn sync_widget(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget> + IsA<gtk::Native>), content: &impl IsA<gtk::Widget>, enabled: bool) {
    let Some(surface) = window.surface() else {
        return;
    };
    let rect = if enabled {
        widget_rect(window, content)
    } else {
        None
    };
    sync_surface(&surface, enabled, rect);
}

/// Liga ou desliga o blur nativo do KWin em `surface`.
pub fn sync_surface(surface: &gtk::gdk::Surface, enabled: bool, rect: Option<(i32, i32, i32, i32)>) {
    let Some(wl_surface) = wl_surface_of(surface) else {
        return;
    };
    let id = wl_surface.id();
    with_bridge(|bridge| {
        if !enabled {
            if let Some(old) = bridge.blurs.remove(&id) {
                old.release();
            }
            bridge.manager.unset(&wl_surface);
            let _ = bridge.connection.flush();
            return;
        }
        if let Some(old) = bridge.blurs.remove(&id) {
            old.release();
        }
        let blur = bridge.manager.create(&wl_surface, &bridge.qh, ());
        if let (Some((x, y, w, h)), Some(compositor)) = (rect, &bridge.compositor) {
            let region = compositor.create_region(&bridge.qh, ());
            region.add(x, y, w, h);
            blur.set_region(Some(&region));
            blur.commit();
            region.destroy();
        } else {
            blur.set_region(None);
            blur.commit();
        }
        bridge.blurs.insert(id, blur);
        let _ = bridge.connection.flush();
    });
}

/// Remove o objeto de blur guardado quando a superfície é desmapeada.
pub fn clear_window(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget> + IsA<gtk::Native>)) {
    let Some(surface) = window.surface() else {
        return;
    };
    sync_surface(&surface, false, None);
}
