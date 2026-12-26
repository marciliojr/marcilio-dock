use std::collections::HashMap;
use std::fs;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gtk::prelude::*;

/// Expande "~/" para a pasta pessoal.
pub fn expand_path(spec: &str) -> PathBuf {
    let spec = spec.trim();
    if let Some(rest) = spec.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    if spec == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(spec)
}

/// O valor parece um caminho de arquivo, e não um nome de tema.
pub fn looks_like_path(spec: &str) -> bool {
    let spec = spec.trim();
    spec.starts_with('/') || spec.starts_with("~/") || spec.starts_with("file://")
}

const IMAGE_EXTENSIONS: [&str; 6] = ["png", "svg", "webp", "jpg", "jpeg", "ico"];

/// Caminho de imagem existente apontado pelo valor salvo, se houver.
pub fn custom_image(spec: &str) -> Option<PathBuf> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    let spec = spec.strip_prefix("file://").unwrap_or(spec);
    if !(spec.starts_with('/') || spec.starts_with("~/")) {
        return None;
    }
    let path = expand_path(spec);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    if path.is_file() && IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        Some(path)
    } else {
        None
    }
}

/// Mostra um arquivo de imagem já reduzido ao tamanho do ícone (o dobro, para
/// telas em escala 2). Um PNG de 512×512 não fica inteiro na memória.
/// SVG é desenhado nesse tamanho, então continua nítido. Se a leitura falhar,
/// volta ao carregamento padrão do GTK.
fn set_file_icon(image: &gtk::Image, path: &Path, size: i32) {
    let px = size.max(1) * 2;
    match gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, px, px, true) {
        Ok(pixbuf) => image.set_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf))),
        Err(_) => image.set_from_file(Some(path)),
    }
}

/// Ícone salvo de um app fixado: arquivo de imagem, nome do tema ou,
/// se estiver vazio, o ícone que o lançador usa.
pub fn image_for_pinned(icon: &str, fallback: &str, size: i32) -> gtk::Image {
    if let Some(path) = custom_image(icon) {
        let image = gtk::Image::builder().pixel_size(size).build();
        set_file_icon(&image, &path, size);
        return image;
    }
    let icon = icon.trim();
    if !icon.is_empty() && !looks_like_path(icon) {
        let image = gtk::Image::builder().pixel_size(size).build();
        set_theme_icon(&image, icon);
        return image;
    }
    image_for("", fallback, size)
}

/// Ícone que o lançador do sistema usa para essa janela.
pub fn image_for(app_id: &str, themed: &str, size: i32) -> gtk::Image {
    let name = choose(app_id, themed, catalog());
    let image = gtk::Image::builder().pixel_size(size).build();
    if Path::new(&name).is_file() {
        set_file_icon(&image, Path::new(&name), size);
    } else {
        set_theme_icon(&image, &name);
    }
    image
}

/// Mostra um ícone do tema em versão colorida.
///
/// `gtk::Image::set_icon_name` segue o estilo de ícone do tema GTK. O Breeze
/// pede ícones simbólicos, então "vlc" virava o contorno `vlc-symbolic`
/// pintado com a cor do texto (#232629), quase invisível na dock escura.
/// Além disso, com 44 px o Breeze entrega as variantes 22@2x de "user-trash"
/// e "user-desktop", que são desenhos escuros de uma cor só.
/// Aqui o ícone é buscado como figura comum (sem forçar simbólico) e, se o
/// arquivo for um desenho escuro de uma cor só, usa a versão maior e colorida.
pub fn set_theme_icon(image: &gtk::Image, name: &str) {
    if let Some(paintable) = color_paintable(name, image.pixel_size().max(16)) {
        image.set_paintable(Some(&paintable));
    } else {
        image.set_icon_name(Some(name));
    }
}

fn color_paintable(name: &str, size: i32) -> Option<gtk::gdk::Paintable> {
    let key = (name.to_string(), size);
    if let Some(paintable) = ICON_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return Some(paintable);
    }
    let paintable = lookup_color_paintable(name, size)?;
    ICON_CACHE.with(|cache| {
        cache.borrow_mut().insert(key, paintable.clone());
    });
    Some(paintable)
}

thread_local! {
    static ICON_CACHE: RefCell<HashMap<(String, i32), gtk::gdk::Paintable>> =
        RefCell::new(HashMap::new());
}

fn lookup_color_paintable(name: &str, size: i32) -> Option<gtk::gdk::Paintable> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let lookup = |size: i32| {
        theme.lookup_icon(
            name,
            &[],
            size,
            1,
            gtk::TextDirection::Ltr,
            gtk::IconLookupFlags::empty(),
        )
    };
    let first = lookup(size);
    if !is_dark_monochrome(&first) {
        return Some(first.upcast());
    }
    for bigger in [48, 64, 96, 128, 256] {
        if bigger <= size {
            continue;
        }
        let candidate = lookup(bigger);
        if !is_dark_monochrome(&candidate) {
            return Some(candidate.upcast());
        }
    }
    Some(first.upcast())
}

/// Ícone simbólico ou SVG pintado só com a cor do texto do tema.
fn is_dark_monochrome(paintable: &gtk::IconPaintable) -> bool {
    let Some(path) = paintable.file().and_then(|file| file.path()) else {
        return false;
    };
    let text = path.to_string_lossy();
    if text.contains("-symbolic") {
        return true;
    }
    if !text.ends_with(".svg") {
        return false;
    }
    let Ok(svg) = fs::read_to_string(&path) else {
        return false;
    };
    svg_is_dark_monochrome(&svg)
}

fn svg_is_dark_monochrome(svg: &str) -> bool {
    let uses_text_color = svg.contains("currentColor") || svg.contains("ColorScheme-Text");
    if !uses_text_color || svg.contains("ColorScheme-Accent") || svg.contains("Gradient") {
        return false;
    }
    // Tem cor própria além de preto, branco e cinzas?
    !svg_has_own_color(svg)
}

fn svg_has_own_color(svg: &str) -> bool {
    let bytes = svg.as_bytes();
    let mut i = 0;
    while let Some(pos) = svg[i..].find('#') {
        let start = i + pos + 1;
        let hex: String = bytes[start..]
            .iter()
            .take(6)
            .take_while(|b| b.is_ascii_hexdigit())
            .map(|b| *b as char)
            .collect();
        i = start;
        let rgb = match hex.len() {
            6 => [
                u8::from_str_radix(&hex[0..2], 16).unwrap_or(0),
                u8::from_str_radix(&hex[2..4], 16).unwrap_or(0),
                u8::from_str_radix(&hex[4..6], 16).unwrap_or(0),
            ],
            3 => [
                u8::from_str_radix(&hex[0..1], 16).unwrap_or(0) * 17,
                u8::from_str_radix(&hex[1..2], 16).unwrap_or(0) * 17,
                u8::from_str_radix(&hex[2..3], 16).unwrap_or(0) * 17,
            ],
            _ => continue,
        };
        let max = *rgb.iter().max().unwrap();
        let min = *rgb.iter().min().unwrap();
        if max - min > 24 {
            return true;
        }
    }
    false
}

/// Ícone do botão de launcher: o salvo, ou a logo do Fedora.
const FEDORA_JANELA_BLUE_SVG: &[u8] = include_bytes!("../../assets/fedora-janela-blue.svg");
const FEDORA_JANELA_OLIVA_SVG: &[u8] = include_bytes!("../../assets/fedora-janela-oliva.svg");
const FEDORA_JANELA_METAL_SVG: &[u8] = include_bytes!("../../assets/fedora-janela-metal.svg");
const FEDORA_JANELA_98_SVG: &[u8] = include_bytes!("../../assets/fedora-janela-98.svg");

/// Logo do Fedora própria de cada predefinição "janela-*".
pub fn preset_logo_svg(preset: crate::config::DockPreset) -> Option<&'static [u8]> {
    use crate::config::DockPreset::*;
    match preset {
        JanelaBlue => Some(FEDORA_JANELA_BLUE_SVG),
        JanelaOliva => Some(FEDORA_JANELA_OLIVA_SVG),
        JanelaMetal => Some(FEDORA_JANELA_METAL_SVG),
        Janela98 => Some(FEDORA_JANELA_98_SVG),
        _ => None,
    }
}

/// O ícone salvo é o padrão (vazio ou uma logo do Fedora), não uma escolha
/// própria do usuário.
pub fn is_default_launcher_icon(icon: &str) -> bool {
    let icon = icon.trim();
    icon.is_empty()
        || matches!(
            icon,
            crate::launcher::DEFAULT_ICON | "fedora-logo-sprite" | "start-here" | "start-here-kde"
        )
}

/// Logo do Fedora da predefinição, embutida no binário.
pub fn preset_launcher_image(svg: &'static [u8], size: i32) -> gtk::Image {
    let image = gtk::Image::builder().pixel_size(size).build();
    let bytes = glib::Bytes::from_static(svg);
    match svg_texture(&bytes, size) {
        Some(texture) => image.set_paintable(Some(&texture)),
        None => {
            tracing::warn!("não foi possível carregar a logo da predefinição");
            return default_launcher_image(size);
        }
    }
    image
}

/// Renderiza o SVG no tamanho pedido (nítido em qualquer escala).
fn svg_texture(bytes: &glib::Bytes, size: i32) -> Option<gtk::gdk::Texture> {
    use gtk::gdk_pixbuf::Pixbuf;
    let px = size.max(1) * 2;
    let stream = gtk::gio::MemoryInputStream::from_bytes(bytes);
    let pixbuf = Pixbuf::from_stream_at_scale(&stream, px, px, true, gtk::gio::Cancellable::NONE).ok()?;
    Some(gtk::gdk::Texture::for_pixbuf(&pixbuf))
}

/// Ícone do launcher considerando a predefinição: janela-blue usa a logo
/// com o "f" verde quando o usuário não escolheu um ícone próprio.
pub fn launcher_image_for(icon: &str, size: i32, preset: crate::config::DockPreset) -> gtk::Image {
    if let Some(svg) = preset_logo_svg(preset) {
        if is_default_launcher_icon(icon) {
            return preset_launcher_image(svg, size);
        }
    }
    launcher_image(icon, size)
}

pub fn launcher_image(icon: &str, size: i32) -> gtk::Image {
    let icon = icon.trim();
    if !icon.is_empty() {
        return image_for_pinned(icon, crate::launcher::DEFAULT_ICON, size);
    }
    default_launcher_image(size)
}

/// Logo do Fedora do tema; se não houver, o ícone "start-here".
pub fn default_launcher_image(size: i32) -> gtk::Image {
    let image = gtk::Image::builder().pixel_size(size).build();
    if theme_has(crate::launcher::DEFAULT_ICON) {
        set_theme_icon(&image, crate::launcher::DEFAULT_ICON);
        return image;
    }
    set_theme_icon(&image, "start-here");
    image
}

fn theme_has(name: &str) -> bool {
    let Some(display) = gtk::gdk::Display::default() else {
        return false;
    };
    gtk::IconTheme::for_display(&display).has_icon(name)
}

/// Mostra um ícone simbólico da bandeja (Wi-Fi, som, bateria) em branco.
///
/// Os simbólicos do Breeze usam `fill:currentColor` com `color:#232629` no
/// próprio SVG e o GTK carrega o arquivo sem tratar como simbólico, então o
/// `color` do CSS não os repinta. Aqui o SVG do tema é lido, todas as cores
/// viram branco (mantendo as opacidades, como as ondas fracas do sinal) e é
/// carregado direto como textura. Se o arquivo não for um SVG, volta ao
/// comportamento normal.
pub fn set_white_symbolic(image: &gtk::Image, name: &str, size: i32) {
    if let Some(texture) = cached_white(name, size) {
        image.set_paintable(Some(&texture));
    } else {
        image.set_icon_name(Some(name));
    }
}

thread_local! {
    static WHITE_CACHE: RefCell<HashMap<(String, i32), gtk::gdk::Texture>> = RefCell::new(HashMap::new());
}

/// Textura branca do ícone, reaproveitada entre atualizações e monitores.
fn cached_white(name: &str, size: i32) -> Option<gtk::gdk::Texture> {
    let key = (name.to_string(), size);
    if let Some(texture) = WHITE_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(texture);
    }
    let texture = white_texture(name, size)?;
    WHITE_CACHE.with(|c| c.borrow_mut().insert(key, texture.clone()));
    Some(texture)
}

fn white_texture(name: &str, size: i32) -> Option<gtk::gdk::Texture> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let paintable = theme.lookup_icon(
        name,
        &[],
        size,
        1,
        gtk::TextDirection::Ltr,
        gtk::IconLookupFlags::FORCE_SYMBOLIC,
    );
    let path = paintable.file().and_then(|file| file.path())?;
    if path.extension().and_then(|e| e.to_str()) != Some("svg") {
        return None;
    }
    let svg = fs::read_to_string(&path).ok()?;
    let white = whiten_svg(&svg);
    render_svg_at(&white, size).or_else(|| {
        gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(white.into_bytes())).ok()
    })
}

/// Desenha o SVG já no tamanho pedido (em vez do tamanho nativo de 16 px do
/// Breeze, que o GTK depois ampliaria e deixaria borrado/acinzentado).
fn render_svg_at(svg: &str, size: i32) -> Option<gtk::gdk::Texture> {
    use gtk::gdk::gdk_pixbuf::{prelude::PixbufLoaderExt, PixbufLoader};
    let loader = PixbufLoader::new();
    loader.set_size(size, size);
    loader.write(svg.as_bytes()).ok()?;
    loader.close().ok()?;
    let pixbuf = loader.pixbuf()?;
    Some(gtk::gdk::Texture::for_pixbuf(&pixbuf))
}

/// Troca `currentColor` e qualquer cor hexadecimal por branco.
fn whiten_svg(svg: &str) -> String {
    let out = svg.replace("currentColor", "#ffffff");
    let mut result = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_hexdigit() {
                j += 1;
            }
            let len = j - i - 1;
            if len == 3 || len == 6 || len == 8 {
                result.push_str("#ffffff");
                i = j;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

const DOCK_SETTINGS_SVG: &[u8] = include_bytes!("../../assets/dock-settings.svg");

/// Ícone próprio do botão "Personalizar a dock", embutido no binário.
/// Carrega o SVG como textura e desenha no tamanho pedido, nítido em qualquer escala.
pub fn dock_settings_image(size: i32) -> gtk::Image {
    let image = gtk::Image::builder().pixel_size(size).build();
    let bytes = glib::Bytes::from_static(DOCK_SETTINGS_SVG);
    match gtk::gdk::Texture::from_bytes(&bytes) {
        Ok(texture) => image.set_paintable(Some(&texture)),
        Err(err) => {
            tracing::warn!("não foi possível carregar assets/dock-settings.svg: {err}");
            set_theme_icon(&image, "preferences-system");
        }
    }
    image
}

fn choose(app_id: &str, themed: &str, catalog: &HashMap<String, Ranked>) -> String {
    for name in candidates(app_id, themed, catalog) {
        if name_is_usable(&name) {
            return name;
        }
    }
    "application-x-executable".to_string()
}

fn candidates(app_id: &str, themed: &str, catalog: &HashMap<String, Ranked>) -> Vec<String> {
    let mut names = Vec::new();
    push_unique(&mut names, lookup(catalog, app_id));
    push_unique(&mut names, lookup(catalog, themed));
    if let Some(base) = themed.strip_suffix("-symbolic") {
        push_unique(&mut names, lookup(catalog, base));
        push_unique(&mut names, Some(base.to_string()));
    }
    if !themed.is_empty() {
        push_unique(&mut names, Some(themed.to_string()));
    }
    if !app_id.is_empty() {
        push_unique(&mut names, Some(app_id.to_string()));
    }
    names
}

fn push_unique(names: &mut Vec<String>, name: Option<String>) {
    let Some(name) = name else {
        return;
    };
    if name.is_empty() || names.iter().any(|existing| existing == &name) {
        return;
    }
    names.push(name);
}

/// Procura a chave e apelidos conhecidos (steamwebhelper -> steam).
fn lookup(catalog: &HashMap<String, Ranked>, key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    let key = key.to_lowercase();
    let key = alias(&key).to_string();
    if let Some(hit) = catalog.get(&key) {
        return Some(hit.value.clone());
    }
    let tail = key.rsplit('.').next().unwrap_or(key.as_str());
    if tail != key {
        if let Some(hit) = catalog.get(tail) {
            return Some(hit.value.clone());
        }
    }
    None
}

/// Janelas cujo app_id não é o nome do aplicativo.
fn alias(key: &str) -> &str {
    match key {
        "steamwebhelper" => "steam",
        other => other,
    }
}

fn name_is_usable(name: &str) -> bool {
    if Path::new(name).is_file() {
        return true;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return !name.is_empty();
    };
    let theme = gtk::IconTheme::for_display(&display);
    let paintable = theme.lookup_icon(
        name,
        &[],
        48,
        1,
        gtk::TextDirection::Ltr,
        gtk::IconLookupFlags::empty(),
    );
    match paintable.file().and_then(|file| file.path()) {
        Some(path) => !path.to_string_lossy().contains("image-missing"),
        None => theme.has_icon(name),
    }
}

struct Catalogs {
    icons: HashMap<String, Ranked>,
    names: HashMap<String, Ranked>,
    execs: HashMap<String, Ranked>,
    categories: HashMap<String, String>,
}

fn catalog() -> &'static HashMap<String, Ranked> {
    &catalogs().icons
}

/// Nome que o lançador mostra para esse aplicativo.
pub fn app_label(app_id: &str, themed: &str) -> Option<String> {
    let names = &catalogs().names;
    lookup(names, app_id).or_else(|| lookup(names, themed))
}

pub fn icon_name(app_id: &str, themed: &str) -> String {
    choose(app_id, themed, catalog())
}

/// Comando do arquivo .desktop, sem os códigos %u e parecidos.
pub fn launch_command(app_id: &str, themed: &str) -> Option<String> {
    let execs = &catalogs().execs;
    lookup(execs, app_id).or_else(|| lookup(execs, themed))
}

fn catalogs() -> &'static Catalogs {
    static CATALOGS: OnceLock<Catalogs> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        let mut catalogs = Catalogs {
            icons: HashMap::new(),
            names: HashMap::new(),
            execs: HashMap::new(),
            categories: HashMap::new(),
        };
        for root in data_dirs() {
            let apps = root.join("applications");
            let _ = walk_desktop_files(&apps, &mut catalogs);
        }
        catalogs.categories = CATEGORIES.with(|c| c.borrow().clone());
        catalogs
    })
}

fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(home));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share"));
    }
    let extra = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for part in extra.split(':') {
        if !part.is_empty() {
            dirs.push(PathBuf::from(part));
        }
    }
    dirs
}

fn walk_desktop_files(dir: &Path, catalogs: &mut Catalogs) -> std::io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let _ = walk_desktop_files(&path, catalogs);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if let Some(name) = desktop_field(&text, "Name") {
            index_entry(&mut catalogs.names, &stem, &text, &name);
        }
        if let Some(icon) = desktop_icon(&text) {
            index_entry(&mut catalogs.icons, &stem, &text, &icon);
        }
        if let Some(exec) = desktop_field(&text, "Exec") {
            let command = clean_exec(&exec);
            if !command.is_empty() {
                index_entry(&mut catalogs.execs, &stem, &text, &command);
            }
        }
    }
    Ok(())
}

/// Prioridade de uma chave: o nome do próprio arquivo .desktop vale mais que
/// o StartupWMClass, que vale mais que o nome do executável. Assim o atalho
/// "RPG Maker MV.desktop" (Exec=steam steam://...) não rouba a chave "steam"
/// do steam.desktop, que era o motivo de a Steam ser fixada como outro app.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ranked {
    rank: u8,
    value: String,
}

const RANK_STEM: u8 = 0;
const RANK_WMCLASS: u8 = 1;
const RANK_BINARY: u8 = 2;

fn index_entry(catalog: &mut HashMap<String, Ranked>, stem: &str, text: &str, value: &str) {
    insert_ranked(catalog, stem.to_string(), RANK_STEM, value);
    // Ids completos como "org.kde.dolphin" também acham "dolphin.desktop"? Não:
    // só o nome do arquivo. Mas arquivos como "grana.me.desktop" têm ponto.
    if let Some(class) = desktop_field(text, "StartupWMClass") {
        insert_ranked(catalog, class.to_lowercase(), RANK_WMCLASS, value);
    }
    if let Some(exec) = desktop_field(text, "Exec") {
        if let Some(bin) = exec.split_whitespace().next() {
            let bin = Path::new(bin.trim_matches('"'))
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(bin)
                .to_lowercase();
            insert_ranked(catalog, bin, RANK_BINARY, value);
        }
    }
    if let Some(cats) = desktop_field(text, "Categories") {
        CATEGORIES.with(|c| {
            let mut c = c.borrow_mut();
            c.entry(stem.to_string()).or_insert_with(|| cats.clone());
            if let Some(class) = desktop_field(text, "StartupWMClass") {
                c.entry(class.to_lowercase()).or_insert_with(|| cats.clone());
            }
        });
    }
}

fn insert_ranked(catalog: &mut HashMap<String, Ranked>, key: String, rank: u8, value: &str) {
    if key.is_empty() || value.is_empty() {
        return;
    }
    match catalog.get(&key) {
        Some(existing) if existing.rank <= rank => {}
        _ => {
            catalog.insert(key, Ranked { rank, value: value.to_string() });
        }
    }
}

thread_local! {
    static CATEGORIES: std::cell::RefCell<HashMap<String, String>> = std::cell::RefCell::new(HashMap::new());
}

fn clean_exec(exec: &str) -> String {
    exec.split_whitespace()
        .filter(|part| !part.starts_with('%'))
        .collect::<Vec<_>>()
        .join(" ")
}


fn desktop_icon(text: &str) -> Option<String> {
    desktop_field(text, "Icon")
}

fn desktop_field(text: &str, field: &str) -> Option<String> {
    let mut in_entry = false;
    let prefix = format!("{field}=");
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line.eq_ignore_ascii_case("[Desktop Entry]");
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        if let Some(value) = line.strip_prefix(&prefix) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod monochrome_tests {
    use super::*;

    #[test]
    fn detects_breeze_small_dark_icons() {
        let trash = r##"<svg><style>.ColorScheme-Text { color:#232629; }</style>
          <path style="fill:currentColor" class="ColorScheme-Text" d="M 8 3"/></svg>"##;
        assert!(svg_is_dark_monochrome(trash));
    }

    #[test]
    fn keeps_colored_icons() {
        let trash48 = r##"<style>.ColorScheme-Accent { color:#3daee9; }</style>
          <path style="fill:#a7afb4"/><path style="fill:currentColor" class="ColorScheme-Accent"/>"##;
        assert!(!svg_is_dark_monochrome(trash48));
        let desktop = r##"<linearGradient id="g"><stop style="stop-color:#1abc9c"/></linearGradient>
          <path style="fill:url(#g)"/>"##;
        assert!(!svg_is_dark_monochrome(desktop));
        let folder = r##"<path style="fill:currentColor" class="ColorScheme-Text"/><path fill="#ff0000"/>"##;
        assert!(!svg_is_dark_monochrome(folder));
    }

    #[test]
    fn embedded_settings_icon_is_svg() {
        let svg = std::str::from_utf8(DOCK_SETTINGS_SVG).unwrap();
        assert!(svg.contains("<svg"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_catalog() -> HashMap<String, Ranked> {
        let mut catalog = HashMap::new();
        let text = "\
[Desktop Entry]
Exec=/usr/bin/vlc --started-from-file %U
Icon=vlc
";
        let icon = desktop_icon(text).unwrap();
        insert_ranked(&mut catalog, "vlc".into(), RANK_STEM, &icon);
        insert_ranked(&mut catalog, "vlc".into(), RANK_STEM, &icon);
        catalog
    }

    #[test]
    fn steam_desktop_file_wins_over_steam_games() {
        let mut execs = HashMap::new();
        let mut icons = HashMap::new();
        let game = "[Desktop Entry]\nName=RPG Maker MV\nExec=steam steam://rungameid/363890\nIcon=steam_icon_363890\n";
        let steam = "[Desktop Entry]\nName=Steam\nExec=/usr/bin/steam %U\nIcon=steam\n";
        for (stem, text) in [("rpg maker mv", game), ("steam", steam)] {
            index_entry(&mut execs, stem, text, &clean_exec(&desktop_field(text, "Exec").unwrap()));
            index_entry(&mut icons, stem, text, &desktop_icon(text).unwrap());
        }
        assert_eq!(lookup(&execs, "steam").as_deref(), Some("/usr/bin/steam"));
        assert_eq!(lookup(&execs, "steamwebhelper").as_deref(), Some("/usr/bin/steam"));
        assert_eq!(lookup(&icons, "steam").as_deref(), Some("steam"));
        assert_eq!(lookup(&icons, "rpg maker mv").as_deref(), Some("steam_icon_363890"));
    }

    #[test]
    fn resolves_grana_me_by_file_name_and_wm_class() {
        let mut execs = HashMap::new();
        let grana = "[Desktop Entry]\nName=grana.me\nExec=/home/u/Apps/GranaMe/grana-me-1.0.0.AppImage\nIcon=/home/u/Apps/GranaMe/grana-me.png\nStartupWMClass=GranaMe\n";
        index_entry(&mut execs, "grana.me", grana, &clean_exec(&desktop_field(grana, "Exec").unwrap()));
        for key in ["grana.me", "GranaMe", "graname"] {
            assert_eq!(
                lookup(&execs, key).as_deref(),
                Some("/home/u/Apps/GranaMe/grana-me-1.0.0.AppImage"),
                "{key}"
            );
        }
    }

    #[test]
    fn prefers_the_desktop_file_icon_over_a_symbolic_name() {
        let catalog = sample_catalog();
        let names = candidates("org.videolan.vlc", "vlc-symbolic", &catalog);
        assert_eq!(names.first().map(String::as_str), Some("vlc"));
    }

    #[test]
    fn reads_icon_only_from_the_desktop_entry_group() {
        let text = "\
[Desktop Action Foo]
Icon=wrong
[Desktop Entry]
Icon=vlc
";
        assert_eq!(desktop_icon(text).as_deref(), Some("vlc"));
    }
}

#[cfg(test)]
mod icon_spec_tests {
    use super::*;

    #[test]
    fn expands_home_and_detects_paths() {
        std::env::set_var("HOME", "/home/teste");
        assert_eq!(expand_path("~/Imagens/a.png"), PathBuf::from("/home/teste/Imagens/a.png"));
        assert_eq!(expand_path("/tmp/a.svg"), PathBuf::from("/tmp/a.svg"));
        assert!(looks_like_path("/tmp/a.svg"));
        assert!(looks_like_path("~/a.png"));
        assert!(!looks_like_path("firefox"));
    }

    #[test]
    fn custom_image_only_for_existing_image_files() {
        let dir = std::env::temp_dir().join(format!("barra-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("icone.PNG");
        std::fs::write(&png, b"x").unwrap();
        let txt = dir.join("icone.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert_eq!(custom_image(png.to_str().unwrap()), Some(png.clone()));
        assert_eq!(custom_image(&format!("file://{}", png.display())), Some(png.clone()));
        assert_eq!(custom_image(txt.to_str().unwrap()), None);
        assert_eq!(custom_image(dir.join("nao-existe.png").to_str().unwrap()), None);
        assert_eq!(custom_image("firefox"), None);
        assert_eq!(custom_image(""), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}


/// `Categories=` do arquivo .desktop que corresponde a essa chave
/// (nome do arquivo, StartupWMClass ou executável).
pub fn categories_for(key: &str) -> Option<String> {
    let key = key.trim().to_lowercase();
    if key.is_empty() {
        return None;
    }
    let c = &catalogs().categories;
    let key = alias(&key).to_string();
    {
        let c = c;
        if let Some(hit) = c.get(&key) {
            return Some(hit.clone());
        }
        let tail = key.rsplit('.').next().unwrap_or(&key);
        if tail != key {
            return c.get(tail).cloned();
        }
        None
    }
}

/// Comando .desktop e ícone .desktop associados a uma janela.
fn desktop_identity(app_id: &str, themed: &str) -> (Option<String>, Option<String>) {
    let c = catalogs();
    let exec = lookup(&c.execs, app_id).or_else(|| lookup(&c.execs, themed));
    let icon = lookup(&c.icons, app_id).or_else(|| lookup(&c.icons, themed));
    (exec, icon)
}

/// Comando inteiro normalizado: sem aspas, sem códigos de campo (%u, @@u, @@)
/// e em minúsculas. Comparar só o primeiro termo fazia todos os apps Flatpak
/// ("/usr/bin/flatpak run ...") parecerem o mesmo app, e a janela do Chrome
/// era ligada aos ícones fixados do DeckCraft e do GridCraft.
fn norm(value: &str) -> String {
    crate::exec::parse_exec(value)
        .into_iter()
        .filter(|part| !part.starts_with("@@"))
        .map(|part| part.trim_matches('"').to_lowercase())
        .collect::<Vec<_>>()
        .join(" ")
}

/// O comando .desktop da janela é o mesmo do app fixado? Iguais por inteiro,
/// ou só diferentes nos argumentos repassados ao app (o fixado pode ter sido
/// salvo sem "%u" ou com "--").
fn same_command(desktop_exec: &str, pinned_exec: &str) -> bool {
    let a = norm(desktop_exec);
    let b = norm(pinned_exec);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let strip = |s: &str| {
        s.split(' ')
            .filter(|p| *p != "--" && *p != "%f" && *p != "%u")
            .collect::<Vec<_>>()
            .join(" ")
    };
    strip(&a) == strip(&b)
}

/// O app fixado é o mesmo da janela? Além da comparação por nome
/// (`wm::same_app`), usa o arquivo .desktop da janela: o grana.me abre com
/// app_id "GranaMe", mas seu ícone é "grana-me.png" e o executável
/// "grana-me-...AppImage", então a comparação direta falhava e a janela
/// aparecia duplicada ao lado do ícone fixado.
pub fn pinned_matches_window(app: &crate::config::PinnedApp, window: &crate::wm::ClientWindow) -> bool {
    if app.is_separator() {
        return false;
    }
    if crate::wm::same_app(app, window) {
        return true;
    }
    let (exec, icon) = desktop_identity(&window.app_id, &window.icon);
    if let Some(exec) = exec {
        if same_command(&exec, &app.exec) {
            return true;
        }
    }
    if let Some(icon) = icon {
        if !app.icon.trim().is_empty() && icon.trim().eq_ignore_ascii_case(app.icon.trim()) {
            return true;
        }
    }
    false
}

/// Grupo de categoria de um app fixado, para ordenar por categoria.
pub fn pinned_category(app: &crate::config::PinnedApp, custom: &[crate::config::CustomApp]) -> String {
    if let Some(c) = custom.iter().find(|c| norm(&c.exec) == norm(&app.exec) && c.name == app.name) {
        return crate::config::category_bucket(&c.category).to_string();
    }
    let bin = norm(&app.exec)
        .split(' ')
        .next()
        .unwrap_or("")
        .to_string();
    let bin_name = std::path::Path::new(&bin)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or(bin.clone());
    for key in [app.name.as_str(), bin_name.as_str(), app.icon.as_str()] {
        if let Some(cats) = categories_for(key) {
            return crate::config::category_bucket(&cats).to_string();
        }
    }
    // Pelo comando completo: procura o .desktop cujo Exec é igual.
    if let Some(cats) = categories_by_exec(&app.exec) {
        return crate::config::category_bucket(&cats).to_string();
    }
    "Outros".to_string()
}

fn categories_by_exec(exec: &str) -> Option<String> {
    let want = norm(exec);
    if want.is_empty() {
        return None;
    }
    let c = catalogs();
    let key = c
        .execs
        .iter()
        .find(|(_, v)| norm(&v.value) == want)
        .map(|(k, _)| k.clone())?;
    categories_for(&key)
}

#[cfg(test)]
mod pinned_match_tests {
    use super::*;
    use crate::config::PinnedApp;

    fn window(app_id: &str) -> crate::wm::ClientWindow {
        crate::wm::ClientWindow {
            id: "1".into(),
            app_id: app_id.into(),
            title: app_id.into(),
            icon: app_id.into(),
            minimized: false,
            active: false,
        }
    }

    #[test]
    fn pinned_grana_me_matches_its_graname_window() {
        let grana = PinnedApp {
            name: "grana.me".into(),
            icon: "/home/marciliojr/Apps/GranaMe/grana-me.png".into(),
            exec: "/home/marciliojr/Apps/GranaMe/grana-me-1.0.0-ca6e96d.AppImage".into(),
            separator: false,
        };
        assert!(pinned_matches_window(&grana, &window("GranaMe")));
        assert!(!pinned_matches_window(&grana, &window("steam")));
        assert_eq!(pinned_category(&grana, &[]), "Escritório");
    }

    #[test]
    fn pinned_steam_matches_steam_and_steamwebhelper_not_games() {
        let steam = PinnedApp {
            name: "Steam".into(),
            icon: "steam".into(),
            exec: "/usr/bin/steam".into(),
            separator: false,
        };
        assert!(pinned_matches_window(&steam, &window("steam")));
        assert!(pinned_matches_window(&steam, &window("steamwebhelper")));
        assert!(!pinned_matches_window(&steam, &window("GranaMe")));
        assert_eq!(launch_command("steamwebhelper", "").as_deref(), Some("/usr/bin/steam"));
        assert_eq!(pinned_category(&steam, &[]), "Jogos");
    }

    #[test]
    fn custom_shortcut_category_comes_from_config() {
        let app = PinnedApp { name: "Backup".into(), icon: "x".into(), exec: "/opt/backup.sh".into(), separator: false };
        let custom = vec![crate::config::CustomApp {
            id: "barra-atalho-backup".into(),
            name: "Backup".into(),
            exec: "/opt/backup.sh".into(),
            icon: "x".into(),
            category: "Sistema".into(),
        }];
        assert_eq!(pinned_category(&app, &custom), "Sistema");
    }
}

#[cfg(test)]
mod chrome_flatpak_tests {
    use super::*;
    use crate::config::PinnedApp;

    fn window(app_id: &str) -> crate::wm::ClientWindow {
        crate::wm::ClientWindow {
            id: "1".into(),
            app_id: app_id.into(),
            title: app_id.into(),
            icon: app_id.into(),
            minimized: false,
            active: false,
        }
    }
    fn pinned(name: &str, icon: &str, exec: &str) -> PinnedApp {
        PinnedApp { name: name.into(), icon: icon.into(), exec: exec.into(), separator: false }
    }
    fn chrome() -> PinnedApp {
        pinned("Google Chrome", "com.google.Chrome", "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=/app/bin/chrome --file-forwarding com.google.Chrome @@u @@")
    }
    fn deck() -> PinnedApp {
        pinned("DeckCraft", "ai.storyteller.deckcraft", "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=deckcraft --file-forwarding ai.storyteller.deckcraft @@ @@")
    }
    fn grid() -> PinnedApp {
        pinned("GridCraft", "ai.storyteller.gridcraft", "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=gridcraft --file-forwarding ai.storyteller.gridcraft @@ @@")
    }

    #[test]
    fn chrome_window_matches_only_pinned_chrome() {
        for id in ["com.google.Chrome", "google-chrome"] {
            let w = window(id);
            assert!(pinned_matches_window(&chrome(), &w), "{id}");
            assert!(!pinned_matches_window(&deck(), &w), "{id}");
            assert!(!pinned_matches_window(&grid(), &w), "{id}");
        }
    }

    #[test]
    fn deckcraft_and_gridcraft_windows_match_only_themselves() {
        let d = window("ai.storyteller.deckcraft");
        assert!(pinned_matches_window(&deck(), &d));
        assert!(!pinned_matches_window(&grid(), &d));
        assert!(!pinned_matches_window(&chrome(), &d));
        let g = window("ai.storyteller.gridcraft");
        assert!(pinned_matches_window(&grid(), &g));
        assert!(!pinned_matches_window(&deck(), &g));
        assert!(!pinned_matches_window(&chrome(), &g));
    }

    #[test]
    fn browser_pwa_commands_never_match_the_browser() {
        let browser = "/usr/bin/google-chrome-stable %U";
        let pwa_a = "/usr/bin/google-chrome-stable --app-id=abcdefghijklmnop";
        let pwa_b = "/usr/bin/google-chrome-stable --app=https://example.com/";
        assert!(!same_command(browser, pwa_a));
        assert!(!same_command(pwa_a, pwa_b));
        assert!(same_command(browser, "/usr/bin/google-chrome-stable"));
        assert!(same_command(pwa_a, "/usr/bin/google-chrome-stable --app-id=abcdefghijklmnop %U"));
    }

    #[test]
    fn grana_and_steam_still_match() {
        let grana = pinned("grana.me", "/home/marciliojr/Apps/GranaMe/grana-me.png", "/home/marciliojr/Apps/GranaMe/grana-me-1.0.0-ca6e96d.AppImage");
        assert!(pinned_matches_window(&grana, &window("GranaMe")));
        assert!(!pinned_matches_window(&grana, &window("com.google.Chrome")));
        let steam = pinned("Steam", "steam", "/usr/bin/steam");
        assert!(pinned_matches_window(&steam, &window("steam")));
        assert!(pinned_matches_window(&steam, &window("steamwebhelper")));
        assert!(!pinned_matches_window(&steam, &window("ai.storyteller.deckcraft")));
    }
}

/// Comando real para um fixado cujo `exec` não existe mais como programa.
/// Acontece quando o app foi fixado pela janela aberta e o app_id da janela
/// (ex.: "gestor-sermao-desktop") foi salvo como comando, porque nenhum
/// .desktop tinha esse nome. Procura o .desktop pelo nome mostrado, pelo
/// ícone salvo e por variações do comando (sem "-desktop").
pub fn resolve_missing_command(exec: &str, name: &str, icon: &str) -> Option<String> {
    let c = catalogs();
    let cmd = exec.trim();
    let mut keys: Vec<String> = vec![cmd.to_lowercase(), name.trim().to_lowercase()];
    if let Some(stripped) = cmd.to_lowercase().strip_suffix("-desktop") {
        keys.push(stripped.to_string());
    }
    let icon_base = std::path::Path::new(icon.trim())
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    keys.push(icon_base);
    for key in keys {
        if key.is_empty() {
            continue;
        }
        if let Some(found) = lookup(&c.execs, &key) {
            return Some(found);
        }
    }
    None
}

/// O programa do comando existe (caminho existente ou nome no PATH)?
pub fn command_exists(exec: &str) -> bool {
    let Some(bin) = crate::exec::parse_exec(exec).into_iter().next() else {
        return false;
    };
    if bin.contains('/') {
        return std::path::Path::new(&bin).is_file();
    }
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| dir.join(&bin).is_file())
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod missing_command_tests {
    use super::*;

    #[test]
    fn gestor_sermao_desktop_id_resolves_to_its_appimage() {
        assert!(!command_exists("gestor-sermao-desktop"));
        assert!(command_exists("dolphin"));
        assert!(command_exists("\"/home/marciliojr/Applications/wordcraft-0.21.0-linux-x86_64.AppImage\""));
        assert_eq!(
            resolve_missing_command(
                "gestor-sermao-desktop",
                "Gestor de Sermão",
                "/home/marciliojr/Apps/GestorSermao/gestor-sermao.png"
            )
            .as_deref(),
            Some("/home/marciliojr/Apps/GestorSermao/GestorSermao-1.0.0.AppImage")
        );
    }
}

#[cfg(test)]
mod green_f_tests {
    use super::*;

    #[test]
    fn janela_logos_are_embedded_and_render() {
        use crate::config::DockPreset;
        for preset in [
            DockPreset::JanelaBlue,
            DockPreset::JanelaOliva,
            DockPreset::JanelaMetal,
            DockPreset::Janela98,
        ] {
            let svg_bytes = preset_logo_svg(preset).expect("logo da predefinição");
            let svg = std::str::from_utf8(svg_bytes).unwrap();
            assert!(svg.starts_with("<svg"), "{preset:?}");
            assert!(svg.trim_end().ends_with("</svg>"), "{preset:?}");
            let bytes = glib::Bytes::from_static(svg_bytes);
            let texture = svg_texture(&bytes, 46).expect("svg renderiza");
            assert!(texture.width() > 0 && texture.height() > 0, "{preset:?}");
        }
        assert!(preset_logo_svg(DockPreset::Custom).is_none());
        assert!(preset_logo_svg(DockPreset::BlackPiano).is_none());
        let grey = std::str::from_utf8(FEDORA_JANELA_98_SVG).unwrap();
        assert!(grey.contains("#e2e2e2") && grey.contains("#808080"));
        for svg in [FEDORA_JANELA_BLUE_SVG, FEDORA_JANELA_OLIVA_SVG, FEDORA_JANELA_METAL_SVG] {
            assert!(std::str::from_utf8(svg).unwrap().contains(r##"fill="#ffffff""##));
        }
    }

    #[test]
    fn only_default_launcher_icons_are_replaced() {
        assert!(is_default_launcher_icon(""));
        assert!(is_default_launcher_icon("fedora-logo-sprite"));
        assert!(is_default_launcher_icon(crate::launcher::DEFAULT_ICON));
        assert!(!is_default_launcher_icon("/home/user/meu-icone.png"));
        assert!(!is_default_launcher_icon("firefox"));
    }
}
