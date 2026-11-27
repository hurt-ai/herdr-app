//! Mermaid fences in Markdown TextViews: a ```mermaid block is drawn as its
//! diagram, and a block merman cannot read stays code under its error.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, OnceLock},
    time::Duration,
};

use gpui::{
    AnyElement, App, Asset, ImageSource, IntoElement, ParentElement as _, RenderImage,
    SMOOTH_SVG_SCALE_FACTOR, SharedString, Styled as _, SvgRenderer, Window, div, img,
};
use gpui_base::{
    MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView,
    TextViewStyle, Theme, ThemeAppearance,
    markdown_ast::{Code, Node},
    v_flex,
};
use merman::diagram_theme::{DiagramTheme, DiagramThemeCompiler, ThemePreset};
use merman::svg::SvgPipeline;
use merman::model::resources::{InputResourceLimitId, InputResourcePolicy, ResourceProfile};
use merman::{OperationControl, RenderError, RenderOutput, RenderRequest, Renderer, SvgRequest};

const NODE_NAME: &str = "mermaid";

// Budget for documents written elsewhere: past it the fence stays code.
const MAX_SOURCE_BYTES: usize = 16 * 1024;
const MAX_MODEL_ITEMS: usize = 500;
const RENDER_DEADLINE: Duration = Duration::from_secs(2);
// Device pixels; SvgRenderer draws at twice the SVG size.
const MAX_RASTER_SIDE: f32 = 8192.;
const MAX_RASTER_PIXELS: f32 = 4096. * 4096.;

/// The Markdown extensions every Herdr TextView carries.
pub fn markdown_extensions() -> MarkdownExtensions {
    MarkdownExtensions::default().plugin(MermaidPlugin)
}

/// What parsing learned about a fence.
enum Fence {
    Diagram(Arc<str>),
    TooLarge,
}

fn fence(code: &Code) -> Option<Fence> {
    let is_mermaid = code
        .lang
        .as_deref()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"));
    if !is_mermaid {
        return None;
    }
    if code.value.len() > MAX_SOURCE_BYTES {
        return Some(Fence::TooLarge);
    }
    Some(Fence::Diagram(code.value.as_str().into()))
}

/// Whether an SVG of this size rasterizes within the pixel budget.
fn fits_raster(width: f32, height: f32) -> bool {
    let (width, height) = (width * SMOOTH_SVG_SCALE_FACTOR, height * SMOOTH_SVG_SCALE_FACTOR);
    width <= MAX_RASTER_SIDE && height <= MAX_RASTER_SIDE && width * height <= MAX_RASTER_PIXELS
}

/// Runs renderer work so that a panic inside it becomes the block's error.
fn guarded<T>(work: impl FnOnce() -> Result<T, SharedString>) -> Result<T, SharedString> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let reason = panic
            .downcast_ref::<&str>()
            .map(|reason| reason.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Err(format!("the renderer failed: {reason}").into())
    })
}

fn diagram_theme(dark: bool) -> Result<DiagramTheme, SharedString> {
    static LIGHT: OnceLock<Result<DiagramTheme, SharedString>> = OnceLock::new();
    static DARK: OnceLock<Result<DiagramTheme, SharedString>> = OnceLock::new();
    let (cell, preset) = if dark {
        (&DARK, ThemePreset::EditorDark)
    } else {
        (&LIGHT, ThemePreset::EditorLight)
    };
    cell.get_or_init(|| {
        DiagramThemeCompiler::new()
            .compile_preset(preset)
            .map_err(|error| error.to_string().into())
    })
    .clone()
}

fn render_svg(source: &str, dark: bool) -> Result<String, SharedString> {
    // A browser SVG keeps labels in <foreignObject>, which resvg does not draw.
    let request = SvgRequest {
        pipeline: Some(SvgPipeline::resvg_safe()),
        ..Default::default()
    };
    let policy = InputResourcePolicy::for_profile(ResourceProfile::Constrained)
        .with_limit(InputResourceLimitId::MaxModelItems, MAX_MODEL_ITEMS)
        .map_err(|error| error.to_string())?;
    let control = OperationControl::new().with_deadline(RENDER_DEADLINE);
    let request = RenderRequest::svg(source, control, request)
        .with_resource_policy(policy)
        .with_theme(diagram_theme(dark)?);
    match Renderer::new().render(request) {
        Ok(RenderOutput::Svg(Some(svg))) => Ok(svg.svg().to_string()),
        Ok(_) => Err("no Mermaid diagram in this block".into()),
        Err(RenderError::ResourceLimitExceeded(_) | RenderError::Cancelled(_)) => {
            Err(TOO_LARGE.into())
        }
        Err(error) => Err(error.to_string().into()),
    }
}

/// Mermaid source to pixels; runs on the background executor.
fn draw(source: &str, dark: bool, renderer: &SvgRenderer) -> Result<Arc<RenderImage>, SharedString> {
    guarded(|| {
        let svg = render_svg(source, dark)?;
        let size = super::refuse_svg_file_references(svg.as_bytes())
            .map_err(|error| error.to_string())?;
        if !fits_raster(size.width(), size.height()) {
            return Err(TOO_LARGE.into());
        }
        renderer
            .render_single_frame(svg.as_bytes(), 1.0)
            .map_err(|error| error.to_string().into())
    })
}

/// A diagram for one appearance, cached by its source.
pub(super) struct MermaidPicture;

impl Asset for MermaidPicture {
    type Source = (Arc<str>, bool);
    type Output = Result<Arc<RenderImage>, SharedString>;

    fn load((source, dark): Self::Source, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move { draw(&source, dark, &renderer) }
    }
}

struct MermaidPlugin;

impl MarkdownPlugin for MermaidPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        NODE_NAME
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Code(code) = node else {
            return None;
        };
        let fence = fence(code)?;
        let source = cx.node_source(node).unwrap_or(&code.value).to_string();
        Some(
            MarkdownNode::new(NODE_NAME, fence)
                .text(code.value.clone())
                .markdown(source),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = match node.data::<Fence>() {
            Some(Fence::Diagram(source)) => source.clone(),
            Some(Fence::TooLarge) => return fallback(node, Some(&TOO_LARGE.into()), cx),
            None => return div().into_any_element(),
        };
        let dark = Theme::global(cx).appearance == ThemeAppearance::Dark;
        match window.use_asset::<MermaidPicture>(&(source, dark), cx) {
            Some(Ok(image)) => img(ImageSource::Render(image)).max_w_full().into_any_element(),
            Some(Err(error)) => fallback(node, Some(&error), cx),
            None => fallback(node, None, cx),
        }
    }
}

const TOO_LARGE: &str = "diagram is too large to draw";

/// The fence as the viewer draws any code block, under the reason it is not a picture.
fn fallback(node: &MarkdownNode, error: Option<&SharedString>, cx: &App) -> AnyElement {
    let theme = Theme::global(cx);
    let start = node.source_range().map_or(0, |range| range.start);
    v_flex()
        .children(error.map(|error| {
            div()
                .text_color(theme.tokens.colors.destructive)
                .child(format!("Mermaid: {error}"))
        }))
        .child(
            TextView::markdown(("mermaid-source", start), node.as_markdown().to_string())
                .style(TextViewStyle::from_theme(&theme))
                .scrollable(false),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests;
