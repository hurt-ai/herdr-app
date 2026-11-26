#![cfg(target_os = "macos")]

use gpui::{FontRun, Hsla, PlatformTextSystem, RenderGlyphParams, font, point, px};
use gpui_macos::{AppleTextSystem as MacTextSystem, set_font_thicken_strength};

fn mask_weight(system: &MacTextSystem, dilation: u8) -> u64 {
    let id = system.font_id(&font("Menlo")).unwrap();
    let line = system.layout_line("H", px(14.0), &[FontRun { len: 1, font_id: id }]);
    let glyph = &line.runs[0].glyphs[0];
    let params = RenderGlyphParams {
        font_id: id,
        glyph_id: glyph.id,
        font_size: px(14.0),
        scale_factor: 2.0,
        subpixel_variant: point(0, 0),
        is_emoji: false,
        subpixel_rendering: false,
        dilation,
        foreground: [0, 0, 0, 255],
    };
    let bounds = system.glyph_raster_bounds(&params).unwrap();
    let (_, bytes) = system.rasterize_glyph(&params, bounds).unwrap();
    bytes.iter().map(|&b| b as u64).sum()
}

// One test: the strength is process-wide, so its cases must not interleave.
#[test]
fn thicken_strength_sets_how_thick_every_glyph_is_drawn() {
    let system = MacTextSystem::new();
    let black = Hsla::black();
    let white = Hsla::white();

    set_font_thicken_strength(Some(200));
    assert_eq!(system.glyph_dilation_for_color(black), 200);
    assert_eq!(system.glyph_dilation_for_color(white), 200);

    set_font_thicken_strength(Some(0));
    assert_eq!(system.glyph_dilation_for_color(white), 0);

    let none = mask_weight(&system, 0);
    let light = mask_weight(&system, 64);
    let mid = mask_weight(&system, 128);
    let thick = mask_weight(&system, 255);
    // Zero draws unsmoothed, whatever macOS would smooth by default.
    assert!(none < light && light < mid && mid < thick, "mask weight {none} < {light} < {mid} < {thick}");

    // Unset: the color decides, as before the setting existed.
    set_font_thicken_strength(None);
    assert_eq!(system.glyph_dilation_for_color(black), 0);
    assert!(system.glyph_dilation_for_color(white) > 0);
}

