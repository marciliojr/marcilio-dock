//! Lançador da tela de configuração no menu de aplicativos.
//!
//! A instalação do sistema já traz o .desktop em /usr/share/applications.
//! Na instalação local, a dock grava o lançador e o ícone em ~/.local/share.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ICON_SVG: &[u8] = include_bytes!("../assets/dock-settings.svg");
const DESKTOP_FILE: &str = "marcilio-dock-settings.desktop";
const APP_DESKTOP_FILE: &str = "marcilio-dock.desktop";
const ICON_NAME: &str = crate::identity::ICON_NAME;
const LEGACY_DESKTOP_FILE: &str = "barra-fedora-settings.desktop";

/// Garante o ícone da configuração no menu de aplicativos.
pub fn ensure_settings_launcher() {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return;
    };
    let data = data_home(&home);
    remove_legacy_launcher(&data);
    if system_desktop_installed() {
        return;
    }
    let Some(launcher) = installed_launcher(&home) else {
        return;
    };
    if let Err(err) = install_launcher(&data, &launcher) {
        tracing::warn!(%err, "não gravei o lançador da configuração no menu de apps");
        return;
    }
    refresh_desktop_database(&data.join("applications"));
    tracing::info!("lançador da Marcilio Dock disponível no menu de apps");
}

fn system_desktop_installed() -> bool {
    Path::new("/usr/share/applications")
        .join(DESKTOP_FILE)
        .is_file()
        || Path::new("/usr/share/applications")
            .join(APP_DESKTOP_FILE)
            .is_file()
}

fn installed_launcher(home: &Path) -> Option<PathBuf> {
    let local = home.join(".local/bin").join(crate::identity::BIN_NAME);
    if is_executable(&local) {
        return Some(local);
    }
    let system = PathBuf::from("/usr/bin").join(crate::identity::BIN_NAME);
    if is_executable(&system) {
        return Some(system);
    }
    None
}

fn remove_legacy_launcher(data_home: &Path) {
    let legacy = data_home.join("applications").join(LEGACY_DESKTOP_FILE);
    if legacy.is_file() {
        let _ = fs::remove_file(legacy);
    }
}

fn install_launcher(data_home: &Path, launcher: &Path) -> Result<(), String> {
    let icon_dir = data_home.join("icons/hicolor/scalable/apps");
    let apps_dir = data_home.join("applications");
    fs::create_dir_all(&icon_dir).map_err(|err| err.to_string())?;
    fs::create_dir_all(&apps_dir).map_err(|err| err.to_string())?;
    write_if_changed(&icon_dir.join(format!("{ICON_NAME}.svg")), ICON_SVG)?;
    ensure_hicolor_index(&data_home.join("icons/hicolor"))?;
    write_if_changed(
        &apps_dir.join(DESKTOP_FILE),
        desktop_entry(launcher).as_bytes(),
    )?;
    refresh_icon_cache(&data_home.join("icons/hicolor"));
    Ok(())
}

/// Sem index.theme o tema local não entra na busca e o ícone some no menu.
fn ensure_hicolor_index(hicolor: &Path) -> Result<(), String> {
    let dest = hicolor.join("index.theme");
    if dest.exists() {
        return Ok(());
    }
    let system = Path::new("/usr/share/icons/hicolor/index.theme");
    if system.is_file() {
        fs::copy(system, &dest).map_err(|err| err.to_string())?;
        return Ok(());
    }
    fs::write(
        dest,
        "[Icon Theme]\n\
         Name=Hicolor\n\
         Comment=Fallback icon theme\n\
         Directories=scalable/apps\n\
         \n\
         [scalable/apps]\n\
         Size=128\n\
         MinSize=1\n\
         MaxSize=512\n\
         Type=Scalable\n\
         Context=Applications\n",
    )
    .map_err(|err| err.to_string())
}

fn desktop_entry(launcher: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.5\n\
         Name=Marcilio Dock\n\
         GenericName=Configurações da Marcilio Dock\n\
         Comment=Abre a tela de configuração da Marcilio Dock\n\
         Exec={} --settings\n\
         Icon={ICON_NAME}\n\
         Terminal=false\n\
         Categories=Settings;DesktopSettings;\n\
         Keywords=dock;marcilio;configuração;personalizar;\n\
         StartupNotify=true\n\
         StartupWMClass=marcilio-dock\n",
        quote_exec(launcher)
    )
}

/// Caminho no campo Exec=. Espaços e aspas pedem aspas no arquivo .desktop.
fn quote_exec(path: &Path) -> String {
    let text = path.to_string_lossy();
    if text.chars().any(|ch| ch.is_whitespace() || ch == '"' || ch == '\\') {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        text.into_owned()
    }
}

fn write_if_changed(path: &Path, contents: &[u8]) -> Result<(), String> {
    if fs::read(path).ok().as_deref() == Some(contents) {
        return Ok(());
    }
    fs::write(path, contents).map_err(|err| err.to_string())
}

fn data_home(home: &Path) -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && path
            .metadata()
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

fn refresh_desktop_database(applications: &Path) {
    let _ = Command::new("update-desktop-database")
        .arg(applications)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn refresh_icon_cache(hicolor: &Path) {
    let _ = Command::new("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(hicolor)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_opens_the_settings_screen() {
        let entry = desktop_entry(Path::new("/home/u/.local/bin/marcilio-dock"));
        assert!(entry.contains("Name=Marcilio Dock\n"));
        assert!(entry.contains("Exec=/home/u/.local/bin/marcilio-dock --settings\n"));
        assert!(entry.contains("Icon=marcilio-dock\n"));
        assert!(entry.contains("Categories=Settings;DesktopSettings;\n"));
        assert!(!entry.contains("NoDisplay=true"));
    }

    #[test]
    fn desktop_entry_quotes_paths_with_spaces() {
        let entry = desktop_entry(Path::new("/home/u/My Apps/marcilio-dock"));
        assert!(entry.contains("Exec=\"/home/u/My Apps/marcilio-dock\" --settings\n"));
    }

    #[test]
    fn install_writes_icon_and_desktop_file() {
        let dir = std::env::temp_dir().join(format!("marcilio-desktop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let launcher = Path::new("/home/u/.local/bin/marcilio-dock");
        install_launcher(&dir, launcher).unwrap();
        let desktop = fs::read_to_string(dir.join("applications").join(DESKTOP_FILE)).unwrap();
        assert!(desktop.contains("--settings"));
        let icon = fs::read(dir.join("icons/hicolor/scalable/apps/marcilio-dock.svg")).unwrap();
        assert_eq!(icon, ICON_SVG);
        assert!(dir.join("icons/hicolor/index.theme").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
