//! Modo Genius: liga a Lâmpada Mágica do KWin (`magiclamp`) e desliga o
//! efeito de minimizar concorrente (`squash`), guardando o estado anterior
//! para restaurar quando o modo é desligado.
//!
//! Tudo roda numa thread própria: kwriteconfig6 e o D-Bus do KWin nunca
//! seguram a thread da interface.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;

const MAGICLAMP: &str = "magiclamp";
const SQUASH: &str = "squash";

/// Estado dos dois efeitos antes de a dock mexer neles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedEffects {
    pub magiclamp: bool,
    pub squash: bool,
}

/// O que fazer com cada efeito. `None` = não mexe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EffectPlan {
    pub magiclamp: Option<bool>,
    pub squash: Option<bool>,
}

/// Decide as mudanças.
/// - Genius ligado: Lâmpada Mágica ligada e Squash desligado.
/// - Genius desligado: volta ao estado guardado (se a dock tinha mexido).
pub fn plan(genius: bool, saved: Option<SavedEffects>) -> EffectPlan {
    if genius {
        EffectPlan {
            magiclamp: Some(true),
            squash: Some(false),
        }
    } else if let Some(saved) = saved {
        EffectPlan {
            magiclamp: Some(saved.magiclamp),
            squash: Some(saved.squash),
        }
    } else {
        EffectPlan::default()
    }
}

fn state_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join(crate::identity::CONFIG_DIR).join("kwin-effects-before-genius"))
}

fn read_saved() -> Option<SavedEffects> {
    let text = std::fs::read_to_string(state_path()?).ok()?;
    let mut parts = text.split_whitespace();
    let magiclamp = parts.next()? == "1";
    let squash = parts.next()? == "1";
    Some(SavedEffects { magiclamp, squash })
}

fn write_saved(saved: SavedEffects) {
    let Some(path) = state_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = format!(
        "{} {}\n",
        u8::from(saved.magiclamp),
        u8::from(saved.squash)
    );
    if let Err(err) = std::fs::write(&path, text) {
        tracing::warn!(%err, "não guardei o estado anterior dos efeitos do KWin");
    }
}

/// Lê `Plugins/<efeito>Enabled` do kwinrc. Sem chave, vale o padrão do KWin:
/// Squash ligado, Lâmpada Mágica desligada.
fn read_enabled(effect: &str, default: bool) -> bool {
    let key = format!("{effect}Enabled");
    let output = Command::new("kreadconfig6")
        .args(["--file", "kwinrc", "--group", "Plugins", "--key", &key])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => match String::from_utf8_lossy(&out.stdout).trim() {
            "" => default,
            value => value.eq_ignore_ascii_case("true"),
        },
        _ => default,
    }
}

fn write_enabled(effect: &str, on: bool) -> bool {
    let key = format!("{effect}Enabled");
    Command::new("kwriteconfig6")
        .args([
            "--file",
            "kwinrc",
            "--group",
            "Plugins",
            "--key",
            &key,
            if on { "true" } else { "false" },
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

async fn kwin_effects(method: &str, effect: &str) -> Result<(), zbus::Error> {
    let connection = zbus::Connection::session().await?;
    connection
        .call_method(
            Some("org.kde.KWin"),
            "/Effects",
            Some("org.kde.kwin.Effects"),
            method,
            &(effect),
        )
        .await?;
    Ok(())
}

async fn effect_loaded(effect: &str) -> bool {
    let Ok(connection) = zbus::Connection::session().await else {
        return false;
    };
    connection
        .call_method(
            Some("org.kde.KWin"),
            "/Effects",
            Some("org.kde.kwin.Effects"),
            "isEffectLoaded",
            &(effect),
        )
        .await
        .ok()
        .and_then(|reply| reply.body().deserialize::<bool>().ok())
        .unwrap_or(false)
}

fn apply_one(effect: &str, on: bool) {
    let current = read_enabled(effect, effect == SQUASH);
    if current != on {
        write_enabled(effect, on);
    }
    let loaded = zbus::block_on(effect_loaded(effect));
    if loaded != on {
        let method = if on { "loadEffect" } else { "unloadEffect" };
        if let Err(err) = zbus::block_on(kwin_effects(method, effect)) {
            tracing::warn!(%err, effect, method, "KWin não mudou o efeito");
        }
    }
}

fn apply(genius: bool) {
    let mut saved = read_saved();
    if genius && saved.is_none() {
        let before = SavedEffects {
            magiclamp: read_enabled(MAGICLAMP, false),
            squash: read_enabled(SQUASH, true),
        };
        write_saved(before);
        saved = Some(before);
    }
    let plan = plan(genius, saved);
    if let Some(on) = plan.squash {
        apply_one(SQUASH, on);
    }
    if let Some(on) = plan.magiclamp {
        apply_one(MAGICLAMP, on);
    }
    if !genius && saved.is_some() {
        if let Some(path) = state_path() {
            let _ = std::fs::remove_file(path);
        }
    }
    tracing::info!(
        genius,
        magiclamp = zbus::block_on(effect_loaded(MAGICLAMP)),
        squash = zbus::block_on(effect_loaded(SQUASH)),
        "efeitos do KWin para o Modo Genius"
    );
}

/// Aplica em segundo plano, um pedido por vez e só quando o modo muda.
pub fn sync(genius: bool) {
    use std::sync::{Mutex, OnceLock};
    static LAST: Mutex<Option<bool>> = Mutex::new(None);
    static QUEUE: OnceLock<mpsc::Sender<bool>> = OnceLock::new();
    {
        let mut last = LAST.lock().unwrap_or_else(|err| err.into_inner());
        if *last == Some(genius) {
            return;
        }
        *last = Some(genius);
    }
    let tx = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<bool>();
        let _ = std::thread::Builder::new()
            .name("kwin-effects".into())
            .spawn(move || {
                while let Ok(mut genius) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        genius = newer;
                    }
                    apply(genius);
                }
            });
        tx
    });
    let _ = tx.send(genius);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genius_on_loads_magiclamp_and_unloads_squash() {
        let p = plan(true, None);
        assert_eq!(p.magiclamp, Some(true));
        assert_eq!(p.squash, Some(false));
    }

    #[test]
    fn genius_off_restores_previous_state() {
        let saved = SavedEffects {
            magiclamp: false,
            squash: true,
        };
        let p = plan(false, Some(saved));
        assert_eq!(p.magiclamp, Some(false));
        assert_eq!(p.squash, Some(true));
        let custom = SavedEffects {
            magiclamp: true,
            squash: false,
        };
        let p = plan(false, Some(custom));
        assert_eq!(p.magiclamp, Some(true));
        assert_eq!(p.squash, Some(false));
    }

    #[test]
    fn genius_off_without_saved_state_leaves_kwin_alone() {
        assert_eq!(plan(false, None), EffectPlan::default());
    }
}
