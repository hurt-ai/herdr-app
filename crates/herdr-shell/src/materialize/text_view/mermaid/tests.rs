use super::*;
use std::time::Instant;

const FLOWCHART: &str = "flowchart TD\n  A[Mermaid fence] --> B[Picture]\n  B --> C[Theme colours]\n";

fn code(lang: Option<&str>, value: &str) -> Code {
    Code {
        value: value.into(),
        position: None,
        lang: lang.map(Into::into),
        meta: None,
    }
}

fn renderer() -> SvgRenderer {
    SvgRenderer::new(Arc::new(()))
}

/// A chain of `nodes` boxes: small text, many model items.
fn chain(direction: &str, nodes: usize) -> String {
    let mut source = format!("flowchart {direction}\n");
    for n in 1..nodes {
        source.push_str(&format!("  n{n} --> n{}\n", n + 1));
    }
    source
}

fn pixels(image: &RenderImage) -> Vec<[u8; 4]> {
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

fn diagram_source(fence: Option<Fence>) -> Arc<str> {
    match fence {
        Some(Fence::Diagram(source)) => source,
        Some(Fence::TooLarge) => panic!("the fence was refused as too large"),
        None => panic!("the fence was not claimed"),
    }
}

#[test]
fn a_mermaid_fence_becomes_a_picture_in_both_appearances() {
    let source = diagram_source(fence(&code(Some("mermaid"), FLOWCHART)));
    for dark in [false, true] {
        let image = draw(&source, dark, &renderer()).expect("a valid flowchart draws");
        let inked = ink(&pixels(&image));
        assert!(inked > 500, "dark={dark}: the picture holds {inked} ink pixels");
    }
}

#[test]
fn the_dark_appearance_draws_a_darker_picture() {
    let source = diagram_source(fence(&code(Some("Mermaid"), FLOWCHART)));
    let light = mean_brightness(&pixels(&draw(&source, false, &renderer()).unwrap()));
    let dark = mean_brightness(&pixels(&draw(&source, true, &renderer()).unwrap()));
    assert!(dark + 40. < light, "light {light:.0}, dark {dark:.0}");
}

#[test]
fn a_broken_mermaid_fence_keeps_its_error() {
    for source in ["flowchart LR\n  A[open --> ", "this is not a diagram", ""] {
        let claimed = diagram_source(fence(&code(Some("mermaid"), source)));
        let error = draw(&claimed, false, &renderer()).expect_err("a broken source has no picture");
        assert!(!error.is_empty(), "{source:?}: the error says what is wrong");
    }
}

#[test]
fn other_fences_stay_code_blocks() {
    for lang in [Some("rust"), Some("text"), Some("mermaidx"), None] {
        assert!(fence(&code(lang, FLOWCHART)).is_none(), "{lang:?}");
    }
}

#[test]
fn parsing_a_fence_leaves_the_drawing_to_the_background() {
    let source = chain("TD", 30);
    let started = Instant::now();
    let claimed = diagram_source(fence(&code(Some("mermaid"), &source)));
    let parsed = started.elapsed();
    let started = Instant::now();
    draw(&claimed, false, &renderer()).expect("a 30-node chain is within the budget");
    let drawn = started.elapsed();
    assert!(
        parsed * 20 < drawn,
        "parsing took {parsed:?} against {drawn:?} to draw: the parser must not render"
    );
}

#[test]
fn a_fence_over_the_text_budget_is_refused_while_parsing() {
    let source = format!("flowchart TD\n  A[{}]\n", "x".repeat(MAX_SOURCE_BYTES));
    assert!(matches!(
        fence(&code(Some("mermaid"), &source)),
        Some(Fence::TooLarge)
    ));
}

#[test]
fn a_diagram_over_the_item_budget_is_refused_not_drawn() {
    let source = chain("LR", MAX_MODEL_ITEMS);
    assert!(source.len() < MAX_SOURCE_BYTES, "the text alone is within its budget");
    let claimed = diagram_source(fence(&code(Some("mermaid"), &source)));
    let started = Instant::now();
    // render_svg stops before the raster, so only the model budget can refuse here.
    let error = render_svg(&claimed, false).expect_err("too many items to lay out");
    assert_eq!(error.as_ref(), TOO_LARGE);
    assert!(started.elapsed().as_secs_f32() < 1.0, "refused before layout: {:?}", started.elapsed());
}

#[test]
fn a_panicking_renderer_falls_back_to_an_error() {
    assert_eq!(guarded(|| Ok::<_, SharedString>(7)), Ok(7));
    let error = guarded::<()>(|| panic!("renderer bug")).expect_err("a panic becomes an error");
    assert!(error.contains("renderer bug"), "{error}");
}

#[test]
fn the_raster_budget_bounds_the_picture_size() {
    assert!(fits_raster(1600., 1000.), "a wide diagram is drawn");
    assert!(!fits_raster(3000., 3000.), "a huge canvas is refused");
    assert!(!fits_raster(100_000., 10.), "a very long strip is refused");
}
