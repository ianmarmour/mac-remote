//! Colors, fonts, and spacing.

use std::{fs, sync::Arc};

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Stroke,
    TextStyle, Theme, ThemePreference, Ui, vec2,
};

/// The size of headings.
pub const HEADING_SIZE: f32 = 17.0;
/// The size of most text.
pub const BODY_SIZE: f32 = 14.0;
/// The size of less important text.
pub const SMALL_SIZE: f32 = 11.0;
/// The distance between the glass and the edge of the window, which leaves room for shadows.
pub const MARGIN: i8 = 16;
/// The distance between two pieces of glass.
pub const GAP: f32 = 12.0;
/// The corner radius of controls that share a piece of glass.
pub const CORNER_RADIUS: u8 = 14;

/// The font of macOS. Other systems use the one that comes with `egui`.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";
/// How long something takes to appear or disappear, in seconds.
const ANIMATION_TIME: f32 = 0.2;

/// How the system wants windows to look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Appearance {
    /// Who draws the glass.
    pub glass: Glass,
    /// Whether edges are easy to see.
    pub contrast: Contrast,
    /// Whether things move.
    pub motion: Motion,
}

/// Who draws the glass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Glass {
    /// The system draws Liquid Glass.
    Liquid,
    /// The system only blurs what is behind the window.
    Blurred,
    /// The interface draws opaque surfaces.
    #[default]
    Painted,
}

/// Whether edges are easy to see.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Contrast {
    /// Edges are subtle.
    #[default]
    Standard,
    /// Every control has an outline.
    Increased,
}

/// Whether things move.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Motion {
    /// Things appear and disappear gradually.
    #[default]
    Full,
    /// Things appear and disappear at once.
    Reduced,
}

/// The colors for light or dark windows. Symbols and text are opaque, and everything between them
/// and the glass is translucent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Text and symbols.
    pub primary: Color32,
    /// Less important text.
    pub secondary: Color32,
    /// Glass that the interface draws. Translucent symbols blend with it.
    pub glass: Color32,
    /// Controls that share a piece of glass.
    pub fill: Color32,
    /// Controls under the pointer.
    pub hovered: Color32,
    /// Controls that are held.
    pub pressed: Color32,
    /// The edge of glass that the interface draws.
    pub edge: Color32,
}

/// Selections and the keyboard focus.
pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
/// Something works.
pub const GOOD: Color32 = Color32::from_rgb(0x30, 0xD1, 0x58);
/// Something needs attention.
pub const ATTENTION: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x0A);

/// The colors for dark windows.
const DARK: Palette = Palette {
    primary: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    secondary: Color32::from_rgb(0xC7, 0xC7, 0xCC),
    glass: Color32::from_rgb(0x2C, 0x2C, 0x2E),
    fill: Color32::from_rgba_premultiplied(0x1C, 0x1C, 0x1C, 0x1C),
    hovered: Color32::from_rgba_premultiplied(0x2C, 0x2C, 0x2C, 0x2C),
    pressed: Color32::from_rgba_premultiplied(0x58, 0x58, 0x58, 0x58),
    edge: Color32::from_rgba_premultiplied(0x38, 0x38, 0x38, 0x38),
};
/// The colors for light windows.
const LIGHT: Palette = Palette {
    primary: Color32::from_rgb(0x1D, 0x1D, 0x1F),
    secondary: Color32::from_rgb(0x4A, 0x4A, 0x4F),
    glass: Color32::from_rgb(0xF2, 0xF2, 0xF7),
    fill: Color32::from_black_alpha(0x10),
    hovered: Color32::from_black_alpha(0x1C),
    pressed: Color32::from_black_alpha(0x38),
    edge: Color32::from_black_alpha(0x20),
};

impl Palette {
    /// Returns the colors for a theme.
    fn new(theme: Theme, contrast: Contrast) -> Self {
        let palette = match theme {
            Theme::Dark => DARK,
            Theme::Light => LIGHT,
        };
        match contrast {
            Contrast::Standard => palette,
            Contrast::Increased => Self {
                secondary: palette.primary,
                edge: palette.primary,
                ..palette
            },
        }
    }

    /// Returns the colors of a window.
    pub fn of(ui: &Ui) -> Self {
        Self::new(ui.ctx().theme(), appearance(ui.ctx()).contrast)
    }
}

/// Returns the font for a text size.
pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Returns how the system wants windows to look.
pub fn appearance(ctx: &Context) -> Appearance {
    ctx.data(|data| data.get_temp(Id::NULL)).unwrap_or_default()
}

/// Returns how visible something is that appears or disappears, from 0 to 1.
pub fn visibility(ui: &Ui, id: Id, is_shown: bool) -> f32 {
    let time = match appearance(ui.ctx()).motion {
        Motion::Full => ANIMATION_TIME,
        Motion::Reduced => 0.0,
    };
    ui.ctx().animate_bool_with_time(id, is_shown, time)
}

/// Prepares a window for the interface.
pub fn prepare(ctx: &Context) {
    if let Ok(font) = fs::read(SYSTEM_FONT) {
        let mut fonts = FontDefinitions::default();
        let name = "system".to_owned();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(font)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name);
        ctx.set_fonts(fonts);
    }
    ctx.set_theme(ThemePreference::System);
    // The window has a fixed size, so enlarged content would not fit.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    apply(ctx, Appearance::default());
}

/// Applies an appearance to everything `egui` draws.
pub fn apply(ctx: &Context, appearance: Appearance) {
    ctx.data_mut(|data| data.insert_temp(Id::NULL, appearance));
    for theme in [Theme::Dark, Theme::Light] {
        let palette = Palette::new(theme, appearance.contrast);
        ctx.style_mut_of(theme, |style| {
            style.text_styles.extend([
                (TextStyle::Heading, font(HEADING_SIZE)),
                (TextStyle::Body, font(BODY_SIZE)),
                (TextStyle::Button, font(BODY_SIZE)),
                (TextStyle::Small, font(SMALL_SIZE)),
            ]);
            style.spacing.item_spacing = vec2(8.0, 8.0);
            style.spacing.button_padding = vec2(16.0, 9.0);
            // Text is not selectable, as in other windows made of controls.
            style.interaction.selectable_labels = false;

            let visuals = &mut style.visuals;
            visuals.panel_fill = Color32::TRANSPARENT;
            visuals.override_text_color = Some(palette.primary);
            visuals.weak_text_color = Some(palette.secondary);
            visuals.selection.bg_fill = ACCENT;
            visuals.selection.stroke = Stroke::new(1.0, ACCENT);
            let widgets = &mut visuals.widgets;
            for (state, fill) in [
                (&mut widgets.noninteractive, palette.fill),
                (&mut widgets.inactive, palette.fill),
                (&mut widgets.hovered, palette.hovered),
                (&mut widgets.active, palette.pressed),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = match appearance.contrast {
                    Contrast::Standard => Stroke::NONE,
                    Contrast::Increased => Stroke::new(1.0, palette.edge),
                };
                state.corner_radius = CornerRadius::same(CORNER_RADIUS);
                state.expansion = 0.0;
            }
        });
    }
}
