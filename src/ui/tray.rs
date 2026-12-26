use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use glib::ControlFlow;
use gtk::prelude::*;
use zbus::proxy;
use zbus::OwnedObjectPath;

pub fn build() -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    root.set_margin_end(4);
    root.add_css_class("tray");

    let (network, _network_icon) = status_button();
    network.connect_clicked(|_| open_settings("kcm_networkmanagement"));
    let (volume, _volume_icon) = status_button();
    volume.connect_clicked(|_| open_settings("kcm_pulseaudio"));

    let battery = gtk::Image::builder().pixel_size(TRAY_ICON_SIZE).build();
    battery.set_visible(false);
    battery.set_margin_start(4);
    battery.set_margin_end(4);
    let clock = gtk::Label::new(Some("--:--"));
    clock.add_css_class("clock");

    root.append(&network);
    root.append(&volume);
    root.append(&battery);
    root.append(&clock);

    // Nada de consultas bloqueantes (D-Bus do NetworkManager, wpctl) aqui:
    // a bandeja nasce oculta e só consulta quando fica visível (arm).
    root
}

/// Liga as consultas da bandeja só quando ela está visível.
pub fn arm(root: &gtk::Box) {
    if !root.is_visible() || root.has_css_class("tray-armed") {
        return;
    }
    root.add_css_class("tray-armed");
    if let Some((network, network_icon)) = tray_button(root, 0) {
        refresh_network_async(&network, &network_icon);
    }
    if let Some((volume, volume_icon)) = tray_button(root, 1) {
        refresh_volume_async(&volume, &volume_icon);
    }
    let Some(clock) = tray_clock(root) else {
        return;
    };
    let Some((network, network_icon)) = tray_button(root, 0) else {
        return;
    };
    let Some((volume, volume_icon)) = tray_button(root, 1) else {
        return;
    };
    let Some(battery) = tray_battery(root) else {
        return;
    };

    let clock_tick = clock.clone();
    let shown = root.clone();
    glib::timeout_add_local(Duration::from_secs(1), move || {
        if shown.is_visible() {
            refresh_clock(&clock_tick);
        }
        ControlFlow::Continue
    });
    let network_tick = network.clone();
    let network_icon_tick = network_icon.clone();
    let shown = root.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        if shown.is_visible() {
            refresh_network_async(&network_tick, &network_icon_tick);
        }
        ControlFlow::Continue
    });
    let volume_tick = volume.clone();
    let volume_icon_tick = volume_icon.clone();
    let shown = root.clone();
    glib::timeout_add_local(Duration::from_secs(2), move || {
        if shown.is_visible() {
            refresh_volume_async(&volume_tick, &volume_icon_tick);
        }
        ControlFlow::Continue
    });
    let shown = root.clone();
    glib::timeout_add_local(Duration::from_secs(30), move || {
        if shown.is_visible() {
            refresh_battery(&battery);
        }
        ControlFlow::Continue
    });
}

fn tray_clock(root: &gtk::Box) -> Option<gtk::Label> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Ok(label) = widget.clone().downcast::<gtk::Label>() {
            return Some(label);
        }
        child = widget.next_sibling();
    }
    None
}

fn tray_battery(root: &gtk::Box) -> Option<gtk::Image> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Ok(image) = widget.clone().downcast::<gtk::Image>() {
            return Some(image);
        }
        child = widget.next_sibling();
    }
    None
}

fn tray_button(root: &gtk::Box, index: usize) -> Option<(gtk::Button, gtk::Image)> {
    let mut child = root.first_child();
    let mut seen = 0;
    while let Some(widget) = child {
        if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
            if seen == index {
                let image = button.child()?.downcast::<gtk::Image>().ok()?;
                return Some((button, image));
            }
            seen += 1;
        }
        child = widget.next_sibling();
    }
    None
}

// 22 px: tamanho dos ícones da bandeja.
const TRAY_ICON_SIZE: i32 = 22;

fn status_button() -> (gtk::Button, gtk::Image) {
    let image = gtk::Image::builder().pixel_size(TRAY_ICON_SIZE).build();
    let button = gtk::Button::new();
    button.add_css_class("tray-status");
    button.set_child(Some(&image));
    button.set_visible(false);
    (button, image)
}

fn open_settings(kcm: &str) {
    if let Err(err) = Command::new("systemsettings")
        .arg(kcm)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        tracing::error!(%err, kcm, "não abri as configurações");
    }
}

fn refresh_clock(clock: &gtk::Label) {
    let Ok(now) = glib::DateTime::now_local() else {
        return;
    };
    let Ok(text) = now.format("%H:%M") else {
        return;
    };
    clock.set_text(text.as_str());
}

/// Consulta a rede fora da thread da interface e aplica o resultado nela.
fn refresh_network_async(button: &gtk::Button, image: &gtk::Image) {
    let button = glib::SendWeakRef::from(button.downgrade());
    let image = glib::SendWeakRef::from(image.downgrade());
    std::thread::spawn(move || {
        let network = read_network();
        glib::MainContext::default().invoke(move || {
            let (Some(button), Some(image)) = (button.upgrade(), image.upgrade()) else {
                return;
            };
            apply_network(&button, &image, network);
        });
    });
}

/// Consulta o volume (wpctl) fora da thread da interface.
fn refresh_volume_async(button: &gtk::Button, image: &gtk::Image) {
    let button = glib::SendWeakRef::from(button.downgrade());
    let image = glib::SendWeakRef::from(image.downgrade());
    std::thread::spawn(move || {
        let volume = read_volume();
        glib::MainContext::default().invoke(move || {
            let (Some(button), Some(image)) = (button.upgrade(), image.upgrade()) else {
                return;
            };
            apply_volume(&button, &image, volume);
        });
    });
}

fn apply_network(button: &gtk::Button, image: &gtk::Image, network: Option<Network>) {
    let Some(network) = network else {
        button.set_visible(false);
        return;
    };
    button.set_visible(true);
    crate::ui::icons::set_white_symbolic(image, network_icon(network.kind, network.strength), TRAY_ICON_SIZE);
    crate::ui::title::set_title(button, &network_tooltip(&network));
}

fn apply_volume(button: &gtk::Button, image: &gtk::Image, volume: Option<Volume>) {
    let Some(volume) = volume else {
        button.set_visible(false);
        return;
    };
    button.set_visible(true);
    crate::ui::icons::set_white_symbolic(image, volume_icon(volume.level, volume.muted), TRAY_ICON_SIZE);
    crate::ui::title::set_title(button, &volume_tooltip(&volume));
}



fn refresh_battery(image: &gtk::Image) {
    let Some(battery) = read_battery() else {
        image.set_visible(false);
        return;
    };
    image.set_visible(true);
    crate::ui::icons::set_white_symbolic(image, battery_icon(battery.percent, battery.charging), TRAY_ICON_SIZE);
    let state = if battery.charging {
        "carregando"
    } else {
        "na bateria"
    };
    crate::ui::title::set_title(image, &format!("Bateria {}% · {state}", battery.percent));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NetKind {
    Offline,
    Connecting,
    Wired,
    Wifi,
}

struct Network {
    kind: NetKind,
    strength: u8,
    name: String,
}

struct Volume {
    level: f32,
    muted: bool,
}

struct Battery {
    percent: u8,
    charging: bool,
}

fn read_network() -> Option<Network> {
    match zbus::block_on(read_network_async()) {
        Ok(network) => Some(network),
        Err(err) => {
            tracing::debug!(%err, "NetworkManager indisponível");
            None
        }
    }
}

async fn read_network_async() -> Result<Network, zbus::Error> {
    let connection = zbus::Connection::system().await?;
    let manager = NetworkManagerProxy::new(&connection).await?;
    let state = manager.state().await?;
    let kind_name = manager.primary_connection_type().await.unwrap_or_default();
    let kind = net_kind(state, &kind_name);
    let (strength, name) = if kind == NetKind::Wifi {
        wifi_details(&connection)
            .await
            .unwrap_or((0, String::new()))
    } else {
        (0, String::new())
    };
    Ok(Network {
        kind,
        strength,
        name,
    })
}

async fn wifi_details(connection: &zbus::Connection) -> Result<(u8, String), zbus::Error> {
    let manager = NetworkManagerProxy::new(connection).await?;
    for path in manager.get_devices().await? {
        let device = NmDeviceProxy::builder(connection)
            .path(&path)
            .build()
            .await?;
        if device.device_type().await? != 2 || device.state().await? != 100 {
            continue;
        }
        let wireless = NmWirelessProxy::builder(connection)
            .path(&path)
            .build()
            .await?;
        let ap_path = wireless.active_access_point().await?;
        if ap_path.as_str() == "/" {
            return Ok((0, String::new()));
        }
        let ap = AccessPointProxy::builder(connection)
            .path(&ap_path)
            .build()
            .await?;
        let strength = ap.strength().await?;
        let bytes = ap.ssid().await?;
        let ssid = String::from_utf8_lossy(&bytes).trim().to_string();
        return Ok((strength, ssid));
    }
    Ok((0, String::new()))
}

fn read_volume() -> Option<Volume> {
    let output = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_volume(&String::from_utf8_lossy(&output.stdout))
}

fn read_battery() -> Option<Battery> {
    let entries = fs::read_dir(Path::new("/sys/class/power_supply")).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("BAT") {
            continue;
        }
        let percent = fs::read_to_string(entry.path().join("capacity"))
            .ok()?
            .trim()
            .parse::<u8>()
            .ok()?;
        let status = fs::read_to_string(entry.path().join("status")).unwrap_or_default();
        let charging = matches!(status.trim(), "Charging" | "Full");
        return Some(Battery { percent, charging });
    }
    None
}

fn net_kind(state: u32, primary_type: &str) -> NetKind {
    if state == 40 {
        return NetKind::Connecting;
    }
    if state < 50 {
        return NetKind::Offline;
    }
    if primary_type.contains("wireless") {
        NetKind::Wifi
    } else if primary_type.contains("ethernet") {
        NetKind::Wired
    } else if primary_type.is_empty() {
        NetKind::Offline
    } else {
        NetKind::Wired
    }
}

fn network_icon(kind: NetKind, strength: u8) -> &'static str {
    match kind {
        NetKind::Offline => "network-offline-symbolic",
        NetKind::Connecting => "network-wireless-acquiring-symbolic",
        NetKind::Wired => "network-wired-activated-symbolic",
        NetKind::Wifi if strength >= 80 => "network-wireless-connected-100-symbolic",
        NetKind::Wifi if strength >= 60 => "network-wireless-connected-75-symbolic",
        NetKind::Wifi if strength >= 40 => "network-wireless-connected-50-symbolic",
        NetKind::Wifi if strength >= 20 => "network-wireless-connected-25-symbolic",
        NetKind::Wifi => "network-wireless-connected-00-symbolic",
    }
}

fn network_tooltip(network: &Network) -> String {
    match network.kind {
        NetKind::Offline => "Sem rede".to_string(),
        NetKind::Connecting => "Conectando".to_string(),
        NetKind::Wired => "Cabo de rede".to_string(),
        NetKind::Wifi if network.name.is_empty() => {
            format!("Wi-Fi · {}%", network.strength)
        }
        NetKind::Wifi => format!("Wi-Fi · {} · {}%", network.name, network.strength),
    }
}

fn parse_volume(text: &str) -> Option<Volume> {
    let line = text.lines().next()?;
    let rest = line.trim().strip_prefix("Volume:")?.trim();
    let muted = rest.contains("MUTED");
    let level = rest.split_whitespace().next()?.parse::<f32>().ok()?;
    Some(Volume {
        level: level.clamp(0.0, 1.5),
        muted,
    })
}

fn volume_icon(level: f32, muted: bool) -> &'static str {
    if muted || level <= 0.0 {
        "audio-volume-muted-symbolic"
    } else if level < 0.33 {
        "audio-volume-low-symbolic"
    } else if level < 0.66 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    }
}

fn volume_tooltip(volume: &Volume) -> String {
    if volume.muted {
        "Volume mudo".to_string()
    } else {
        format!("Volume {}%", (volume.level * 100.0).round() as i32)
    }
}

fn battery_icon(percent: u8, charging: bool) -> &'static str {
    let level = if percent >= 90 {
        "full"
    } else if percent >= 60 {
        "good"
    } else if percent >= 30 {
        "low"
    } else {
        "caution"
    };
    match (level, charging) {
        ("full", true) => "battery-full-charging-symbolic",
        ("full", false) => "battery-full-symbolic",
        ("good", true) => "battery-good-charging-symbolic",
        ("good", false) => "battery-good-symbolic",
        ("low", true) => "battery-low-charging-symbolic",
        ("low", false) => "battery-low-symbolic",
        (_, true) => "battery-caution-charging-symbolic",
        (_, false) => "battery-caution-symbolic",
    }
}

#[proxy(
    interface = "org.freedesktop.NetworkManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager"
)]
trait NetworkManager {
    #[zbus(property)]
    fn primary_connection_type(&self) -> zbus::Result<String>;

    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;

    #[zbus(name = "GetDevices")]
    fn get_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
}

#[proxy(
    interface = "org.freedesktop.NetworkManager.Device",
    default_service = "org.freedesktop.NetworkManager"
)]
trait NmDevice {
    #[zbus(property, name = "DeviceType")]
    fn device_type(&self) -> zbus::Result<u32>;

    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
}

#[proxy(
    interface = "org.freedesktop.NetworkManager.Device.Wireless",
    default_service = "org.freedesktop.NetworkManager"
)]
trait NmWireless {
    #[zbus(property)]
    fn active_access_point(&self) -> zbus::Result<OwnedObjectPath>;
}

#[proxy(
    interface = "org.freedesktop.NetworkManager.AccessPoint",
    default_service = "org.freedesktop.NetworkManager"
)]
trait AccessPoint {
    #[zbus(property)]
    fn strength(&self) -> zbus::Result<u8>;

    #[zbus(property)]
    fn ssid(&self) -> zbus::Result<Vec<u8>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_networkmanager_state() {
        assert_eq!(net_kind(20, ""), NetKind::Offline);
        assert_eq!(net_kind(40, "802-11-wireless"), NetKind::Connecting);
        assert_eq!(net_kind(70, "802-11-wireless"), NetKind::Wifi);
        assert_eq!(net_kind(70, "802-3-ethernet"), NetKind::Wired);
    }

    #[test]
    fn picks_wifi_and_volume_icons() {
        assert_eq!(
            network_icon(NetKind::Wifi, 90),
            "network-wireless-connected-100-symbolic"
        );
        assert_eq!(
            network_icon(NetKind::Wifi, 10),
            "network-wireless-connected-00-symbolic"
        );
        assert_eq!(volume_icon(0.62, false), "audio-volume-medium-symbolic");
        assert_eq!(volume_icon(0.8, true), "audio-volume-muted-symbolic");
    }

    #[test]
    fn parses_wpctl_volume() {
        let audible = parse_volume("Volume: 0.62\n").expect("volume");
        assert!((audible.level - 0.62).abs() < 0.001);
        assert!(!audible.muted);
        let muted = parse_volume("Volume: 0.40 [MUTED]\n").expect("mudo");
        assert!(muted.muted);
        assert_eq!(volume_tooltip(&muted), "Volume mudo");
    }
}

/// Ajusta os ícones da bandeja ao tamanho geral da dock (1.0 = 100%).
pub fn set_scale(root: &gtk::Box, factor: f64) {
    let size = ((TRAY_ICON_SIZE as f64) * factor).round().max(8.0) as i32;
    fn walk(w: &gtk::Widget, size: i32) {
        if let Some(image) = w.downcast_ref::<gtk::Image>() {
            image.set_pixel_size(size);
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            walk(&c, size);
            child = c.next_sibling();
        }
    }
    walk(root.upcast_ref::<gtk::Widget>(), size);
}
