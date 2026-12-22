use gpui_kit::component::{
    Root, TitleBar,
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::*;

struct HelloWorld;

impl Render for HelloWorld {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            // Шапка с кнопками управления окном (свернуть / развернуть / закрыть)
            .child(TitleBar::new().child(Label::new("Моё приложение")))
            // Основная рабочая область окна
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Label::new("Hello, World!"))
                    .child(
                        Button::new("hello")
                            .primary()
                            .label("Click me")
                            .on_click(|_, _, _| println!("Clicked!")),
                    ),
            )
    }
}

fn main() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);

        // Настраиваем параметры окна для работы TitleBar и отключаем двойную рамку ОС
        let mut options = TitleBar::window_options();
        options.window_decorations = Some(WindowDecorations::Client);

        open_window(options, cx, |window, cx| {
            let view = cx.new(|_| HelloWorld);
            cx.new(|cx| Root::new(view, window, cx))
        })
        .detach_and_log_err(cx);
    });
}
