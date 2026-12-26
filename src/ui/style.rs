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

/// Luminância relativa sRGB (0.0 = preto, 1.0 = branco).
pub fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    fn channel(c: u8) -> f64 {
        let s = f64::from(c) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

pub fn is_light_color(r: u8, g: u8, b: u8) -> bool {
    relative_luminance(r, g, b) > 0.42
}

fn custom_rgb(config: &Config) -> (u8, u8, u8) {
    crate::config::parse_hex_rgb(&config.appearance.background_color).unwrap_or((28, 28, 32))
}

fn stylesheet(config: &Config) -> String {
    let radius = config.appearance.corner_radius;
    let opacity = config.appearance.opacity;
    let (bg_r, bg_g, bg_b) = custom_rgb(config);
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
            background-color: rgba({bg_r}, {bg_g}, {bg_b}, {opacity});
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
        /* Breeze dá margem negativa ao slider de qualquer barra de rolagem.
           Zerar em todas evita o aviso GtkGizmo (slider) -2, também na
           pré-visualização e na lista de ícones. */
        scrollbar slider {{
            margin: 0;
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
        button.dock-scroll-indicator {{
            background: transparent;
            border: none;
            border-radius: 6px;
            min-width: 24px;
            min-height: 16px;
            padding: 0;
            margin: 0;
            color: rgba(255, 255, 255, 0.82);
        }}
        button.dock-scroll-indicator:hover {{
            background: rgba(255, 255, 255, 0.14);
        }}
        button.dock-manual-sep-btn {{
            background: transparent;
            border: none;
            padding: 0;
            margin: 0;
            min-width: 0;
            min-height: 0;
        }}
        button.dock-manual-sep-btn:hover {{
            background: transparent;
        }}
        .dock-stack {{
            min-width: 220px;
        }}
        .dock-stack-title {{
            font-weight: 600;
            padding: 4px 10px 6px 10px;
        }}
        .dock-stack-empty {{
            opacity: 0.65;
            padding: 8px 10px;
        }}
        {vertical}
        {scaled}
        {glass}
        {menu}
        window.dock-animation,
        window.dock-animation drawingarea {{
            background: transparent;
        }}
        "#,
        preset = preset_rules(config),
        vertical = vertical_rules(config),
        scaled = scaled_spacing_rules(config),
        glass = glass_rules(config),
        menu = menu_rules(config),
    )
}

/// Vidro por cima da predefinição. Os temas opacos passam a deixar o fundo aparecer.
fn glass_rules(config: &Config) -> String {
    if !config.appearance.blur {
        return ".dock { backdrop-filter: none; }\n".to_string();
    }
    let alpha = glass_alpha(config.appearance.opacity);
    let dir = glass_direction(config);
    let fill = match config.appearance.preset {
        DockPreset::Custom | DockPreset::Fruit27 | DockPreset::FruitSequoia => {
            return ".dock, .dock.dock-vertical { backdrop-filter: blur(32px); }\n".to_string();
        }
        DockPreset::FruitMavericks => {
            format!(
                ".dock, .dock.dock-vertical {{ background-color: rgba(18, 18, 22, {alpha:.3}); backdrop-filter: blur(32px); }}\n"
            )
        }
        DockPreset::BlackPiano => format!(
            ".dock, .dock.dock-vertical {{
                background-color: rgba(0, 0, 0, {alpha:.3});
                background-image: linear-gradient({dir}, rgba(70, 70, 70, {top:.3}) 0%, rgba(18, 18, 18, {alpha:.3}) 42%, rgba(0, 0, 0, {alpha:.3}) 100%);
                backdrop-filter: blur(32px);
             }}\n",
            top = (alpha + 0.12).min(0.92),
            dir = dir,
        ),
        DockPreset::JanelaBlue => format!(
            ".dock, .dock.dock-vertical {{
                background-color: rgba(31, 95, 208, {alpha:.3});
                background-image: linear-gradient({dir}, rgba(74, 148, 240, {top:.3}) 0%, rgba(36, 95, 200, {alpha:.3}) 50%, rgba(61, 127, 224, {top:.3}) 100%);
                backdrop-filter: blur(32px);
             }}
             .tray, .dock-vertical .tray {{ background-image: linear-gradient({dir}, rgba(26, 167, 232, {alpha:.3}) 0%, rgba(13, 127, 196, {alpha:.3}) 100%); }}\n",
            top = (alpha + 0.08).min(0.92),
            dir = dir,
        ),
        DockPreset::JanelaOliva => format!(
            ".dock, .dock.dock-vertical {{
                background-color: rgba(124, 138, 69, {alpha:.3});
                background-image: linear-gradient({dir}, rgba(185, 196, 122, {top:.3}) 0%, rgba(123, 139, 66, {alpha:.3}) 50%, rgba(139, 154, 76, {top:.3}) 100%);
                backdrop-filter: blur(32px);
             }}
             .tray, .dock-vertical .tray {{ background-image: linear-gradient({dir}, rgba(149, 164, 87, {alpha:.3}) 0%, rgba(114, 129, 56, {alpha:.3}) 100%); }}\n",
            top = (alpha + 0.08).min(0.92),
            dir = dir,
        ),
        DockPreset::JanelaMetal => format!(
            ".dock, .dock.dock-vertical {{
                background-color: rgba(215, 217, 228, {alpha:.3});
                background-image: linear-gradient({dir}, rgba(241, 242, 247, {top:.3}) 0%, rgba(186, 188, 201, {alpha:.3}) 55%, rgba(195, 197, 210, {top:.3}) 100%);
                backdrop-filter: blur(32px);
             }}
             .tray, .dock-vertical .tray {{ background-image: linear-gradient({dir}, rgba(118, 123, 144, {alpha:.3}) 0%, rgba(95, 100, 120, {alpha:.3}) 100%); }}\n",
            top = (alpha + 0.08).min(0.92),
            dir = dir,
        ),
        DockPreset::Janela98 => format!(
            ".dock, .dock.dock-vertical {{
                background-color: rgba(192, 192, 192, {alpha:.3});
                background-image: none;
                backdrop-filter: blur(32px);
             }}
             .tray, .dock-vertical .tray {{ background-color: rgba(104, 104, 104, {alpha:.3}); }}\n"
        ),
    };
    fill
}

/// Na dock lateral o degradê do vidro corre da borda da tela para dentro.
fn glass_direction(config: &Config) -> &'static str {
    use crate::config::DockPosition;
    match config.behavior.position {
        DockPosition::Left => "to right",
        DockPosition::Right => "to left",
        DockPosition::Bottom => "to bottom",
    }
}

fn glass_alpha(opacity: f32) -> f64 {
    f64::from(opacity).clamp(0.28, 0.78)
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
        DockPreset::Custom => {
            let (r, g, b) = custom_rgb(config);
            if is_light_color(r, g, b) {
                "separator.dock-sep { background: rgba(24, 24, 28, 0.25); }
.dot { background: rgba(24, 24, 28, 0.85); }
button.dock-scroll-indicator { color: #18181c; }
button.dock-scroll-indicator:hover { background: rgba(0, 0, 0, 0.10); }
".to_string()
            } else {
                String::new()
            }
        }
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
            cfg.appearance.blur = true;
            let glass = stylesheet(&cfg);
            assert!(glass.contains("backdrop-filter: blur(32px);"), "{preset:?}");
            assert!(glass.contains("rgba("), "{preset:?} glass translúcido");
            cfg.behavior.position = crate::config::DockPosition::Left;
            let side = stylesheet(&cfg);
            assert!(side.contains(".dock.dock-vertical"), "{preset:?} glass lateral");
            if preset != DockPreset::Janela98 {
                assert!(side.contains("to right"), "{preset:?} degradê lateral");
            }
            cfg.behavior.position = crate::config::DockPosition::Bottom;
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

/// Raio dos cantos do menu: acompanha a dock, mas fica entre 0 e 14 px
/// para o menu continuar com cara de menu mesmo com a dock em pílula.
pub fn menu_radius(corner_radius: u32) -> u32 {
    corner_radius.min(14)
}

struct MenuPalette {
    background: String,
    text: &'static str,
    hover: &'static str,
    separator: &'static str,
    border: String,
    shadow: String,
}

fn rgba(r: u8, g: u8, b: u8, a: f64) -> String {
    format!("rgba({r}, {g}, {b}, {a:.3})")
}

/// Fundo do menu do botão direito: as mesmas cores e o mesmo degradê da
/// barra da dock em cada predefinição, com ou sem o vidro.
fn menu_palette(config: &Config) -> MenuPalette {
    let a = &config.appearance;
    let glass = a.blur;
    let opacity = f64::from(a.opacity);
    // Com vidro, a mesma transparência que a dock usa no vidro.
    let alpha = if glass { glass_alpha(a.opacity) } else { opacity };
    let top = (alpha + 0.08).min(0.96);
    let bw = a.border_width.max(1);
    let bo = a.border_opacity;
    let light_border = format!("border: {bw}px solid rgba(255, 255, 255, {:.2});", bo.max(0.18));
    let soft_shadow = "box-shadow: 0 8px 24px rgba(0, 0, 0, 0.38), inset 0 1px 1px rgba(255, 255, 255, 0.22);".to_string();
    let gradient = |base: (u8, u8, u8), stops: &str| {
        format!(
            "background-color: {}; background-image: linear-gradient(to bottom, {stops});",
            rgba(base.0, base.1, base.2, if glass { alpha } else { 1.0 })
        )
    };
    match a.preset {
        DockPreset::Custom => {
            // Mesmo fundo, mesma opacidade e mesmo contorno da dock personalizada.
            let (r, g, b) = custom_rgb(config);
            let light = is_light_color(r, g, b);
            let (border, shadow) = outline_rules(a.border_width, a.border_opacity);
            MenuPalette {
                background: format!("background-color: {}; background-image: none;", rgba(r, g, b, alpha)),
                text: if light { "#18181c" } else { "#f4f4f5" },
                hover: if light { "rgba(0, 0, 0, 0.10)" } else { "rgba(255, 255, 255, 0.12)" },
                separator: if light { "rgba(0, 0, 0, 0.20)" } else { "rgba(255, 255, 255, 0.22)" },
                border,
                shadow,
            }
        }
        DockPreset::Fruit27 => MenuPalette {
            background: format!(
                "background-color: transparent; background-image: linear-gradient(to bottom, {}, {});",
                rgba(255, 255, 255, (opacity + 0.18).min(0.92)),
                rgba(214, 224, 238, opacity)
            ),
            text: "#1d2433",
            hover: "rgba(40, 70, 120, 0.14)",
            separator: "rgba(60, 70, 90, 0.28)",
            border: format!("border: {bw}px solid rgba(255, 255, 255, {:.2});", bo.max(0.5)),
            shadow: "box-shadow: 0 10px 26px rgba(0, 0, 0, 0.28), inset 0 1px 1px rgba(255, 255, 255, 0.8);".to_string(),
        },
        DockPreset::FruitMavericks => MenuPalette {
            background: format!(
                "background-color: {}; background-image: none;",
                rgba(22, 22, 26, if glass { glass_alpha(a.opacity) } else { 0.94 })
            ),
            text: "#f4f4f5",
            hover: "rgba(120, 220, 255, 0.20)",
            separator: "rgba(255, 255, 255, 0.30)",
            border: light_border,
            shadow: soft_shadow,
        },
        DockPreset::FruitSequoia => MenuPalette {
            background: format!(
                "background-color: transparent; background-image: linear-gradient(to bottom, {}, {});",
                rgba(72, 72, 78, (opacity + 0.08).min(0.95)),
                rgba(34, 34, 38, opacity)
            ),
            text: "#f2f2f5",
            hover: "rgba(255, 255, 255, 0.14)",
            separator: "rgba(255, 255, 255, 0.22)",
            border: light_border,
            shadow: soft_shadow,
        },
        DockPreset::BlackPiano => MenuPalette {
            background: if glass {
                gradient(
                    (0, 0, 0),
                    &format!(
                        "{} 0%, {} 42%, {} 100%",
                        rgba(70, 70, 70, (alpha + 0.12).min(0.92)),
                        rgba(18, 18, 18, alpha),
                        rgba(0, 0, 0, alpha)
                    ),
                )
            } else {
                "background-color: #000000; background-image: linear-gradient(to bottom, rgba(70, 70, 70, 0.95) 0%, rgba(18, 18, 18, 0.98) 42%, #000000 55%, #050505 100%);".to_string()
            },
            text: "#ffffff",
            hover: "rgba(255, 255, 255, 0.16)",
            separator: "rgba(255, 255, 255, 0.18)",
            border: format!("border: {bw}px solid rgba(255, 255, 255, {:.2});", bo.max(0.12)),
            shadow: "box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55), inset 0 1px 1px rgba(255, 255, 255, 0.22);".to_string(),
        },
        DockPreset::JanelaBlue => MenuPalette {
            background: if glass {
                gradient(
                    (31, 95, 208),
                    &format!(
                        "{} 0%, {} 50%, {} 100%",
                        rgba(74, 148, 240, top),
                        rgba(36, 95, 200, alpha),
                        rgba(61, 127, 224, top)
                    ),
                )
            } else {
                "background-color: #1f5fd0; background-image: linear-gradient(to bottom, #4a94f0 0%, #3b82e6 8%, #2f6fd9 18%, #245fc8 50%, #1f55bd 88%, #3d7fe0 100%);".to_string()
            },
            text: "#ffffff",
            hover: "rgba(255, 255, 255, 0.22)",
            separator: "rgba(255, 255, 255, 0.35)",
            border: format!("border: {bw}px solid rgba(170, 205, 255, {:.2});", bo.max(0.6)),
            shadow: "box-shadow: 0 8px 22px rgba(0, 0, 0, 0.40), inset 0 1px 1px rgba(255, 255, 255, 0.45);".to_string(),
        },
        DockPreset::JanelaOliva => MenuPalette {
            background: if glass {
                gradient(
                    (124, 138, 69),
                    &format!(
                        "{} 0%, {} 50%, {} 100%",
                        rgba(185, 196, 122, top),
                        rgba(123, 139, 66, alpha),
                        rgba(139, 154, 76, top)
                    ),
                )
            } else {
                "background-color: #7c8a45; background-image: linear-gradient(to bottom, #b9c47a 0%, #a3b064 8%, #8d9c50 18%, #7b8b42 50%, #6c7c38 88%, #8b9a4c 100%);".to_string()
            },
            text: "#ffffff",
            hover: "rgba(255, 255, 255, 0.22)",
            separator: "rgba(255, 255, 255, 0.35)",
            border: format!("border: {bw}px solid rgba(225, 232, 180, {:.2});", bo.max(0.6)),
            shadow: "box-shadow: 0 8px 22px rgba(0, 0, 0, 0.40), inset 0 1px 1px rgba(255, 255, 255, 0.45);".to_string(),
        },
        DockPreset::JanelaMetal => MenuPalette {
            background: if glass {
                gradient(
                    (215, 217, 228),
                    &format!(
                        "{} 0%, {} 55%, {} 100%",
                        rgba(241, 242, 247, top),
                        rgba(186, 188, 201, alpha),
                        rgba(195, 197, 210, top)
                    ),
                )
            } else {
                "background-color: #d7d9e4; background-image: linear-gradient(to bottom, #f1f2f7 0%, #d7d9e4 18%, #babcc9 55%, #a3a6b8 88%, #c3c5d2 100%);".to_string()
            },
            text: "#1f2230",
            hover: "rgba(40, 60, 120, 0.16)",
            separator: "rgba(60, 64, 84, 0.35)",
            border: format!("border: {bw}px solid rgba(120, 124, 145, {:.2});", bo.max(0.6)),
            shadow: "box-shadow: 0 8px 22px rgba(0, 0, 0, 0.35), inset 0 1px 1px rgba(255, 255, 255, 0.85);".to_string(),
        },
        DockPreset::Janela98 => MenuPalette {
            background: format!(
                "background-color: {}; background-image: none;",
                if glass { rgba(192, 192, 192, alpha) } else { "#c0c0c0".to_string() }
            ),
            text: "#000000",
            hover: "#0a246a",
            separator: "#808080",
            border: "border: 2px solid; border-color: #ffffff #404040 #404040 #ffffff;".to_string(),
            shadow: "box-shadow: 1px 1px 0 #000000, inset -1px -1px 0 #808080, inset 1px 1px 0 #dfdfdf;".to_string(),
        },
    }
}

/// CSS do menu do botão direito: mesma paleta da dock e, com o vidro ligado,
/// o mesmo desfoque de fundo.
fn menu_rules(config: &Config) -> String {
    let p = menu_palette(config);
    let radius = if config.appearance.preset == DockPreset::Custom {
        config.appearance.corner_radius
    } else {
        menu_radius(config.appearance.corner_radius)
    };
    let item_radius = if config.appearance.preset == DockPreset::Janela98 {
        0
    } else {
        radius.min(8)
    };
    let backdrop = if config.appearance.blur {
        "backdrop-filter: blur(32px);"
    } else {
        "backdrop-filter: none;"
    };
    let hover_text = if config.appearance.preset == DockPreset::Janela98 {
        "color: #ffffff;"
    } else {
        ""
    };
    let disabled = if p.text == "#000000" || p.text.starts_with("#1") {
        "rgba(0, 0, 0, 0.40)"
    } else {
        "rgba(244, 244, 245, 0.40)"
    };
    format!(
        ".dock-menu {{
            {bg}
            {border}
            border-radius: {radius}px;
            {shadow}
            {backdrop}
        }}
        button.dock-menu-item {{ background: transparent; background-image: none; color: {text}; border-radius: {item_radius}px; }}
        button.dock-menu-item label {{ color: {text}; }}
        button.dock-menu-item:hover {{ background: {hover}; }}
        button.dock-menu-item:hover label {{ {hover_text} }}
        button.dock-menu-item:disabled, button.dock-menu-item:disabled label {{ color: {disabled}; }}
        .dock-menu separator {{ background: {sep}; }}
        .dock-stack-title, .dock-stack-empty {{ color: {text}; }}
        window.dock-menu-window {{ {backdrop} }}
",
        bg = p.background,
        border = p.border,
        shadow = p.shadow,
        text = p.text,
        hover = p.hover,
        sep = p.separator,
    )
}

#[cfg(test)]
mod menu_theme_tests {
    use super::*;

    fn css(preset: DockPreset, glass: bool) -> String {
        let mut cfg = Config::default();
        cfg.appearance.preset = preset;
        cfg.appearance.blur = glass;
        menu_rules(&cfg)
    }

    #[test]
    fn every_preset_styles_the_menu_with_and_without_glass() {
        for preset in DockPreset::ALL {
            let plain = css(preset, false);
            let glass = css(preset, true);
            assert!(plain.contains(".dock-menu {"), "{preset:?}");
            assert!(plain.contains("backdrop-filter: none;"), "{preset:?}");
            assert!(glass.contains("backdrop-filter: blur(32px);"), "{preset:?}");
            assert!(plain.contains("button.dock-menu-item:hover"), "{preset:?}");
        }
    }

    #[test]
    fn presets_use_their_dock_palette() {
        assert!(css(DockPreset::JanelaBlue, false).contains("background-color: #1f5fd0;"));
        assert!(css(DockPreset::JanelaOliva, false).contains("background-color: #7c8a45;"));
        // Com vidro, o menu usa o mesmo degradê translúcido da dock.
        assert!(css(DockPreset::JanelaBlue, true).contains("rgba(31, 95, 208,"));
        assert!(css(DockPreset::JanelaOliva, true).contains("rgba(124, 138, 69,"));
        assert!(css(DockPreset::JanelaMetal, false).contains("color: #1f2230;"));
        assert!(css(DockPreset::Janela98, false).contains("#ffffff #404040 #404040 #ffffff"));
        assert!(css(DockPreset::BlackPiano, false).contains("background-color: #000000;"));
        assert!(css(DockPreset::Fruit27, false).contains("color: #1d2433;"));
    }

    #[test]
    fn custom_menu_is_dark_with_light_text_and_user_border() {
        let mut cfg = Config::default();
        cfg.appearance.preset = DockPreset::Custom;
        cfg.appearance.border_width = 2;
        cfg.appearance.border_opacity = 0.5;
        let css = menu_rules(&cfg);
        assert!(css.contains("rgba(28, 28, 32"));
        assert!(css.contains("color: #f4f4f5;"));
        assert!(css.contains("border: 2px solid rgba(255, 255, 255, 0.50);"));
    }

    #[test]
    fn custom_menu_follows_opacity_radius_and_no_border() {
        let mut cfg = Config::default();
        cfg.appearance.preset = DockPreset::Custom;
        cfg.appearance.blur = false;
        cfg.appearance.opacity = 0.5;
        cfg.appearance.corner_radius = 30;
        cfg.appearance.border_width = 0;
        let css = menu_rules(&cfg);
        assert!(css.contains("rgba(28, 28, 32, 0.500)"), "{css}");
        assert!(css.contains("border-radius: 30px;"), "{css}");
        assert!(css.contains("border: none;"), "{css}");
    }

    #[test]
    fn menu_items_are_transparent_at_rest() {
        for preset in DockPreset::ALL {
            assert!(css(preset, false).contains("button.dock-menu-item { background: transparent;"));
        }
    }

    #[test]
    fn menu_radius_is_capped() {
        assert_eq!(menu_radius(0), 0);
        assert_eq!(menu_radius(10), 10);
        assert_eq!(menu_radius(60), 14);
    }
}

#[cfg(test)]
mod slider_css_tests {
    #[test]
    fn every_scrollbar_slider_has_no_negative_margin() {
        let css = super::stylesheet(&crate::config::Config::default());
        let rule = "\n        scrollbar slider {\n            margin: 0;\n        }";
        assert!(css.contains(rule), "{css}");
    }
}

#[cfg(test)]
mod custom_color_css_tests {
    use super::*;

    #[test]
    fn custom_light_and_dark_colors_compute_contrasting_text() {
        assert!(!is_light_color(28, 28, 32));
        assert!(is_light_color(240, 240, 245));

        let mut dark = Config::default();
        dark.appearance.preset = DockPreset::Custom;
        dark.appearance.background_color = "#102030".into();
        let dark_css = stylesheet(&dark);
        assert!(dark_css.contains("rgba(16, 32, 48,"));
        assert!(menu_rules(&dark).contains("color: #f4f4f5;"));

        let mut light = Config::default();
        light.appearance.preset = DockPreset::Custom;
        light.appearance.background_color = "#f2f4f8".into();
        let light_css = stylesheet(&light);
        assert!(light_css.contains("rgba(242, 244, 248,"));
        assert!(menu_rules(&light).contains("color: #18181c;"));
        assert!(menu_rules(&light).contains("rgba(0, 0, 0, 0.10)"));
    }
}
