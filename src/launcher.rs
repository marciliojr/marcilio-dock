//! Botão de launcher: descobre os lançadores de aplicativos instalados e abre
//! o escolhido. "auto" abre o lançador que o Plasma usa na tecla Meta.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const AUTO: &str = "auto";
/// Lançador de aplicativos padrão do Fedora KDE Plasma.
pub const KICKOFF: &str = "kickoff";

/// Ícone padrão do botão: a logo do Fedora.
pub const DEFAULT_ICON: &str = "fedora-logo-icon";

const KICKOFF_PLUGIN: &str = "org.kde.plasma.kickoff";
const LAUNCHER_MENU: &str = "org.kde.plasma.launchermenu";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// D-Bus: destino, caminho, interface, método.
    Dbus(&'static str, &'static str, &'static str, &'static str),
    /// Comando: programa e argumentos.
    Command(&'static str, &'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct Launcher {
    pub id: &'static str,
    pub name: &'static str,
    /// Programa que precisa existir no PATH. Vazio = sempre disponível.
    binary: &'static str,
    pub action: Action,
    /// Usado se a ação principal falhar.
    fallback: Option<Action>,
}

/// Lançador do Plasma encontrado no painel ou instalado como plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlasmaLauncher {
    pub id: String,
    pub name: String,
    pub plugin: String,
    pub widgets: Vec<u32>,
}

const KNOWN: &[Launcher] = &[
    Launcher {
        id: "krunner",
        name: "KRunner",
        binary: "krunner",
        action: Action::Dbus(
            "org.kde.krunner",
            "/App",
            "org.kde.krunner.App",
            "toggleDisplay",
        ),
        fallback: Some(Action::Dbus(
            "org.kde.krunner",
            "/App",
            "org.kde.krunner.App",
            "display",
        )),
    },
    Launcher {
        id: "rofi",
        name: "Rofi",
        binary: "rofi",
        action: Action::Command("rofi", &["-show", "drun"]),
        fallback: None,
    },
    Launcher {
        id: "wofi",
        name: "Wofi",
        binary: "wofi",
        action: Action::Command("wofi", &["--show", "drun"]),
        fallback: None,
    },
    Launcher {
        id: "fuzzel",
        name: "Fuzzel",
        binary: "fuzzel",
        action: Action::Command("fuzzel", &[]),
        fallback: None,
    },
    Launcher {
        id: "ulauncher",
        name: "Ulauncher",
        binary: "ulauncher",
        action: Action::Command("ulauncher-toggle", &[]),
        fallback: Some(Action::Command("ulauncher", &[])),
    },
    Launcher {
        id: "albert",
        name: "Albert",
        binary: "albert",
        action: Action::Command("albert", &["toggle"]),
        fallback: Some(Action::Command("albert", &[])),
    },
    Launcher {
        id: "vicinae",
        name: "Vicinae",
        binary: "vicinae",
        action: Action::Command("vicinae", &["toggle"]),
        fallback: None,
    },
    Launcher {
        id: "walker",
        name: "Walker",
        binary: "walker",
        action: Action::Command("walker", &[]),
        fallback: None,
    },
    Launcher {
        id: "nwg-drawer",
        name: "nwg-drawer",
        binary: "nwg-drawer",
        action: Action::Command("nwg-drawer", &[]),
        fallback: None,
    },
    Launcher {
        id: "xfce4-appfinder",
        name: "Localizador de aplicativos (Xfce)",
        binary: "xfce4-appfinder",
        action: Action::Command("xfce4-appfinder", &[]),
        fallback: None,
    },
    Launcher {
        id: "win8-start",
        name: "Gaveta Fedora",
        binary: "win8-start",
        action: Action::Command("win8-start", &[]),
        fallback: None,
    },
];

const PLASMA_MENU: Action = Action::Dbus(
    "org.kde.plasmashell",
    "/PlasmaShell",
    "org.kde.PlasmaShell",
    "activateLauncherMenu",
);

fn search_dirs() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    if let Some(home) = std::env::var_os("HOME") {
        let local = Path::new(&home).join(".local/bin");
        if !dirs.iter().any(|dir| dir == &local) {
            dirs.push(local);
        }
    }
    dirs
}

fn in_path(binary: &str) -> bool {
    if binary.is_empty() {
        return true;
    }
    resolve_binary(binary).is_some()
}

/// Resolve um programa pelo PATH, incluindo sempre `~/.local/bin`.
fn resolve_binary(binary: &str) -> Option<PathBuf> {
    if binary.is_empty() {
        return None;
    }
    let as_path = Path::new(binary);
    if as_path.is_absolute() || binary.contains('/') {
        return as_path.is_file().then(|| as_path.to_path_buf());
    }
    search_dirs()
        .into_iter()
        .map(|dir| dir.join(binary))
        .find(|path| path.is_file())
}

/// Mesma lógica de `resolve_binary`, mas com diretórios e existência injetáveis.
#[cfg(test)]
fn resolve_binary_with(
    binary: &str,
    dirs: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if binary.is_empty() {
        return None;
    }
    let as_path = Path::new(binary);
    if as_path.is_absolute() || binary.contains('/') {
        return exists(as_path).then(|| as_path.to_path_buf());
    }
    dirs.iter()
        .map(|dir| dir.join(binary))
        .find(|path| exists(path))
}

/// Lançadores de comando instalados, como o KRunner.
pub fn installed() -> Vec<&'static Launcher> {
    installed_with(in_path)
}

pub fn installed_with(exists: impl Fn(&str) -> bool) -> Vec<&'static Launcher> {
    KNOWN
        .iter()
        .filter(|launcher| exists(launcher.binary))
        .collect()
}

/// Opções da caixa de seleção: (id, nome), cada uma com o nome real.
pub fn choices(selected: &str) -> Vec<(String, String)> {
    choices_with(selected, &plasma_launchers(), kickoff_installed(), &installed())
}

pub fn choices_with(
    selected: &str,
    plasma: &[PlasmaLauncher],
    kickoff: bool,
    found: &[&Launcher],
) -> Vec<(String, String)> {
    let mut list = Vec::new();
    for launcher in plasma {
        push_choice(&mut list, &launcher.id, &launcher.name);
    }
    if kickoff {
        push_choice(&mut list, KICKOFF, "Kickoff");
    }
    for launcher in found {
        push_choice(&mut list, launcher.id, launcher.name);
    }
    let selected = selected.trim();
    let resolved = resolve_selected(selected, plasma);
    if !resolved.is_empty() && !list.iter().any(|(id, _)| id == &resolved) {
        // Salvo mas não encontrado agora: continua listado para não trocar sozinho.
        list.push((resolved.clone(), format!("{resolved} (não encontrado)")));
    }
    list
}

fn push_choice(list: &mut Vec<(String, String)>, id: &str, name: &str) {
    if !list.iter().any(|(existing, _)| existing == id) {
        list.push((id.to_string(), name.to_string()));
    }
}

/// Id mostrado na caixa. "auto" vira o lançador que o Plasma abre agora.
pub fn selection_id(selected: &str) -> String {
    resolve_selected(selected, &plasma_launchers())
}

fn resolve_selected(selected: &str, plasma: &[PlasmaLauncher]) -> String {
    let selected = selected.trim();
    if selected.is_empty() || selected == AUTO {
        return plasma
            .first()
            .map(|launcher| launcher.id.clone())
            .unwrap_or_else(|| {
                if kickoff_installed() {
                    KICKOFF.to_string()
                } else {
                    "krunner".to_string()
                }
            });
    }
    if selected == KICKOFF_PLUGIN {
        return KICKOFF.to_string();
    }
    selected.to_string()
}

/// Nome mostrado na dica do botão.
/// Se `command` não estiver vazio, ele tem prioridade sobre `selected`.
pub fn label_for(selected: &str, command: &str) -> String {
    let command = command.trim();
    if !command.is_empty() {
        let parts = crate::exec::parse_exec(command);
        let bin = parts.first().map(String::as_str).unwrap_or(command);
        if let Some(launcher) = KNOWN.iter().find(|launcher| launcher.id == bin || launcher.binary == bin) {
            return launcher.name.to_string();
        }
        return format!("Comando: {command}");
    }
    let id = selection_id(selected);
    if id == KICKOFF {
        return "Kickoff".to_string();
    }
    if let Some(launcher) = plasma_launchers().iter().find(|launcher| launcher.id == id) {
        return launcher.name.clone();
    }
    KNOWN
        .iter()
        .find(|launcher| launcher.id == id)
        .map(|launcher| launcher.name.to_string())
        .unwrap_or(id)
}

/// Monitor, botão e borda da dock que pediu o lançador.
#[derive(Debug, Clone, Copy)]
pub struct OpenPlace {
    pub screen_x: i32,
    pub screen_y: i32,
    pub screen_w: i32,
    pub screen_h: i32,
    pub screen_count: i32,
    pub position: crate::config::DockPosition,
    /// Centro do botão do lançador, em coordenadas da tela.
    pub anchor_x: i32,
    pub anchor_y: i32,
    /// Borda da dock voltada para a tela: topo, direita ou esquerda.
    pub bar_edge: i32,
}

/// Folga entre o Kickoff e a dock, a mesma do título.
const POPUP_GAP: i32 = 3;
const HOST_LENGTH: i32 = 16;
const KWIN_SCRIPT: &str = "marcilio-dock-kickoff";

const HOST_SHORTCUT: &str = "Meta+Ctrl+Alt+Shift+F12";

/// Tira o painel oculto que a dock usa só para abrir o Kickoff.
pub fn release_kickoff_host() {
    unload_kickoff_script();
    if let Err(err) = evaluate_script(
        r#"
var ps = panels();
for (var i = 0; i < ps.length; i++) {
  if (ps[i].readConfig("barraFedoraHost", "") == "kickoff") ps[i].remove();
}
print("released");
"#,
    ) {
        tracing::warn!(%err, "não removi o painel temporário do Kickoff");
    }
}

/// Abre o lançador escolhido. Um lançador salvo que sumiu volta ao do Plasma.
/// Se `command` não estiver vazio, executa esse comando em vez de `selected`.
pub fn open(selected: &str, command: &str, place: OpenPlace) {
    let selected = selected.trim().to_string();
    let command = command.trim().to_string();
    std::thread::spawn(move || {
        if !command.is_empty() {
            release_kickoff_host();
            if let Err(err) = spawn_user_command(&command) {
                tracing::warn!(%err, command, "não abri o comando do lançador");
            }
            return;
        }
        let id = selection_id(&selected);
        if id != KICKOFF {
            release_kickoff_host();
        }
        if id == KICKOFF || plasma_launchers().iter().any(|launcher| launcher.id == id) {
            if open_plasma(&id, place).is_err() {
                tracing::warn!(launcher = id, "não abri o lançador do Plasma");
                open_system_default(place);
            }
            return;
        }
        let chosen = KNOWN
            .iter()
            .find(|launcher| launcher.id == id && in_path(launcher.binary));
        match chosen {
            Some(launcher) => {
                if run(launcher.action).is_err() {
                    if let Some(fallback) = launcher.fallback {
                        if let Err(err) = run(fallback) {
                            tracing::warn!(%err, launcher = launcher.id, "não abri o lançador");
                        }
                    }
                }
            }
            None => open_system_default(place),
        }
    });
}

fn open_plasma(id: &str, place: OpenPlace) -> Result<(), String> {
    let launchers = plasma_launchers();
    if id == KICKOFF {
        if let Some(launcher) = launchers.iter().find(|launcher| launcher.id == KICKOFF) {
            for widget in &launcher.widgets {
                if activate_widget(*widget).is_ok() {
                    return Ok(());
                }
            }
        }
        return open_hosted_kickoff(place);
    }
    let current = launchers.first();
    if current.is_some_and(|launcher| launcher.id == id) {
        return run(PLASMA_MENU);
    }
    if let Some(launcher) = launchers.iter().find(|launcher| launcher.id == id) {
        for widget in &launcher.widgets {
            if activate_widget(*widget).is_ok() {
                return Ok(());
            }
        }
    }
    let plugin = launchers
        .iter()
        .find(|launcher| launcher.id == id)
        .map(|launcher| launcher.plugin.clone())
        .unwrap_or_else(|| id.to_string());
    spawn_command("plasmawindowed", &[&plugin])
}

/// Abre o Kickoff como o popup do Plasma, acima da dock e centrado no botão.
fn open_hosted_kickoff(place: OpenPlace) -> Result<(), String> {
    let reply = evaluate_script(&host_script(place))?;
    let id = widget_id_from_reply(&reply).ok_or_else(|| format!("Kickoff sem widget: {reply}"))?;
    if !shortcut_ready(id)? {
        wait_for_widget_shortcut(id)?;
    }
    if let Err(err) = arm_kickoff_placement(place) {
        tracing::warn!(%err, "não preparei a posição do Kickoff");
    }
    activate_widget(id)
}

fn host_script(place: OpenPlace) -> String {
    let (location, alignment) = match place.position {
        crate::config::DockPosition::Bottom => ("bottom", "left"),
        crate::config::DockPosition::Left => ("left", "top"),
        crate::config::DockPosition::Right => ("right", "top"),
    };
    let count = place.screen_count.max(1);
    let x = place.screen_x;
    let y = place.screen_y;
    let offset = host_offset(place);
    format!(
        r#"
var screen = 0;
for (var i = 0; i < {count}; i++) {{
  var g = screenGeometry(i);
  if (g && g.x == {x} && g.y == {y}) screen = i;
}}
var host = null;
var ps = panels();
for (var i = 0; i < ps.length; i++) {{
  if (ps[i].readConfig("barraFedoraHost", "") == "kickoff") host = ps[i];
}}
if (!host) {{
  host = new Panel;
  host.writeConfig("barraFedoraHost", "kickoff");
}}
host.screen = screen;
host.location = "{location}";
host.height = 12;
host.hiding = "autohide";
host.lengthMode = "custom";
host.minimumLength = {HOST_LENGTH};
host.maximumLength = {HOST_LENGTH};
host.length = {HOST_LENGTH};
host.alignment = "{alignment}";
host.offset = {offset};
host.floating = false;
host.opacity = "translucent";
var widget = null;
var ws = host.widgets();
for (var j = 0; j < ws.length; j++) {{
  if (ws[j].type == "org.kde.plasma.kickoff") widget = ws[j];
}}
if (!widget) widget = host.addWidget("org.kde.plasma.kickoff");
if (!widget) print("add-failed");
else {{
  widget.writeConfig("barraFedoraHost", "kickoff");
  widget.globalShortcut = "{HOST_SHORTCUT}";
  print(widget.id);
}}
"#
    )
}

/// Desloca o painel auxiliar até ficar sob o botão, dentro da dock.
fn host_offset(place: OpenPlace) -> i32 {
    let (origin, span, anchor) = match place.position {
        crate::config::DockPosition::Bottom => (place.screen_x, place.screen_w, place.anchor_x),
        crate::config::DockPosition::Left | crate::config::DockPosition::Right => {
            (place.screen_y, place.screen_h, place.anchor_y)
        }
    };
    let max = (span - HOST_LENGTH).max(0);
    (anchor - origin - HOST_LENGTH / 2).clamp(0, max)
}

/// Posição do popup: centrado no botão e do lado de dentro da dock.
#[cfg(test)]
fn popup_origin(
    position: crate::config::DockPosition,
    anchor: (i32, i32),
    bar_edge: i32,
    popup: (i32, i32),
    screen: (i32, i32, i32, i32),
) -> (i32, i32) {
    let (pw, ph) = (popup.0.max(1), popup.1.max(1));
    let (sx, sy, sw, sh) = screen;
    let margin = 4;
    let clamp = |value: i32, start: i32, span: i32, size: i32| {
        let min = start + margin;
        let max = (start + span - size - margin).max(min);
        value.clamp(min, max)
    };
    match position {
        crate::config::DockPosition::Bottom => (
            clamp(anchor.0 - pw / 2, sx, sw, pw),
            clamp(bar_edge - POPUP_GAP - ph, sy, sh, ph),
        ),
        crate::config::DockPosition::Left => (
            clamp(bar_edge + POPUP_GAP, sx, sw, pw),
            clamp(anchor.1 - ph / 2, sy, sh, ph),
        ),
        crate::config::DockPosition::Right => (
            clamp(bar_edge - POPUP_GAP - pw, sx, sw, pw),
            clamp(anchor.1 - ph / 2, sy, sh, ph),
        ),
    }
}

fn arm_kickoff_placement(place: OpenPlace) -> Result<(), String> {
    let path = kickoff_script_path();
    std::fs::write(&path, kickoff_place_script(place)).map_err(|err| err.to_string())?;
    unload_kickoff_script();
    let id = kwin_load_script(&path)?;
    kwin_run_script(id)
}

fn kickoff_script_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("marcilio-dock-kickoff.js")
}

fn kickoff_place_script(place: OpenPlace) -> String {
    let edge = match place.position {
        crate::config::DockPosition::Bottom => "bottom",
        crate::config::DockPosition::Left => "left",
        crate::config::DockPosition::Right => "right",
    };
    format!(
        r#"
var screen = {{ x: {sx}, y: {sy}, w: {sw}, h: {sh} }};
var anchorX = {ax};
var anchorY = {ay};
var barEdge = {bar};
var gap = {gap};
var edge = "{edge}";
var watched = {{}};

function clamp(value, start, span, size) {{
  var min = start + 4;
  var max = start + span - size - 4;
  if (max < min) max = min;
  if (value < min) return min;
  if (value > max) return max;
  return value;
}}

function ours(w) {{
  if (!w) return false;
  var cls = "" + (w.resourceClass || "");
  if (cls.indexOf("plasmashell") < 0) return false;
  if (w.width < 420 || w.height < 320) return false;
  var cx = w.x + w.width / 2;
  var cy = w.y + w.height / 2;
  if (cx < screen.x || cx > screen.x + screen.w) return false;
  if (cy < screen.y || cy > screen.y + screen.h) return false;
  if (watched[w.internalId]) return true;
  if (edge == "bottom") return w.y + w.height > screen.y + screen.h - 160;
  if (edge == "left") return w.x < screen.x + 160;
  return w.x + w.width > screen.x + screen.w - 160;
}}

function place(w) {{
  if (!ours(w)) return;
  var x;
  var y;
  if (edge == "bottom") {{
    x = clamp(Math.round(anchorX - w.width / 2), screen.x, screen.w, w.width);
    y = clamp(Math.round(barEdge - gap - w.height), screen.y, screen.h, w.height);
  }} else if (edge == "left") {{
    x = clamp(Math.round(barEdge + gap), screen.x, screen.w, w.width);
    y = clamp(Math.round(anchorY - w.height / 2), screen.y, screen.h, w.height);
  }} else {{
    x = clamp(Math.round(barEdge - gap - w.width), screen.x, screen.w, w.width);
    y = clamp(Math.round(anchorY - w.height / 2), screen.y, screen.h, w.height);
  }}
  if (Math.abs(w.x - x) < 2 && Math.abs(w.y - y) < 2) {{
    watched[w.internalId] = true;
    return;
  }}
  w.frameGeometry = {{ x: x, y: y, width: w.width, height: w.height }};
  watched[w.internalId] = true;
}}

function watch(w) {{
  if (!ours(w) || watched[w.internalId]) {{
    place(w);
    return;
  }}
  place(w);
  w.frameGeometryChanged.connect(function () {{ place(w); }});
}}

workspace.windowAdded.connect(watch);
var list = workspace.windowList();
for (var i = 0; i < list.length; i++) watch(list[i]);
"#,
        sx = place.screen_x,
        sy = place.screen_y,
        sw = place.screen_w.max(1),
        sh = place.screen_h.max(1),
        ax = place.anchor_x,
        ay = place.anchor_y,
        bar = place.bar_edge,
        gap = POPUP_GAP,
        edge = edge,
    )
}

fn unload_kickoff_script() {
    let _ = zbus::block_on(async {
        let connection = zbus::Connection::session().await?;
        connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "unloadScript",
                &(KWIN_SCRIPT),
            )
            .await?;
        Ok::<(), zbus::Error>(())
    });
}

fn kwin_load_script(path: &Path) -> Result<i32, String> {
    let path = path.to_string_lossy().into_owned();
    zbus::block_on(async {
        let connection = zbus::Connection::session()
            .await
            .map_err(|err| err.to_string())?;
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(path.as_str(), KWIN_SCRIPT),
            )
            .await
            .map_err(|err| err.to_string())?;
        reply.body().deserialize::<i32>().map_err(|err| err.to_string())
    })
}

fn kwin_run_script(id: i32) -> Result<(), String> {
    let path = format!("/Scripting/Script{id}");
    zbus::block_on(async {
        let connection = zbus::Connection::session()
            .await
            .map_err(|err| err.to_string())?;
        connection
            .call_method(
                Some("org.kde.KWin"),
                path.as_str(),
                Some("org.kde.kwin.Script"),
                "run",
                &(),
            )
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    })
}

fn shortcut_ready(id: u32) -> Result<bool, String> {
    let name = format!("activate widget {id}");
    Ok(shortcut_names()?.iter().any(|shortcut| shortcut == &name))
}

fn widget_id_from_reply(reply: &str) -> Option<u32> {
    reply
        .split(|c: char| !c.is_ascii_digit())
        .find(|part| !part.is_empty())
        .and_then(|part| part.parse().ok())
}

fn wait_for_widget_shortcut(id: u32) -> Result<(), String> {
    let name = format!("activate widget {id}");
    for _ in 0..40 {
        if shortcut_names()?.iter().any(|shortcut| shortcut == &name) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err(format!("o atalho do Kickoff {id} não registrou"))
}

fn shortcut_names() -> Result<Vec<String>, String> {
    zbus::block_on(async {
        let connection = zbus::Connection::session()
            .await
            .map_err(|err| err.to_string())?;
        let reply = connection
            .call_method(
                Some("org.kde.kglobalaccel"),
                "/component/plasmashell",
                Some("org.kde.kglobalaccel.Component"),
                "shortcutNames",
                &(),
            )
            .await
            .map_err(|err| err.to_string())?;
        reply
            .body()
            .deserialize::<Vec<String>>()
            .map_err(|err| err.to_string())
    })
}

fn evaluate_script(script: &str) -> Result<String, String> {
    zbus::block_on(async {
        let connection = zbus::Connection::session()
            .await
            .map_err(|err| err.to_string())?;
        let reply = connection
            .call_method(
                Some("org.kde.plasmashell"),
                "/PlasmaShell",
                Some("org.kde.PlasmaShell"),
                "evaluateScript",
                &(script),
            )
            .await
            .map_err(|err| err.to_string())?;
        reply
            .body()
            .deserialize::<String>()
            .map_err(|err| err.to_string())
    })
}

fn activate_widget(id: u32) -> Result<(), String> {
    let shortcut = format!("activate widget {id}");
    zbus::block_on(async {
        let connection = zbus::Connection::session()
            .await
            .map_err(|err| err.to_string())?;
        connection
            .call_method(
                Some("org.kde.kglobalaccel"),
                "/component/plasmashell",
                Some("org.kde.kglobalaccel.Component"),
                "invokeShortcut",
                &(shortcut.as_str()),
            )
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    })
}

fn open_system_default(place: OpenPlace) {
    if let Err(err) = run(PLASMA_MENU) {
        tracing::warn!(%err, "o lançador do Plasma não respondeu; tentando o Kickoff");
        if kickoff_installed() && open_hosted_kickoff(place).is_ok() {
            return;
        }
        tracing::warn!("o Kickoff não abriu; tentando o KRunner");
        if let Some(krunner) = KNOWN.iter().find(|l| l.id == "krunner") {
            if in_path("krunner") {
                if run(krunner.action).is_err() {
                    let _ = spawn_command("krunner", &[]);
                }
                return;
            }
        }
        if let Some(other) = installed().first() {
            let _ = run(other.action);
        }
    }
}

fn run(action: Action) -> Result<(), String> {
    match action {
        Action::Dbus(dest, path, iface, method) => call_dbus(dest, path, iface, method),
        Action::Command(bin, args) => spawn_command(bin, args),
    }
}

fn call_dbus(
    dest: &'static str,
    path: &'static str,
    iface: &'static str,
    method: &'static str,
) -> Result<(), String> {
    zbus::block_on(async {
        let connection = zbus::Connection::session()
            .await
            .map_err(|err| err.to_string())?;
        connection
            .call_method(Some(dest), path, Some(iface), method, &())
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    })
}

fn spawn_user_command(command: &str) -> Result<(), String> {
    let parts = crate::exec::parse_exec(command);
    let Some((bin, rest)) = parts.split_first() else {
        return Err("comando vazio".into());
    };
    let args: Vec<&str> = rest.iter().map(String::as_str).collect();
    spawn_command(bin, &args)
}

fn spawn_command(bin: &str, args: &[&str]) -> Result<(), String> {
    let program = resolve_binary(bin).unwrap_or_else(|| PathBuf::from(bin));
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

fn kickoff_installed() -> bool {
    plasma_plugin_installed(KICKOFF_PLUGIN)
}

fn plasma_plugin_installed(plugin: &str) -> bool {
    if plasmoid_metadata(plugin).is_some() {
        return true;
    }
    plugin_library_paths(plugin).iter().any(|path| path.is_file())
}

fn plugin_library_paths(plugin: &str) -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from(format!("/usr/lib64/qt6/plugins/plasma/applets/{plugin}.so")),
        PathBuf::from(format!("/usr/lib/qt6/plugins/plasma/applets/{plugin}.so")),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        paths.push(
            Path::new(&home).join(format!(".local/lib/qt6/plugins/plasma/applets/{plugin}.so")),
        );
    }
    paths
}

/// Lançadores de menu que estão nos painéis do Plasma, na ordem do arquivo.
pub fn plasma_launchers() -> Vec<PlasmaLauncher> {
    let Some(text) = read_appletsrc() else {
        return Vec::new();
    };
    plasma_launchers_from(&text, |plugin| plasmoid_info(plugin))
}

fn plasma_launchers_from(
    appletsrc: &str,
    info: impl Fn(&str) -> Option<(String, bool)>,
) -> Vec<PlasmaLauncher> {
    let hosted = host_containments(appletsrc);
    let mut found: Vec<PlasmaLauncher> = Vec::new();
    let mut widget = None;
    let mut containment = None;
    for line in appletsrc.lines() {
        let line = line.trim();
        if let Some(id) = containment_id(line) {
            containment = Some(id);
        }
        if let Some(id) = applet_widget_id(line) {
            widget = Some(id);
            continue;
        }
        let Some(plugin) = line.strip_prefix("plugin=") else {
            continue;
        };
        let Some(widget_id) = widget.take() else {
            continue;
        };
        if containment.is_some_and(|id| hosted.contains(&id)) {
            continue;
        }
        let Some((name, menu)) = info(plugin) else {
            continue;
        };
        if !menu {
            continue;
        }
        let id = launcher_id(plugin);
        if let Some(existing) = found.iter_mut().find(|launcher| launcher.id == id) {
            existing.widgets.push(widget_id);
        } else {
            found.push(PlasmaLauncher {
                id,
                name,
                plugin: plugin.to_string(),
                widgets: vec![widget_id],
            });
        }
    }
    found
}

/// Painéis que a dock criou só para hospedar o Kickoff.
fn host_containments(appletsrc: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut containment = None;
    for line in appletsrc.lines() {
        let line = line.trim();
        if let Some(id) = containment_id(line) {
            containment = Some(id);
        }
        if line == "barraFedoraHost=kickoff" {
            if let Some(id) = containment {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    ids
}

fn containment_id(line: &str) -> Option<u32> {
    let rest = line.strip_prefix("[Containments][")?;
    let id = rest.split(']').next()?;
    if id.is_empty() || id.contains('[') {
        return None;
    }
    id.parse().ok()
}

fn applet_widget_id(line: &str) -> Option<u32> {
    let rest = line.strip_prefix("[Containments][")?;
    let (_, rest) = rest.split_once("][Applets][")?;
    let id = rest.strip_suffix(']')?;
    if id.contains(']') {
        return None;
    }
    id.parse().ok()
}

fn launcher_id(plugin: &str) -> String {
    if plugin == KICKOFF_PLUGIN {
        KICKOFF.to_string()
    } else {
        plugin.to_string()
    }
}

fn plasmoid_info(plugin: &str) -> Option<(String, bool)> {
    if let Some(text) = plasmoid_metadata(plugin) {
        let name = applet_name(&text).unwrap_or_else(|| plugin.to_string());
        let menu = text.contains(LAUNCHER_MENU) || known_plasma_menu(plugin);
        return Some((display_name(plugin, &name), menu));
    }
    if known_plasma_menu(plugin) && plasma_plugin_installed(plugin) {
        return Some((display_name(plugin, plugin), true));
    }
    None
}

fn display_name(plugin: &str, name: &str) -> String {
    match plugin {
        KICKOFF_PLUGIN => "Kickoff".to_string(),
        "org.kde.plasma.kicker" => "Kicker".to_string(),
        "org.kde.plasma.kickerdash" => "Application Dashboard".to_string(),
        _ => name.to_string(),
    }
}

fn known_plasma_menu(plugin: &str) -> bool {
    matches!(
        plugin,
        KICKOFF_PLUGIN | "org.kde.plasma.kicker" | "org.kde.plasma.kickerdash"
    )
}

fn plasmoid_metadata(plugin: &str) -> Option<String> {
    for dir in data_dirs() {
        let json = dir.join("plasma/plasmoids").join(plugin).join("metadata.json");
        if let Ok(text) = std::fs::read_to_string(&json) {
            return Some(text);
        }
        let desktop = dir
            .join("plasma/plasmoids")
            .join(plugin)
            .join("metadata.desktop");
        if let Ok(text) = std::fs::read_to_string(&desktop) {
            return Some(text);
        }
    }
    None
}

/// Nome do applet. Em metadata.json o primeiro "Name" costuma ser o do autor.
fn applet_name(text: &str) -> Option<String> {
    if let Some(name) = kplugin_name(text) {
        return Some(name);
    }
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("Name=") {
            let name = name.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn kplugin_name(text: &str) -> Option<String> {
    let start = text.find("\"KPlugin\"")?;
    let brace = text[start..].find('{')? + start;
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut i = brace;
    let mut in_string = false;
    let mut escape = false;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if in_string {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                if depth == 1 && text[i..].starts_with("\"Name\"") {
                    return json_string_at(text, i + 6);
                }
                in_string = true;
            }
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn json_string_at(text: &str, from: usize) -> Option<String> {
    let after = text[from..].trim_start().strip_prefix(':')?.trim_start();
    let after = after.strip_prefix('"')?;
    let end = after.find('"')?;
    Some(after[..end].to_string())
}

fn read_appletsrc() -> Option<String> {
    let path = config_home().join("plasma-org.kde.plasma.desktop-appletsrc");
    std::fs::read_to_string(path).ok()
}

fn config_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(dir);
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
}

fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(dir));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share"));
    }
    let extra = std::env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(std::env::split_paths(&extra));
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tahoe() -> PlasmaLauncher {
        PlasmaLauncher {
            id: "TahoeLauncher".into(),
            name: "Tahoe Launcher".into(),
            plugin: "TahoeLauncher".into(),
            widgets: vec![538],
        }
    }

    #[test]
    fn lists_real_names_including_kickoff_and_krunner() {
        let found = installed_with(|bin| bin == "krunner" || bin == "rofi");
        let list = choices_with("auto", &[tahoe()], true, &found);
        let names: Vec<&str> = list.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, vec!["Tahoe Launcher", "Kickoff", "KRunner", "Rofi"]);
        assert!(!names.iter().any(|name| name.contains("Padrão")));
    }

    #[test]
    fn keeps_a_saved_launcher_that_is_missing() {
        let found = installed_with(|bin| bin == "krunner");
        let list = choices_with("wofi", &[], true, &found);
        assert_eq!(list.last().unwrap().0, "wofi");
        assert!(list.last().unwrap().1.contains("não encontrado"));
    }

    #[test]
    fn reads_panel_launchers_and_skips_menus_that_are_not_launchers() {
        let appletsrc = "\
[Containments][536][Applets][537]\n\
plugin=com.github.chrtall.kppleMenu\n\
\n\
[Containments][536][Applets][538]\n\
plugin=TahoeLauncher\n\
\n\
[Containments][561][Applets][563]\n\
plugin=TahoeLauncher\n";
        let found = plasma_launchers_from(appletsrc, |plugin| match plugin {
            "TahoeLauncher" => Some(("Tahoe Launcher".into(), true)),
            "com.github.chrtall.kppleMenu" => Some(("Kpple Menu".into(), false)),
            _ => None,
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Tahoe Launcher");
        assert_eq!(found[0].widgets, vec![538, 563]);
    }

    #[test]
    fn applet_name_comes_from_kplugin_not_the_author() {
        let metadata = r#"{
            "KPlugin": {
                "Authors": [{ "Name": "EliverLara" }],
                "Id": "TahoeLauncher",
                "Name": "Tahoe Launcher"
            }
        }"#;
        assert_eq!(applet_name(metadata).as_deref(), Some("Tahoe Launcher"));
    }

    #[test]
    fn resolves_actions_for_known_launchers() {
        let krunner = KNOWN.iter().find(|l| l.id == "krunner").unwrap();
        assert_eq!(
            krunner.action,
            Action::Dbus("org.kde.krunner", "/App", "org.kde.krunner.App", "toggleDisplay")
        );
        let rofi = KNOWN.iter().find(|l| l.id == "rofi").unwrap();
        assert_eq!(rofi.action, Action::Command("rofi", &["-show", "drun"]));
        assert_eq!(
            PLASMA_MENU,
            Action::Dbus(
                "org.kde.plasmashell",
                "/PlasmaShell",
                "org.kde.PlasmaShell",
                "activateLauncherMenu"
            )
        );
        assert_eq!(resolve_selected("auto", &[tahoe()]), "TahoeLauncher");
        assert_eq!(resolve_selected("kickoff", &[tahoe()]), "kickoff");
    }

    #[test]
    fn ignores_the_hidden_panel_that_hosts_kickoff() {
        let appletsrc = "\
[Containments][536][Applets][538]\n\
plugin=TahoeLauncher\n\
\n\
[Containments][700]\n\
barraFedoraHost=kickoff\n\
\n\
[Containments][700][Applets][701]\n\
plugin=org.kde.plasma.kickoff\n";
        let found = plasma_launchers_from(appletsrc, |plugin| match plugin {
            "TahoeLauncher" => Some(("Tahoe Launcher".into(), true)),
            "org.kde.plasma.kickoff" => Some(("Kickoff".into(), true)),
            _ => None,
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "TahoeLauncher");
    }

    #[test]
    fn reads_the_hosted_kickoff_widget_id() {
        assert_eq!(widget_id_from_reply("701"), Some(701));
        assert_eq!(widget_id_from_reply("add-failed"), None);
    }

    #[test]
    fn kickoff_opens_centered_on_the_button_above_the_dock() {
        let screen = (1920, 0, 1920, 1080);
        let popup = (617, 514);
        let (x, y) = popup_origin(
            crate::config::DockPosition::Bottom,
            (2415, 1040),
            1013,
            popup,
            screen,
        );
        assert_eq!(x, 2415 - 617 / 2);
        assert_eq!(y, 1013 - POPUP_GAP - 514);
        assert!(y + popup.1 < 1013);
    }

    #[test]
    fn host_panel_sits_under_the_launcher_button() {
        let place = OpenPlace {
            screen_x: 1920,
            screen_y: 0,
            screen_w: 1920,
            screen_h: 1080,
            screen_count: 2,
            position: crate::config::DockPosition::Bottom,
            anchor_x: 2415,
            anchor_y: 1040,
            bar_edge: 1013,
        };
        assert_eq!(host_offset(place), 2415 - 1920 - HOST_LENGTH / 2);
    }

    #[test]
    fn lists_gaveta_fedora_when_win8_start_is_installed() {
        let found = installed_with(|bin| bin == "win8-start" || bin == "krunner");
        let list = choices_with("auto", &[], true, &found);
        assert!(
            list.iter().any(|(id, name)| id == "win8-start" && name == "Gaveta Fedora"),
            "{list:?}"
        );
        let launcher = KNOWN.iter().find(|l| l.id == "win8-start").unwrap();
        assert_eq!(launcher.name, "Gaveta Fedora");
        assert_eq!(launcher.action, Action::Command("win8-start", &[]));
        assert_eq!(label_for("win8-start", ""), "Gaveta Fedora");
        assert_eq!(label_for("krunner", "win8-start"), "Gaveta Fedora");
        assert_eq!(
            label_for("auto", "my-custom-launcher --toggle"),
            "Comando: my-custom-launcher --toggle"
        );
    }

    #[test]
    fn resolves_binaries_from_local_bin_even_outside_path() {
        let local = PathBuf::from("/home/u/.local/bin");
        let dirs = vec![PathBuf::from("/usr/bin"), local.clone()];
        let exists = |path: &Path| path == local.join("win8-start");
        assert_eq!(
            resolve_binary_with("win8-start", &dirs, exists),
            Some(local.join("win8-start"))
        );
        assert_eq!(
            resolve_binary_with("/home/u/.local/bin/win8-start", &[], exists),
            Some(PathBuf::from("/home/u/.local/bin/win8-start"))
        );
        assert_eq!(resolve_binary_with("missing", &dirs, exists), None);
    }
}
