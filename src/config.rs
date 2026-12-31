use std::fs;
use std::cell::Cell;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

pub const TEMPLATE: &str = include_str!("../config/default.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockMode {
    Floating,
    AutoHide,
    Dodge,
}

/// Animação ao minimizar e ao restaurar pela dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MinimizeAnimation {
    /// A janela se dobra até o ícone, como a lâmpada do Mac.
    #[default]
    Genius,
    /// A janela encolhe até o ícone.
    Normal,
    /// A janela some no lugar.
    Fade,
}

impl MinimizeAnimation {
    pub const ALL: [MinimizeAnimation; 3] = [
        MinimizeAnimation::Genius,
        MinimizeAnimation::Normal,
        MinimizeAnimation::Fade,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MinimizeAnimation::Genius => "Genius",
            MinimizeAnimation::Normal => "Normal",
            MinimizeAnimation::Fade => "Desaparecer",
        }
    }
}

/// Posição da dock na tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockPosition {
    #[default]
    Bottom,
    Left,
    Right,
}

impl DockPosition {
    pub const ALL: [DockPosition; 3] = [DockPosition::Bottom, DockPosition::Left, DockPosition::Right];

    pub fn label(self) -> &'static str {
        match self {
            DockPosition::Bottom => "Inferior",
            DockPosition::Left => "Esquerda",
            DockPosition::Right => "Direita",
        }
    }

    /// Esquerda e direita deixam a dock em pé.
    pub fn is_vertical(self) -> bool {
        !matches!(self, DockPosition::Bottom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstanceMode {
    Group,
    Repeat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Behavior {
    pub mode: DockMode,
    pub instances: InstanceMode,
    pub autohide_delay_ms: u64,
    /// "auto" (o compositor escolhe), "all" (uma dock por monitor) ou o
    /// nome do conector, como "HDMI-A-1" ou "eDP-1".
    #[serde(default = "default_monitor")]
    pub monitor: String,
    /// Inferior (padrão), esquerda ou direita.
    #[serde(default)]
    pub position: DockPosition,
    /// Mostra o botão de área de trabalho na dock.
    #[serde(default = "default_true")]
    pub show_desktop: bool,
    /// Mostra o botão de configuração na dock.
    #[serde(default = "default_true")]
    pub show_settings: bool,
    /// Animação ao minimizar e ao voltar pela dock.
    #[serde(default)]
    pub minimize_animation: MinimizeAnimation,
}

fn default_true() -> bool {
    true
}

fn default_monitor() -> String {
    MONITOR_AUTO.to_string()
}

pub const MONITOR_AUTO: &str = "auto";
pub const MONITOR_ALL: &str = "all";

/// Escolha de monitor já interpretada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorChoice {
    Auto,
    All,
    Named(String),
}

impl Behavior {
    pub fn monitor_choice(&self) -> MonitorChoice {
        let value = self.monitor.trim();
        if value.is_empty() || value.eq_ignore_ascii_case(MONITOR_AUTO) {
            MonitorChoice::Auto
        } else if value.eq_ignore_ascii_case(MONITOR_ALL) {
            MonitorChoice::All
        } else {
            MonitorChoice::Named(value.to_string())
        }
    }
}

pub const MIN_DOCK_SCALE: u32 = 60;
pub const MAX_DOCK_SCALE: u32 = 140;

fn default_dock_scale() -> u32 {
    100
}

pub const DEFAULT_BACKGROUND_COLOR: &str = "#1c1c20";

fn default_background_color() -> String {
    DEFAULT_BACKGROUND_COLOR.to_string()
}

/// Normaliza uma cor hexadecimal (#RGB, RGB, #RRGGBB ou RRGGBB) para "#rrggbb".
/// Valores inválidos voltam para o padrão escuro da dock.
pub fn sanitize_hex_color(raw: &str) -> String {
    let s = raw.trim().trim_start_matches('#');
    let expanded = if s.len() == 3 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = String::with_capacity(6);
        for ch in s.chars() {
            out.push(ch);
            out.push(ch);
        }
        out
    } else if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        s.to_string()
    } else {
        return DEFAULT_BACKGROUND_COLOR.to_string();
    };
    format!("#{}", expanded.to_ascii_lowercase())
}

/// Converte "#rrggbb" (ou equivalente válido) em (r, g, b).
pub fn parse_hex_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let s = raw.trim().trim_start_matches('#');
    let hex = if s.len() == 3 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = String::with_capacity(6);
        for ch in s.chars() {
            out.push(ch);
            out.push(ch);
        }
        out
    } else if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        s.to_string()
    } else {
        return None;
    };
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((r, g, b))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    #[serde(default = "default_radius")]
    pub corner_radius: u32,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    /// Vidro da dock. Continua valendo depois de trocar a predefinição.
    pub blur: bool,
    #[serde(default = "default_noise")]
    pub noise: f32,
    #[serde(default = "default_margin")]
    pub margin_bottom: i32,
    #[serde(default = "default_icon_size")]
    pub icon_size: i32,
    #[serde(default = "default_zoom")]
    pub zoom_max: i32,
    /// 0 esconde a pré-visualização. 100 é o tamanho normal.
    /// Espessura da linha que contorna a dock, em px. 0 = sem contorno.
    #[serde(default = "default_border_width")]
    pub border_width: u32,
    /// Opacidade da linha que contorna a dock (0.05 a 1.0).
    #[serde(default = "default_border_opacity")]
    pub border_opacity: f64,
    #[serde(default = "default_preview")]
    pub preview_scale: u32,
    /// Estilo visual da dock.
    #[serde(default)]
    pub preset: DockPreset,
    /// Tamanho geral da dock, em % (60 a 140). 100 é o tamanho normal.
    #[serde(default = "default_dock_scale")]
    pub dock_scale: u32,
    /// Cor de fundo no tema Personalizado (ex.: "#1c1c20").
    #[serde(default = "default_background_color")]
    pub background_color: String,
}

/// Predefinições de aparência da dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockPreset {
    #[default]
    Custom,
    #[serde(rename = "fruit-27")]
    Fruit27,
    FruitMavericks,
    FruitSequoia,
    BlackPiano,
    JanelaBlue,
    JanelaOliva,
    JanelaMetal,
    #[serde(rename = "janela-98")]
    Janela98,
}

impl DockPreset {
    pub const ALL: [DockPreset; 9] = [
        DockPreset::Custom,
        DockPreset::Fruit27,
        DockPreset::FruitMavericks,
        DockPreset::FruitSequoia,
        DockPreset::BlackPiano,
        DockPreset::JanelaBlue,
        DockPreset::JanelaOliva,
        DockPreset::JanelaMetal,
        DockPreset::Janela98,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DockPreset::Custom => "Personalizado",
            DockPreset::Fruit27 => "Fruit-27",
            DockPreset::FruitMavericks => "Fruit Mavericks",
            DockPreset::FruitSequoia => "Fruit Sequoia",
            DockPreset::BlackPiano => "black-piano",
            DockPreset::JanelaBlue => "janela-blue",
            DockPreset::JanelaOliva => "janela-oliva",
            DockPreset::JanelaMetal => "janela-metal",
            DockPreset::Janela98 => "janela-98",
        }
    }

    /// Aplica os valores visuais da predefinição. "Personalizado" não muda
    /// nada. Tamanho dos ícones, zoom, pré-visualização e o efeito glass
    /// continuam do usuário.
    pub fn apply_to(self, appearance: &mut Appearance) {
        match self {
            DockPreset::Custom => {}
            DockPreset::Fruit27 => {
                appearance.corner_radius = 24;
                appearance.opacity = 0.32;
                appearance.border_width = 1;
                appearance.border_opacity = 0.55;
                appearance.margin_bottom = 8;
            }
            DockPreset::FruitMavericks => {
                appearance.corner_radius = 4;
                appearance.opacity = 0.35;
                appearance.border_width = 0;
                appearance.border_opacity = 0.3;
                appearance.margin_bottom = 0;
            }
            DockPreset::FruitSequoia => {
                appearance.corner_radius = 18;
                appearance.opacity = 0.6;
                appearance.border_width = 1;
                appearance.border_opacity = 0.18;
                appearance.margin_bottom = 8;
            }
            DockPreset::BlackPiano => {
                appearance.corner_radius = 14;
                appearance.opacity = 1.0;
                appearance.border_width = 0;
                appearance.border_opacity = 0.0;
                appearance.margin_bottom = 8;
            }
            DockPreset::JanelaBlue
            | DockPreset::JanelaOliva
            | DockPreset::JanelaMetal
            | DockPreset::Janela98 => {
                appearance.corner_radius = 0;
                appearance.opacity = 1.0;
                appearance.border_width = 0;
                appearance.border_opacity = 0.0;
                appearance.margin_bottom = 0;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tray {
    pub enabled: bool,
}

/// Botão de launcher, o primeiro ícone da dock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launcher {
    /// "auto" = lançador que o Plasma abre agora, ou o id de um lançador
    /// ("kickoff", "krunner", "win8-start", "TahoeLauncher", ...).
    pub selected: String,
    /// Vazio = logo do Fedora. Também aceita nome do tema ou caminho de imagem.
    pub icon: String,
    /// Se não vazio, o botão executa este comando em vez do lançador em
    /// `selected`. Aceita programa + argumentos (como a linha Exec de um
    /// .desktop). O programa é buscado no PATH e em `~/.local/bin`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            selected: "auto".to_string(),
            icon: String::new(),
            command: String::new(),
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinnedApp {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub exec: String,
    /// Separador visual manual entre ícones fixados (modo manual).
    #[serde(default, skip_serializing_if = "is_false")]
    pub separator: bool,
}

impl PinnedApp {
    pub fn separator() -> Self {
        Self {
            name: String::new(),
            icon: String::new(),
            exec: String::new(),
            separator: true,
        }
    }

    pub fn is_separator(&self) -> bool {
        self.separator
    }
}

fn default_folder_icon() -> String {
    "folder".to_string()
}

/// Pasta rápida (stack) fixada na dock.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinnedFolder {
    pub name: String,
    pub path: String,
    #[serde(default = "default_folder_icon")]
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub behavior: Behavior,
    pub appearance: Appearance,
    pub tray: Tray,
    #[serde(default)]
    pub launcher: Launcher,
    /// Ordem de exibição dos apps fixados.
    #[serde(default)]
    pub pinned_order: PinnedOrder,
    /// Atalhos criados em "Personalizar a dock".
    #[serde(default)]
    pub custom_apps: Vec<CustomApp>,
    /// Pastas rápidas (stacks) fixadas na dock.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_folders: Vec<PinnedFolder>,
    pub pinned: Vec<PinnedApp>,
}

/// Como os ícones fixados são ordenados na dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PinnedOrder {
    /// A ordem salva em `pinned`, que o usuário muda arrastando na barra.
    #[default]
    Manual,
    Name,
    Category,
}

/// Atalho criado pelo usuário em "Personalizar a dock". O fixado
/// correspondente guarda o mesmo `exec`, que liga os dois.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomApp {
    pub id: String,
    pub name: String,
    pub exec: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_category")]
    pub category: String,
}

fn default_category() -> String {
    "Outros".to_string()
}

fn default_radius() -> u32 {
    24
}
fn default_opacity() -> f32 {
    0.55
}
fn default_noise() -> f32 {
    0.0
}
fn default_margin() -> i32 {
    8
}
fn default_icon_size() -> i32 {
    48
}
fn default_zoom() -> i32 {
    80
}
fn default_preview() -> u32 {
    100
}
fn default_border_width() -> u32 {
    1
}
fn default_border_opacity() -> f64 {
    0.15
}
/// Maior espessura do contorno escolhida na tela de configuração.
pub const MAX_BORDER_WIDTH: u32 = 6;

impl Default for DockMode {
    fn default() -> Self {
        Self::Floating
    }
}

impl Default for InstanceMode {
    fn default() -> Self {
        Self::Group
    }
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            mode: DockMode::Floating,
            instances: InstanceMode::Group,
            autohide_delay_ms: 350,
            monitor: default_monitor(),
            position: DockPosition::Bottom,
            show_desktop: true,
            show_settings: true,
            minimize_animation: MinimizeAnimation::Genius,
        }
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            corner_radius: default_radius(),
            opacity: default_opacity(),
            blur: true,
            noise: default_noise(),
            margin_bottom: default_margin(),
            icon_size: default_icon_size(),
            zoom_max: default_zoom(),
            preview_scale: default_preview(),
            border_width: default_border_width(),
            border_opacity: default_border_opacity(),
            preset: DockPreset::Custom,
            dock_scale: default_dock_scale(),
            background_color: default_background_color(),
        }
    }
}

impl Default for Tray {
    fn default() -> Self {
        Self { enabled: true }
    }
}

fn default_pinned() -> Vec<PinnedApp> {
    vec![
        PinnedApp {
            name: "Dolphin".into(),
            icon: "system-file-manager".into(),
            exec: "dolphin".into(),
            separator: false,
        },
        PinnedApp {
            name: "Konsole".into(),
            icon: "utilities-terminal".into(),
            exec: "konsole".into(),
            separator: false,
        },
        PinnedApp {
            name: "Firefox".into(),
            icon: "firefox".into(),
            exec: "firefox".into(),
            separator: false,
        },
        PinnedApp {
            name: "Configurações".into(),
            icon: "preferences-system".into(),
            exec: "systemsettings".into(),
            separator: false,
        },
    ]
}

impl Default for Config {
    fn default() -> Self {
        Self {
            behavior: Behavior::default(),
            appearance: Appearance::default(),
            tray: Tray::default(),
            launcher: Launcher::default(),
            pinned_order: PinnedOrder::Manual,
            custom_apps: Vec::new(),
            pinned_folders: Vec::new(),
            pinned: default_pinned(),
        }
    }
}

impl Config {
    pub fn sanitized(mut self) -> Self {
        self.appearance.opacity = self.appearance.opacity.clamp(0.15, 0.92);
        self.appearance.corner_radius = self.appearance.corner_radius.min(64);
        self.appearance.noise = 0.0;
        self.appearance.margin_bottom = self.appearance.margin_bottom.clamp(0, 128);
        self.appearance.icon_size = self.appearance.icon_size.clamp(24, 96);
        self.appearance.zoom_max = self.appearance.zoom_max.clamp(32, 160);
        self.appearance.dock_scale = self.appearance.dock_scale.clamp(MIN_DOCK_SCALE, MAX_DOCK_SCALE);
        self.appearance.background_color = sanitize_hex_color(&self.appearance.background_color);
        self.appearance.preview_scale = self.appearance.preview_scale.min(200);
        self.appearance.border_width = self.appearance.border_width.min(MAX_BORDER_WIDTH);
        let border_opacity = self.appearance.border_opacity;
        self.appearance.border_opacity = if border_opacity.is_finite() {
            border_opacity.clamp(0.05, 1.0)
        } else {
            default_border_opacity()
        };
        self.behavior.autohide_delay_ms = self.behavior.autohide_delay_ms.clamp(50, 5_000);
        let selected = self.launcher.selected.trim().to_lowercase();
        self.launcher.selected = if selected.is_empty() {
            "auto".to_string()
        } else {
            selected
        };
        self.launcher.icon = self.launcher.icon.trim().to_string();
        self.launcher.command = self.launcher.command.trim().to_string();
        let monitor = self.behavior.monitor.trim();
        self.behavior.monitor = if monitor.is_empty() {
            default_monitor()
        } else if monitor.eq_ignore_ascii_case(MONITOR_AUTO) {
            MONITOR_AUTO.to_string()
        } else if monitor.eq_ignore_ascii_case(MONITOR_ALL) {
            MONITOR_ALL.to_string()
        } else {
            monitor.to_string()
        };
        self
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&config_path())
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or_else(|| format!("caminho sem diretório: {}", path.display()))?;
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        let text = toml::to_string_pretty(self).map_err(|err| err.to_string())?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text).map_err(|err| err.to_string())?;
        if corrupt_pending() {
            preserve_unreadable(&path)?;
        }
        fs::rename(&tmp, &path).map_err(|err| err.to_string())?;
        mark_corrupt(false);
        Ok(())
    }
}

pub fn config_path() -> PathBuf {
    let path = if let Some(dirs) = ProjectDirs::from("dev", "Marcilio", crate::identity::CONFIG_DIR) {
        dirs.config_dir().join("config.toml")
    } else {
        PathBuf::from("config.toml")
    };
    migrate_legacy_config(&path);
    path
}

/// Copia a configuração da barra-fedora na primeira execução com o nome novo.
fn migrate_legacy_config(path: &Path) {
    if path.exists() {
        return;
    }
    let Some(parent) = path.parent() else {
        return;
    };
    let Some(config_home) = parent.parent() else {
        return;
    };
    let legacy = config_home
        .join(crate::identity::LEGACY_CONFIG_DIR)
        .join("config.toml");
    if !legacy.is_file() {
        return;
    }
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let _ = fs::copy(&legacy, path);
}

thread_local! {
    /// A última leitura encontrou um config.toml que não pôde ser interpretado.
    static CORRUPT: Cell<bool> = const { Cell::new(false) };
}

fn mark_corrupt(value: bool) {
    CORRUPT.with(|flag| flag.set(value));
}

fn corrupt_pending() -> bool {
    CORRUPT.with(Cell::get)
}

/// Copia o config.toml ilegível para config.toml.corrupt-<data>.bak.
/// Se a cópia falhar, a gravação é abortada para não perder o arquivo.
fn preserve_unreadable(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let stamp = chrono_stamp();
    let mut backup = path.with_file_name(format!(
        "{}.corrupt-{stamp}.bak",
        path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    ));
    let mut n = 1;
    while backup.exists() {
        backup = path.with_file_name(format!(
            "{}.corrupt-{stamp}-{n}.bak",
            path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        ));
        n += 1;
    }
    fs::copy(path, &backup).map_err(|err| {
        format!("não guardei cópia da config ilegível {}: {err}", path.display())
    })?;
    tracing::warn!(
        path = %path.display(),
        backup = %backup.display(),
        "config.toml ilegível preservada antes de gravar"
    );
    Ok(())
}

fn chrono_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

pub fn load() -> Config {
    let path = config_path();
    if !path.exists() {
        if let Some(parent) = path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                tracing::warn!(%err, "não criei o diretório de config");
            }
        }
        mark_corrupt(false);
        if let Err(err) = fs::write(&path, TEMPLATE) {
            tracing::warn!(%err, path = %path.display(), "não gravei a config padrão");
        } else {
            tracing::info!(path = %path.display(), "config padrão criada");
        }
        return Config::default().sanitized();
    }

    match fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<Config>(&text) {
            Ok(cfg) => {
                mark_corrupt(false);
                cfg.sanitized()
            }
            Err(err) => {
                tracing::error!(
                    %err,
                    path = %path.display(),
                    "config inválida; a dock segue com o padrão em memória"
                );
                mark_corrupt(true);
                Config::default().sanitized()
            }
        },
        Err(err) => {
            tracing::error!(%err, path = %path.display(), "falha ao ler a config");
            Config::default().sanitized()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_matches_the_documented_defaults() {
        let from_file: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(from_file, Config::default());
        let cfg = from_file.sanitized();
        assert_eq!(cfg.behavior.mode, DockMode::Floating);
        assert_eq!(cfg.behavior.instances, InstanceMode::Group);
        assert_eq!(cfg.appearance.corner_radius, 24);
        assert!(cfg.appearance.blur);
        assert!(cfg.tray.enabled);
        assert_eq!(cfg.pinned[0].exec, "dolphin");
    }

    #[test]
    fn partial_file_keeps_missing_appearance_values() {
        let cfg: Config = toml::from_str(
            r#"
            [appearance]
            corner_radius = 12
            "#,
        )
        .unwrap();
        assert_eq!(cfg.appearance.corner_radius, 12);
        assert_eq!(cfg.appearance.zoom_max, 80);
        assert_eq!(cfg.appearance.preview_scale, 100);
        assert!((cfg.appearance.opacity - 0.55).abs() < f32::EPSILON);
        assert_eq!(cfg.behavior.mode, DockMode::Floating);
        assert!(cfg.tray.enabled);
        assert!(cfg.behavior.show_desktop);
        assert!(cfg.behavior.show_settings);
        assert_eq!(
            cfg.behavior.minimize_animation,
            crate::config::MinimizeAnimation::Genius
        );
    }

    #[test]
    fn old_config_gets_genius_animation() {
        let cfg: Config = toml::from_str("[behavior]\nmode = \"floating\"\n").unwrap();
        assert_eq!(cfg.behavior.minimize_animation, MinimizeAnimation::Genius);
    }

    #[test]
    fn preset_keeps_the_glass_choice() {
        let mut appearance = Appearance::default();
        appearance.blur = true;
        DockPreset::JanelaBlue.apply_to(&mut appearance);
        assert!(appearance.blur);
        appearance.blur = false;
        DockPreset::Fruit27.apply_to(&mut appearance);
        assert!(!appearance.blur);
    }

    #[test]
    fn missing_monitor_defaults_to_auto() {
        let from_template: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(from_template.behavior.monitor, "auto");
        let partial: Config = toml::from_str("[behavior]\nmode = \"dodge\"\n").unwrap();
        assert_eq!(partial.behavior.monitor, "auto");
        assert_eq!(partial.behavior.monitor_choice(), MonitorChoice::Auto);
        assert_eq!(Config::default().behavior.monitor, "auto");
    }

    #[test]
    fn parses_monitor_all_and_connector_names() {
        let all: Config = toml::from_str("[behavior]\nmonitor = \"all\"\n").unwrap();
        assert_eq!(all.behavior.monitor_choice(), MonitorChoice::All);
        let named: Config = toml::from_str("[behavior]\nmonitor = \"HDMI-A-1\"\n").unwrap();
        assert_eq!(
            named.behavior.monitor_choice(),
            MonitorChoice::Named("HDMI-A-1".into())
        );
        let laptop: Config = toml::from_str("[behavior]\nmonitor = \"eDP-1\"\n").unwrap();
        assert_eq!(
            laptop.behavior.monitor_choice(),
            MonitorChoice::Named("eDP-1".into())
        );
        let upper: Config = toml::from_str("[behavior]\nmonitor = \"ALL\"\n").unwrap();
        assert_eq!(upper.sanitized().behavior.monitor, "all");
        let blank: Config = toml::from_str("[behavior]\nmonitor = \"  \"\n").unwrap();
        assert_eq!(blank.sanitized().behavior.monitor, "auto");
        // ida e volta pelo arquivo
        let text = toml::to_string_pretty(&named).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.behavior.monitor, "HDMI-A-1");
    }

    #[test]
    fn launcher_defaults_and_persists() {
        let from_template: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(from_template.launcher.selected, "auto");
        assert_eq!(from_template.launcher.icon, "");
        assert_eq!(from_template.launcher.command, "");
        // Arquivo antigo, sem a seção [launcher].
        let old: Config = toml::from_str("[tray]\nenabled = true\n").unwrap();
        assert_eq!(old.launcher, Launcher::default());
        let custom: Config =
            toml::from_str(r#"[launcher]
selected = "KRunner"
icon = "~/icone.png"
"#).unwrap();
        let custom = custom.sanitized();
        assert_eq!(custom.launcher.selected, "krunner");
        assert_eq!(custom.launcher.icon, "~/icone.png");
        assert_eq!(custom.launcher.command, "");
        let text = toml::to_string_pretty(&custom).unwrap();
        assert!(text.contains("[launcher]"));
        assert!(!text.contains("command"));
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.launcher, custom.launcher);
        let blank: Config = toml::from_str(r#"[launcher]
selected = "  "
"#).unwrap();
        assert_eq!(blank.sanitized().launcher.selected, "auto");
        let with_command = toml::from_str::<Config>(
            r#"[launcher]
selected = "auto"
command = "win8-start"
"#,
        )
        .unwrap()
        .sanitized();
        assert_eq!(with_command.launcher.selected, "auto");
        assert_eq!(with_command.launcher.command, "win8-start");
        let round = toml::to_string_pretty(&with_command).unwrap();
        assert!(round.contains("command = \"win8-start\""));
        let back: Config = toml::from_str(&round).unwrap();
        assert_eq!(back.launcher.command, "win8-start");
    }

    #[test]
    fn sanitize_clamps_opacity_and_radius() {
        let mut cfg = Config::default();
        cfg.appearance.opacity = 4.0;
        cfg.appearance.corner_radius = 400;
        let cfg = cfg.sanitized();
        assert!((cfg.appearance.opacity - 0.92).abs() < f32::EPSILON);
        assert_eq!(cfg.appearance.corner_radius, 64);
    }
}

/// Categorias mostradas ao ordenar por categoria, nesta ordem.
pub const CATEGORY_BUCKETS: [&str; 9] = [
    "Internet/Rede",
    "Desenvolvimento",
    "Jogos",
    "Multimídia",
    "Gráficos",
    "Escritório",
    "Utilitários",
    "Sistema",
    "Outros",
];

/// Converte `Categories=` do arquivo .desktop (ou uma categoria digitada)
/// num grupo em português.
pub fn category_bucket(categories: &str) -> &'static str {
    let cats: Vec<String> = categories
        .split(';')
        .map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty())
        .collect();
    let has = |names: &[&str]| cats.iter().any(|c| names.contains(&c.as_str()));
    // Nomes já em português, como os da tela de atalhos.
    for bucket in CATEGORY_BUCKETS {
        if cats.iter().any(|c| *c == bucket.to_lowercase()) {
            return bucket;
        }
    }
    if has(&["game"]) {
        "Jogos"
    } else if has(&["development"]) {
        "Desenvolvimento"
    } else if has(&["audiovideo", "audio", "video", "multimedia"]) {
        "Multimídia"
    } else if has(&["graphics"]) {
        "Gráficos"
    } else if has(&["network", "webbrowser", "email", "internet"]) {
        "Internet/Rede"
    } else if has(&["office", "finance", "spreadsheet", "wordprocessor"]) {
        "Escritório"
    } else if has(&["system", "settings", "security"]) {
        "Sistema"
    } else if has(&["utility", "utilities", "accessories"]) {
        "Utilitários"
    } else {
        "Outros"
    }
}

fn category_rank(bucket: &str) -> usize {
    CATEGORY_BUCKETS
        .iter()
        .position(|b| *b == bucket)
        .unwrap_or(CATEGORY_BUCKETS.len())
}

/// Índices de `pinned` na ordem de exibição. `category_of` devolve o grupo
/// de cada fixado. Nome e categoria usam ordem alfabética sem diferenciar
/// maiúsculas; empates mantêm a ordem manual.
pub fn pinned_display_order(
    pinned: &[PinnedApp],
    order: PinnedOrder,
    category_of: impl Fn(&PinnedApp) -> String,
) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..pinned.len())
        .filter(|&i| order == PinnedOrder::Manual || !pinned[i].is_separator())
        .collect();
    match order {
        PinnedOrder::Manual => {}
        PinnedOrder::Name => {
            idx.sort_by_key(|&i| pinned[i].name.trim().to_lowercase());
        }
        PinnedOrder::Category => {
            idx.sort_by_key(|&i| {
                (
                    category_rank(&category_of(&pinned[i])),
                    pinned[i].name.trim().to_lowercase(),
                )
            });
        }
    }
    idx
}

/// Move o item da posição `from` para a posição `to`, empurrando os demais.
pub fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() || from == to {
        return false;
    }
    let item = items.remove(from);
    items.insert(to, item);
    true
}

#[cfg(test)]
mod order_tests {
    use super::*;

    fn app(name: &str) -> PinnedApp {
        PinnedApp { name: name.into(), icon: String::new(), exec: name.to_lowercase(), separator: false }
    }

    #[test]
    fn sorts_manual_name_and_category() {
        let pinned = vec![app("Spotify"), app("dolphin"), app("Chrome"), app("Konsole")];
        let cat = |a: &PinnedApp| match a.name.to_lowercase().as_str() {
            "spotify" => "Multimídia".to_string(),
            "chrome" => "Internet/Rede".to_string(),
            _ => "Sistema".to_string(),
        };
        let names = |order| pinned_display_order(&pinned, order, cat).iter().map(|&i| pinned[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(PinnedOrder::Manual), ["Spotify", "dolphin", "Chrome", "Konsole"]);
        assert_eq!(names(PinnedOrder::Name), ["Chrome", "dolphin", "Konsole", "Spotify"]);
        assert_eq!(names(PinnedOrder::Category), ["Chrome", "Spotify", "dolphin", "Konsole"]);
    }

    #[test]
    fn maps_desktop_categories_to_portuguese_buckets() {
        assert_eq!(category_bucket("Network;FileTransfer;Game;"), "Jogos");
        assert_eq!(category_bucket("Office;Finance;"), "Escritório");
        assert_eq!(category_bucket("Network;WebBrowser;"), "Internet/Rede");
        assert_eq!(category_bucket("AudioVideo;Player;"), "Multimídia");
        assert_eq!(category_bucket("Graphics;"), "Gráficos");
        assert_eq!(category_bucket("Development;IDE;"), "Desenvolvimento");
        assert_eq!(category_bucket("Utility;"), "Utilitários");
        assert_eq!(category_bucket("System;FileManager;"), "Sistema");
        assert_eq!(category_bucket(""), "Outros");
        assert_eq!(category_bucket("jogos"), "Jogos");
    }

    #[test]
    fn move_item_reorders_both_directions() {
        let mut v = vec!["a", "b", "c", "d"];
        assert!(move_item(&mut v, 0, 2));
        assert_eq!(v, ["b", "c", "a", "d"]);
        assert!(move_item(&mut v, 3, 0));
        assert_eq!(v, ["d", "b", "c", "a"]);
        assert!(!move_item(&mut v, 1, 1));
        assert!(!move_item(&mut v, 9, 0));
        assert_eq!(v, ["d", "b", "c", "a"]);
    }

    #[test]
    fn old_config_without_new_fields_still_loads() {
        let text = "[[pinned]]\nname = \"Dolphin\"\nicon = \"system-file-manager\"\nexec = \"dolphin\"\n";
        let cfg: Config = toml::from_str(text).unwrap();
        assert_eq!(cfg.pinned_order, PinnedOrder::Manual);
        assert!(cfg.custom_apps.is_empty());
        assert_eq!(cfg.pinned.len(), 1);
    }

    #[test]
    fn custom_shortcuts_round_trip() {
        let mut cfg = Config::default();
        cfg.pinned_order = PinnedOrder::Category;
        cfg.custom_apps.push(CustomApp {
            id: "barra-atalho-backup".into(),
            name: "Backup".into(),
            exec: "\"/home/u/Meus Scripts/backup.sh\"".into(),
            icon: "/home/u/ícones/backup.png".into(),
            category: "Sistema".into(),
        });
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, cfg);
        let no_cat: CustomApp = toml::from_str("id='a'\nname='A'\nexec='a'").unwrap();
        assert_eq!(no_cat.category, "Outros");
    }
}

#[cfg(test)]
mod border_tests {
    use super::*;

    #[test]
    fn border_width_defaults_to_one_for_old_configs() {
        assert_eq!(Config::default().appearance.border_width, 1);
        let cfg: Config = toml::from_str("[appearance]\nopacity = 0.5\n").unwrap();
        assert_eq!(cfg.appearance.border_width, 1);
        let cfg: Config = toml::from_str("[appearance]\nborder_width = 3\n").unwrap();
        assert_eq!(cfg.appearance.border_width, 3);
        let mut cfg = Config::default();
        cfg.appearance.border_width = 40;
        assert_eq!(cfg.clone().sanitized().appearance.border_width, MAX_BORDER_WIDTH);
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert!(text.contains("border_width"));
    }
}

#[cfg(test)]
mod border_opacity_tests {
    use super::*;

    #[test]
    fn border_opacity_defaults_to_delicate_and_is_clamped() {
        assert_eq!(Config::default().appearance.border_opacity, 0.15);
        let cfg: Config = toml::from_str("[appearance]\nborder_width = 2\n").unwrap();
        assert_eq!(cfg.appearance.border_opacity, 0.15);
        let cfg: Config = toml::from_str("[appearance]\nborder_opacity = 0.4\n").unwrap();
        assert_eq!(cfg.appearance.border_opacity, 0.4);
        let mut cfg = Config::default();
        cfg.appearance.border_opacity = 0.0;
        assert_eq!(cfg.clone().sanitized().appearance.border_opacity, 0.05);
        cfg.appearance.border_opacity = 3.0;
        assert_eq!(cfg.clone().sanitized().appearance.border_opacity, 1.0);
        cfg.appearance.border_opacity = f64::NAN;
        assert_eq!(cfg.clone().sanitized().appearance.border_opacity, 0.15);
        assert!(toml::to_string_pretty(&cfg).unwrap().contains("border_opacity"));
    }
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    #[test]
    fn preset_names_round_trip_and_old_configs_are_custom() {
        for (preset, name) in [
            (DockPreset::Custom, format!("\"{}\"", "custom")),
            (DockPreset::Fruit27, format!("\"{}\"", "fruit-27")),
            (DockPreset::FruitMavericks, format!("\"{}\"", "fruit-mavericks")),
            (DockPreset::FruitSequoia, format!("\"{}\"", "fruit-sequoia")),
        ] {
            assert_eq!(toml::Value::try_from(preset).unwrap().to_string(), name);
        }
        let cfg: Config = toml::from_str("[appearance]\nopacity = 0.5\n").unwrap();
        assert_eq!(cfg.appearance.preset, DockPreset::Custom);
        let cfg: Config = toml::from_str(r#"[appearance]
preset = "fruit-mavericks"
"#).unwrap();
        assert_eq!(cfg.appearance.preset, DockPreset::FruitMavericks);
        assert_eq!(DockPreset::FruitMavericks.label(), "Fruit Mavericks");
    }

    #[test]
    fn applying_a_preset_keeps_icon_size_and_zoom() {
        let mut a = Appearance::default();
        a.icon_size = 60;
        a.zoom_max = 90;
        a.preview_scale = 40;
        DockPreset::FruitSequoia.apply_to(&mut a);
        assert_eq!((a.corner_radius, a.border_width, a.margin_bottom), (18, 1, 8));
        assert_eq!((a.icon_size, a.zoom_max, a.preview_scale), (60, 90, 40));
        let before = a.clone();
        DockPreset::Custom.apply_to(&mut a);
        assert_eq!(a, before);
        DockPreset::FruitMavericks.apply_to(&mut a);
        assert_eq!(a.border_width, 0);
        DockPreset::Fruit27.apply_to(&mut a);
        assert_eq!(a.corner_radius, 24);
    }
}

#[cfg(test)]
mod corrupt_config_tests {
    use super::*;

    fn backups(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| {
                        let n = n.to_string_lossy();
                        n.starts_with("config.toml.corrupt-") && n.ends_with(".bak")
                    })
                    .unwrap_or(false)
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn unreadable_config_is_backed_up_before_overwrite_and_saves_are_atomic() {
        let dir = std::env::temp_dir().join(format!(
            "marcilio-dock-corrupt-test-{}-{}",
            std::process::id(),
            chrono_stamp()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");

        // Ilegível: marca, e a gravação preserva o conteúdo original.
        let broken = "[appearance\nopacity = 1";
        fs::write(&path, broken).unwrap();
        assert!(toml::from_str::<Config>(broken).is_err());
        mark_corrupt(true);
        let cfg = Config::default().sanitized();
        cfg.save_to(&path).unwrap();
        let b = backups(&dir);
        assert_eq!(b.len(), 1);
        assert_eq!(fs::read_to_string(&b[0]).unwrap(), broken);
        assert!(toml::from_str::<Config>(&fs::read_to_string(&path).unwrap()).is_ok());
        assert!(!path.with_extension("toml.tmp").exists());
        assert!(!corrupt_pending());

        // Gravação normal depois disso não cria novas cópias.
        cfg.save_to(&path).unwrap();
        assert_eq!(backups(&dir).len(), 1);

        // Segunda corrupção no mesmo segundo ganha nome próprio.
        fs::write(&path, broken).unwrap();
        mark_corrupt(true);
        cfg.save_to(&path).unwrap();
        assert_eq!(backups(&dir).len(), 2);
        assert!(backups(&dir).iter().all(|p| fs::read_to_string(p).unwrap() == broken));
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod new_preset_tests {
    use super::*;

    #[test]
    fn new_presets_serialize_with_exact_names_and_round_trip() {
        for (preset, name) in [
            (DockPreset::BlackPiano, "black-piano"),
            (DockPreset::JanelaBlue, "janela-blue"),
            (DockPreset::JanelaOliva, "janela-oliva"),
        ] {
            assert_eq!(toml::Value::try_from(preset).unwrap().to_string(), format!("\"{name}\""));
            assert_eq!(preset.label(), name);
            let text = format!("[appearance]\npreset = \"{name}\"\n");
            let cfg: Config = toml::from_str(&text).unwrap();
            assert_eq!(cfg.appearance.preset, preset);
            assert!(DockPreset::ALL.contains(&preset));
        }
    }

    #[test]
    fn new_presets_have_no_dock_outline() {
        for preset in [DockPreset::BlackPiano, DockPreset::JanelaBlue, DockPreset::JanelaOliva] {
            let mut a = Appearance::default();
            a.icon_size = 50;
            preset.apply_to(&mut a);
            assert_eq!(a.border_width, 0, "{preset:?}");
            assert_eq!(a.icon_size, 50);
        }
    }
}

/// Grava a configuração atual em path de forma atômica (arquivo temporário + rename).
pub fn export_config(cfg: &Config, path: &Path) -> Result<(), String> {
    let text = toml::to_string_pretty(cfg).map_err(|err| err.to_string())?;
    let tmp = path.with_extension("toml.export-tmp");
    fs::write(&tmp, text).map_err(|err| format!("não gravei {}: {err}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        format!("não gravei {}: {err}", path.display())
    })
}

/// Lê e valida um arquivo TOML de configuração. Não altera nada em disco.
pub fn import_config(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path)
        .map_err(|err| format!("não consegui ler {}: {err}", path.display()))?;
    let value: toml::Value = toml::from_str(&text).map_err(|err| format!("TOML inválido: {err}"))?;
    let table = value
        .as_table()
        .ok_or_else(|| "o arquivo não é uma configuração da dock".to_string())?;
    let known = ["behavior", "appearance", "tray", "launcher", "pinned", "custom_apps", "pinned_order"];
    if !known.iter().any(|key| table.contains_key(*key)) {
        return Err("o arquivo não parece ser um config.toml da Marcilio Dock".to_string());
    }
    toml::from_str::<Config>(&text)
        .map(Config::sanitized)
        .map_err(|err| format!("configuração inválida: {err}"))
}

#[cfg(test)]
mod export_import_tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "marcilio-dock-{name}-{}-{:?}.toml",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    #[test]
    fn export_then_import_round_trip() {
        let mut cfg = Config::default();
        cfg.appearance.icon_size = 52;
        cfg.pinned.push(PinnedApp { name: "Firefox".into(), icon: "firefox".into(), exec: "firefox".into(), separator: false });
        cfg.custom_apps.push(CustomApp {
            id: "barra-atalho-x".into(),
            name: "X".into(),
            exec: "/opt/x".into(),
            icon: "x".into(),
            category: "Outros".into(),
        });
        let path = temp("export");
        export_config(&cfg, &path).unwrap();
        assert!(!path.with_extension("toml.export-tmp").exists());
        let imported = import_config(&path).unwrap();
        assert_eq!(imported, cfg.clone().sanitized());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn invalid_import_returns_error_and_keeps_files() {
        let current = temp("current");
        let cfg = Config::default();
        export_config(&cfg, &current).unwrap();
        let before = fs::read_to_string(&current).unwrap();

        let bad = temp("bad");
        fs::write(&bad, "appearance = [não é toml").unwrap();
        assert!(import_config(&bad).is_err());

        let unrelated = temp("unrelated");
        fs::write(&unrelated, "titulo = \"outra coisa\"\n").unwrap();
        assert!(import_config(&unrelated).is_err());

        let wrong_type = temp("wrongtype");
        fs::write(&wrong_type, "[appearance]\nicon_size = \"grande\"\n").unwrap();
        assert!(import_config(&wrong_type).is_err());

        assert!(import_config(&temp("missing")).is_err());
        assert_eq!(fs::read_to_string(&current).unwrap(), before);
        for p in [current, bad, unrelated, wrong_type] {
            let _ = fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod janela_metal_98_tests {
    use super::*;

    #[test]
    fn janela_metal_and_98_serialize_and_are_listed() {
        for (preset, name) in [(DockPreset::JanelaMetal, "janela-metal"), (DockPreset::Janela98, "janela-98")] {
            assert!(DockPreset::ALL.contains(&preset));
            assert_eq!(preset.label(), name);
            let text = toml::to_string(&Appearance { preset, ..Appearance::default() }).unwrap();
            assert!(text.contains(&format!("preset = \"{name}\"")), "{text}");
            let back: Appearance = toml::from_str(&text).unwrap();
            assert_eq!(back.preset, preset);
            let mut a = Appearance::default();
            preset.apply_to(&mut a);
            assert_eq!((a.corner_radius, a.border_width, a.margin_bottom), (0, 0, 0));
            assert!(a.blur, "a predefinição não desliga o glass");
        }
        let cfg: Config = toml::from_str("[appearance]\npreset = \"janela-98\"\n").unwrap();
        assert_eq!(cfg.appearance.preset, DockPreset::Janela98);
        let cfg: Config = toml::from_str("[appearance]\npreset = \"janela-metal\"\n").unwrap();
        assert_eq!(cfg.appearance.preset, DockPreset::JanelaMetal);
    }
}

#[cfg(test)]
mod position_tests {
    use super::*;

    #[test]
    fn position_defaults_to_bottom_for_old_configs() {
        let cfg: Config = toml::from_str("[behavior]\nmode = \"dodge\"\n").unwrap();
        assert_eq!(cfg.behavior.position, DockPosition::Bottom);
        assert_eq!(Behavior::default().position, DockPosition::Bottom);
        assert!(!DockPosition::Bottom.is_vertical());
        assert!(DockPosition::Left.is_vertical() && DockPosition::Right.is_vertical());
    }

    #[test]
    fn position_round_trips_lowercase() {
        for (pos, name) in [(DockPosition::Bottom, "bottom"), (DockPosition::Left, "left"), (DockPosition::Right, "right")] {
            let mut b = Behavior::default();
            b.position = pos;
            let text = toml::to_string(&b).unwrap();
            assert!(text.contains(&format!("position = \"{name}\"")), "{text}");
            let back: Behavior = toml::from_str(&text).unwrap();
            assert_eq!(back.position, pos);
            assert_eq!(pos.label(), match pos { DockPosition::Bottom => "Inferior", DockPosition::Left => "Esquerda", DockPosition::Right => "Direita" });
        }
        let cfg: Config = toml::from_str("[behavior]\nposition = \"right\"\n").unwrap();
        assert_eq!(cfg.behavior.position, DockPosition::Right);
    }
}

impl Appearance {
    fn scaled(&self, value: i32) -> i32 {
        ((value as f64) * f64::from(self.dock_scale.clamp(MIN_DOCK_SCALE, MAX_DOCK_SCALE)) / 100.0)
            .round() as i32
    }

    /// Tamanho dos ícones já multiplicado pelo tamanho geral da dock.
    pub fn effective_icon_size(&self) -> i32 {
        self.scaled(self.icon_size).max(12)
    }

    /// Zoom máximo já multiplicado pelo tamanho geral da dock.
    pub fn effective_zoom_max(&self) -> i32 {
        self.scaled(self.zoom_max).max(self.effective_icon_size())
    }

    /// Fator do tamanho geral (1.0 = 100%).
    pub fn dock_scale_factor(&self) -> f64 {
        f64::from(self.dock_scale.clamp(MIN_DOCK_SCALE, MAX_DOCK_SCALE)) / 100.0
    }
}

#[cfg(test)]
mod dock_scale_tests {
    use super::*;

    #[test]
    fn dock_scale_defaults_to_100_and_is_clamped() {
        let cfg: Config = toml::from_str("[appearance]\nicon_size = 46\n").unwrap();
        assert_eq!(cfg.appearance.dock_scale, 100);
        assert_eq!(cfg.appearance.effective_icon_size(), 46);
        let mut cfg = Config::default();
        cfg.appearance.dock_scale = 500;
        assert_eq!(cfg.sanitized().appearance.dock_scale, MAX_DOCK_SCALE);
        let mut cfg = Config::default();
        cfg.appearance.dock_scale = 10;
        assert_eq!(cfg.sanitized().appearance.dock_scale, MIN_DOCK_SCALE);
    }

    #[test]
    fn dock_scale_scales_icons_and_zoom_proportionally() {
        let mut a = Appearance::default();
        a.icon_size = 50;
        a.zoom_max = 60;
        a.dock_scale = 80;
        assert_eq!(a.effective_icon_size(), 40);
        assert_eq!(a.effective_zoom_max(), 48);
        a.dock_scale = 140;
        assert_eq!(a.effective_icon_size(), 70);
        let text = toml::to_string(&a).unwrap();
        let back: Appearance = toml::from_str(&text).unwrap();
        assert_eq!(back.dock_scale, 140);
    }

    #[test]
    fn presets_do_not_change_dock_scale() {
        for preset in DockPreset::ALL {
            let mut a = Appearance::default();
            a.dock_scale = 75;
            preset.apply_to(&mut a);
            assert_eq!(a.dock_scale, 75, "{preset:?}");
        }
    }
}

#[cfg(test)]
mod upgrade_config_tests {
    use super::*;

    #[test]
    fn background_color_sanitizes_and_parses() {
        assert_eq!(sanitize_hex_color("#AABBCC"), "#aabbcc");
        assert_eq!(sanitize_hex_color("  #f0a  "), "#ff00aa");
        assert_eq!(sanitize_hex_color("123456"), "#123456");
        assert_eq!(sanitize_hex_color("not-a-color"), DEFAULT_BACKGROUND_COLOR);
        assert_eq!(sanitize_hex_color("#12345"), DEFAULT_BACKGROUND_COLOR);
        assert_eq!(parse_hex_rgb("#ff8000"), Some((255, 128, 0)));
        assert_eq!(parse_hex_rgb("xyz"), None);

        let mut cfg = Config::default();
        cfg.appearance.background_color = "invalid".to_string();
        assert_eq!(cfg.sanitized().appearance.background_color, DEFAULT_BACKGROUND_COLOR);
    }

    #[test]
    fn manual_separator_serde_and_ordering() {
        let mut cfg = Config::default();
        cfg.pinned = vec![
            PinnedApp { name: "B".into(), icon: String::new(), exec: "b".into(), separator: false },
            PinnedApp::separator(),
            PinnedApp { name: "A".into(), icon: String::new(), exec: "a".into(), separator: false },
        ];
        let toml_text = toml::to_string_pretty(&cfg).unwrap();
        assert!(toml_text.contains("separator = true"));
        let back: Config = toml::from_str(&toml_text).unwrap();
        assert_eq!(back.pinned.len(), 3);
        assert!(!back.pinned[0].is_separator());
        assert!(back.pinned[1].is_separator());
        assert!(!back.pinned[2].is_separator());

        // Manual preserva separador; Nome/Categoria ignoram separadores.
        assert_eq!(pinned_display_order(&back.pinned, PinnedOrder::Manual, |_| "Outros".into()), vec![0, 1, 2]);
        assert_eq!(pinned_display_order(&back.pinned, PinnedOrder::Name, |_| "Outros".into()), vec![2, 0]);
        assert_eq!(pinned_display_order(&back.pinned, PinnedOrder::Category, |_| "Outros".into()), vec![2, 0]);
    }

    #[test]
    fn pinned_folders_default_empty_and_roundtrip() {
        let old_cfg: Config = toml::from_str("").unwrap();
        assert!(old_cfg.pinned_folders.is_empty());

        let mut cfg = Config::default();
        cfg.pinned_folders.push(PinnedFolder {
            name: "Downloads".into(),
            path: "/tmp/downloads".into(),
            icon: "folder-download".into(),
        });
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.pinned_folders, cfg.pinned_folders);
    }

    #[test]
    fn migrates_legacy_barra_fedora_config_without_overwriting() {
        let base = std::env::temp_dir().join(format!("marcilio-dock-mig-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let legacy_dir = base.join(crate::identity::LEGACY_CONFIG_DIR);
        let new_dir = base.join(crate::identity::CONFIG_DIR);
        fs::create_dir_all(&legacy_dir).unwrap();
        let legacy_file = legacy_dir.join("config.toml");
        let new_file = new_dir.join("config.toml");
        fs::write(&legacy_file, "[appearance]
opacity = 0.77
").unwrap();

        migrate_legacy_config(&new_file);
        assert!(new_file.is_file());
        assert!(fs::read_to_string(&new_file).unwrap().contains("0.77"));

        // Nunca sobrescreve arquivo já existente.
        fs::write(&new_file, "[appearance]
opacity = 0.42
").unwrap();
        migrate_legacy_config(&new_file);
        assert!(fs::read_to_string(&new_file).unwrap().contains("0.42"));

        let _ = fs::remove_dir_all(&base);
    }
}
