//! Informa ao KWin para onde a janela deve ser minimizada (o ícone da dock),
//! via `org_kde_plasma_window.set_minimized_geometry`.
//!
//! O pedido leva a `wl_surface` da dock, que pertence à conexão Wayland do
//! GTK. Por isso usamos essa mesma conexão (a do plasma-window-management da
//! lista de janelas é outra e não pode citar essa superfície).

use std::cell::RefCell;
use std::collections::HashMap;

use wayland_client::backend::Backend;
use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

use super::plasma::proto::{org_kde_plasma_window::OrgKdePlasmaWindow, org_kde_plasma_window_management::OrgKdePlasmaWindowManagement};

struct Bridge {
    connection: Connection,
    management: OrgKdePlasmaWindowManagement,
    windows: HashMap<String, OrgKdePlasmaWindow>,
    qh: QueueHandle<Registry>,
    _queue: wayland_client::EventQueue<Registry>,
}

#[derive(Default)]
struct Registry {
    management: Option<OrgKdePlasmaWindowManagement>,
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
            if interface == "org_kde_plasma_window_management" && state.management.is_none() {
                state.management = Some(registry.bind(name, version.min(19), qh, ()));
            }
        }
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &OrgKdePlasmaWindowManagement,
        _: <OrgKdePlasmaWindowManagement as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<OrgKdePlasmaWindow, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &OrgKdePlasmaWindow,
        _: <OrgKdePlasmaWindow as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

thread_local! {
    static BRIDGE: RefCell<Option<Bridge>> = const { RefCell::new(None) };
}

/// Conexão Wayland do GTK, sem assumir a posse do display.
fn gtk_connection() -> Option<Connection> {
    use gdk4_wayland::prelude::*;
    let display = gtk::gdk::Display::default()?;
    let display = display.downcast::<gdk4_wayland::WaylandDisplay>().ok()?;
    let ptr = display.wl_display_raw()?;
    // SAFETY: o wl_display é do GTK e continua vivo enquanto o display existir.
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
    let management = registry.management.take()?;
    if management.version() < 12 {
        return None;
    }
    Some(Bridge {
        connection,
        management,
        windows: HashMap::new(),
        qh,
        _queue: queue,
    })
}

fn wl_surface_of(surface: &gtk::gdk::Surface) -> Option<WlSurface> {
    use gdk4_wayland::prelude::*;
    let surface = surface.downcast_ref::<gdk4_wayland::WaylandSurface>()?;
    surface.wl_surface()
}

/// Define o alvo da minimização da janela `uuid` como o retângulo `rect`
/// (coordenadas relativas à superfície da dock).
pub fn set(uuid: &str, surface: &gtk::gdk::Surface, rect: (i32, i32, i32, i32)) {
    let Some(panel) = wl_surface_of(surface) else {
        return;
    };
    BRIDGE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = connect();
        }
        let Some(bridge) = slot.as_mut() else {
            return;
        };
        // A superfície do GTK precisa estar na mesma conexão.
        let panel = WlSurface::from_id(&bridge.connection, panel.id()).ok();
        let Some(panel) = panel else {
            return;
        };
        let window = bridge.windows.entry(uuid.to_string()).or_insert_with(|| {
            bridge
                .management
                .get_window_by_uuid(uuid.to_string(), &bridge.qh, ())
        });
        let (x, y, w, h) = rect;
        window.set_minimized_geometry(
            &panel,
            x.max(0) as u32,
            y.max(0) as u32,
            w.max(1) as u32,
            h.max(1) as u32,
        );
        if let Err(err) = bridge.connection.flush() {
            tracing::debug!(%err, "não enviei a geometria de minimização");
        }
    });
}
