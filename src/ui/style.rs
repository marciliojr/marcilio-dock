use crate::config::{Config, DockPreset};

pub fn install(display: &gtk::gdk::Display, provider: &gtk::CssProvider) {
    gtk::style_context_add_provider_for_display(
        display,
        provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub fn load(provider: &gtk::CssProvider, config: &Config) {
    provider.load_from_string(&stylesheet(config));
}

/// Contorno da dock: borda da espessura escolhida e o brilho interno do topo.
/// Com 0, nem a borda nem o brilho interno aparecem.
fn outline_rules(width: u32, opacity: f64) -> (String, String) {
    if width == 0 {
        (
            "border: none;".to_string(),
            "box-shadow: 0 10px 28px rgba(0, 0, 0, 0.35);".to_string(),
        )
    } else {
        // O brilho interno do topo acompanha a opacidade do contorno,
        // um pouco mais suave, para não virar uma linha branca.
        let highlight = (opacity * 0.75).min(1.0);
        (
            format!("border: {width}px solid rgba(255, 255, 255, {opacity:.2});"),
            format!(
                "box-shadow:\n                0 10px 28px rgba(0, 0, 0, 0.35),\n                inset 0 1px 0 rgba(255, 255, 255, {highlight:.2});"
            ),
        )
    }
}

fn stylesheet(config: &Config) -> String {
    let radius = config.appearance.corner_radius;
    let opacity = config.appearance.opacity;
    let icon = config.appearance.effective_icon_size();
    let pad = (6.0 * config.appearance.dock_scale_factor()).round() as i32;
    let (preview_w, preview_h) = super::preview::thumb_size(config.appearance.preview_scale);
    let noise = noise_rule(config.appearance.noise);
    let (border, shadow) = outline_rules(config.appearance.border_width, config.appearance.border_opacity);
    let backdrop = if config.appearance.blur {
        // GTK 4.24 já é dono do ext_background_effect_surface_v1. Este filtro
        // é o que faz o GTK preencher a região de blur no KWin.
        "backdrop-filter: blur(32px);".to_string()
    } else {
        "backdrop-filter: none;".to_string()
    };
    format!(
        r#"
        window.dock-shell {{
            background: transparent;
        }}
        image.dock-zoom-img {{
            transform-origin: 50% 100%;
        }}
        .dock {{
            background-color: rgba(28, 28, 32, {opacity});
            border-radius: {radius}px;
            {border}
            {shadow}
            {backdrop}
            {noise}
        }}
        button.dock-app {{
            background: transparent;
            border: none;
            border-radius: 14px;
            min-width: {icon}px;
            min-height: {icon}px;
            padding: {pad}px;
        }}
        /* Animação de clique: o botão encolhe; o zoom de hover fica na imagem. */
        button.dock-app,
        button.show-desktop,
        button.dock-settings {{
            transition: transform 110ms cubic-bezier(0.2, 0.9, 0.3, 1.2), opacity 110ms ease-out;
        }}
        button.dock-app.pressed,
        button.show-desktop.pressed,
        button.dock-settings.pressed {{
            transform: scale(0.86) translateY(3px);
            opacity: 0.85;
        }}
        /* Pulso leve enquanto um app fixado está abrindo (só opacidade da imagem,
           para não disputar o transform do zoom de hover nem do clique). */
        @keyframes barra-launching {{
            0% {{ opacity: 1; }}
            50% {{ opacity: 0.35; }}
            100% {{ opacity: 1; }}
        }}
        button.dock-app.launching > image {{
            animation: barra-launching 800ms ease-in-out infinite;
        }}
        button.dragging {{
            opacity: 0.55;
        }}
        button.drop-before {{
            box-shadow: inset 3px 0 0 #3daee9;
        }}
        button.drop-after {{
            box-shadow: inset -3px 0 0 #3daee9;
        }}
        button.dock-app:hover {{
            background: transparent;
        }}
        button.dock-app.active {{
            background: rgba(255, 255, 255, 0.16);
        }}
        button.dock-app.active:hover {{
            background: transparent;
        }}
        /* Janela minimizada mantém a cor normal do ícone. */
        button.dock-app.minimized {{
            opacity: 1;
        }}
        /* "Mostrar área de trabalho" e "Personalizar a dock": iguais aos outros ícones. */
        button.show-desktop,
        button.dock-settings {{
            background: transparent;
            border: none;
            border-radius: 14px;
            min-width: {icon}px;
            min-height: {icon}px;
            padding: {pad}px;
            margin: 0;
        }}
        button.show-desktop:hover,
        button.show-desktop.active,
        button.dock-settings:hover,
        button.dock-settings.active {{
            background: transparent;
        }}
        /* Ícones simbólicos da bandeja: o Breeze pinta com a cor do texto do
           tema (escura). Na dock escura eles ficam brancos. */
        .tray image,
        button.tray-status,
        button.tray-status:hover,
        button.tray-status:active {{
            color: #ffffff;
        }}
        button.tray-status {{
            background: transparent;
            border: none;
            border-radius: 8px;
            padding: 2px;
            min-width: 22px;
            min-height: 22px;
        }}
        button.tray-status:hover {{
            background: rgba(255, 255, 255, 0.16);
        }}
        .clock {{
            color: rgba(255, 255, 255, 0.92);
            font-weight: 600;
            padding: 0 8px;
        }}
        .dot {{
            background: rgba(255, 255, 255, 0.85);
            border-radius: 99px;
            min-width: 4px;
            min-height: 4px;
        }}
        .badge {{
            background: rgba(255, 255, 255, 0.9);
            color: #16161a;
            border-radius: 99px;
            padding: 0 4px;
            font-size: 10px;
            font-weight: 700;
        }}
        button.preview-card {{
            background: rgba(20, 20, 24, 0.72);
            border: 1px solid rgba(255, 255, 255, 0.2);
            border-radius: 12px;
            padding: 8px;
        }}
        button.preview-card:hover {{
            background: rgba(48, 48, 56, 0.92);
        }}
        button.preview-card label {{
            color: rgba(255, 255, 255, 0.92);
        }}
        .preview-thumb {{
            background: rgba(255, 255, 255, 0.08);
            border-radius: 8px;
            min-width: {preview_w}px;
            min-height: {preview_h}px;
            color: rgba(255, 255, 255, 0.7);
        }}
        window.dock-menu-window,
        window.dock-toast-window {{
            background: transparent;
        }}
        .dock-menu {{
            background: rgba(28, 28, 32, 0.94);
            border: 1px solid rgba(255, 255, 255, 0.14);
            border-radius: 12px;
            padding: 6px;
            min-width: 180px;
        }}
        button.dock-menu-item {{
            background: transparent;
            color: #f4f4f5;
            padding: 6px 12px;
            border-radius: 8px;
        }}
        button.dock-menu-item:hover {{
            background: rgba(255, 255, 255, 0.12);
        }}
        button.dock-menu-item:disabled {{
            color: rgba(244, 244, 245, 0.38);
        }}
        .dock-toast {{
            background: rgba(28, 28, 32, 0.94);
            color: #f4f4f5;
            border: 1px solid rgba(255, 255, 255, 0.14);
            border-radius: 14px;
            padding: 8px 16px;
            font-weight: 600;
        }}
        window.dock-title-window {{
            background: transparent;
        }}
        .dock-title {{
            background: rgba(24, 24, 28, 0.96);
            color: #ffffff;
            border: 1px solid rgba(255, 255, 255, 0.18);
            border-radius: 999px;
            padding: 4px 12px;
            font-weight: 600;
            box-shadow: 0 2px 8px rgba(0, 0, 0, 0.45);
        }}
        button.preview-card label.preview-title {{
            color: #ffffff;
            font-weight: 600;
        }}
        window.dock-preview {{
            background: rgba(28, 28, 32, 0.94);
            border-radius: 16px;
            border: 1px solid rgba(255, 255, 255, 0.28);
        }}
        button.preview-close {{
            background: rgba(20, 20, 24, 0.88);
            color: #ffffff;
            border: 1px solid rgba(255, 255, 255, 0.45);
            border-radius: 99px;
            min-width: 20px;
            min-height: 20px;
            padding: 0;
            margin: 2px;
            font-size: 15px;
            font-weight: 700;
        }}
        button.preview-close:hover {{
            background: rgba(220, 50, 60, 0.95);
            border-color: rgba(255, 255, 255, 0.8);
        }}
        flowbox.icon-picker flowboxchild {{
            border-radius: 8px;
            padding: 4px;
        }}
        flowbox.icon-picker flowboxchild:selected {{
            background: rgba(90, 140, 255, 0.45);
        }}
        .icon-picker-name {{
            font-size: 10px;
            color: rgba(255, 255, 255, 0.8);
        }}
        window.settings-screen {{
            background: #1c1c20;
            color: rgba(255, 255, 255, 0.92);
        }}
        .settings-card label {{
            color: rgba(255, 255, 255, 0.92);
        }}
        .settings-card label.section {{
            font-weight: 700;
            margin-top: 4px;
        }}
        .settings-card label.hint {{
            opacity: 0.7;
            font-size: 11px;
        }}
        /* Configurações e "Mudar ícone": tema claro do sistema deixava
           fundo branco com texto branco. Tudo aqui usa fundo escuro e texto claro. */
        window.settings-screen,
        window.settings-screen viewport,
        window.settings-screen scrolledwindow {{
            background: #1c1c20;
            color: #f4f4f5;
        }}
        window.settings-screen label,
        window.settings-screen checkbutton,
        window.settings-screen radiobutton {{
            color: #f4f4f5;
        }}
        window.settings-screen checkbutton:disabled,
        window.settings-screen label:disabled {{
            color: rgba(244, 244, 245, 0.45);
        }}
        window.settings-screen button {{
            background: #34343c;
            color: #f4f4f5;
            border: 1px solid rgba(255, 255, 255, 0.16);
        }}
        window.settings-screen button label {{
            color: #f4f4f5;
        }}
        window.settings-screen button:hover {{
            background: #42424c;
        }}
        window.settings-screen button.suggested-action {{
            background: #3daee9;
            color: #ffffff;
        }}
        window.settings-screen entry,
        window.settings-screen spinbutton {{
            background: #2a2a31;
            color: #f4f4f5;
            border: 1px solid rgba(255, 255, 255, 0.18);
        }}
        window.settings-screen entry text,
        window.settings-screen spinbutton text {{
            background: transparent;
            color: #f4f4f5;
        }}
        window.settings-screen entry > text > placeholder {{
            color: rgba(244, 244, 245, 0.5);
        }}
        window.settings-screen spinbutton button {{
            background: #34343c;
            color: #f4f4f5;
            border: none;
        }}
        window.settings-screen scale trough {{
            background: #3a3a44;
            min-height: 6px;
        }}
        window.settings-screen scale highlight {{
            background: #3daee9;
        }}
        /* margin: 0 anula a margem -9px do Breeze, que com min 16px dava
           tamanho mínimo -2 e gerava o aviso GtkGizmo (slider). */
        window.settings-screen scale slider {{
            background: #f4f4f5;
            min-width: 16px;
            min-height: 16px;
            margin: 0;
        }}
        /* A barra de rolagem do Breeze também usa margens negativas no slider. */
        window.settings-screen scrollbar slider {{
            margin: 0;
        }}
        window.settings-screen scale value {{
            color: #f4f4f5;
        }}
        window.settings-screen switch {{
            background: #3a3a44;
        }}
        window.settings-screen switch:checked {{
            background: #3daee9;
        }}
        window.settings-screen switch slider {{
            background: #f4f4f5;
        }}
        window.settings-screen dropdown > button {{
            background: #2a2a31;
            color: #f4f4f5;
            border: 1px solid rgba(255, 255, 255, 0.18);
        }}
        window.settings-screen dropdown > button:hover {{
            background: #34343c;
        }}
        window.settings-screen dropdown > button label,
        window.settings-screen dropdown > button arrow,
        window.settings-screen dropdown > button image {{
            color: #f4f4f5;
            -gtk-icon-palette: success #f4f4f5, warning #f4f4f5, error #f4f4f5;
        }}
        /* A lista aberta do combo fica num popover próprio. */
        popover.menu,
        popover {{
            color: #f4f4f5;
        }}
        popover > contents {{
            background: #24242a;
            color: #f4f4f5;
            border: 1px solid rgba(255, 255, 255, 0.18);
        }}
        popover listview,
        popover list {{
            background: #24242a;
            color: #f4f4f5;
        }}
        popover row,
        popover listview > row {{
            background: transparent;
            color: #f4f4f5;
            border-radius: 6px;
            padding: 4px 6px;
        }}
        popover row label,
        popover listview > row label {{
            color: #f4f4f5;
        }}
        popover row:hover,
        popover listview > row:hover {{
            background: rgba(255, 255, 255, 0.10);
        }}
        popover row:selected,
        popover listview > row:selected {{
            background: #2f6f96;
            color: #ffffff;
        }}
        popover row:selected label,
        popover listview > row:selected label {{
            color: #ffffff;
        }}
        popover row image,
        popover listview > row image {{
            color: #f4f4f5;
        }}
        separator.dock-sep {{
            margin: 8px 4px;
            background: rgba(255, 255, 255, 0.28);
            min-width: 1px;
        }}
        {preset}
        /* Dock em pé nas laterais: separadores deitados e marcas de soltar acima/abaixo. */
        .dock-vertical separator.dock-sep {{
            margin: 4px 8px;
            min-width: 0;
            min-height: 1px;
        }}
        .dock-vertical button.drop-before {{
            box-shadow: inset 0 3px 0 #3daee9;
        }}
        /* Mesma correção do slider da barra de rolagem do Breeze (margens negativas). */
        scrolledwindow.dock-scroll scrollbar slider {{
            margin: 0;
        }}
        /* Nas laterais a rolagem é externa: nenhuma barra de rolagem é desenhada. */
        scrolledwindow.dock-scroll scrollbar {{
            min-width: 0;
            min-height: 0;
            padding: 0;
            margin: 0;
            border: none;
            background: none;
            opacity: 0;
        }}
        scrolledwindow.dock-scroll scrollbar slider {{
            min-width: 0;
            min-height: 0;
            margin: 0;
        }}
        .dock-vertical button.drop-after {{
            box-shadow: inset 0 -3px 0 #3daee9;
        }}
        {vertical}
        {scaled}
        "#,
        preset = preset_rules(config),
        vertical = vertical_rules(config),
        scaled = scaled_spacing_rules(config),
    )
}

/// Nas laterais, os degradês das predefinições correm da borda da tela para
/// dentro, e os relevos 3D do janela-98 mudam de lado.
fn vertical_rules(config: &Config) -> String {
    use crate::config::{DockPosition, DockPreset};
    let position = config.behavior.position;
    if !position.is_vertical() {
        return String::new();
    }
    let a = &config.appearance;
    let opacity = a.opacity;
    let dir = if position == DockPosition::Left { "to right" } else { "to left" };
    let mut css = String::new();
    match a.preset {
        DockPreset::Fruit27 => css.push_str(&format!(
            ".dock-vertical {{ background-image: linear-gradient({dir}, rgba(255, 255, 255, {top:.3}), rgba(214, 224, 238, {bottom:.3})); }}\n",
            top = (opacity + 0.18).min(0.92),
            bottom = f64::from(opacity),
        )),
        DockPreset::FruitSequoia => css.push_str(&format!(
            ".dock-vertical {{ background-image: linear-gradient({dir}, rgba(72, 72, 78, {top:.3}), rgba(34, 34, 38, {bottom:.3})); }}\n",
            top = (f64::from(opacity) + 0.08).min(0.95),
            bottom = f64::from(opacity),
        )),
        DockPreset::BlackPiano => css.push_str(&format!(
            ".dock-vertical {{ background-image: linear-gradient({dir}, rgba(70, 70, 70, 0.95) 0%, rgba(18, 18, 18, 0.98) 42%, #000000 55%, #050505 100%); }}\n"
        )),
        DockPreset::JanelaBlue => css.push_str(&format!(
            ".dock-vertical {{ background-image: linear-gradient({dir}, #4a94f0 0%, #3b82e6 8%, #2f6fd9 18%, #245fc8 50%, #1f55bd 88%, #3d7fe0 100%); }}\n             .dock-vertical .tray {{ background-image: linear-gradient({dir}, #1aa7e8 0%, #1294d8 45%, #0d7fc4 100%); }}\n"
        )),
        DockPreset::JanelaOliva => css.push_str(&format!(
            ".dock-vertical {{ background-image: linear-gradient({dir}, #b9c47a 0%, #a3b064 8%, #8d9c50 18%, #7b8b42 50%, #6c7c38 88%, #8b9a4c 100%); }}\n             .dock-vertical .tray {{ background-image: linear-gradient({dir}, #95a457 0%, #82913f 50%, #728138 100%); }}\n"
        )),
        DockPreset::JanelaMetal => css.push_str(&format!(
            ".dock-vertical {{ background-image: linear-gradient({dir}, #f1f2f7 0%, #d7d9e4 18%, #babcc9 55%, #a3a6b8 88%, #c3c5d2 100%); }}\n             .dock-vertical .tray {{ background-image: linear-gradient({dir}, #767b90 0%, #6a6f84 50%, #5f6478 100%); }}\n"
        )),
        DockPreset::Janela98 => {
            if position == DockPosition::Left {
                css.push_str(".dock-vertical { box-shadow: inset 2px 0 0 #ffffff, inset -1px 0 0 #808080; }\n");
            } else {
                css.push_str(".dock-vertical { box-shadow: inset -2px 0 0 #ffffff, inset 1px 0 0 #808080; }\n");
            }
        }
        DockPreset::Custom | DockPreset::FruitMavericks => {}
    }
    css
}

/// Visual próprio de cada predefinição. Os valores de raio, opacidade,
/// contorno e margem continuam vindo da configuração, então dá para ajustar
/// a predefinição depois de escolhê-la. "Personalizado" mantém o visual atual.
/// Nenhum contorno, anel de foco ou caixa em volta dos ícones da dock.
const NO_ICON_OUTLINE: &str = "button.dock-app, button.dock-app:hover, button.dock-app:active, button.dock-app:focus, button.dock-app:focus-visible, button.dock-app.active, button.dock-app.active:hover, button.show-desktop, button.show-desktop:hover, button.show-desktop:focus, button.show-desktop.active, button.dock-settings, button.dock-settings:hover, button.dock-settings:focus, button.dock-settings.active, button.tray-status, button.tray-status:hover { background: transparent; border: none; outline: none; box-shadow: none; }\n";

fn preset_rules(config: &Config) -> String {
    let a = &config.appearance;
    let opacity = a.opacity;
    let radius = a.corner_radius;
    match a.preset {
        DockPreset::Custom => String::new(),
        DockPreset::Fruit27 => format!(
            ".dock {{
             background-color: transparent;
             background-image: linear-gradient(to bottom, rgba(255, 255, 255, {top:.3}), rgba(214, 224, 238, {bottom:.3}));
             border-radius: {radius}px;
             box-shadow: 0 12px 30px rgba(0, 0, 0, 0.28), inset 0 1px 0 rgba(255, 255, 255, {sheen:.2}), inset 0 -1px 1px rgba(255, 255, 255, {sheen_low:.2});
             }}
             separator.dock-sep {{ background: rgba(60, 70, 90, 0.28); }}
             .dot {{ background: rgba(255, 255, 255, 0.95); box-shadow: 0 0 3px rgba(255, 255, 255, 0.6); }}
",
            top = (opacity + 0.18).min(0.92),
            bottom = f64::from(opacity),
            sheen = (a.border_opacity + 0.3).min(1.0),
            sheen_low = (a.border_opacity * 0.6).min(1.0),
        ),
        DockPreset::FruitMavericks => ".dock {
             background-color: transparent;
             background-image: none;
             border: none;
             box-shadow: none;
             backdrop-filter: none;
             }
             separator.dock-sep { background: rgba(255, 255, 255, 0.35); }
             .dot { background: #bff4ff; box-shadow: 0 0 5px rgba(80, 210, 255, 0.95), 0 0 9px rgba(120, 220, 255, 0.6); }
"
            .to_string(),
        DockPreset::BlackPiano => format!("{}{}", ".dock {
             background-color: #000000;
             background-image: linear-gradient(to bottom, rgba(70, 70, 70, 0.95) 0%, rgba(18, 18, 18, 0.98) 42%, #000000 55%, #050505 100%);
             border: none;
             box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.22);
             backdrop-filter: none;
             }
             separator.dock-sep { background: rgba(255, 255, 255, 0.18); }
             .dot { background: rgba(255, 255, 255, 0.95); }
", NO_ICON_OUTLINE),
        DockPreset::JanelaBlue => format!("{}{}", ".dock {
             background-color: #1f5fd0;
             background-image: linear-gradient(to bottom, #4a94f0 0%, #3b82e6 8%, #2f6fd9 18%, #245fc8 50%, #1f55bd 88%, #3d7fe0 100%);
             box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.45);
             backdrop-filter: none;
             }
             separator.dock-sep { background: rgba(255, 255, 255, 0.35); }
             .dot { background: #ffffff; }
             .tray { background-image: linear-gradient(to bottom, #1aa7e8 0%, #1294d8 45%, #0d7fc4 100%); border-radius: 0; }
", NO_ICON_OUTLINE),
        DockPreset::JanelaOliva => format!("{}{}", ".dock {
             background-color: #7c8a45;
             background-image: linear-gradient(to bottom, #b9c47a 0%, #a3b064 8%, #8d9c50 18%, #7b8b42 50%, #6c7c38 88%, #8b9a4c 100%);
             box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.45);
             backdrop-filter: none;
             }
             separator.dock-sep { background: rgba(255, 255, 255, 0.35); }
             .dot { background: #ffffff; }
             .tray { background-image: linear-gradient(to bottom, #95a457 0%, #82913f 50%, #728138 100%); border-radius: 0; }
", NO_ICON_OUTLINE),
        DockPreset::JanelaMetal => format!("{}{}", ".dock {
             background-color: #d7d9e4;
             background-image: linear-gradient(to bottom, #f1f2f7 0%, #d7d9e4 18%, #babcc9 55%, #a3a6b8 88%, #c3c5d2 100%);
             box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.85);
             backdrop-filter: none;
             }
             separator.dock-sep { background: rgba(60, 64, 84, 0.35); }
             .dot { background: #3d4258; }
             .tray { background-image: linear-gradient(to bottom, #767b90 0%, #6a6f84 50%, #5f6478 100%); border-radius: 0; }
             .tray label { color: #ffffff; }
", NO_ICON_OUTLINE),
        DockPreset::Janela98 => format!("{}{}", ".dock {
             background-color: #c0c0c0;
             background-image: none;
             box-shadow: inset 0 2px 0 #ffffff, inset 0 -1px 0 #808080;
             backdrop-filter: none;
             }
             separator.dock-sep { background: #808080; }
             .dot { background: #1c2a52; }
             .tray { background-color: #686868; background-image: none; border-radius: 0; box-shadow: inset 1px 1px 0 #404040, inset -1px -1px 0 #ffffff; }
             .tray label { color: #ffffff; }
", NO_ICON_OUTLINE),
        DockPreset::FruitSequoia => format!(
            ".dock {{
             background-color: transparent;
             background-image: linear-gradient(to bottom, rgba(72, 72, 78, {top:.3}), rgba(34, 34, 38, {bottom:.3}));
             border-radius: {radius}px;
             box-shadow: 0 10px 26px rgba(0, 0, 0, 0.38), inset 0 1px 0 rgba(255, 255, 255, {sheen:.2});
             }}
             separator.dock-sep {{ background: rgba(255, 255, 255, 0.22); }}
             .dot {{ background: rgba(235, 235, 240, 0.9); }}
",
            top = (f64::from(opacity) + 0.08).min(0.95),
            bottom = f64::from(opacity),
            sheen = (a.border_opacity * 0.9).min(1.0),
        ),
    }
}

fn noise_rule(amount: f32) -> String {
    if amount <= 0.0 {
        return String::new();
    }
    let alpha = (amount * 2.2).clamp(0.02, 0.35);
    format!(
        "background-image: radial-gradient(rgba(255, 255, 255, {alpha:.3}) 0.6px, transparent 0.75px);\n            background-size: 3px 3px;"
    )
}

#[cfg(test)]
mod outline_tests {
    use super::*;

    #[test]
    fn outline_follows_border_width() {
        let mut cfg = Config::default();
        cfg.appearance.border_width = 0;
        let css = stylesheet(&cfg);
        assert!(css.contains("border: none;"));
        assert!(!css.contains("inset 0 1px 0"));
        cfg.appearance.border_width = 1;
        let css = stylesheet(&cfg);
        assert!(css.contains("border: 1px solid rgba(255, 255, 255, 0.15);"));
        assert!(css.contains("inset 0 1px 0 rgba(255, 255, 255, 0.11);"));
        assert!(css.contains("inset 0 1px 0"));
        cfg.appearance.border_width = 3;
        assert!(stylesheet(&cfg).contains("border: 3px solid rgba(255, 255, 255, 0.15);"));
        cfg.appearance.border_opacity = 0.6;
        let css = stylesheet(&cfg);
        assert!(css.contains("border: 3px solid rgba(255, 255, 255, 0.60);"));
        assert!(css.contains("inset 0 1px 0 rgba(255, 255, 255, 0.45);"));
        cfg.appearance.border_width = 0;
        assert!(!stylesheet(&cfg).contains("inset 0 1px 0"));
    }
}

#[cfg(test)]
mod preset_css_tests {
    use super::*;

    #[test]
    fn each_preset_has_its_own_look_and_custom_is_unchanged() {
        let mut cfg = Config::default();
        let custom = stylesheet(&cfg);
        assert!(custom.contains("background-color: rgba(28, 28, 32,"));
        assert!(!custom.contains("linear-gradient(to bottom, rgba(255, 255, 255"));
        cfg.appearance.preset = DockPreset::Fruit27;
        DockPreset::Fruit27.apply_to(&mut cfg.appearance);
        let css = stylesheet(&cfg);
        assert!(css.contains("linear-gradient(to bottom, rgba(255, 255, 255, 0.500)"));
        assert!(css.contains("border-radius: 24px;"));
        cfg.appearance.preset = DockPreset::FruitMavericks;
        assert!(stylesheet(&cfg).contains(".dot { background: #bff4ff;"));
        cfg.appearance.preset = DockPreset::FruitSequoia;
        DockPreset::FruitSequoia.apply_to(&mut cfg.appearance);
        let css = stylesheet(&cfg);
        assert!(css.contains("rgba(34, 34, 38, 0.600)"));
        assert!(css.contains("border: 1px solid rgba(255, 255, 255, 0.18);"));
        for forbidden in ["macOS", "Mac OS", "OS X"] {
            assert!(!stylesheet(&cfg).contains(forbidden));
        }
    }
}

#[cfg(test)]
mod new_preset_css_tests {
    use super::*;
    use crate::config::{Config, DockPreset};

    #[test]
    fn new_presets_draw_their_look_without_outlines() {
        let mut cfg = Config::default();
        for (preset, needle) in [
            (DockPreset::BlackPiano, "#000000"),
            (DockPreset::JanelaBlue, "#245fc8"),
            (DockPreset::JanelaOliva, "#7b8b42"),
            (DockPreset::JanelaMetal, "#d7d9e4"),
            (DockPreset::Janela98, "#c0c0c0"),
        ] {
            cfg.appearance.preset = preset;
            preset.apply_to(&mut cfg.appearance);
            let css = stylesheet(&cfg);
            assert!(css.contains(needle), "{preset:?}");
            assert!(css.contains("outline: none;"), "{preset:?}");
            assert!(css.contains("button.dock-app.active"), "{preset:?}");
            // O contorno da dock vira "border: none;" e nenhum contorno branco é gerado.
            // Contorno da própria dock: o bloco ".dock {" base não pode ter borda.
            let dock_block = css.split(".dock {").nth(1).unwrap().split('}').next().unwrap();
            assert!(dock_block.contains("border: none;"), "{preset:?} contorno: {dock_block}");
            assert!(css.contains("border: none;"), "{preset:?}");
        }
        cfg.appearance.preset = DockPreset::Custom;
        assert!(!stylesheet(&cfg).contains("outline: none;"));
    }
}


#[cfg(test)]
mod launching_tests {
    use super::*;

    #[test]
    fn launching_css_is_generated() {
        let css = stylesheet(&Config::default());
        assert!(css.contains("@keyframes barra-launching"));
        assert!(css.contains("button.dock-app.launching > image"));
        assert!(!css.contains("{{"));
    }
}

#[cfg(test)]
mod janela_edit_tests {
    use super::*;

    const JANELAS: [DockPreset; 4] = [
        DockPreset::JanelaBlue,
        DockPreset::JanelaOliva,
        DockPreset::JanelaMetal,
        DockPreset::Janela98,
    ];

    fn dock_block(css: &str) -> &str {
        css.split(".dock {").nth(1).unwrap().split('}').next().unwrap()
    }

    #[test]
    fn janela_presets_start_square_without_border_but_follow_edits() {
        for preset in JANELAS {
            let mut cfg = Config::default();
            cfg.appearance.preset = preset;
            preset.apply_to(&mut cfg.appearance);
            assert_eq!(cfg.appearance.corner_radius, 0, "{preset:?}");
            assert_eq!(cfg.appearance.border_width, 0, "{preset:?}");
            let block = dock_block(&stylesheet(&cfg)).to_string();
            assert!(block.contains("border-radius: 0px;"), "{preset:?}: {block}");
            assert!(block.contains("border: none;"), "{preset:?}: {block}");

            cfg.appearance.corner_radius = 12;
            cfg.appearance.border_width = 3;
            cfg.appearance.border_opacity = 0.6;
            let css = stylesheet(&cfg);
            let block = dock_block(&css);
            assert!(block.contains("border-radius: 12px;"), "{preset:?}: {block}");
            assert!(block.contains("border: 3px solid rgba(255, 255, 255, 0.60);"), "{preset:?}: {block}");
            assert!(!block.contains("border-radius: 0;"), "{preset:?}: {block}");
            assert!(css.contains("outline: none;"), "{preset:?}");
        }
    }
}

/// Espaçamentos proporcionais ao "Tamanho geral da dock". Em 100% não muda nada.
fn scaled_spacing_rules(config: &Config) -> String {
    let f = config.appearance.dock_scale_factor();
    if (f - 1.0).abs() < 0.001 {
        return String::new();
    }
    let px = |v: f64| (v * f).round() as i32;
    format!(
        ".dock {{ padding: {p}px; }}\n         separator.dock-sep {{ margin: {m1}px {m2}px; }}\n         .dock-vertical separator.dock-sep {{ margin: {m2}px {m1}px; }}\n         .tray {{ padding: {t}px; }}\n",
        p = px(4.0),
        m1 = px(8.0),
        m2 = px(4.0),
        t = px(2.0),
    )
}
