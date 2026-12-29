use anyhow::Result;
use gpui_kit::component::{
    ActiveTheme as _, Disableable, StyledExt, TitleBar,
    badge::Badge,
    button::{Button, ButtonVariants as _},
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

// --- 3. Отдельное окно детальной информации об акции ---

struct StockDetailWindow {
    stock: StockTile,
}

impl Render for StockDetailWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(TitleBar::new().child(Label::new(format!(
                "{} — Карточка эмитента",
                self.stock.ticker
            ))))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .p_4()
                    .gap_3()
                    .justify_between()
                    .child(
                        div()
                            .v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{} ({})", self.stock.name, self.stock.ticker)),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_2()
                                    .p_3()
                                    .rounded_md()
                                    .bg(cx.theme().secondary)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .child(Label::new(format!(
                                        "Текущая цена: {:.2} ₽",
                                        self.stock.price
                                    )))
                                    .child(Label::new(format!(
                                        "Изменение за день: {:+.2}%",
                                        self.stock.change_pct
                                    )))
                                    .child(Label::new(format!(
                                        "Вес в индексе MOEXBC: {:.2}%",
                                        self.stock.weight
                                    )))
                                    .child(Label::new(format!(
                                        "Оборот за день: {:.2} млн ₽",
                                        self.stock.volume_rub / 1_000_000.0
                                    ))),
                            ),
                    )
                    .child(
                        div().h_flex().justify_end().child(
                            Button::new("close-detail-win")
                                .primary()
                                .label("Закрыть окно")
                                .on_click(move |_, window, _| {
                                    window.remove_window();
                                }),
                        ),
                    ),
            )
    }
}
// --- 4. Главное окно приложения ---
struct MoexMapApp {
    stocks: Vec<StockTile>,
    status: SharedString,
    is_loading: bool,
    hovered_ticker: Option<String>,
    map_size: Size<Pixels>,
}
impl MoexMapApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            stocks: Vec::new(),
            status: "Загрузка MOEXBC...".into(),
            is_loading: true,
            hovered_ticker: None,
            map_size: size(px(1200.0), px(700.0)),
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
    fn open_stock_window(stock: StockTile, cx: &mut App) {
        let mut options = TitleBar::window_options();
        options.window_decorations = Some(WindowDecorations::Client);
        options.window_background = WindowBackgroundAppearance::Transparent;
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(380.0), px(280.0)),
            cx,
        )));
        open_window(options, cx, move |_win, cx| {
            cx.new(|_cx| StockDetailWindow { stock })
        })
        .detach_and_log_err(cx);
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
                div().flex_1().size_full().p_2().overflow_hidden().child(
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
                            let show_details = rect.w > 78.0 && rect.h > 50.0;
                            let show_ticker = rect.w > 34.0 && rect.h > 20.0;
                            let title_size = (min_dim * 0.22).clamp(11.0, 26.0);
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
                                .on_click(move |_ev, _win, cx| {
                                    Self::open_stock_window(stock.clone(), cx);
                                })
                                .when(show_ticker, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(title_size))
                                            .font_weight(FontWeight::BOLD)
                                            .child(ticker),
                                    )
                                })
                                .when(show_details, |el| {
                                    el.child(
                                        div()
                                            .text_size(px((title_size * 0.65).max(10.0)))
                                            .child(format!("{:+.2}%", rect.stock.change_pct)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px((title_size * 0.55).max(9.0)))
                                            .text_color(rgb(0xe0e4ec))
                                            .child(format!("{:.2} ₽", rect.stock.price)),
                                    )
                                })
                        })),
                ),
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
