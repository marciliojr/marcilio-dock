// O gtk4-layer-shell intercepta símbolos do libwayland. Com o
// wayland-client no binário, essa biblioteca precisa aparecer antes
// de libwayland-client na ordem de carga.
#[link(name = "gtk4-layer-shell")]
extern "C" {}

mod config;
mod desktop;
mod effects;
mod exec;
mod identity;
mod launcher;
mod memory;
mod platform;
mod restart;
mod shortcut;
mod state;
mod ui;
mod wm;

use gtk::gio::prelude::*;
use gtk::prelude::*;

fn main() -> glib::ExitCode {
    set_process_name();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("marcilio_dock=info")),
        )
        .init();

    glib::set_application_name(identity::APP_NAME);
    let app = gtk::Application::builder()
        .application_id(identity::APP_ID)
        .flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.add_main_option(
        "settings",
        glib::Char::from(b's'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Abre a tela de configuração da dock",
        None,
    );
    // Segunda execução: o GApplication reaproveita o processo e emite
    // "command-line" de novo. A janela layer-shell da dock não entra em
    // app.windows(), então a guarda é esta marca, e não a lista de janelas.
    let built = std::cell::Cell::new(false);
    app.connect_command_line(move |app, cmdline| {
        let open_settings = wants_settings(cmdline);
        if built.replace(true) {
            if open_settings {
                ui::open_settings();
            } else {
                tracing::info!("a dock já está aberta; segunda execução ignorada");
                if let Some(window) = app
                    .windows()
                    .into_iter()
                    .find(|window| window.title().as_deref() == Some(ui::DOCK_TITLE))
                {
                    window.present();
                }
            }
            return glib::ExitCode::SUCCESS;
        }
        // Duas chamadas D-Bus síncronas ao KWin/plasmashell: fora da thread
        // da interface, para a dock aparecer e responder logo no login.
        if let Err(err) = std::thread::Builder::new()
            .name("kickoff-release".into())
            .spawn(crate::launcher::release_kickoff_host)
        {
            tracing::warn!(%err, "não iniciei a limpeza do painel do Kickoff");
        }
        ui::build(app);
        desktop::ensure_settings_launcher();
        if open_settings {
            ui::open_settings();
        }
        glib::ExitCode::SUCCESS
    });
    app.connect_shutdown(|_| crate::launcher::release_kickoff_host());
    app.run()
}

/// O monitor do sistema lê o nome curto do processo.
fn set_process_name() {
    let mut name = [0u8; 16];
    let bytes = identity::PROCESS_NAME.as_bytes();
    let len = bytes.len().min(15);
    name[..len].copy_from_slice(&bytes[..len]);
    unsafe {
        libc::prctl(libc::PR_SET_NAME, name.as_ptr(), 0, 0, 0);
    }
}

fn wants_settings(cmdline: &gtk::gio::ApplicationCommandLine) -> bool {
    if cmdline
        .options_dict()
        .lookup::<bool>("settings")
        .ok()
        .flatten()
        == Some(true)
    {
        return true;
    }
    cmdline.arguments().iter().any(|arg| {
        arg == "--settings" || arg == "-s"
    })
}
