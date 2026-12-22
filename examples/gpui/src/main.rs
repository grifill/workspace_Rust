use gpui::{
    App, AppContext, Bounds, Context, QuitMode, TaskExt, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};

struct HelloWorld {
    count: usize,
}

impl Render for HelloWorld {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x1e1e1e))
            .flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .id("counter-btn")
                    .cursor_pointer()
                    .rounded(px(6.0))
                    .px_5()
                    .py_3()
                    .bg(rgb(0x3b82f6))
                    .hover(|style| style.bg(rgb(0x2563eb)))
                    .text_color(rgb(0xffffff))
                    .child(format!("Нажатий: {}", self.count))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.count += 1;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("quit-btn")
                    .cursor_pointer()
                    .rounded(px(6.0))
                    .px_5()
                    .py_3()
                    .bg(rgb(0xef4444))
                    .hover(|style| style.bg(rgb(0xdc2626)))
                    .text_color(rgb(0xffffff))
                    .child("Закрыть")
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.quit();
                    })),
            )
    }
}

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(400.0), px(300.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_window, cx| cx.new(|_| HelloWorld { count: 0 }),
            )
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}
