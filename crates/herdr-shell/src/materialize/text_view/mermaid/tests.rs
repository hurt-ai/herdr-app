use super::*;
use gpui::SvgRenderer;

const FLOWCHART: &str = "flowchart TD\n  A[Mermaid fence] --> B[Picture]\n  B --> C[Theme colours]\n";

fn fence(lang: Option<&str>, value: &str) -> Code {
    Code {
        value: value.into(),
        position: None,
        lang: lang.map(Into::into),
        meta: None,
    }
}

/// Premultiplied BGRA pixels of the diagram as GPUI rasterizes it.
fn raster(svg: &str) -> Vec<[u8; 4]> {
    let image = SvgRenderer::new(Arc::new(()))
        .render_single_frame(svg.as_bytes(), 1.0)
        .expect("the diagram rasterizes");
    image
        .as_bytes(0)
        .expect("frame 0")
        .chunks_exact(4)
        .map(|p| [p[0], p[1], p[2], p[3]])
        .collect()
}

/// Pixels that differ from the most common one: lines, fills and letters on the canvas.
fn ink(pixels: &[[u8; 4]]) -> usize {
    let mut counts = std::collections::HashMap::new();
    for pixel in pixels {
        *counts.entry(*pixel).or_insert(0usize) += 1;
    }
    let canvas = counts.into_iter().max_by_key(|(_, n)| *n).unwrap().0;
    pixels
        .iter()
        .filter(|p| p.iter().zip(canvas).any(|(a, b)| a.abs_diff(b) > 48))
        .count()
}

fn mean_brightness(pixels: &[[u8; 4]]) -> f64 {
    let opaque: Vec<_> = pixels.iter().filter(|p| p[3] > 0).collect();
    let sum: u64 = opaque.iter().map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum();
    sum as f64 / (opaque.len().max(1) * 3) as f64
}

#[test]
fn a_mermaid_fence_becomes_a_picture_in_both_appearances() {
    let block = diagram(&fence(Some("mermaid"), FLOWCHART)).expect("a mermaid fence is a diagram");
    for appearance in [ThemeAppearance::Light, ThemeAppearance::Dark] {
        let svg = block.svg(appearance).expect("a valid flowchart renders");
        assert_eq!(svg.matches("<foreignObject").count(), 0, "resvg draws no HTML labels");
        let inked = ink(&raster(svg));
        assert!(inked > 500, "{appearance:?}: the picture holds {inked} ink pixels");
    }
}

#[test]
fn the_dark_appearance_draws_a_darker_picture() {
    let block = diagram(&fence(Some("Mermaid"), FLOWCHART)).expect("the language tag ignores case");
    let light = mean_brightness(&raster(block.svg(ThemeAppearance::Light).unwrap()));
    let dark = mean_brightness(&raster(block.svg(ThemeAppearance::Dark).unwrap()));
    assert!(dark + 40. < light, "light {light:.0}, dark {dark:.0}");
}

#[test]
fn a_broken_mermaid_fence_keeps_its_error() {
    for source in ["flowchart LR\n  A[open --> ", "this is not a diagram", ""] {
        let block = diagram(&fence(Some("mermaid"), source)).expect("a broken fence is still claimed");
        for appearance in [ThemeAppearance::Light, ThemeAppearance::Dark] {
            let error = block.svg(appearance).expect_err("a broken source has no picture");
            assert!(!error.is_empty(), "{source:?}: the error says what is wrong");
        }
    }
}

#[test]
fn other_fences_stay_code_blocks() {
    for lang in [Some("rust"), Some("text"), Some("mermaidx"), None] {
        assert!(diagram(&fence(lang, FLOWCHART)).is_none(), "{lang:?}");
    }
}
