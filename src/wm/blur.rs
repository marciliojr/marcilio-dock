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
    /// Registro pedido, esperando a lista de globais chegar pela leitura do GTK.
    Discovering(Discovery),
    Unavailable,
    Ready(Bridge),
}

struct Discovery {
    connection: Connection,
    queue: wayland_client::EventQueue<Registry>,
    registry: Registry,
    started: std::time::Instant,
    pending: Vec<PendingBlur>,
}

/// Pedido de blur feito antes de saber se o KWin oferece o protocolo.
struct PendingBlur {
    surface: WlSurface,
    enabled: bool,
    rect: Option<(i32, i32, i32, i32)>,
}

/// Quanto tempo esperar pelos globais antes de desistir do blur nativo.
const DISCOVERY_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);
const DISCOVERY_POLL: std::time::Duration = std::time::Duration::from_millis(30);

#[derive(Debug, PartialEq, Eq)]
enum DiscoveryStep {
    Wait,
    Ready,
    GiveUp,
}

/// Decide o próximo passo da descoberta sem bloquear.
fn discovery_step(found: bool, elapsed: std::time::Duration, limit: std::time::Duration) -> DiscoveryStep {
    if found {
        DiscoveryStep::Ready
    } else if elapsed >= limit {
        DiscoveryStep::GiveUp
    } else {
        DiscoveryStep::Wait
    }
}

/// Guarda só o último pedido de cada superfície.
fn remember_pending(pending: &mut Vec<PendingBlur>, request: PendingBlur) {
    pending.retain(|old| old.surface.id() != request.surface.id());
    pending.push(request);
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

/// Pede o registro sem esperar resposta.
///
/// A conexão é a do GTK. Um roundtrip aqui leria o socket do Wayland por
/// fora do GTK: os eventos que o compositor já mandou (inclusive os de
/// ponteiro) ficariam na fila do GTK sem ninguém despachar, porque o descritor
/// já teria sido lido. A dock aparecia e só voltava a responder quando outro
/// evento acordasse o GTK, o que no login, com o KWin ocupado, demorava.
/// Por isso só despachamos o que o próprio GTK já leu.
fn start_discovery() -> Option<Discovery> {
    let connection = gtk_connection()?;
    let queue = connection.new_event_queue::<Registry>();
    let qh = queue.handle();
    connection.display().get_registry(&qh, ());
    let _ = connection.flush();
    Some(Discovery {
        connection,
        queue,
        registry: Registry::default(),
        started: std::time::Instant::now(),
        pending: Vec::new(),
    })
}

fn schedule_poll() {
    glib::timeout_add_local(DISCOVERY_POLL, || {
        if poll_discovery() {
            glib::ControlFlow::Continue
        } else {
            glib::ControlFlow::Break
        }
    });
}

/// Avança a descoberta. Devolve true enquanto ainda vale consultar de novo.
fn poll_discovery() -> bool {
    BRIDGE.with(|slot| {
        let mut state = slot.borrow_mut();
        let State::Discovering(discovery) = &mut *state else {
            return false;
        };
        if let Err(err) = discovery.queue.dispatch_pending(&mut discovery.registry) {
            tracing::debug!(%err, "registro do blur nativo falhou");
            *state = State::Unavailable;
            return false;
        }
        let found = discovery.registry.manager.is_some();
        match discovery_step(found, discovery.started.elapsed(), DISCOVERY_LIMIT) {
            DiscoveryStep::Wait => true,
            DiscoveryStep::GiveUp => {
                tracing::debug!("o compositor não anunciou o blur nativo");
                *state = State::Unavailable;
                false
            }
            DiscoveryStep::Ready => {
                let State::Discovering(discovery) = std::mem::replace(&mut *state, State::Unavailable) else {
                    return false;
                };
                let Discovery {
                    connection,
                    queue,
                    mut registry,
                    pending,
                    ..
                } = discovery;
                let qh = queue.handle();
                let Some(manager) = registry.manager.take() else {
                    return false;
                };
                let mut bridge = Bridge {
                    connection,
                    manager,
                    compositor: registry.compositor.take(),
                    blurs: HashMap::new(),
                    qh,
                    _queue: queue,
                };
                for request in pending {
                    apply_blur(&mut bridge, &request.surface, request.enabled, request.rect);
                }
                *state = State::Ready(bridge);
                false
            }
        }
    })
}

fn wl_surface_of(surface: &gtk::gdk::Surface) -> Option<WlSurface> {
    use gdk4_wayland::prelude::*;
    let surface = surface.downcast_ref::<gdk4_wayland::WaylandSurface>()?;
    surface.wl_surface()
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
    BRIDGE.with(|slot| {
        let mut state = slot.borrow_mut();
        if matches!(*state, State::Uninit) {
            match start_discovery() {
                Some(discovery) => {
                    *state = State::Discovering(discovery);
                    schedule_poll();
                }
                None => *state = State::Unavailable,
            }
        }
        match &mut *state {
            State::Ready(bridge) => apply_blur(bridge, &wl_surface, enabled, rect),
            State::Discovering(discovery) => remember_pending(
                &mut discovery.pending,
                PendingBlur {
                    surface: wl_surface,
                    enabled,
                    rect,
                },
            ),
            State::Uninit | State::Unavailable => {}
        }
    });
}

fn apply_blur(
    bridge: &mut Bridge,
    wl_surface: &WlSurface,
    enabled: bool,
    rect: Option<(i32, i32, i32, i32)>,
) {
    let id = wl_surface.id();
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
}

/// Remove o objeto de blur guardado quando a superfície é desmapeada.
pub fn clear_window(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget> + IsA<gtk::Native>)) {
    let Some(surface) = window.surface() else {
        return;
    };
    sync_surface(&surface, false, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_waits_until_found_or_limit() {
        let limit = std::time::Duration::from_secs(10);
        assert_eq!(discovery_step(false, std::time::Duration::from_millis(0), limit), DiscoveryStep::Wait);
        assert_eq!(discovery_step(false, std::time::Duration::from_secs(9), limit), DiscoveryStep::Wait);
        assert_eq!(discovery_step(false, std::time::Duration::from_secs(10), limit), DiscoveryStep::GiveUp);
        assert_eq!(discovery_step(true, std::time::Duration::from_secs(30), limit), DiscoveryStep::Ready);
    }
}
