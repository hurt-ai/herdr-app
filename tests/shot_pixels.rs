//! Real GPU readback, not a mocked image. Linux CI uses Vulkan software rendering.
use gpui::{prelude::*, *};

#[path = "../src/sprites.rs"]
#[allow(unused_imports)]
mod sprites;

struct Scene;
impl Render for Scene {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x123456))
            .child(
                div()
                    .absolute()
                    .left(px(4.))
                    .top(px(4.))
                    .size(px(16.))
                    .bg(rgb(0xff0000)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .top(px(4.))
                    .size(px(16.))
                    .bg(rgb(0x00ff00)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(44.))
                    .top(px(4.))
                    .size(px(16.))
                    .bg(rgb(0x0000ff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(64.))
                    .top(px(4.))
                    .size(px(16.))
                    .bg(rgb(0x808080)),
            )
            // Later paint must win over the red square.
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(px(8.))
                    .size(px(4.))
                    .bg(rgb(0xf08020)),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    |_, _, window, _| {
                        for (x, width) in [(110., 9.), (119., 9.5)] {
                            for row in 0..2 {
                                sprites::paint(
                                    "⡇",
                                    Bounds::new(
                                        point(px(x), px(4. + row as f32 * 24.)),
                                        size(px(width), px(24.)),
                                    ),
                                    rgb(0xffffff).into(),
                                    window,
                                );
                            }
                        }
                    },
                )
                .size_full(),
            )
    }
}

fn check(window: &mut Window, cx: &mut App) {
    assert!(sprites::is_sprite("⡇"));
    let _ = window.draw(cx);
    let image = window.render_to_image().expect("real GPU screenshot");
    let scale = window.scale_factor();
    let viewport = window.viewport_size();
    assert_eq!(
        image.dimensions(),
        (
            (f32::from(viewport.width) * scale).round() as u32,
            (f32::from(viewport.height) * scale).round() as u32,
        )
    );
    for (x, y, expected) in [
        (2., 2., [0x12, 0x34, 0x56, 255]),
        (6., 6., [255, 0, 0, 255]),
        (26., 6., [0, 255, 0, 255]),
        (46., 6., [0, 0, 255, 255]),
        (66., 6., [128, 128, 128, 255]),
        (10., 10., [240, 128, 32, 255]),
        (100., 40., [0x12, 0x34, 0x56, 255]),
    ] {
        assert_eq!(
            image.get_pixel((x * scale) as u32, (y * scale) as u32).0,
            expected,
            "pixel ({x}, {y}) at scale {scale}"
        );
    }
    // The four dots in each Braille row should keep the same spacing across rows.
    for x in [112., 121.5] {
        for dot in 0..8 {
            let x = (x * scale) as u32;
            let y = ((7. + dot as f32 * 6.) * scale) as u32;
            assert_eq!(image.get_pixel(x, y).0, [255, 255, 255, 255], "dot {dot}");
            if dot < 7 {
                let gap = ((10. + dot as f32 * 6.) * scale) as u32;
                assert_eq!(
                    image.get_pixel(x, gap).0,
                    [0x12, 0x34, 0x56, 255],
                    "gap after dot {dot}"
                );
            }
        }
    }
    // Capture must not consume the frame or change the next result.
    assert_eq!(image, window.render_to_image().unwrap());
    println!(
        "shot pixel test passed: {}x{}, scale {scale}",
        image.width(),
        image.height()
    );
}

struct CaptureScene {
    color: u32,
    cascade_on_next_frame: bool,
    cascade_on_defer: bool,
}

impl CaptureScene {
    fn new(cx: &mut Context<Self>, model: &Entity<u32>) -> Self {
        cx.observe(model, |this, model, cx| {
            this.color = *model.read(cx);
            cx.notify();
        })
        .detach();
        Self {
            color: 0xff0000,
            cascade_on_next_frame: false,
            cascade_on_defer: false,
        }
    }
}

impl Render for CaptureScene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.cascade_on_next_frame {
            self.cascade_on_next_frame = false;
            let view = cx.entity();
            window.on_next_frame(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.color = 0xffff00;
                    cx.notify();
                });
            });
        }
        if self.cascade_on_defer {
            self.cascade_on_defer = false;
            let view = cx.entity();
            cx.defer(move |cx| {
                view.update(cx, |this, cx| {
                    this.color = 0x00ffff;
                    cx.notify();
                });
            });
        }
        div().size_full().bg(rgb(self.color))
    }
}

fn assert_solid_color<C: AppContext>(
    window: WindowHandle<CaptureScene>,
    cx: &mut C,
    expected: [u8; 4],
    label: &str,
) {
    let image = window
        .render_current_to_image(cx)
        .unwrap_or_else(|err| panic!("{label}: capture failed: {err:#}"));
    assert_eq!(image.get_pixel(4, 4).0, expected, "{label}");
    assert_eq!(
        image,
        window.render_current_to_image(cx).unwrap(),
        "{label}: repeat capture must be idempotent"
    );
}

fn check_capture_settles_pending_updates<C: AppContext>(
    window: WindowHandle<CaptureScene>,
    model: Entity<u32>,
    cx: &mut C,
) {
    assert_solid_color(window, cx, [255, 0, 0, 255], "initial frame");

    window
        .update(cx, |view, _, cx| {
            view.color = 0x00ff00;
            cx.notify();
        })
        .unwrap();
    assert_solid_color(window, cx, [0, 255, 0, 255], "cx.notify without manual draw");

    model.update(cx, |color, cx| {
        *color = 0x0000ff;
        cx.notify();
    });
    assert_solid_color(window, cx, [0, 0, 255, 255], "observed model cx.notify");

    window
        .update(cx, |_, window, cx| {
            let view = cx.entity();
            window.on_next_frame(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.color = 0x8040c0;
                    cx.notify();
                });
            });
        })
        .unwrap();
    assert_solid_color(window, cx, [0x80, 0x40, 0xc0, 255], "pending on_next_frame callback");

    window
        .update(cx, |view, _, cx| {
            view.cascade_on_next_frame = true;
            cx.notify();
        })
        .unwrap();
    assert_solid_color(window, cx, [255, 255, 0, 255], "mid-render on_next_frame cascade");

    window
        .update(cx, |view, _, cx| {
            view.cascade_on_defer = true;
            cx.notify();
        })
        .unwrap();
    assert_solid_color(window, cx, [0, 255, 255, 255], "mid-render cx.defer cascade");
}

#[cfg(not(windows))]
fn headless() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    markdown_selection_pixels(&mut cx);
    mermaid_fence_pixels(&mut cx);
    let mut model_slot = None;
    let capture_window = cx
        .open_window(size(px(64.), px(48.)), |window, cx| {
            let err = window.render_to_image().unwrap_err().to_string();
            assert!(err.contains("no window frame has been rendered yet"), "{err}");
            let model = cx.new(|_| 0xff0000);
            model_slot = Some(model.clone());
            cx.new(|cx| CaptureScene::new(cx, &model))
        })
        .unwrap();
    check_capture_settles_pending_updates(capture_window, model_slot.unwrap(), &mut cx);
    capture_window
        .update(&mut cx, |view, window, cx| {
            view.color = 0x112233;
            cx.notify();
            window.resize(size(px(90.), px(40.)));
        })
        .unwrap();
    let resized = capture_window.render_current_to_image(&mut cx).unwrap();
    assert_eq!(resized.dimensions(), (180, 80));
    assert_eq!(resized.get_pixel(170, 70).0, [0x11, 0x22, 0x33, 255]);
    // TestPlatform uses 2x HiDPI; these physical widths force row padding.
    for width in [129., 131.] {
        let window = cx
            .open_window(size(px(width), px(54.)), |_, cx| cx.new(|_| Scene))
            .unwrap();
        cx.update_window(window.into(), |_, window, cx| check(window, cx))
            .unwrap();
    }
}

#[cfg(not(windows))]
fn mermaid_fence_pixels(cx: &mut HeadlessAppContext) {
    use gpui_base::TextView;

    struct Document(SharedString);
    impl Render for Document {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().bg(rgb(0x202020)).child(
                TextView::markdown("document", self.0.clone())
                    .markdown_extensions(herdr_shell::markdown_extensions())
                    .scrollable(false),
            )
        }
    }

    // The lowest row that is not background: how tall the document is drawn.
    let mut drawn_height = |name: &str, markdown: String| -> u32 {
        let window = cx
            .open_window(size(px(600.), px(900.)), |_, cx| {
                gpui_base::init(cx);
                cx.new(|_| Document(markdown.into()))
            })
            .unwrap();
        for _ in 0..8 {
            cx.update_window(window.into(), |_, window, cx| {
                let _ = window.draw(cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        let image = window.render_current_to_image(cx).unwrap();
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("mermaid-pixels");
        std::fs::create_dir_all(&dir).unwrap();
        image.save(dir.join(format!("{name}.png"))).unwrap();
        let background = *image.get_pixel(image.width() - 1, image.height() - 1);
        (0..image.height())
            .rev()
            .find(|&y| (0..image.width()).any(|x| *image.get_pixel(x, y) != background))
            .unwrap_or(0)
    };

    let flowchart = "flowchart TD\n  A[Mermaid fence] --> B[Picture]\n  B --> C[Theme colours]\n";
    let broken = "flowchart TD\n  A[open --> \n";
    let fenced = |lang: &str, body: &str| format!("Before\n\n```{lang}\n{body}```\n");
    let as_code = drawn_height("flowchart-as-text", fenced("text", flowchart));
    let as_picture = drawn_height("flowchart-as-mermaid", fenced("mermaid", flowchart));
    let broken_as_code = drawn_height("broken-as-text", fenced("text", broken));
    let broken_as_mermaid = drawn_height("broken-as-mermaid", fenced("mermaid", broken));
    println!(
        "mermaid drawn heights: flowchart text={as_code} mermaid={as_picture}, broken text={broken_as_code} mermaid={broken_as_mermaid}"
    );
    assert!(as_picture > as_code + 100, "a mermaid fence is drawn as a picture, not as its source");
    assert!(
        broken_as_mermaid > broken_as_code + 10,
        "a broken mermaid fence keeps its source and adds the error line"
    );
    assert!(broken_as_mermaid < as_picture, "a broken fence draws no picture");
}

#[cfg(not(windows))]
fn markdown_selection_pixels(cx: &mut HeadlessAppContext) {
    use gpui_base::{TextSelectionLayer, TextView, TextViewState, TextViewStyle};

    struct MarkdownScene {
        text: Entity<TextViewState>,
    }
    impl Render for MarkdownScene {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .bg(rgb(0x000000))
                .text_size(px(24.))
                .child(TextSelectionLayer)
                .child(
                    TextView::new(&self.text)
                        .scrollable(false)
                        .selectable(true)
                        .style(
                            TextViewStyle::default()
                                .with_foreground(rgb(0xffffff).into())
                                .with_selection(rgb(0xff0000).into()),
                        ),
                )
        }
    }

    let window = cx
        .open_window(size(px(320.), px(100.)), |_, cx| {
            gpui_base::init(cx);
            let text = cx.new(|cx| TextViewState::markdown("Selected glyphs stay visible", cx));
            cx.new(|_| MarkdownScene { text })
        })
        .unwrap();
    cx.update_window(window.into(), |root, window, cx| {
        let _ = window.draw(cx);
        let before = window.render_to_image().unwrap();
        root.downcast::<MarkdownScene>().unwrap().update(cx, |root, cx| {
            root.text.update(cx, |text, cx| text.select_all(cx));
        });
        let _ = window.draw(cx);
        let after = window.render_to_image().unwrap();
        let white = |image: &image::RgbaImage| {
            image.pixels().filter(|p| p[0] > 240 && p[1] > 240 && p[2] > 240).count()
        };
        let unselected_glyphs = white(&before);
        let selected_glyphs = white(&after);
        println!("markdown white glyph pixels: unselected={unselected_glyphs}, selected={selected_glyphs}");
        assert!(unselected_glyphs > 100, "fixture must render visible glyphs");
        assert!(after.pixels().any(|p| p[0] == 255 && p[1] == 0 && p[2] == 0),
            "fixture must paint a selection");
        assert!(selected_glyphs >= unselected_glyphs * 9 / 10,
            "selection must be behind glyphs");
    }).unwrap();
}

fn native() {
    gpui_platform::application().run(|cx| {
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(0.), px(0.)),
                        size(px(259.), px(107.)),
                    ))),
                    show: false,
                    focus: false,
                    titlebar: None,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| Scene),
            )
            .unwrap();
        let mut model_slot = None;
        let capture_window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(0.), px(0.)),
                        size(px(80.), px(60.)),
                    ))),
                    show: false,
                    focus: false,
                    titlebar: None,
                    ..Default::default()
                },
                |window, cx| {
                    let err = window.render_to_image().unwrap_err().to_string();
                    assert!(err.contains("no window frame has been rendered yet"), "{err}");
                    let model = cx.new(|_| 0xff0000);
                    model_slot = Some(model.clone());
                    cx.new(|cx| CaptureScene::new(cx, &model))
                },
            )
            .unwrap();
        let model = model_slot.unwrap();
        cx.spawn(async move |cx| {
            cx.update_window(window.into(), |_, window, cx| check(window, cx))
                .unwrap();
            check_capture_settles_pending_updates(capture_window, model, cx);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

fn main() {
    #[cfg(not(windows))]
    if std::env::var_os("HERDR_SHOT_NATIVE_TEST").is_none() {
        return headless();
    }
    native();
}
