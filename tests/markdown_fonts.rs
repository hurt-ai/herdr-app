//! A Markdown view draws bold text heavier than plain text in the bundled interface font (headless).
use gpui::{prelude::*, *};
use std::borrow::Cow;

#[path = "../src/bundled_fonts.rs"]
#[allow(dead_code)]
mod bundled_fonts;

struct Doc(SharedString);
impl Render for Doc {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x000000))
            .font_family("Geist")
            .text_size(px(15.))
            .p(px(8.))
            .child(gpui_base::TextView::markdown("doc", self.0.clone()).scrollable(false))
    }
}

/// How many pixels the drawn document darkens: the more ink, the heavier the text.
fn ink(cx: &mut HeadlessAppContext, source: &str) -> u32 {
    let source: SharedString = source.to_string().into();
    let window = cx
        .open_window(size(px(700.), px(120.)), |_, cx| {
            gpui_base::init(cx);
            cx.new(|_| Doc(source))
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
    image.pixels().filter(|p| p.0[0] < 128).count() as u32
}

fn main() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    // The fonts the app loads at start, the way it loads them.
    cx.text_system()
        .add_fonts(bundled_fonts::BUNDLED_FONTS.iter().map(|font| Cow::Borrowed(*font)).collect())
        .unwrap();
    let words = "Хорошо плохо риск good bad risk";
    let plain = ink(&mut cx, words);
    let bold = ink(&mut cx, &format!("**{words}**"));
    let heading = ink(&mut cx, &format!("#### {words}"));
    println!("Geist ink: plain {plain}, bold {bold}, heading {heading}");
    assert!(plain > 0, "the plain text is drawn");
    assert!(bold * 100 > plain * 110, "bold text is drawn heavier than plain text: {bold} against {plain}");
    assert!(heading * 100 > plain * 110, "a heading is drawn heavier than plain text: {heading} against {plain}");
}
