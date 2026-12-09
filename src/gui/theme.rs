use eframe::egui;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, Style, TextStyle, Theme, ThemePreference, Visuals, style::ScrollStyle, vec2,
};
use std::sync::Arc;

/// Font family for semibold UI text such as section headers.
pub const SEMIBOLD: &str = "semibold";
/// Font family for Phosphor icon glyphs.
pub const ICONS: &str = "icons";

const INTER_REGULAR: &str = "Inter";
const INTER_SEMIBOLD: &str = "Inter-SemiBold";
const JETBRAINS_MONO: &str = "JetBrainsMono";
const PHOSPHOR: &str = "phosphor";

/// Workbench and graph colors for one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,

    pub editor_bg: Color32,
    pub sidebar_bg: Color32,
    pub activity_bg: Color32,
    pub popup_bg: Color32,
    pub panel_border: Color32,
    pub fg: Color32,
    pub fg_strong: Color32,
    pub fg_muted: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    pub link: Color32,
    pub statusbar_bg: Color32,
    pub statusbar_fg: Color32,
    pub statusbar_hover: Color32,
    pub hover_bg: Color32,
    pub selection_bg: Color32,
    pub input_bg: Color32,
    pub input_border: Color32,
    pub focus_border: Color32,
    pub badge_bg: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub symbol_function: Color32,
    pub symbol_class: Color32,

    pub canvas_grid: Color32,
    pub edge: Color32,
    pub edge_dim: Color32,
    pub edge_highlight: Color32,
    pub node_border: Color32,
    pub label_bg: Color32,
}

impl Palette {
    /// Colors modeled on VS Code's Dark Modern theme.
    pub const DARK: Palette = Palette {
        dark: true,

        editor_bg: Color32::from_rgb(0x1F, 0x1F, 0x1F),
        sidebar_bg: Color32::from_rgb(0x18, 0x18, 0x18),
        activity_bg: Color32::from_rgb(0x18, 0x18, 0x18),
        popup_bg: Color32::from_rgb(0x20, 0x20, 0x20),
        panel_border: Color32::from_rgb(0x2B, 0x2B, 0x2B),
        fg: Color32::from_rgb(0xCC, 0xCC, 0xCC),
        fg_strong: Color32::from_rgb(0xE7, 0xE7, 0xE7),
        fg_muted: Color32::from_rgb(0x9D, 0x9D, 0x9D),
        accent: Color32::from_rgb(0x00, 0x78, 0xD4),
        accent_fg: Color32::WHITE,
        link: Color32::from_rgb(0x4D, 0xAA, 0xFC),
        statusbar_bg: Color32::from_rgb(0x00, 0x78, 0xD4),
        statusbar_fg: Color32::WHITE,
        statusbar_hover: Color32::from_rgba_premultiplied(0x1F, 0x1F, 0x1F, 0x1F),
        hover_bg: Color32::from_rgb(0x2A, 0x2D, 0x2E),
        selection_bg: Color32::from_rgb(0x04, 0x39, 0x5E),
        input_bg: Color32::from_rgb(0x31, 0x31, 0x31),
        input_border: Color32::from_rgb(0x3C, 0x3C, 0x3C),
        focus_border: Color32::from_rgb(0x00, 0x78, 0xD4),
        badge_bg: Color32::from_rgb(0x61, 0x61, 0x61),
        warning: Color32::from_rgb(0xCC, 0xA7, 0x00),
        error: Color32::from_rgb(0xF1, 0x4C, 0x4C),
        symbol_function: Color32::from_rgb(0xB1, 0x80, 0xD7),
        symbol_class: Color32::from_rgb(0xEE, 0x9D, 0x28),

        canvas_grid: Color32::from_rgb(0x30, 0x30, 0x30),
        edge: Color32::from_rgba_premultiplied(0x5A, 0x60, 0x66, 0xB4),
        edge_dim: Color32::from_rgba_premultiplied(0x18, 0x1A, 0x1C, 0x40),
        edge_highlight: Color32::from_rgb(0x37, 0x94, 0xFF),
        node_border: Color32::from_rgb(0x1F, 0x1F, 0x1F),
        label_bg: Color32::from_rgb(0x25, 0x25, 0x26),
    };

    /// Colors modeled on VS Code's Light Modern theme.
    pub const LIGHT: Palette = Palette {
        dark: false,

        editor_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        sidebar_bg: Color32::from_rgb(0xF8, 0xF8, 0xF8),
        activity_bg: Color32::from_rgb(0xF8, 0xF8, 0xF8),
        popup_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        panel_border: Color32::from_rgb(0xE5, 0xE5, 0xE5),
        fg: Color32::from_rgb(0x3B, 0x3B, 0x3B),
        fg_strong: Color32::from_rgb(0x1F, 0x1F, 0x1F),
        fg_muted: Color32::from_rgb(0x6E, 0x6E, 0x6E),
        accent: Color32::from_rgb(0x00, 0x5F, 0xB8),
        accent_fg: Color32::WHITE,
        link: Color32::from_rgb(0x00, 0x5F, 0xB8),
        statusbar_bg: Color32::from_rgb(0x00, 0x5F, 0xB8),
        statusbar_fg: Color32::WHITE,
        statusbar_hover: Color32::from_rgba_premultiplied(0x1F, 0x1F, 0x1F, 0x1F),
        hover_bg: Color32::from_rgb(0xF0, 0xF0, 0xF0),
        selection_bg: Color32::from_rgb(0xE4, 0xE6, 0xF1),
        input_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        input_border: Color32::from_rgb(0xCE, 0xCE, 0xCE),
        focus_border: Color32::from_rgb(0x00, 0x5F, 0xB8),
        badge_bg: Color32::from_rgb(0xCC, 0xCC, 0xCC),
        warning: Color32::from_rgb(0xBF, 0x88, 0x03),
        error: Color32::from_rgb(0xE5, 0x14, 0x00),
        symbol_function: Color32::from_rgb(0x65, 0x2D, 0x90),
        symbol_class: Color32::from_rgb(0xD6, 0x7E, 0x00),

        canvas_grid: Color32::from_rgb(0xE3, 0xE3, 0xE3),
        edge: Color32::from_rgba_premultiplied(0x6E, 0x76, 0x81, 0xB4),
        edge_dim: Color32::from_rgba_premultiplied(0x2C, 0x2F, 0x33, 0x48),
        edge_highlight: Color32::from_rgb(0x00, 0x5F, 0xB8),
        node_border: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        label_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    };

    pub fn for_theme(theme: Theme) -> &'static Palette {
        match theme {
            Theme::Dark => &Self::DARK,
            Theme::Light => &Self::LIGHT,
        }
    }

    /// The palette of the theme `ctx` currently renders with.
    pub fn of(ctx: &Context) -> &'static Palette {
        Self::for_theme(ctx.theme())
    }
}

/// Builds the egui style for `palette`.
pub fn style_for(palette: &Palette) -> Style {
    let p = palette;
    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    let radius = CornerRadius::same(4);
    let text = |color| Stroke::new(1.0, color);

    let widgets = &mut visuals.widgets;
    // Static chrome: labels, separators and panel borders.
    widgets.noninteractive.bg_fill = p.sidebar_bg;
    widgets.noninteractive.weak_bg_fill = p.sidebar_bg;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.panel_border);
    widgets.noninteractive.fg_stroke = text(p.fg);
    widgets.noninteractive.corner_radius = radius;
    // Buttons and other controls are flat until hovered.
    widgets.inactive.bg_fill = p.input_bg;
    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    widgets.inactive.bg_stroke = Stroke::NONE;
    widgets.inactive.fg_stroke = text(p.fg);
    widgets.inactive.corner_radius = radius;
    widgets.hovered.bg_fill = p.hover_bg;
    widgets.hovered.weak_bg_fill = p.hover_bg;
    widgets.hovered.bg_stroke = Stroke::NONE;
    widgets.hovered.fg_stroke = text(p.fg_strong);
    widgets.hovered.corner_radius = radius;
    widgets.hovered.expansion = 0.0;
    widgets.active.bg_fill = p.selection_bg;
    widgets.active.weak_bg_fill = p.selection_bg;
    widgets.active.bg_stroke = Stroke::new(1.0, p.focus_border);
    widgets.active.fg_stroke = text(p.fg_strong);
    widgets.active.corner_radius = radius;
    widgets.active.expansion = 0.0;
    widgets.open.bg_fill = p.hover_bg;
    widgets.open.weak_bg_fill = p.hover_bg;
    widgets.open.bg_stroke = Stroke::new(1.0, p.focus_border);
    widgets.open.fg_stroke = text(p.fg_strong);
    widgets.open.corner_radius = radius;

    visuals.selection.bg_fill = p.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0, p.fg_strong);
    visuals.hyperlink_color = p.link;
    visuals.faint_bg_color = p.hover_bg;
    visuals.extreme_bg_color = p.input_bg;
    visuals.text_edit_bg_color = Some(p.input_bg);
    visuals.code.bg_color = p.hover_bg;
    visuals.code.stroke = Stroke::NONE;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.error;
    visuals.panel_fill = p.sidebar_bg;
    visuals.window_fill = p.popup_bg;
    visuals.window_stroke = Stroke::new(1.0, p.panel_border);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(6);
    let shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 110 } else { 40 }),
    };
    visuals.window_shadow = shadow;
    visuals.popup_shadow = shadow;
    visuals.collapsing_header_frame = false;
    visuals.indent_has_left_vline = true;

    let mut style = Style {
        visuals,
        animation_time: 0.1,
        ..Style::default()
    };

    let spacing = &mut style.spacing;
    spacing.item_spacing = vec2(6.0, 4.0);
    spacing.button_padding = vec2(8.0, 3.0);
    spacing.interact_size.y = 22.0;
    spacing.indent = 14.0;
    spacing.icon_spacing = 6.0;
    spacing.window_margin = Margin::same(8);
    spacing.menu_margin = Margin::same(4);
    spacing.scroll = ScrollStyle {
        bar_width: 8.0,
        ..ScrollStyle::floating()
    };

    style.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Heading, FontId::proportional(15.0)),
        (TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();

    style
}

/// Font definitions with Inter for UI text, JetBrains Mono for code, and Phosphor icons.
pub fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut add_font = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add_font(
        INTER_REGULAR,
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    );
    add_font(
        INTER_SEMIBOLD,
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    );
    add_font(
        JETBRAINS_MONO,
        include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
    );

    // egui's bundled fonts stay behind ours as fallbacks (emoji, symbols).
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, INTER_REGULAR.to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, JETBRAINS_MONO.to_owned());

    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // Semibold shares the proportional fallbacks (including icons), led by Inter SemiBold.
    let mut semibold = fonts.families[&FontFamily::Proportional].clone();
    semibold.retain(|font| font != INTER_REGULAR);
    semibold.insert(0, INTER_SEMIBOLD.to_owned());
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold);

    // Inter defines glyphs at some of Phosphor's private-use codepoints, so icons need a
    // family where Phosphor comes first.
    let mut icon_family = fonts.families[&FontFamily::Proportional].clone();
    icon_family.retain(|font| font != PHOSPHOR);
    icon_family.insert(0, PHOSPHOR.to_owned());
    fonts
        .families
        .insert(FontFamily::Name(ICONS.into()), icon_family);

    fonts
}

/// Installs fonts and both theme styles on `ctx`, following the OS light/dark setting.
pub fn install(ctx: &Context) {
    ctx.set_fonts(font_definitions());
    ctx.set_style_of(Theme::Dark, style_for(&Palette::DARK));
    ctx.set_style_of(Theme::Light, style_for(&Palette::LIGHT));
    ctx.set_theme(ThemePreference::System);
}

/// Font for semibold text of `size` points.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// Font for Phosphor icon glyphs of `size` points.
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(channel: u8) -> f64 {
        let c = channel as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(color: Color32) -> f64 {
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }

    /// WCAG 2 contrast ratio between two opaque colors.
    fn contrast(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    const PALETTES: [(&str, Palette); 2] = [("dark", Palette::DARK), ("light", Palette::LIGHT)];

    #[test]
    fn body_text_meets_wcag_aa_on_every_surface() {
        for (name, p) in PALETTES {
            for (surface, bg) in [
                ("editor", p.editor_bg),
                ("sidebar", p.sidebar_bg),
                ("popup", p.popup_bg),
                ("selection", p.selection_bg),
                ("hover", p.hover_bg),
            ] {
                let ratio = contrast(p.fg, bg);
                assert!(ratio >= 4.5, "{name} fg on {surface}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn muted_text_meets_wcag_aa_on_sidebar() {
        for (name, p) in PALETTES {
            let ratio = contrast(p.fg_muted, p.sidebar_bg);
            assert!(ratio >= 4.5, "{name}: {ratio:.2}");
        }
    }

    #[test]
    fn status_bar_text_meets_wcag_aa() {
        for (name, p) in PALETTES {
            let ratio = contrast(p.statusbar_fg, p.statusbar_bg);
            assert!(ratio >= 4.5, "{name}: {ratio:.2}");
        }
    }

    #[test]
    fn palette_for_theme_matches_mode() {
        assert!(Palette::for_theme(Theme::Dark).dark);
        assert!(!Palette::for_theme(Theme::Light).dark);
    }

    #[test]
    fn style_mode_and_surfaces_follow_palette() {
        for (name, p) in PALETTES {
            let style = style_for(&p);
            assert_eq!(style.visuals.dark_mode, p.dark, "{name}");
            assert_eq!(style.visuals.panel_fill, p.sidebar_bg, "{name}");
            assert_eq!(style.visuals.selection.bg_fill, p.selection_bg, "{name}");
            assert_eq!(
                style.visuals.widgets.noninteractive.bg_stroke.color, p.panel_border,
                "{name}"
            );
        }
    }

    #[test]
    fn style_buttons_are_flat_until_hovered() {
        let style = style_for(&Palette::DARK);
        let widgets = &style.visuals.widgets;
        assert_eq!(widgets.inactive.weak_bg_fill, Color32::TRANSPARENT);
        assert_eq!(widgets.inactive.bg_stroke, Stroke::NONE);
        assert_eq!(widgets.hovered.weak_bg_fill, Palette::DARK.hover_bg);
    }

    #[test]
    fn style_uses_compact_text_sizes() {
        let style = style_for(&Palette::LIGHT);
        assert_eq!(style.text_styles[&TextStyle::Body].size, 13.0);
        assert_eq!(style.text_styles[&TextStyle::Small].size, 11.0);
        assert_eq!(
            style.text_styles[&TextStyle::Monospace].family,
            FontFamily::Monospace
        );
    }

    #[test]
    fn fonts_put_inter_and_jetbrains_mono_first() {
        let fonts = font_definitions();
        assert_eq!(fonts.families[&FontFamily::Proportional][0], INTER_REGULAR);
        assert_eq!(fonts.families[&FontFamily::Monospace][0], JETBRAINS_MONO);
    }

    #[test]
    fn icon_family_resolves_phosphor_before_text_fonts() {
        let fonts = font_definitions();
        let icon_family = &fonts.families[&FontFamily::Name(ICONS.into())];
        assert_eq!(icon_family[0], "phosphor");
        assert_eq!(icon_font(14.0).family, FontFamily::Name(ICONS.into()));
    }

    #[test]
    fn fonts_register_semibold_family_and_icons() {
        let fonts = font_definitions();
        let semibold = &fonts.families[&FontFamily::Name(SEMIBOLD.into())];
        assert_eq!(semibold[0], INTER_SEMIBOLD);
        assert!(semibold.iter().any(|font| font == "phosphor"));
        assert!(
            fonts.families[&FontFamily::Proportional]
                .iter()
                .any(|font| font == "phosphor")
        );
    }

    #[test]
    fn install_sets_both_styles_and_follows_system_theme() {
        let ctx = Context::default();

        install(&ctx);

        assert_eq!(
            ctx.style_of(Theme::Dark).visuals.panel_fill,
            Palette::DARK.sidebar_bg
        );
        assert_eq!(
            ctx.style_of(Theme::Light).visuals.panel_fill,
            Palette::LIGHT.sidebar_bg
        );
        assert_eq!(
            ctx.options(|opt| opt.theme_preference),
            ThemePreference::System
        );
    }
}
