//! Atalho global Ctrl+Alt+O para abrir a configuração da Marcilio Dock.
//!
//! O Plasma guarda o atalho no KGlobalAccel. A dock registra a ação ao
//! iniciar e abre a tela quando o atalho é pressionado.

use futures_util::StreamExt;
use zbus::proxy;
use zbus::OwnedObjectPath;

const COMPONENT: &str = crate::identity::BIN_NAME;
const LEGACY_COMPONENT: &str = crate::identity::LEGACY_CONFIG_DIR;
const ACTION: &str = "open-settings";
const COMPONENT_FRIENDLY: &str = crate::identity::APP_NAME;
const LEGACY_COMPONENT_FRIENDLY: &str = "Barra Fedora";
const ACTION_FRIENDLY: &str = "Abrir configurações da dock";

/// Ctrl+Alt+O no formato de tecla do Qt.
pub const CTRL_ALT_O: i32 = 0x0400_0000 | 0x0800_0000 | 0x004f;

/// Só grava o atalho ativo; o padrão continua sendo Ctrl+Alt+O.
const SET_PRESENT: u32 = 2;

#[proxy(
    interface = "org.kde.KGlobalAccel",
    default_service = "org.kde.kglobalaccel",
    default_path = "/kglobalaccel"
)]
trait GlobalAccel {
    #[zbus(name = "doRegister")]
    fn do_register(&self, action_id: &[&str]) -> zbus::Result<()>;
    fn shortcut(&self, action_id: &[&str]) -> zbus::Result<Vec<i32>>;
    #[zbus(name = "setShortcut")]
    fn set_shortcut(&self, action_id: &[&str], keys: &[i32], flags: u32) -> zbus::Result<Vec<i32>>;
    #[zbus(name = "getComponent")]
    fn get_component(&self, component_unique: &str) -> zbus::Result<OwnedObjectPath>;
    #[zbus(name = "unRegister")]
    fn un_register(&self, action_id: &[&str]) -> zbus::Result<()>;
}

/// Registra o atalho e fica escutando. Falha só registra aviso: a tela
/// continua abrindo pelo botão, pelo menu de apps e por `--settings`.
pub fn start() {
    let context = glib::MainContext::default();
    if let Err(err) = std::thread::Builder::new()
        .name("settings-shortcut".into())
        .spawn(move || {
            if let Err(err) = zbus::block_on(listen(context)) {
                tracing::warn!(%err, "atalho Ctrl+Alt+O da configuração não ficou ativo");
            }
        })
    {
        tracing::warn!(%err, "não iniciei o atalho da configuração");
    }
}

async fn listen(context: glib::MainContext) -> zbus::Result<()> {
    let connection = zbus::Connection::session().await?;
    let accel = GlobalAccelProxy::new(&connection).await?;
    let action_id = [
        COMPONENT,
        ACTION,
        COMPONENT_FRIENDLY,
        ACTION_FRIENDLY,
    ];
    let legacy_id = [
        LEGACY_COMPONENT,
        ACTION,
        LEGACY_COMPONENT_FRIENDLY,
        ACTION_FRIENDLY,
    ];
    // O nome antigo ainda segura Ctrl+Alt+O neste computador. Sem soltar
    // essa ação, o Plasma entrega o atalho para a barra-fedora e a
    // Marcilio Dock não abre a configuração.
    let legacy = accel.shortcut(&legacy_id).await.unwrap_or_default();
    let _ = accel.un_register(&legacy_id).await;
    accel.do_register(&action_id).await?;
    let current = accel.shortcut(&action_id).await.unwrap_or_default();
    let keys = preferred_keys(&current, &legacy);
    accel
        .set_shortcut(&action_id, &keys, SET_PRESENT)
        .await?;
    let path = accel.get_component(COMPONENT).await?;
    let component = zbus::Proxy::new(
        &connection,
        "org.kde.kglobalaccel",
        path,
        "org.kde.kglobalaccel.Component",
    )
    .await?;
    let mut pressed = component.receive_signal("globalShortcutPressed").await?;
    tracing::info!("atalho Ctrl+Alt+O abre a configuração da dock");
    while let Some(message) = pressed.next().await {
        let Ok((_, action, _)) = message.body().deserialize::<(String, String, i64)>() else {
            continue;
        };
        if action != ACTION {
            continue;
        }
        context.invoke(crate::ui::open_settings);
    }
    Ok(())
}

fn shortcut_unset(keys: &[i32]) -> bool {
    keys.iter().all(|key| *key == 0)
}

/// Mantém o atalho já escolhido. Se a Marcilio Dock ainda não tem um,
/// reaproveita o da barra-fedora e, na falta dele, usa Ctrl+Alt+O.
fn preferred_keys(current: &[i32], legacy: &[i32]) -> Vec<i32> {
    if !shortcut_unset(current) {
        current.iter().copied().filter(|key| *key != 0).collect()
    } else if !shortcut_unset(legacy) {
        legacy.iter().copied().filter(|key| *key != 0).collect()
    } else {
        vec![CTRL_ALT_O]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_alt_o_matches_qt_key() {
        assert_eq!(CTRL_ALT_O, 0x0c00_004f);
    }

    #[test]
    fn empty_or_zero_shortcut_counts_as_unset() {
        assert!(shortcut_unset(&[]));
        assert!(shortcut_unset(&[0]));
        assert!(!shortcut_unset(&[CTRL_ALT_O]));
    }

    #[test]
    fn preferred_keys_keep_current_then_legacy_then_default() {
        let custom = 0x0c00_0050;
        assert_eq!(preferred_keys(&[CTRL_ALT_O], &[custom]), vec![CTRL_ALT_O]);
        assert_eq!(preferred_keys(&[0], &[custom]), vec![custom]);
        assert_eq!(preferred_keys(&[], &[]), vec![CTRL_ALT_O]);
    }
}
