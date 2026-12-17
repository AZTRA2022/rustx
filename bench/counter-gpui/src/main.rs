//! The counter, in GPUI 0.3 (Zed's UI framework): wgpu renderer.
use gpui::{App, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use gpui_platform::application;

struct Counter {
    n: u64,
}

impl Render for Counter {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .size_full()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x000000))
            .child(div().text_xl().child("Counter"))
            .child(div().text_3xl().child(self.n.to_string()))
            .child(
                div()
                    .id("add")
                    .px_4()
                    .py_1()
                    .border_1()
                    .border_color(rgb(0x767676))
                    .bg(rgb(0xefefef))
                    .rounded_sm()
                    .child("Add one")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.n += 1;
                        cx.notify();
                    })),
            )
    }
}

fn main() {
    env_logger::init();
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(360.), px(240.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |_, cx| cx.new(|_| Counter { n: 0 }),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
