//! Colors, fonts, and spacing.

use eframe::egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, vec2,
};

/// The window's background.
pub const BACKGROUND: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1E);
/// Controls.
pub const SURFACE: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2E);
/// Controls under the pointer.
pub const SURFACE_HOVERED: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3C);
/// Controls that are held.
pub const SURFACE_PRESSED: Color32 = Color32::from_rgb(0x63, 0x63, 0x66);
/// Text and symbols.
pub const PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF7);
/// Less important text.
pub const SECONDARY: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xA6);
/// Selections and the keyboard focus.
pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
/// Something works.
pub const GOOD: Color32 = Color32::from_rgb(0x30, 0xD1, 0x58);
/// Something needs attention.
pub const ATTENTION: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x0A);

/// The size of headings.
pub const HEADING_SIZE: f32 = 20.0;
/// The size of most text.
pub const BODY_SIZE: f32 = 15.0;
/// The size of less important text.
pub const SMALL_SIZE: f32 = 12.0;
/// The distance between the content and the edge of the window.
pub const MARGIN: i8 = 20;
/// The corner radius of rectangular controls.
pub const CORNER_RADIUS: u8 = 10;

/// Returns the font for a text size.
pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Applies the theme to everything `egui` draws.
pub fn apply(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    // The window has a fixed size, so enlarged content would not fit.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    ctx.all_styles_mut(|style| {
        style.text_styles.extend([
            (TextStyle::Heading, font(HEADING_SIZE)),
            (TextStyle::Body, font(BODY_SIZE)),
            (TextStyle::Button, font(BODY_SIZE)),
            (TextStyle::Small, font(SMALL_SIZE)),
        ]);
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 8.0);
        // Text is not selectable, as in other windows made of controls.
        style.interaction.selectable_labels = false;

        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = BACKGROUND;
        visuals.override_text_color = Some(PRIMARY);
        visuals.weak_text_color = Some(SECONDARY);
        visuals.text_edit_bg_color = Some(SURFACE);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        let widgets = &mut visuals.widgets;
        for (state, fill) in [
            (&mut widgets.noninteractive, SURFACE),
            (&mut widgets.inactive, SURFACE),
            (&mut widgets.hovered, SURFACE_HOVERED),
            (&mut widgets.active, SURFACE_PRESSED),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.corner_radius = CornerRadius::same(CORNER_RADIUS);
            state.expansion = 0.0;
        }
    });
}
