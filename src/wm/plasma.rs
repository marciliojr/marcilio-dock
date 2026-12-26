//! Lista de janelas pelo `org_kde_plasma_window_management`.
//!
//! O XML ainda diz que só um cliente pode usar a interface. No KWin 6.8 o
//! `bind` não recusa o segundo cliente: cada um recebe os eventos e o
//! plasmashell continua com o dele. A conexão é própria, fora do `wl_display`
//! do GTK.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::model::ClientWindow;

#[allow(dead_code, non_upper_case_globals, unused_imports)]
pub mod proto {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/plasma-window-management.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("protocols/plasma-window-management.xml");
}

use proto::org_kde_plasma_window::OrgKdePlasmaWindow;
use proto::org_kde_plasma_window_management::OrgKdePlasmaWindowManagement;

const ACTIVE: u32 = 0x1;
const MINIMIZED: u32 = 0x2;
const SKIPTASKBAR: u32 = 0x1000;
const BIND_VERSION: u32 = 19;
const OWN_APP: &str = "dev.marcilio.Dock";

struct Control {
    tx: mpsc::Sender<Command>,
    wake: std::io::PipeWriter,
}

enum Command {
    Activate(String),
    Minimize(String),
    Close(String),
}

static CONTROL: Mutex<Option<Control>> = Mutex::new(None);

struct Tracked {
    proxy: OrgKdePlasmaWindow,
    title: String,
    app_id: String,
    icon: String,
    state: u32,
    ready: bool,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

struct State {
    management: Option<OrgKdePlasmaWindowManagement>,
    global_name: u32,
    windows: HashMap<String, Tracked>,
    order: Vec<String>,
    dirty: bool,
    stop: bool,
    last: Vec<ClientWindow>,
    last_ids: Vec<String>,
}

pub fn start(on_update: impl Fn(Vec<ClientWindow>) + 'static) {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let Ok((wake_read, wake_write)) = std::io::pipe() else {
        tracing::error!("não abri o pipe de comandos da lista de janelas");
        return;
    };
    {
        let mut slot = CONTROL.lock().unwrap_or_else(|err| err.into_inner());
        *slot = Some(Control {
            tx: cmd_tx,
            wake: wake_write,
        });
    }

    let (tx, rx) = futures_channel::mpsc::unbounded::<Vec<ClientWindow>>();
    glib::MainContext::default().spawn_local(async move {
        use futures_util::StreamExt;
        let mut rx = rx;
        while let Some(mut windows) = rx.next().await {
            while let Ok(newer) = rx.try_recv() {
                windows = newer;
            }
            on_update(windows);
        }
    });

    if std::thread::Builder::new()
        .name("plasma-windows".into())
        .spawn(move || run(tx, cmd_rx, wake_read))
        .is_err()
    {
        tracing::error!("não criei a thread da lista de janelas");
    }
}


/// O app_id das janelas da própria dock. O GApplication usa
/// dev.marcilio.Dock, mas o KWin informa marcilio-dock (nome do binário,
/// igual ao namespace do layer-shell), inclusive para a janela de configuração.
/// Os nomes antigos continuam ocultos se uma dock anterior ainda estiver aberta.
const OWN_APPS: [&str; 5] = [
    OWN_APP,
    "marcilio-dock",
    "marcilio dock",
    "dev.barra.FedoraDock",
    "barra-fedora",
];

pub(crate) fn is_own_window(app_id: &str) -> bool {
    OWN_APPS.iter().any(|own| app_id.eq_ignore_ascii_case(own))
}

pub(crate) fn listed(app_id: &str, state: u32, ready: bool) -> bool {
    ready && state & SKIPTASKBAR == 0 && !is_own_window(app_id) && app_id != "org.kde.plasmashell"
}

fn run(
    tx: futures_channel::mpsc::UnboundedSender<Vec<ClientWindow>>,
    rx: mpsc::Receiver<Command>,
    mut wake: std::io::PipeReader,
) {
    let conn = match Connection::connect_to_env() {
        Ok(conn) => conn,
        Err(err) => {
            tracing::warn!(%err, "sem Wayland: a lista de janelas fica vazia");
            return;
        }
    };
    set_nonblocking(wake.as_raw_fd());

    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let display = conn.display();
    let _registry = display.get_registry(&qh, ());
    let mut state = State {
        management: None,
        global_name: 0,
        windows: HashMap::new(),
        order: Vec::new(),
        dirty: false,
        stop: false,
        last: Vec::new(),
        last_ids: Vec::new(),
    };

    for _ in 0..3 {
        if let Err(err) = queue.roundtrip(&mut state) {
            tracing::error!(%err, "falha ao sincronizar plasma-window-management");
            return;
        }
    }
    if state.management.is_none() {
        tracing::warn!("o compositor não ofereceu plasma-window-management");
        return;
    }

    let wayland_fd = conn.backend().poll_fd().as_raw_fd();
    let mut publish_at = state
        .dirty
        .then(|| Instant::now() + Duration::from_millis(120));
    loop {
        if state.stop {
            break;
        }
        apply_commands(&mut state, &rx);
        if let Err(err) = queue.dispatch_pending(&mut state) {
            tracing::error!(%err, "eventos do plasma-window-management pararam");
            break;
        }
        if state.dirty {
            publish_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(120));
        }
        if publish_at.is_some_and(|at| Instant::now() >= at) {
            state.publish(&tx);
            publish_at = None;
        }
        if state.stop {
            break;
        }

        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        if let Err(err) = conn.flush() {
            tracing::error!(%err, "flush do wayland");
            break;
        }
        let mut fds = [
            libc::pollfd {
                fd: wayland_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let timeout = match publish_at {
            Some(at) => at
                .saturating_duration_since(Instant::now())
                .as_millis()
                .min(i32::MAX as u128) as i32,
            None => -1,
        };
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            tracing::error!(%err, "poll da lista de janelas");
            break;
        }
        if fds[1].revents & libc::POLLIN != 0 {
            drain_wake(&mut wake);
        }
        let wayland = fds[0].revents;
        if wayland & libc::POLLIN != 0 {
            if let Err(err) = guard.read() {
                tracing::error!(%err, "leitura do wayland");
                break;
            }
        } else if wayland & (libc::POLLHUP | libc::POLLERR) != 0 {
            tracing::warn!("conexão wayland da lista de janelas fechou");
            break;
        }
    }
}

pub fn activate(uuid: &str) {
    send(Command::Activate(uuid.to_string()));
}

pub fn close(uuid: &str) {
    send(Command::Close(uuid.to_string()));
}

pub fn minimize(uuid: &str) {
    send(Command::Minimize(uuid.to_string()));
}

/// Geometria absoluta da janela, quando o compositor já informou.
pub fn geometry(uuid: &str) -> Option<(i32, i32, u32, u32)> {
    let slot = GEOMETRY.lock().unwrap_or_else(|err| err.into_inner());
    slot.get(uuid).copied()
}

static GEOMETRY: std::sync::LazyLock<Mutex<HashMap<String, (i32, i32, u32, u32)>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn remember_geometry(uuid: &str, x: i32, y: i32, width: u32, height: u32) {
    if width < 2 || height < 2 {
        return;
    }
    let mut slot = GEOMETRY.lock().unwrap_or_else(|err| err.into_inner());
    slot.insert(uuid.to_string(), (x, y, width, height));
}

fn forget_geometry(uuid: &str) {
    let mut slot = GEOMETRY.lock().unwrap_or_else(|err| err.into_inner());
    slot.remove(uuid);
}

fn send(command: Command) {
    let mut slot = CONTROL.lock().unwrap_or_else(|err| err.into_inner());
    let Some(control) = slot.as_mut() else {
        tracing::warn!("lista de janelas ainda não está ligada");
        return;
    };
    if control.tx.send(command).is_err() {
        return;
    }
    let _ = control.wake.write_all(&[1]);
}

fn apply_commands(state: &mut State, rx: &mpsc::Receiver<Command>) {
    while let Ok(command) = rx.try_recv() {
        match command {
            Command::Activate(uuid) => activate_window(state, &uuid),
            Command::Minimize(uuid) => minimize_window(state, &uuid),
            Command::Close(uuid) => match state.windows.get(&uuid) {
                Some(win) => win.proxy.close(),
                None => tracing::warn!(%uuid, "janela para fechar não encontrada"),
            },
        }
    }
}

/// Traz a janela para frente e a desminimiza, sem nunca minimizá-la.
fn activate_window(state: &State, uuid: &str) {
    let Some(win) = state.windows.get(uuid) else {
        tracing::warn!(%uuid, "janela para ativar não encontrada");
        return;
    };
    win.proxy.set_state(ACTIVE | MINIMIZED, ACTIVE);
}

fn minimize_window(state: &State, uuid: &str) {
    let Some(win) = state.windows.get(uuid) else {
        tracing::warn!(%uuid, "janela para minimizar não encontrada");
        return;
    };
    win.proxy.set_state(ACTIVE | MINIMIZED, MINIMIZED);
}


fn drain_wake(wake: &mut std::io::PipeReader) {
    let mut buf = [0u8; 32];
    loop {
        match wake.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => continue,
        }
    }
}

fn set_nonblocking(fd: i32) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}

impl State {
    fn publish(&mut self, tx: &futures_channel::mpsc::UnboundedSender<Vec<ClientWindow>>) -> bool {
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        let snap = self.snapshot();
        if snap == self.last {
            return false;
        }
        let ids: Vec<String> = snap.iter().map(|win| win.id.clone()).collect();
        if ids != self.last_ids {
            let titles: Vec<&str> = snap.iter().map(|win| win.title.as_str()).collect();
            tracing::info!(count = snap.len(), ?titles, "janelas na dock");
            self.last_ids = ids;
        }
        self.last = snap.clone();
        if tx.unbounded_send(snap).is_err() {
            self.stop = true;
            return false;
        }
        true
    }

    fn snapshot(&self) -> Vec<ClientWindow> {
        self.order
            .iter()
            .filter_map(|id| {
                let win = self.windows.get(id)?;
                if !listed(&win.app_id, win.state, win.ready) {
                    return None;
                }
                let title = if win.title.is_empty() {
                    win.app_id.clone()
                } else {
                    win.title.clone()
                };
                let icon = if win.icon.is_empty() {
                    win.app_id.clone()
                } else {
                    win.icon.clone()
                };
                Some(ClientWindow {
                    id: id.clone(),
                    app_id: win.app_id.clone(),
                    title,
                    icon,
                    minimized: win.state & MINIMIZED != 0,
                    active: win.state & ACTIVE != 0,
                })
            })
            .collect()
    }

    fn insert_window(&mut self, uuid: String, proxy: OrgKdePlasmaWindow) {
        if self.windows.contains_key(&uuid) {
            return;
        }
        self.order.push(uuid.clone());
        self.windows.insert(
            uuid,
            Tracked {
                proxy,
                title: String::new(),
                app_id: String::new(),
                icon: String::new(),
                state: 0,
                ready: false,
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            },
        );
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "org_kde_plasma_window_management" && state.management.is_none() => {
                if version < 13 {
                    tracing::warn!(version, "plasma-window-management sem uuid");
                    return;
                }
                let bound = version.min(BIND_VERSION);
                let mgmt = registry.bind(name, bound, qh, ());
                state.global_name = name;
                state.management = Some(mgmt);
                tracing::info!(version = bound, "plasma-window-management ligado");
            }
            wl_registry::Event::GlobalRemove { name } if name == state.global_name && name != 0 => {
                state.management = None;
                state.windows.clear();
                state.order.clear();
                state.dirty = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &OrgKdePlasmaWindowManagement,
        event: proto::org_kde_plasma_window_management::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let uuid = match event {
            proto::org_kde_plasma_window_management::Event::WindowWithUuid { uuid, .. } => uuid,
            _ => return,
        };
        let Some(mgmt) = state.management.clone() else {
            return;
        };
        let window = mgmt.get_window_by_uuid(uuid.clone(), qh, uuid.clone());
        state.insert_window(uuid, window);
    }
}

impl Dispatch<OrgKdePlasmaWindow, String> for State {
    fn event(
        state: &mut Self,
        _proxy: &OrgKdePlasmaWindow,
        event: proto::org_kde_plasma_window::Event,
        uuid: &String,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let mut unmapped = false;
        {
            let Some(win) = state.windows.get_mut(uuid) else {
                return;
            };
            match event {
                proto::org_kde_plasma_window::Event::TitleChanged { title } => {
                    if win.title != title {
                        win.title = title;
                        if win.ready {
                            state.dirty = true;
                        }
                    }
                }
                proto::org_kde_plasma_window::Event::AppIdChanged { app_id } => {
                    if win.app_id != app_id {
                        win.app_id = app_id;
                        if win.ready {
                            state.dirty = true;
                        }
                    }
                }
                proto::org_kde_plasma_window::Event::StateChanged { flags } => {
                    if win.state != flags {
                        win.state = flags;
                        if win.ready {
                            state.dirty = true;
                        }
                    }
                }
                proto::org_kde_plasma_window::Event::ThemedIconNameChanged { name } => {
                    if win.icon != name {
                        win.icon = name;
                        if win.ready {
                            state.dirty = true;
                        }
                    }
                }
                proto::org_kde_plasma_window::Event::Geometry {
                    x,
                    y,
                    width,
                    height,
                } => {
                    win.x = x;
                    win.y = y;
                    win.width = width;
                    win.height = height;
                    remember_geometry(uuid, x, y, width, height);
                }
                proto::org_kde_plasma_window::Event::InitialState => {
                    win.ready = true;
                    state.dirty = true;
                }
                proto::org_kde_plasma_window::Event::Unmapped => unmapped = true,
                _ => {}
            }
        }
        if unmapped {
            forget_geometry(uuid);
            if let Some(win) = state.windows.remove(uuid) {
                win.proxy.destroy();
            }
            state.order.retain(|id| id != uuid);
            state.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::listed;

    #[test]
    fn hides_taskbar_skips_and_the_shell() {
        assert!(!listed("org.kde.dolphin", 0, false));
        assert!(listed("org.kde.dolphin", 0, true));
        assert!(!listed("org.kde.dolphin", 0x1000, true));
        assert!(!listed("org.kde.plasmashell", 0, true));
        assert!(!listed("dev.marcilio.Dock", 0, true));
    }

    #[test]
    fn hides_the_dock_and_its_settings_window() {
        // app_id que o KWin informa para a dock e para a janela de configuração
        assert!(!listed("marcilio-dock", 0, true));
        assert!(!listed("Marcilio-Dock", 0, true));
        assert!(!listed("marcilio dock", 0, true));
        assert!(!listed("dev.marcilio.dock", 0, true));
        assert!(!listed("barra-fedora", 0, true));
        // nomes parecidos de outros aplicativos continuam aparecendo
        assert!(listed("marcilio-dock-settings", 0, true));
        assert!(listed("org.kde.dolphin", 0, true));
    }
}
