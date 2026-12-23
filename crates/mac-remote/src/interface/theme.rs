//! Colors, fonts, and spacing.

use std::{fs, sync::Arc};

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Id,
    Stroke, TextStyle, Theme, Ui, emath::easing, epaint::text::VariationCoords, vec2,
};

/// The size of most text.
pub const BODY_SIZE: f32 = 12.0;
/// The size of less important text.
pub const SMALL_SIZE: f32 = 11.0;
/// How much macOS spreads the letters of less important text.
pub const SMALL_SPACING: f32 = 0.06;
/// The weight of titles, for fonts that have more than one.
pub const TITLE_WEIGHT: f32 = 590.0;
/// The distance between two pieces of glass.
pub const GAP: f32 = 10.0;
/// The corner radius of controls that share a piece of glass.
pub const CORNER_RADIUS: u8 = 12;

/// The font of macOS. Other systems use the one that comes with `egui`.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";
/// The size that the letters of the font are made for. macOS uses the ones for this size in all smaller
/// text, which are wider and further apart than the ones for headlines.
const OPTICAL_SIZE: f32 = 17.0;
/// How long something takes to appear or disappear, in seconds.
const ANIMATION_TIME: f32 = 0.3;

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

/// The colors of the controls, which are light in light and dark windows, like in the Control
/// Center. Symbols and text are opaque, and everything between them and the glass is translucent.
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
    /// The light on the edge of glass, or the outline of controls with increased contrast.
    pub edge: Color32,
}

/// Selections and the keyboard focus.
pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
/// Something works.
pub const GOOD: Color32 = Color32::from_rgb(0x30, 0xD1, 0x58);
/// Something needs attention.
pub const ATTENTION: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x0A);

/// The colors with standard contrast.
const STANDARD: Palette = Palette {
    primary: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    secondary: Color32::from_rgb(0xDC, 0xDC, 0xE1),
    glass: Color32::from_rgb(0x2C, 0x2C, 0x2E),
    fill: Color32::from_rgba_premultiplied(0x1C, 0x1C, 0x1C, 0x1C),
    hovered: Color32::from_rgba_premultiplied(0x2C, 0x2C, 0x2C, 0x2C),
    pressed: Color32::from_rgba_premultiplied(0x58, 0x58, 0x58, 0x58),
    edge: Color32::from_rgba_premultiplied(0x70, 0x70, 0x70, 0x70),
};
impl Palette {
    /// Returns the colors for a contrast.
    fn new(contrast: Contrast) -> Self {
        match contrast {
            Contrast::Standard => STANDARD,
            Contrast::Increased => Self {
                secondary: STANDARD.primary,
                edge: STANDARD.primary,
                ..STANDARD
            },
        }
    }

    /// Returns the colors of a window.
    pub fn of(ui: &Ui) -> Self {
        Self::new(appearance(ui.ctx()).contrast)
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
    let ctx = ui.ctx();
    fade(ctx, id, is_shown, animation_time(ctx))
}

/// Returns how visible something is, from 0 to 1. It changes slowly at the start and at the end, like
/// the animations of macOS.
///
/// The animations of `egui` for a `bool` would skip everything that fits into the pause before a click.
pub fn fade(ctx: &Context, id: Id, is_shown: bool, time: f32) -> f32 {
    let target = if is_shown { 1.0 } else { 0.0 };
    easing::quadratic_in_out(ctx.animate_value_with_time(id, target, time))
}

/// Returns how long something takes to appear or disappear, in seconds.
pub fn animation_time(ctx: &Context) -> f32 {
    match appearance(ctx).motion {
        Motion::Full => ANIMATION_TIME,
        Motion::Reduced => 0.0,
    }
}

/// Prepares a window for the interface.
pub fn prepare(ctx: &Context) {
    if let Ok(font) = fs::read(SYSTEM_FONT) {
        let mut fonts = FontDefinitions::default();
        let name = "system".to_owned();
        let font = FontData::from_owned(font).tweak(FontTweak {
            coords: VariationCoords::new([("opsz", OPTICAL_SIZE)]),
            ..FontTweak::default()
        });
        fonts.font_data.insert(name.clone(), Arc::new(font));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name);
        ctx.set_fonts(fonts);
    }
    ctx.set_theme(Theme::Dark);
    // The window has a fixed size, so enlarged content would not fit.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    apply(ctx, Appearance::default());
}

/// Applies an appearance to everything `egui` draws.
pub fn apply(ctx: &Context, appearance: Appearance) {
    ctx.data_mut(|data| data.insert_temp(Id::NULL, appearance));
    let palette = Palette::new(appearance.contrast);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.text_styles.extend([
            (TextStyle::Body, font(BODY_SIZE)),
            (TextStyle::Button, font(BODY_SIZE)),
            (TextStyle::Small, font(SMALL_SIZE)),
        ]);
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(16.0, 9.0);
        // Text is not selectable, as in other windows made of controls.
        style.interaction.selectable_labels = false;
        // The gaps between controls don't belong to either of them.
        style.interaction.interact_radius = 0.0;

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
