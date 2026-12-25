//! "Reiniciar dock": encerra este processo e abre a dock de novo.
//!
//! A dock é instância única (dev.marcilio.Dock). Se a nova dock fosse
//! aberta enquanto esta ainda segura o nome no D-Bus, ela só ativaria esta
//! e sairia. Por isso um processo separado, numa sessão própria, espera este
//! PID terminar antes de abrir a dock de novo.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script do processo auxiliar: $1 = PID atual, $2 = lançador.
/// Confere a cada 50 ms; depois de 2 s pede para encerrar (TERM) e depois
/// de 4 s força (KILL). Depois de 5 s abre a dock mesmo assim.
const WAITER: &str = r#"
pid="$1"
launcher="$2"
i=0
while kill -0 "$pid" 2>/dev/null; do
    i=$((i+1))
    if [ "$i" -eq 40 ]; then kill -TERM "$pid" 2>/dev/null; fi
    if [ "$i" -eq 80 ]; then kill -KILL "$pid" 2>/dev/null; fi
    if [ "$i" -ge 100 ]; then break; fi
    sleep 0.05
done
exec "$launcher"
"#;

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && path
            .metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

/// Lançador instalado, se existir e for executável; senão o próprio executável.
pub fn resolve_launcher(
    home: Option<&Path>,
    current_exe: Option<PathBuf>,
    executable: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let system = Path::new("/usr/bin/marcilio-dock");
    if executable(system) {
        return Some(system.to_path_buf());
    }
    if let Some(home) = home {
        let wrapper = home.join(".local/bin/marcilio-dock");
        if executable(&wrapper) {
            return Some(wrapper);
        }
    }
    current_exe
}

fn launcher() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    resolve_launcher(home.as_deref(), std::env::current_exe().ok(), is_executable)
}

/// Inicia o processo auxiliar que reabre a dock depois que este PID sair.
/// Devolve true se ele foi iniciado; quem chama deve então encerrar a dock.
pub fn spawn_restarter() -> bool {
    let Some(launcher) = launcher() else {
        tracing::error!("não encontrei o lançador da dock para reiniciar");
        return false;
    };
    let pid = std::process::id().to_string();
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(WAITER)
        .arg("marcilio-dock-reiniciar")
        .arg(&pid)
        .arg(&launcher)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    match command.spawn() {
        Ok(_) => {
            tracing::info!(launcher = %launcher.display(), "reiniciando a dock");
            true
        }
        Err(err) => {
            tracing::error!(%err, "não iniciei o reinício da dock");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_installed_wrapper_when_executable() {
        let home = Path::new("/home/u");
        let got = resolve_launcher(Some(home), Some("/opt/barra".into()), |p| {
            p == Path::new("/home/u/.local/bin/marcilio-dock")
        });
        assert_eq!(got, Some(PathBuf::from("/home/u/.local/bin/marcilio-dock")));
    }

    #[test]
    fn falls_back_to_current_exe_without_wrapper() {
        let home = Path::new("/home/u");
        let got = resolve_launcher(Some(home), Some("/opt/barra".into()), |_| false);
        assert_eq!(got, Some(PathBuf::from("/opt/barra")));
        let got = resolve_launcher(None, Some("/opt/barra".into()), |p| p == Path::new("/opt/barra"));
        assert_eq!(got, Some(PathBuf::from("/opt/barra")));
    }

    #[test]
    fn executable_check_requires_exec_bit() {
        let dir = std::env::temp_dir().join(format!("marcilio-restart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("marcilio-dock");
        std::fs::write(&file, b"#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!is_executable(&file));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_executable(&file));
        assert!(!is_executable(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
