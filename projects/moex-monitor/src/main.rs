mod api;
mod models;

use api::{
    fetch_index_stocks, fetch_period_candles, fetch_single_stock, fetch_stock_metrics, tokio_rt,
};
use gpui_kit::component::{
    Disableable, Sizable as _, StyledExt, TitleBar,
    badge::Badge,
    button::{Button, ButtonVariants as _},
    chart::LineChart,
    input::{Input, InputEvent, InputState},
    label::Label,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use models::{
    CandlePoint, ChartPeriod, LayoutRect, MarketIndex, StockMetrics, StockTile,
    build_scaled_bottom_ticks, color_for_change, compute_treemap, light_palette,
};
use std::time::Duration;

struct MoexMapApp {
    current_index: MarketIndex,
    stocks: Vec<StockTile>,
    cached_rects: Vec<LayoutRect>,
    status: SharedString,
    is_loading: bool,
    hovered_idx: Option<usize>,
    map_size: Size<Pixels>,
    search_input: Entity<InputState>,
    search_query: String,
    _search_sub: Subscription,
    selected_stock: Option<StockTile>,
    selected_metrics: StockMetrics,
    selected_period: ChartPeriod,
    candles: Vec<CandlePoint>,
    cached_bottom_ticks: Vec<(f32, SharedString)>,
    chart_status: SharedString,
    _refresh_task: Task<()>,
}

impl MoexMapApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Тикер (напр. GAZP)"));

        let _search_sub = cx.subscribe_in(
            &search_input,
            window,
            |view, state, event: &InputEvent, _win, cx| match event {
                InputEvent::Change => {
                    view.search_query = state.read(cx).value().trim().to_uppercase();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    view.open_ticker_from_search(cx);
                }
                _ => {}
            },
        );

        let refresh_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if this
                    .update(cx, |view, cx| {
                        view.trigger_refresh(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        let mut app = Self {
            current_index: MarketIndex::MoexBc,
            stocks: Vec::new(),
            cached_rects: Vec::new(),
            status: "Загрузка MOEXBC...".into(),
            is_loading: true,
            hovered_idx: None,
            map_size: size(px(1200.0), px(700.0)),
            search_input,
            search_query: String::new(),
            _search_sub,
            selected_stock: None,
            selected_metrics: StockMetrics::default(),
            selected_period: ChartPeriod::Day,
            candles: Vec::new(),
            cached_bottom_ticks: Vec::new(),
            chart_status: "".into(),
            _refresh_task: refresh_task,
        };

        app.trigger_refresh(cx);
        app
    }

    fn rebuild_layout(&mut self) {
        let map_w = f32::from(self.map_size.width);
        let map_h = f32::from(self.map_size.height);
        self.cached_rects = compute_treemap(&self.stocks, map_w, map_h);
    }

    fn switch_index(&mut self, index: MarketIndex, cx: &mut Context<Self>) {
        if self.current_index == index && !self.stocks.is_empty() {
            return;
        }
        self.current_index = index;
        self.hovered_idx = None;
        self.status = format!("Загрузка {}...", index.code()).into();
        self.trigger_refresh(cx);
    }

    fn trigger_refresh(&mut self, cx: &mut Context<Self>) {
        let index = self.current_index;
        self.is_loading = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { tokio_rt().block_on(fetch_index_stocks(index)) })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.current_index != index {
                    return;
                }
                view.is_loading = false;
                match res {
                    Ok(data) if !data.is_empty() => {
                        if let Some(sel) = &view.selected_stock {
                            if let Some(updated) = data.iter().find(|s| s.ticker == sel.ticker) {
                                view.selected_stock = Some(updated.clone());
                            }
                        }
                        view.stocks = data;
                        if view.hovered_idx.is_some_and(|i| i >= view.stocks.len()) {
                            view.hovered_idx = None;
                        }
                        view.rebuild_layout();
                        view.status =
                            format!("{} • {} бумаг", index.code(), view.stocks.len()).into();
                    }
                    Ok(_) => {
                        view.stocks.clear();
                        view.cached_rects.clear();
                        view.hovered_idx = None;
                        view.status = if index == MarketIndex::Other {
                            "Нет бумаг вне индексов с ненулевым оборотом (торги закрыты)".into()
                        } else {
                            format!("Нет данных по индексу {}", index.code()).into()
                        };
                    }
                    Err(e) => {
                        view.status = format!("Ошибка загрузки: {e:#}").into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_ticker_from_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_query.trim().to_uppercase();
        if query.is_empty() {
            return;
        }

        if let Some(found) = self
            .stocks
            .iter()
            .find(|s| s.ticker.as_ref().eq_ignore_ascii_case(&query))
            .cloned()
        {
            self.select_stock(found, cx);
            return;
        }

        self.status = format!("Поиск тикера {query} на MOEX...").into();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let q = query.clone();
            let res = cx
                .background_executor()
                .spawn(async move { tokio_rt().block_on(fetch_single_stock(q)) })
                .await;

            let _ = this.update(cx, |view, cx| match res {
                Ok(Some(stock)) => {
                    view.status = format!(
                        "{} • {} бумаг",
                        view.current_index.code(),
                        view.stocks.len()
                    )
                    .into();
                    view.select_stock(stock, cx);
                }
                Ok(None) => {
                    view.status = format!("Тикер «{query}» не найден на TQBR").into();
                    cx.notify();
                }
                Err(e) => {
                    view.status = format!("Ошибка поиска {query}: {e:#}").into();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn select_stock(&mut self, stock: StockTile, cx: &mut Context<Self>) {
        let ticker = stock.ticker.to_string();
        let fallback_price = stock.price;
        self.selected_stock = Some(stock);
        self.selected_metrics = StockMetrics::default();
        self.load_selected_candles(cx);

        cx.spawn(async move |this, cx| {
            let t_clone = ticker.clone();
            let res =
                cx.background_executor()
                    .spawn(async move {
                        tokio_rt().block_on(fetch_stock_metrics(t_clone, fallback_price))
                    })
                    .await;

            if let Ok(metrics) = res {
                let _ = this.update(cx, |view, cx| {
                    if view
                        .selected_stock
                        .as_ref()
                        .is_some_and(|s| s.ticker.as_ref() == ticker)
                    {
                        view.selected_metrics = metrics;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn set_period(&mut self, period: ChartPeriod, cx: &mut Context<Self>) {
        if self.selected_period == period && !self.candles.is_empty() {
            return;
        }
        self.selected_period = period;
        self.load_selected_candles(cx);
    }

    fn load_selected_candles(&mut self, cx: &mut Context<Self>) {
        let Some(stock) = &self.selected_stock else {
            return;
        };
        let ticker = stock.ticker.to_string();
        let period = self.selected_period;

        self.candles.clear();
        self.cached_bottom_ticks.clear();
        self.chart_status = format!("Загрузка графика ({})...", period.label()).into();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let t_clone = ticker.clone();
            let res = cx
                .background_executor()
                .spawn(async move { tokio_rt().block_on(fetch_period_candles(t_clone, period)) })
                .await;

            let _ = this.update(cx, |view, cx| {
                let is_same = view
                    .selected_stock
                    .as_ref()
                    .is_some_and(|s| s.ticker.as_ref() == ticker)
                    && view.selected_period == period;
                if !is_same {
                    return;
                }
                match res {
                    Ok(points) if !points.is_empty() => {
                        view.cached_bottom_ticks = build_scaled_bottom_ticks(&points, period);
                        view.candles = points;
                        view.chart_status = "".into();
                    }
                    Ok(_) => {
                        view.chart_status = "Нет данных за выбранный период".into();
                    }
                    Err(e) => {
                        view.chart_status = format!("Ошибка загрузки графика: {e:#}").into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn close_stock_detail(&mut self, cx: &mut Context<Self>) {
        self.selected_stock = None;
        self.selected_metrics = StockMetrics::default();
        self.candles = Vec::new();
        self.cached_bottom_ticks = Vec::new();
        self.chart_status = "".into();
        cx.notify();
    }
    fn render_detail_overlay(&self, stock: &StockTile, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = light_palette();
        let period_change_pct =
            if let (Some(first), Some(last)) = (self.candles.first(), self.candles.last()) {
                if first.close > 0.0 {
                    Some(((last.close - first.close) / first.close) * 100.0)
                } else {
                    None
                }
            } else {
                None
            };
        let display_change_pct = if self.selected_period == ChartPeriod::Day {
            stock.change_pct
        } else {
            period_change_pct.unwrap_or(stock.change_pct)
        };
        let line_color = if display_change_pct >= 0.0 {
            rgb(0x2ecc59)
        } else {
            rgb(0xf63538)
        };
        let (y_min, y_max) = if !self.candles.is_empty() {
            let min_val = self
                .candles
                .iter()
                .map(|c| c.close)
                .fold(f64::INFINITY, f64::min);
            let max_val = self
                .candles
                .iter()
                .map(|c| c.close)
                .fold(f64::NEG_INFINITY, f64::max);
            let span = (max_val - min_val).max(max_val * 0.002).max(0.01);
            let pad = span * 0.12;
            ((min_val - pad).max(0.0), max_val + pad)
        } else {
            (0.0, 100.0)
        };
        let x_ticks = if self.selected_period == ChartPeriod::Week {
            5
        } else {
            6
        };
        let date_range_label = match (self.candles.first(), self.candles.last()) {
            (Some(first), Some(last)) if first.full_date != last.full_date => {
                format!("{} — {}", first.full_date, last.full_date)
            }
            (Some(first), _) => first.full_date.to_string(),
            _ => String::new(),
        };
        let weight_label = if stock.weight > 0.0 {
            format!("Вес в {}: {:.2}%", self.current_index.code(), stock.weight)
        } else {
            "Вне индексов (TQBR)".to_string()
        };
        div()
            .id("detail-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(0x00000099))
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .on_click(cx.listener(|view, _ev, _win, cx| {
                view.close_stock_detail(cx);
            }))
            .child(
                div()
                    .id("detail-modal")
                    .v_flex()
                    .w(px(840.0))
                    .h(px(565.0))
                    .max_w_full()
                    .max_h_full()
                    .p_4()
                    .gap_3()
                    .rounded_lg()
                    .bg(pal.bg_primary)
                    .text_color(pal.text_primary)
                    .border_1()
                    .border_color(pal.border)
                    .shadow_xl()
                    .on_click(|_ev, _win, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .h_flex()
                            .justify_between()
                            .items_center()
                            .p_3()
                            .rounded_md()
                            .bg(pal.bg_secondary)
                            .border_1()
                            .border_color(pal.border)
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::BOLD)
                                            .child(format!("{} ({})", stock.name, stock.ticker)),
                                    )
                                    .child(Label::new(format!(
                                        "Цена: {:.2} ₽ • Сегодня: {:+.2}% • {}: {:+.2}%",
                                        stock.price,
                                        stock.change_pct,
                                        self.selected_period.label(),
                                        display_change_pct
                                    )))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_muted)
                                            .child(self.selected_metrics.format_line()),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_4()
                                    .items_center()
                                    .child(
                                        div()
                                            .v_flex()
                                            .gap_1()
                                            .items_end()
                                            .child(Label::new(weight_label))
                                            .child(Label::new(format!(
                                                "Оборот: {:.2} млн ₽",
                                                stock.volume_rub / 1_000_000.0
                                            ))),
                                    )
                                    .child(
                                        Button::new("close-detail-btn").label("Закрыть").on_click(
                                            cx.listener(|view, _ev, _win, cx| {
                                                view.close_stock_detail(cx);
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .justify_between()
                            .items_center()
                            .px_1()
                            .child(div().h_flex().gap_1p5().items_center().children(
                                ChartPeriod::ALL.into_iter().map(|period| {
                                    let is_active = self.selected_period == period;
                                    let btn = Button::new(ElementId::Name(
                                        format!("period-{}", period.label()).into(),
                                    ))
                                    .small()
                                    .label(period.label())
                                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                                        view.set_period(period, cx);
                                    }));
                                    if is_active { btn.primary() } else { btn }
                                }),
                            ))
                            .when(!date_range_label.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.text_muted)
                                        .child(date_range_label),
                                )
                            }),
                    )
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .size_full()
                            .p_4()
                            .gap_1()
                            .rounded_md()
                            .bg(pal.bg_secondary)
                            .border_1()
                            .border_color(pal.border)
                            .when(self.candles.is_empty(), |el| {
                                el.flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Label::new(self.chart_status.clone()))
                            })
                            .when(!self.candles.is_empty(), |el| {
                                el.child(
                                    div().flex_1().size_full().child(
                                        LineChart::new(self.candles.clone())
                                            .x(|d| d.x_label.clone())
                                            .y(|d| d.close)
                                            .linear()
                                            .stroke(line_color)
                                            .x_tick_count(x_ticks)
                                            .y_domain(y_min, y_max)
                                            .y_axis(true)
                                            .y_tick_count(6)
                                            .y_tick_format(|v| format!("{v:.2}")),
                                    ),
                                )
                                .child(
                                    div()
                                        .relative()
                                        .h(px(22.0))
                                        .w_full()
                                        .ml(px(52.0))
                                        .mr(px(12.0))
                                        .border_t_1()
                                        .border_color(pal.border)
                                        .children(self.cached_bottom_ticks.iter().map(
                                            |(ratio, label_str)| {
                                                div()
                                                    .v_flex()
                                                    .absolute()
                                                    .top_0()
                                                    .left(relative(*ratio))
                                                    .items_start()
                                                    .child(
                                                        div()
                                                            .w(px(1.0))
                                                            .h(px(4.0))
                                                            .bg(pal.text_muted),
                                                    )
                                                    .child(
                                                        div()
                                                            .pl_1()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(pal.text_muted)
                                                            .child(label_str.clone()),
                                                    )
                                            },
                                        )),
                                )
                            }),
                    ),
            )
    }
}
impl Render for MoexMapApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = light_palette();
        let hovered_stock = self.hovered_idx.and_then(|idx| self.stocks.get(idx));
        let view_entity = cx.entity().clone();
        div()
            .v_flex()
            .size_full()
            .bg(pal.bg_primary)
            .text_color(pal.text_primary)
            .border_1()
            .border_color(pal.border)
            .child(TitleBar::new().child(Label::new(format!("{}", self.current_index.title()))))
            .child(
                div()
                    .h_flex()
                    .h(px(44.0))
                    .px_3()
                    .gap_3()
                    .justify_between()
                    .items_center()
                    .bg(pal.bg_secondary)
                    .border_b_1()
                    .border_color(pal.border)
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .items_center()
                            .child(Badge::new().count(self.stocks.len()))
                            .child(Label::new(self.status.clone())),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .items_center()
                            .when_some(hovered_stock, |el, s| {
                                let metric_text = if s.weight > 0.0 {
                                    format!("Вес: {:.2}%", s.weight)
                                } else {
                                    format!("Оборот: {:.2} млн ₽", s.volume_rub / 1_000_000.0)
                                };
                                el.child(Label::new(format!(
                                    "{} ({}) • {:.2} ₽ ({:+.2}%) • {}",
                                    s.ticker, s.name, s.price, s.change_pct, metric_text
                                )))
                            })
                            .child(
                                div()
                                    .w(px(170.0))
                                    .child(Input::new(&self.search_input).small().cleanable(true)),
                            )
                            .child(
                                Button::new("search-btn")
                                    .small()
                                    .label("Открыть")
                                    .disabled(self.search_query.is_empty())
                                    .on_click(cx.listener(|view, _ev, _win, cx| {
                                        view.open_ticker_from_search(cx);
                                    })),
                            )
                            .child(
                                div().w(px(116.0)).child(
                                    Button::new("refresh-btn")
                                        .w_full()
                                        .primary()
                                        .small()
                                        .label(if self.is_loading {
                                            "Обновление..."
                                        } else {
                                            "Обновить"
                                        })
                                        .disabled(self.is_loading)
                                        .on_click(cx.listener(|view, _ev, _win, cx| {
                                            view.trigger_refresh(cx);
                                        })),
                                ),
                            ),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .px_3()
                    .py_1p5()
                    .gap_1p5()
                    .flex_wrap()
                    .items_center()
                    .bg(pal.bg_secondary)
                    .border_b_1()
                    .border_color(pal.border)
                    .children(MarketIndex::ALL.into_iter().map(|idx| {
                        let is_active = self.current_index == idx;
                        let btn =
                            Button::new(ElementId::Name(format!("idx-{}", idx.code()).into()))
                                .xsmall()
                                .label(format!("{} · {}", idx.code(), idx.short_label()))
                                .on_click(cx.listener(move |view, _ev, _win, cx| {
                                    view.switch_index(idx, cx);
                                }));
                        if is_active { btn.primary() } else { btn }
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .size_full()
                    .p_2()
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .rounded_md()
                            .bg(pal.map_bg)
                            .overflow_hidden()
                            .child(
                                canvas(
                                    move |bounds, _win, cx| {
                                        let new_size = bounds.size;
                                        view_entity.update(cx, |view, cx| {
                                            if (f32::from(view.map_size.width)
                                                - f32::from(new_size.width))
                                            .abs()
                                                > 0.5
                                                || (f32::from(view.map_size.height)
                                                    - f32::from(new_size.height))
                                                .abs()
                                                    > 0.5
                                            {
                                                view.map_size = new_size;
                                                view.rebuild_layout();
                                                cx.notify();
                                            }
                                        });
                                    },
                                    |_bounds, _state, _win, _cx| {},
                                )
                                .absolute()
                                .size_full(),
                            )
                            .when(self.cached_rects.is_empty(), |el| {
                                el.flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Label::new(self.status.clone()))
                            })
                            .children(self.cached_rects.iter().filter_map(|rect| {
                                let idx = rect.stock_idx;
                                let stock = self.stocks.get(idx)?;
                                let is_hovered = self.hovered_idx == Some(idx);
                                let bg_color = color_for_change(stock.change_pct);
                                let min_dim = rect.w.min(rect.h);
                                let show_details = rect.w > 46.0 && rect.h > 34.0;
                                let show_ticker = rect.w > 26.0 && rect.h > 16.0;
                                let title_size = (min_dim * 0.22).clamp(10.0, 26.0);
                                let sub_size = (title_size * 0.68).clamp(9.0, 16.0);
                                Some(
                                    div()
                                        .id(ElementId::Name(stock.ticker.clone()))
                                        .v_flex()
                                        .absolute()
                                        .left(px(rect.x))
                                        .top(px(rect.y))
                                        .w(px(rect.w))
                                        .h(px(rect.h))
                                        .bg(bg_color)
                                        .border_1()
                                        .border_color(if is_hovered {
                                            pal.hover_border
                                        } else {
                                            pal.map_bg
                                        })
                                        .text_color(rgb(0xffffff))
                                        .items_center()
                                        .justify_center()
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .on_hover(cx.listener(move |view, hovered, _win, cx| {
                                            if *hovered {
                                                view.hovered_idx = Some(idx);
                                            } else if view.hovered_idx == Some(idx) {
                                                view.hovered_idx = None;
                                            }
                                            cx.notify();
                                        }))
                                        .on_click(cx.listener(move |view, _ev, _win, cx| {
                                            if let Some(s) = view.stocks.get(idx).cloned() {
                                                view.select_stock(s, cx);
                                            }
                                        }))
                                        .when(show_ticker, |el| {
                                            el.child(
                                                div()
                                                    .text_size(px(title_size))
                                                    .line_height(px(title_size + 2.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .child(stock.ticker.clone()),
                                            )
                                        })
                                        .when(show_details, |el| {
                                            el.child(
                                                div()
                                                    .text_size(px(sub_size))
                                                    .line_height(px(sub_size + 2.0))
                                                    .child(format!("{:+.2}%", stock.change_pct)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(sub_size))
                                                    .line_height(px(sub_size + 2.0))
                                                    .text_color(rgb(0xf1f5f9))
                                                    .child(format!("{:.2} ₽", stock.price)),
                                            )
                                        }),
                                )
                            })),
                    )
                    .when_some(self.selected_stock.as_ref(), |el, stock| {
                        el.child(self.render_detail_overlay(stock, cx))
                    }),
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
            size(px(1240.0), px(780.0)),
            cx,
        )));
        open_window(options, cx, |win, cx| cx.new(|cx| MoexMapApp::new(win, cx)))
            .detach_and_log_err(cx);
    });
}
