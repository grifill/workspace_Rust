use gpui_kit::component::{
    ActiveTheme as _, TitleBar,
    button::{Button, ButtonVariants as _},
    chart::LineChart,
    input::{Input, InputState},
    label::Label,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone)]
struct MetricPoint {
    label: SharedString,
    value: f64,
}

/// Палитра стандартных RGB-цветов, упорядоченная по спектру
const RGB_PALETTE: &[(&str, u32)] = &[
    ("Красный", 0xdc2626),
    ("Оранжевый", 0xea580c),
    ("Жёлтый", 0xca8a04),
    ("Зелёный", 0x16a34a),
    ("Бирюзовый", 0x0891b2),
    ("Синий", 0x2563eb),
    ("Фиолетовый", 0x9333ea),
    ("Розовый", 0xdb2777),
];

/// Главное окно: редактируемая таблица слева и график справа
struct AnalyticsWindow {
    data: Vec<MetricPoint>,
    inputs: Vec<Entity<InputState>>,
    chart_color: Rgba,
    palette_open: bool,
}

impl AnalyticsWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_data = vec![
            MetricPoint {
                label: "Пн".into(),
                value: 18.0,
            },
            MetricPoint {
                label: "Вт".into(),
                value: 34.0,
            },
            MetricPoint {
                label: "Ср".into(),
                value: 27.0,
            },
            MetricPoint {
                label: "Чт".into(),
                value: 52.0,
            },
            MetricPoint {
                label: "Пт".into(),
                value: 46.0,
            },
            MetricPoint {
                label: "Сб".into(),
                value: 68.0,
            },
            MetricPoint {
                label: "Вс".into(),
                value: 61.0,
            },
        ];

        let inputs = initial_data
            .iter()
            .map(|point| {
                let initial_text = format!("{:.1}", point.value);
                cx.new(|cx| InputState::new(window, cx).default_value(initial_text))
            })
            .collect();

        Self {
            data: initial_data,
            inputs,
            chart_color: rgb(RGB_PALETTE[5].1), // Синий по умолчанию
            palette_open: false,
        }
    }

    /// Считывает числа из полей ввода и перерисовывает график
    fn apply_values(&mut self, cx: &mut Context<Self>) {
        for (point, input) in self.data.iter_mut().zip(self.inputs.iter()) {
            let raw = input.read(cx).value();
            let normalized = raw.trim().replace(',', ".");
            if let Ok(parsed) = normalized.parse::<f64>() {
                if parsed.is_finite() {
                    point.value = parsed;
                }
            }
        }
        cx.notify();
    }

    /// Левая панель: таблица, кнопки управления и упорядоченная палитра RGB
    fn render_table_panel(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(260.0))
            .gap_3()
            // Таблица со значениями
            .child(
                div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .px_3()
                            .py_2()
                            .bg(cx.theme().secondary)
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .font_weight(FontWeight::BOLD)
                            .child(div().flex_1().child("День (X)"))
                            .child(div().w(px(110.0)).text_right().child("Значение (Y)")),
                    )
                    .children(self.data.iter().zip(self.inputs.iter()).enumerate().map(
                        |(ix, (row, input))| {
                            div()
                                .flex()
                                .items_center()
                                .px_3()
                                .py_1p5()
                                .when(ix > 0, |el| el.border_t_1().border_color(cx.theme().border))
                                .child(div().flex_1().child(row.label.clone()))
                                .child(div().w(px(110.0)).child(Input::new(input)))
                        },
                    )),
            )
            // Кнопка «Перерисовать»
            .child(
                Button::new("redraw-chart")
                    .primary()
                    .label("Перерисовать")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.apply_values(cx);
                    })),
            )
            // Кнопка «Выбрать цвет графика»
            .child(
                Button::new("toggle-color-palette")
                    .outline()
                    .label("Выбрать цвет графика")
                    .child(
                        div()
                            .w(px(14.0))
                            .h(px(14.0))
                            .rounded_sm()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(self.chart_color),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.palette_open = !this.palette_open;
                        cx.notify();
                    })),
            )
            // Упорядоченная сетка цветов 2x4
            .when(self.palette_open, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .p_2()
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded_lg()
                        .bg(cx.theme().secondary)
                        .children(RGB_PALETTE.chunks(2).enumerate().map(|(row_ix, pair)| {
                            div()
                                .flex()
                                .flex_row()
                                .gap_1p5()
                                .children(pair.iter().enumerate().map(|(col_ix, (name, hex))| {
                                    let idx = row_ix * 2 + col_ix;
                                    let color = rgb(*hex);
                                    let is_selected = self.chart_color == color;

                                    div().flex_1().child(
                                        Button::new(("palette-color", idx))
                                            .ghost()
                                            .w_full()
                                            .justify_start()
                                            .child(
                                                div()
                                                    .w(px(14.0))
                                                    .h(px(14.0))
                                                    .rounded_sm()
                                                    .flex_shrink_0()
                                                    .bg(color)
                                                    .when(is_selected, |swatch| {
                                                        swatch
                                                            .border_2()
                                                            .border_color(cx.theme().foreground)
                                                    }),
                                            )
                                            .label(*name)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.chart_color = color;
                                                this.palette_open = false;
                                                cx.notify();
                                            })),
                                    )
                                }))
                        })),
                )
            })
    }

    /// Правая панель: график с осями X и Y выбранного цвета
    fn render_chart(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .h_full()
            .p_4()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .child(
                LineChart::new(self.data.clone())
                    .x(|d| d.label.clone())
                    .y(|d| d.value)
                    .stroke(self.chart_color)
                    .dot()
                    .tick_margin(1)
                    .y_axis(true)
                    .y_tick_count(6),
            )
    }
}

impl Render for AnalyticsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().child(Label::new("Моё приложение — Таблица и график")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .p_4()
                    .gap_4()
                    .child(self.render_table_panel(cx))
                    .child(self.render_chart(cx)),
            )
    }
}

fn main() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);
        let mut options = TitleBar::window_options();
        options.window_decorations = Some(WindowDecorations::Client);
        options.window_background = WindowBackgroundAppearance::Transparent;
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1000.0), px(900.0)),
            cx,
        )));
        open_window(options, cx, |window, cx| {
            cx.new(|cx| AnalyticsWindow::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
