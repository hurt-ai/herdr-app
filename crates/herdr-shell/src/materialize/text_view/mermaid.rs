//! Mermaid fences in Markdown TextViews: a ```mermaid block is drawn as its
//! diagram, and a block merman cannot read stays code under its error.

use std::sync::{Arc, OnceLock};

use gpui::{
    AnyElement, App, Asset, ImageCacheError, ImageSource, IntoElement, ParentElement as _,
    RenderImage, SharedString, Styled as _, Window, div, img,
};
use gpui_base::{
    MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView,
    TextViewStyle, Theme, ThemeAppearance,
    markdown_ast::{Code, Node},
    v_flex,
};
use merman::diagram_theme::{DiagramTheme, DiagramThemeCompiler, ThemePreset};
use merman::svg::SvgPipeline;
use merman::{OperationControl, RenderOutput, RenderRequest, Renderer, SvgRequest};

const NODE_NAME: &str = "mermaid";

/// The Markdown extensions every Herdr TextView carries.
pub fn markdown_extensions() -> MarkdownExtensions {
    MarkdownExtensions::default().plugin(MermaidPlugin)
}

/// A parsed fence: the diagram for each appearance, or why there is none.
struct MermaidBlock {
    outcome: Result<[Arc<str>; 2], SharedString>,
}

impl MermaidBlock {
    fn svg(&self, appearance: ThemeAppearance) -> Result<&Arc<str>, &SharedString> {
        let [light, dark] = self.outcome.as_ref()?;
        Ok(match appearance {
            ThemeAppearance::Light => light,
            ThemeAppearance::Dark => dark,
        })
    }
}

/// Both appearances are drawn while parsing, so a theme switch only picks the other picture.
fn diagram(code: &Code) -> Option<MermaidBlock> {
    let is_mermaid = code
        .lang
        .as_deref()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"));
    if !is_mermaid {
        return None;
    }
    let outcome = render_svg(&code.value, ThemeAppearance::Light)
        .and_then(|light| Ok([light, render_svg(&code.value, ThemeAppearance::Dark)?]));
    Some(MermaidBlock { outcome })
}

fn diagram_theme(appearance: ThemeAppearance) -> Result<DiagramTheme, SharedString> {
    static LIGHT: OnceLock<Result<DiagramTheme, SharedString>> = OnceLock::new();
    static DARK: OnceLock<Result<DiagramTheme, SharedString>> = OnceLock::new();
    let (cell, preset) = match appearance {
        ThemeAppearance::Light => (&LIGHT, ThemePreset::EditorLight),
        ThemeAppearance::Dark => (&DARK, ThemePreset::EditorDark),
    };
    cell.get_or_init(|| {
        DiagramThemeCompiler::new()
            .compile_preset(preset)
            .map_err(|error| error.to_string().into())
    })
    .clone()
}

fn render_svg(source: &str, appearance: ThemeAppearance) -> Result<Arc<str>, SharedString> {
    // A browser SVG keeps labels in <foreignObject>, which resvg does not draw.
    let request = SvgRequest {
        pipeline: Some(SvgPipeline::resvg_safe()),
        ..Default::default()
    };
    let request = RenderRequest::svg(source, OperationControl::new(), request)
        .with_theme(diagram_theme(appearance)?);
    match Renderer::new().render(request) {
        Ok(RenderOutput::Svg(Some(svg))) => Ok(svg.svg().into()),
        Ok(_) => Err("no Mermaid diagram in this block".into()),
        Err(error) => Err(error.to_string().into()),
    }
}

/// Rasterizes a diagram on GPUI's background executor, cached by its SVG.
struct MermaidImage;

impl Asset for MermaidImage {
    type Source = Arc<str>;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(svg: Arc<str>, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move {
            super::refuse_svg_file_references(svg.as_bytes())?;
            renderer
                .render_single_frame(svg.as_bytes(), 1.0)
                .map_err(Into::into)
        }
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
        let block = diagram(code)?;
        let fence = cx.node_source(node).unwrap_or(&code.value).to_string();
        Some(
            MarkdownNode::new(NODE_NAME, block)
                .text(code.value.clone())
                .markdown(fence),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(block) = node.data::<MermaidBlock>() else {
            return div().into_any_element();
        };
        match block.svg(Theme::global(cx).appearance) {
            Ok(svg) => {
                let svg = svg.clone();
                img(ImageSource::Custom(Arc::new(move |window, cx| {
                    window.use_asset::<MermaidImage>(&svg, cx)
                })))
                .max_w_full()
                .into_any_element()
            }
            Err(error) => broken(node, error, cx),
        }
    }
}

/// The fence as the viewer draws any code block, under the reason it is not a picture.
fn broken(node: &MarkdownNode, error: &SharedString, cx: &App) -> AnyElement {
    let theme = Theme::global(cx);
    let start = node.source_range().map_or(0, |range| range.start);
    v_flex()
        .child(
            div()
                .text_color(theme.tokens.colors.destructive)
                .child(format!("Mermaid: {error}")),
        )
        .child(
            TextView::markdown(("mermaid-source", start), node.as_markdown().to_string())
                .style(TextViewStyle::from_theme(&theme))
                .scrollable(false),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests;
