use anyhow::Result;
use gpui_kit::component::{
    ActiveTheme as _, Disableable, StyledExt, TitleBar,
    badge::Badge,
    button::{Button, ButtonVariants as _},
    chart::LineChart,
    label::Label,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

fn tokio_rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Runtime::new().expect("Не удалось создать Tokio Runtime"))
}

// --- 1. Модели данных MOEX ISS ---

#[derive(Clone, Debug)]
struct StockTile {
    ticker: String,
    name: String,
    price: f64,
    change_pct: f64,
    weight: f64,
    volume_rub: f64,
}

#[derive(Clone, Debug)]
struct CandlePoint {
    date_label: SharedString,
    time_label: SharedString,
    close: f64,
}

#[derive(Clone, Debug)]
struct LayoutRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    stock: StockTile,
}

#[derive(Deserialize)]
struct IssResponse {
    #[serde(default)]
    analytics: Option<IssBlock>,
    #[serde(default)]
    securities: Option<IssBlock>,
    #[serde(default)]
    marketdata: Option<IssBlock>,
    #[serde(default)]
    candles: Option<IssBlock>,
}

#[derive(Deserialize)]
struct IssBlock {
    data: Vec<Vec<serde_json::Value>>,
}

async fn fetch_moex_blue_chips() -> Result<Vec<StockTile>> {
    let client = reqwest::Client::builder()
        .user_agent("moex-monitor/0.1")
        .timeout(Duration::from_secs(10))
        .build()?;

    let host = ["iss", "moex", "com"].join(".");

    let index_url = format!(
        "https://{host}/iss/statistics/engines/stock/markets/index/analytics/MOEXBC.json\
         ?iss.meta=off\
         &iss.only=analytics\
         &analytics.columns=ticker,shortnames,weight\
         &limit=50"
    );
    let index_resp: IssResponse = client.get(&index_url).send().await?.json().await?;

    let mut weights: HashMap<String, (String, f64)> = HashMap::new();
    if let Some(analytics) = index_resp.analytics {
        for row in analytics.data {
            if let (Some(ticker), Some(weight)) = (
                row.first().and_then(|v| v.as_str()),
                row.get(2).and_then(|v| v.as_f64()),
            ) {
                let name = row
                    .get(1)
                    .and_then(|v| v.as_str())
                    .unwrap_or(ticker)
                    .to_string();
                weights.insert(ticker.to_string(), (name, weight));
            }
        }
    }

    let quotes_url = format!(
        "https://{host}/iss/engines/stock/markets/shares/boards/TQBR/securities.json\
         ?iss.meta=off\
         &iss.only=securities,marketdata\
         &securities.columns=SECID,PREVPRICE\
         &marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY"
    );
    let quotes_resp: IssResponse = client.get(&quotes_url).send().await?.json().await?;

    let mut prev_prices: HashMap<String, f64> = HashMap::new();
    if let Some(sec) = quotes_resp.securities {
        for row in sec.data {
            if let (Some(secid), Some(prev)) = (
                row.first().and_then(|v| v.as_str()),
                row.get(1).and_then(|v| v.as_f64()),
            ) {
                prev_prices.insert(secid.to_string(), prev);
            }
        }
    }

    let mut stocks = Vec::new();
    if let Some(md) = quotes_resp.marketdata {
        for row in md.data {
            let Some(secid) = row.first().and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some((name, weight)) = weights.get(secid) {
                let price = row
                    .get(1)
                    .and_then(|v| v.as_f64())
                    .or_else(|| prev_prices.get(secid).copied())
                    .unwrap_or(0.0);
                let change_pct = row.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let volume_rub = row.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);

                stocks.push(StockTile {
                    ticker: secid.to_string(),
                    name: name.clone(),
                    price,
                    change_pct,
                    weight: *weight,
                    volume_rub,
                });
            }
        }
    }

    stocks.sort_by(|a, b| {
        b.weight
            .partial_cmp(&a.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(stocks)
}

/// Форматирует дату из "YYYY-MM-DD" в "DD.MM.YYYY"
fn format_ru_date(iso_date: &str) -> String {
    let mut parts = iso_date.split('-');
    if let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) {
        format!("{d}.{m}.{y}")
    } else {
        iso_date.to_string()
    }
}

/// Загрузка 10-минутных свечей за последние торги для внутридневного графика
async fn fetch_intraday_candles(ticker: String) -> Result<Vec<CandlePoint>> {
    let client = reqwest::Client::builder()
        .user_agent("moex-monitor/0.1")
        .timeout(Duration::from_secs(10))
        .build()?;

    let host = ["iss", "moex", "com"].join(".");
    let url = format!(
        "https://{host}/iss/engines/stock/markets/shares/boards/TQBR/securities/{ticker}/candles.json\
         ?iss.meta=off\
         &iss.only=candles\
         &candles.columns=begin,close\
         &interval=10\
         &iss.reverse=true\
         &limit=65"
    );

    let resp: IssResponse = client.get(&url).send().await?.json().await?;
    let mut points = Vec::new();

    if let Some(candles) = resp.candles {
        for row in candles.data {
            if let (Some(begin), Some(close)) = (
                row.first().and_then(|v| v.as_str()),
                row.get(1).and_then(|v| v.as_f64()),
            ) {
                let mut parts = begin.split_whitespace();
                let raw_date = parts.next().unwrap_or("");
                let raw_time = parts.next().unwrap_or(begin);

                let date_label = format_ru_date(raw_date);
                let short_time = raw_time.get(0..5).unwrap_or(raw_time).to_string();

                points.push(CandlePoint {
                    date_label: date_label.into(),
                    time_label: short_time.into(),
                    close,
                });
            }
        }
    }

    // Разворачиваем в хронологическом порядке (слева направо)
    points.reverse();
    Ok(points)
}

// --- 2. Точный Squarified Treemap ---

fn compute_treemap(stocks: &[StockTile], width: f32, height: f32) -> Vec<LayoutRect> {
    if stocks.is_empty() || width <= 1.0 || height <= 1.0 {
        return Vec::new();
    }

    let total_weight: f64 = stocks.iter().map(|s| s.weight).sum();
    if total_weight <= 0.0 {
        return Vec::new();
    }

    let total_area = (width * height) as f64;
    let areas: Vec<f64> = stocks
        .iter()
        .map(|s| (s.weight / total_weight) * total_area)
        .collect();

    let mut result = Vec::with_capacity(stocks.len());
    squarify(stocks, &areas, 0.0, 0.0, width, height, &mut result);
    result
}

fn squarify(
    stocks: &[StockTile],
    areas: &[f64],
    mut x: f32,
    mut y: f32,
    mut w: f32,
    mut h: f32,
    out: &mut Vec<LayoutRect>,
) {
    let mut idx = 0;
    while idx < stocks.len() {
        let short_side = w.min(h) as f64;
        if short_side <= 0.0 {
            break;
        }

        let mut row_end = idx + 1;
        let mut row_sum = areas[idx];

        while row_end < stocks.len() {
            let next_sum = row_sum + areas[row_end];
            if worst_ratio(&areas[idx..row_end], row_sum, short_side)
                >= worst_ratio(&areas[idx..=row_end], next_sum, short_side)
            {
                row_sum = next_sum;
                row_end += 1;
            } else {
                break;
            }
        }

        let horizontal = w >= h;
        let is_last_row = row_end == stocks.len();
        let row_thickness = if is_last_row {
            if horizontal { w } else { h }
        } else {
            ((row_sum / short_side) as f32).min(if horizontal { w } else { h })
        };

        let mut offset = 0.0_f32;
        let total_span = if horizontal { h } else { w };

        for i in idx..row_end {
            let is_last_in_row = i + 1 == row_end;
            let item_len = if is_last_in_row {
                (total_span - offset).max(0.0)
            } else if row_sum > 0.0 {
                (((areas[i] / row_sum) * short_side) as f32).min((total_span - offset).max(0.0))
            } else {
                0.0
            };

            let rect = if horizontal {
                LayoutRect {
                    x,
                    y: y + offset,
                    w: row_thickness,
                    h: item_len,
                    stock: stocks[i].clone(),
                }
            } else {
                LayoutRect {
                    x: x + offset,
                    y,
                    w: item_len,
                    h: row_thickness,
                    stock: stocks[i].clone(),
                }
            };
            out.push(rect);
            offset += item_len;
        }

        if horizontal {
            x += row_thickness;
            w = (w - row_thickness).max(0.0);
        } else {
            y += row_thickness;
            h = (h - row_thickness).max(0.0);
        }

        idx = row_end;
    }
}

fn worst_ratio(row: &[f64], sum: f64, side: f64) -> f64 {
    if row.is_empty() || sum <= 0.0 || side <= 0.0 {
        return f64::MAX;
    }
    let s2 = side * side;
    let sum2 = sum * sum;
    let mut max_r = 0.0_f64;
    for &a in row {
        if a > 0.0 {
            let r = (s2 * a / sum2).max(sum2 / (s2 * a));
            if r > max_r {
                max_r = r;
            }
        }
    }
    max_r
}

fn color_for_change(pct: f64) -> Rgba {
    let clamped = pct.clamp(-3.0, 3.0) as f32;
    let neutral = (
        0x26 as f32 / 255.0,
        0x29 as f32 / 255.0,
        0x31 as f32 / 255.0,
    );

    let (r, g, b) = if clamped > 0.0 {
        let t = clamped / 3.0;
        let target = (
            0x2e as f32 / 255.0,
            0xcc as f32 / 255.0,
            0x59 as f32 / 255.0,
        );
        (
            neutral.0 + (target.0 - neutral.0) * t,
            neutral.1 + (target.1 - neutral.1) * t,
            neutral.2 + (target.2 - neutral.2) * t,
        )
    } else if clamped < 0.0 {
        let t = -clamped / 3.0;
        let target = (
            0xf6 as f32 / 255.0,
            0x35 as f32 / 255.0,
            0x38 as f32 / 255.0,
        );
        (
            neutral.0 + (target.0 - neutral.0) * t,
            neutral.1 + (target.1 - neutral.1) * t,
            neutral.2 + (target.2 - neutral.2) * t,
        )
    } else {
        neutral
    };
    Rgba { r, g, b, a: 1.0 }
}

/// Строит подписи торговых дат вдоль оси X: в точках смены дня (и в начале серии)
/// возвращает дату (например, "29.12.2026"), а в остальных точках — пустую строку.
fn build_date_axis_ticks(candles: &[CandlePoint]) -> Vec<(usize, SharedString)> {
    let mut ticks = Vec::new();
    let mut prev_date: Option<&str> = None;

    for (idx, point) in candles.iter().enumerate() {
        let current_date = point.date_label.as_ref();
        if !current_date.is_empty() && prev_date != Some(current_date) {
            ticks.push((idx, point.date_label.clone()));
            prev_date = Some(current_date);
        }
    }
    ticks
}

// --- 3. Главное окно приложения (карта рынка + встроенная панель графика) ---

struct MoexMapApp {
    stocks: Vec<StockTile>,
    status: SharedString,
    is_loading: bool,
    hovered_ticker: Option<String>,
    map_size: Size<Pixels>,
    // Состояние встроенного окна деталей акции
    selected_stock: Option<StockTile>,
    candles: Vec<CandlePoint>,
    chart_status: SharedString,
}

impl MoexMapApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            stocks: Vec::new(),
            status: "Загрузка MOEXBC...".into(),
            is_loading: true,
            hovered_ticker: None,
            map_size: size(px(1200.0), px(700.0)),
            selected_stock: None,
            candles: Vec::new(),
            chart_status: "".into(),
        };
        app.trigger_refresh(cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.trigger_refresh(cx);
                });
            }
        })
        .detach();
        app
    }

    fn trigger_refresh(&mut self, cx: &mut Context<Self>) {
        self.is_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async { tokio_rt().block_on(fetch_moex_blue_chips()) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.is_loading = false;
                match res {
                    Ok(data) if !data.is_empty() => {
                        if let Some(sel) = &view.selected_stock {
                            if let Some(updated) = data.iter().find(|s| s.ticker == sel.ticker) {
                                view.selected_stock = Some(updated.clone());
                            }
                        }
                        view.stocks = data;
                        view.status = format!("MOEXBC • {} бумаг", view.stocks.len()).into();
                    }
                    Ok(_) => {
                        view.status = "Нет данных от MOEX ISS".into();
                    }
                    Err(e) => {
                        view.status = format!("Ошибка загрузки: {e}").into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_stock(&mut self, stock: StockTile, cx: &mut Context<Self>) {
        let ticker = stock.ticker.clone();
        self.selected_stock = Some(stock);
        self.candles.clear();
        self.chart_status = "Загрузка внутридневного графика...".into();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { tokio_rt().block_on(fetch_intraday_candles(ticker)) })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.selected_stock.is_none() {
                    return;
                }
                match res {
                    Ok(points) if !points.is_empty() => {
                        view.candles = points;
                        view.chart_status = "".into();
                    }
                    Ok(_) => {
                        view.chart_status = "Нет свечных данных за сессию".into();
                    }
                    Err(e) => {
                        view.chart_status = format!("Ошибка загрузки графика: {e}").into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_stock_detail(&mut self, cx: &mut Context<Self>) {
        self.selected_stock = None;
        self.candles.clear();
        self.chart_status = "".into();
        cx.notify();
    }

    /// Встроенное модальное окно с информацией об акции и отмасштабированным графиком
    fn render_detail_overlay(&self, stock: &StockTile, cx: &mut Context<Self>) -> impl IntoElement {
        let line_color = if stock.change_pct >= 0.0 {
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

        let total_points = self.candles.len();
        let date_ticks = build_date_axis_ticks(&self.candles);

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
                    .w(px(780.0))
                    .h(px(520.0))
                    .max_w_full()
                    .max_h_full()
                    .p_4()
                    .gap_3()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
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
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().border)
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
                                        "Цена: {:.2} ₽ ({:+.2}%)",
                                        stock.price, stock.change_pct
                                    ))),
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
                                            .child(Label::new(format!(
                                                "Вес в MOEXBC: {:.2}%",
                                                stock.weight
                                            )))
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
                            .v_flex()
                            .flex_1()
                            .size_full()
                            .p_4()
                            .gap_1()
                            .rounded_md()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().border)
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
                                            .x(|d| d.time_label.clone())
                                            .y(|d| d.close)
                                            .linear()
                                            .stroke(line_color)
                                            .x_tick_count(7)
                                            .y_domain(y_min, y_max)
                                            .y_axis(true)
                                            .y_tick_count(6)
                                            .y_tick_format(|v| format!("{v:.2}")),
                                    ),
                                )
                                // Дополнительная нижняя шкала дат под осью времени X
                                .child(
                                    div()
                                        .relative()
                                        .h(px(22.0))
                                        .w_full()
                                        .ml(px(52.0))
                                        .mr(px(12.0))
                                        .border_t_1()
                                        .border_color(cx.theme().border)
                                        .children(date_ticks.into_iter().map(|(idx, date_str)| {
                                            let ratio = if total_points > 1 {
                                                (idx as f32) / ((total_points - 1) as f32)
                                            } else {
                                                0.0
                                            };
                                            div()
                                                .v_flex()
                                                .absolute()
                                                .top_0()
                                                .left(relative(ratio))
                                                .items_start()
                                                // Засечка на дополнительной оси даты
                                                .child(
                                                    div()
                                                        .w(px(1.0))
                                                        .h(px(4.0))
                                                        .bg(cx.theme().muted_foreground),
                                                )
                                                .child(
                                                    div()
                                                        .pl_1()
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(date_str),
                                                )
                                        })),
                                )
                            }),
                    ),
            )
    }
}

impl Render for MoexMapApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let map_w = f32::from(self.map_size.width);
        let map_h = f32::from(self.map_size.height);
        let rects = compute_treemap(&self.stocks, map_w, map_h);
        let hovered_stock = self
            .hovered_ticker
            .as_ref()
            .and_then(|t| self.stocks.iter().find(|s| &s.ticker == t));
        let view_entity = cx.entity().clone();

        div()
            .v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(TitleBar::new().child(Label::new("MOEX Blue Chips — Карта рынка")))
            .child(
                div()
                    .h_flex()
                    .h(px(44.0))
                    .px_3()
                    .justify_between()
                    .items_center()
                    .bg(cx.theme().secondary)
                    .border_b_1()
                    .border_color(cx.theme().border)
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
                            .gap_3()
                            .items_center()
                            .when_some(hovered_stock, |el, s| {
                                el.child(Label::new(format!(
                                    "{} ({}) • {:.2} ₽ ({:+.2}%) • Вес: {:.2}%",
                                    s.ticker, s.name, s.price, s.change_pct, s.weight
                                )))
                            })
                            .child(
                                Button::new("refresh-btn")
                                    .primary()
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
                                                cx.notify();
                                            }
                                        });
                                    },
                                    |_bounds, _state, _win, _cx| {},
                                )
                                .absolute()
                                .size_full(),
                            )
                            .when(rects.is_empty(), |el| {
                                el.flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Label::new(self.status.clone()))
                            })
                            .children(rects.into_iter().map(|rect| {
                                let stock = rect.stock.clone();
                                let ticker = stock.ticker.clone();
                                let ticker_hover = ticker.clone();
                                let is_hovered =
                                    self.hovered_ticker.as_deref() == Some(ticker.as_str());
                                let bg_color = color_for_change(stock.change_pct);
                                let min_dim = rect.w.min(rect.h);
                                let show_details = rect.w > 46.0 && rect.h > 34.0;
                                let show_ticker = rect.w > 26.0 && rect.h > 16.0;
                                let title_size = (min_dim * 0.22).clamp(10.0, 26.0);
                                let sub_size = (title_size * 0.68).clamp(9.0, 16.0);
                                div()
                                    .id(ElementId::Name(ticker.clone().into()))
                                    .v_flex()
                                    .absolute()
                                    .left(px(rect.x))
                                    .top(px(rect.y))
                                    .w(px(rect.w))
                                    .h(px(rect.h))
                                    .bg(bg_color)
                                    .border_1()
                                    .border_color(if is_hovered {
                                        rgb(0xffffff)
                                    } else {
                                        rgb(0x181a20)
                                    })
                                    .text_color(rgb(0xffffff))
                                    .items_center()
                                    .justify_center()
                                    .overflow_hidden()
                                    .cursor_pointer()
                                    .on_hover(cx.listener(move |view, hovered, _win, cx| {
                                        if *hovered {
                                            view.hovered_ticker = Some(ticker_hover.clone());
                                        } else if view.hovered_ticker.as_deref()
                                            == Some(ticker_hover.as_str())
                                        {
                                            view.hovered_ticker = None;
                                        }
                                        cx.notify();
                                    }))
                                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                                        view.select_stock(stock.clone(), cx);
                                    }))
                                    .when(show_ticker, |el| {
                                        el.child(
                                            div()
                                                .text_size(px(title_size))
                                                .line_height(px(title_size + 2.0))
                                                .font_weight(FontWeight::BOLD)
                                                .child(ticker),
                                        )
                                    })
                                    .when(show_details, |el| {
                                        el.child(
                                            div()
                                                .text_size(px(sub_size))
                                                .line_height(px(sub_size + 2.0))
                                                .child(format!("{:+.2}%", rect.stock.change_pct)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(sub_size))
                                                .line_height(px(sub_size + 2.0))
                                                .text_color(rgb(0xe0e4ec))
                                                .child(format!("{:.2} ₽", rect.stock.price)),
                                        )
                                    })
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
        open_window(options, cx, |_win, cx| cx.new(MoexMapApp::new)).detach_and_log_err(cx);
    });
}
