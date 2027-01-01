use anyhow::{Context as _, Result};
use gpui_kit::component::{
    ActiveTheme as _, Disableable, Sizable as _, StyledExt, TitleBar,
    badge::Badge,
    button::{Button, ButtonVariants as _},
    chart::LineChart,
    input::{Input, InputEvent, InputState},
    label::Label,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn tokio_rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Runtime::new().expect("Не удалось создать Tokio Runtime"))
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .pool_max_idle_per_host(12)
            .tcp_keepalive(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .build()
            .expect("Не удалось создать HTTP клиент")
    })
}

fn indexed_tickers_cache() -> &'static RwLock<Option<(Instant, HashSet<String>)>> {
    static CACHE: OnceLock<RwLock<Option<(Instant, HashSet<String>)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

// --- 1. Модели данных и конфигурации MOEX ISS ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarketIndex {
    MoexBc,
    Imoex,
    MoexOg,
    MoexFn,
    MoexMm,
    MoexCn,
    MoexIt,
    MoexEu,
    MoexTn,
    MoexCh,
    MoexRe,
    Other,
}

impl MarketIndex {
    const ALL: [Self; 12] = [
        Self::MoexBc,
        Self::Imoex,
        Self::MoexOg,
        Self::MoexFn,
        Self::MoexMm,
        Self::MoexCn,
        Self::MoexIt,
        Self::MoexEu,
        Self::MoexTn,
        Self::MoexCh,
        Self::MoexRe,
        Self::Other,
    ];

    const INDEXED: [Self; 11] = [
        Self::MoexBc,
        Self::Imoex,
        Self::MoexOg,
        Self::MoexFn,
        Self::MoexMm,
        Self::MoexCn,
        Self::MoexIt,
        Self::MoexEu,
        Self::MoexTn,
        Self::MoexCh,
        Self::MoexRe,
    ];

    fn code(self) -> &'static str {
        match self {
            Self::MoexBc => "MOEXBC",
            Self::Imoex => "IMOEX",
            Self::MoexOg => "MOEXOG",
            Self::MoexFn => "MOEXFN",
            Self::MoexMm => "MOEXMM",
            Self::MoexCn => "MOEXCN",
            Self::MoexIt => "MOEXIT",
            Self::MoexEu => "MOEXEU",
            Self::MoexTn => "MOEXTN",
            Self::MoexCh => "MOEXCH",
            Self::MoexRe => "MOEXRE",
            Self::Other => "OTHER",
        }
    }

    fn short_label(self) -> &'static str {
        match self {
            Self::MoexBc => "MOEXBC",
            Self::Imoex => "IMOEX",
            Self::MoexOg => "Нефтегаз",
            Self::MoexFn => "Финансы",
            Self::MoexMm => "Металлы",
            Self::MoexCn => "Потреб.",
            Self::MoexIt => "ИТ/Телеком",
            Self::MoexEu => "Энергетика",
            Self::MoexTn => "Транспорт",
            Self::MoexCh => "Химия",
            Self::MoexRe => "Недвиж.",
            Self::Other => "Вне индексов",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::MoexBc => "MOEXBC (Голубые фишки)",
            Self::Imoex => "IMOEX (Индекс МосБиржи)",
            Self::MoexOg => "MOEXOG (Нефть и газ)",
            Self::MoexFn => "MOEXFN (Финансы)",
            Self::MoexMm => "MOEXMM (Металлы и добыча)",
            Self::MoexCn => "MOEXCN (Потребительский сектор)",
            Self::MoexIt => "MOEXIT (ИТ и телекоммуникации)",
            Self::MoexEu => "MOEXEU (Электроэнергетика)",
            Self::MoexTn => "MOEXTN (Транспорт)",
            Self::MoexCh => "MOEXCH (Химия и нефтехимия)",
            Self::MoexRe => "MOEXRE (Недвижимость)",
            Self::Other => "Бумаги вне индексов (TQBR, с оборотом > 0)",
        }
    }
}

/// Читаемые горизонты просмотра графика с точным календарным диапазоном (from)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChartPeriod {
    Day,
    Week,
    Month,
    Year,
    FiveYears,
}

impl ChartPeriod {
    const ALL: [Self; 5] = [
        Self::Day,
        Self::Week,
        Self::Month,
        Self::Year,
        Self::FiveYears,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Day => "За день",
            Self::Week => "За неделю",
            Self::Month => "За месяц",
            Self::Year => "За год",
            Self::FiveYears => "За 5 лет",
        }
    }

    fn iss_interval(self) -> u32 {
        match self {
            Self::Day => 10,
            Self::Week => 60,
            Self::Month => 60,
            Self::Year => 24,
            Self::FiveYears => 7,
        }
    }

    fn lookback_days(self) -> u64 {
        match self {
            Self::Day => 5,
            Self::Week => 8,
            Self::Month => 31,
            Self::Year => 366,
            Self::FiveYears => 1827,
        }
    }
}

fn format_date_days_ago(days_ago: u64) -> String {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let target_days = (now_secs + 3 * 3600) / 86_400 - days_ago;

    let z = target_days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02}")
}

#[derive(Clone, Debug)]
struct StockTile {
    ticker: SharedString,
    name: SharedString,
    price: f64,
    change_pct: f64,
    weight: f64,
    volume_rub: f64,
}

#[derive(Clone, Debug)]
struct CandlePoint {
    full_date: SharedString,
    period_group: SharedString,
    x_label: SharedString,
    close: f64,
}

#[derive(Clone, Debug)]
struct LayoutRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    stock_idx: usize,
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
    #[serde(default)]
    data: Vec<Vec<serde_json::Value>>,
}

async fn get_iss_json(url: &str) -> Result<IssResponse> {
    let resp = http_client()
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
        .header(reqwest::header::ACCEPT_LANGUAGE, "ru-RU,ru;q=0.9,en;q=0.8")
        .send()
        .await
        .with_context(|| format!("Запрос к {url}"))?;

    let status = resp.status();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown")
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .with_context(|| format!("Чтение ответа от {url}"))?;

    if !status.is_success() {
        let snippet = String::from_utf8_lossy(&bytes);
        let preview: String = snippet.chars().take(160).collect();
        anyhow::bail!("HTTP {status}: {preview}");
    }

    let trimmed = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|pos| &bytes[pos..])
        .unwrap_or(&bytes);

    serde_json::from_slice::<IssResponse>(trimmed).with_context(|| {
        let snippet = String::from_utf8_lossy(trimmed);
        let preview: String = snippet.chars().take(120).collect();
        format!(
            "Некорректный JSON (type={content_type}, len={}): {preview}",
            bytes.len()
        )
    })
}

async fn fetch_index_stocks(index: MarketIndex) -> Result<Vec<StockTile>> {
    if index == MarketIndex::Other {
        return fetch_other_stocks().await;
    }

    let index_code = index.code();
    let index_url = format!(
        "https://iss.moex.com/iss/statistics/engines/stock/markets/index/analytics/{index_code}.json?iss.meta=off&iss.only=analytics&analytics.columns=ticker,shortnames,weight&limit=100"
    );
    let quotes_url = "https://iss.moex.com/iss/engines/stock/markets/shares/boards/TQBR/securities.json?iss.meta=off&iss.only=securities,marketdata&securities.columns=SECID,PREVPRICE&marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY";

    // Параллельная загрузка состава индекса и котировок TQBR
    let (index_res, quotes_res) = tokio::join!(get_iss_json(&index_url), get_iss_json(quotes_url));
    let index_resp = index_res?;
    let quotes_resp = quotes_res?;

    let mut weights: HashMap<String, (SharedString, f64)> = HashMap::new();
    if let Some(analytics) = index_resp.analytics {
        weights.reserve(analytics.data.len());
        for row in analytics.data {
            if let (Some(ticker), Some(weight)) = (
                row.first().and_then(|v| v.as_str()),
                row.get(2).and_then(|v| v.as_f64()),
            ) {
                let name: SharedString = row
                    .get(1)
                    .and_then(|v| v.as_str())
                    .unwrap_or(ticker)
                    .to_string()
                    .into();
                weights.insert(ticker.to_string(), (name, weight));
            }
        }
    }

    let mut prev_prices: HashMap<String, f64> = HashMap::new();
    if let Some(sec) = quotes_resp.securities {
        prev_prices.reserve(sec.data.len());
        for row in sec.data {
            if let (Some(secid), Some(prev)) = (
                row.first().and_then(|v| v.as_str()),
                row.get(1).and_then(|v| v.as_f64()),
            ) {
                prev_prices.insert(secid.to_string(), prev);
            }
        }
    }

    let mut stocks = Vec::with_capacity(weights.len());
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
                    ticker: secid.to_string().into(),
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

async fn get_all_indexed_tickers() -> HashSet<String> {
    if let Ok(guard) = indexed_tickers_cache().read() {
        if let Some((ts, set)) = guard.as_ref() {
            if ts.elapsed() < Duration::from_secs(600) {
                return set.clone();
            }
        }
    }

    // Параллельный запрос всех 11 индексов через встроенный tokio::task::JoinSet
    let mut join_set = tokio::task::JoinSet::new();
    for idx in MarketIndex::INDEXED {
        let code = idx.code();
        join_set.spawn(async move {
            let url = format!(
                "https://iss.moex.com/iss/statistics/engines/stock/markets/index/analytics/{code}.json?iss.meta=off&iss.only=analytics&analytics.columns=ticker&limit=100"
            );
            get_iss_json(&url).await
        });
    }

    let mut indexed_tickers = HashSet::with_capacity(120);
    while let Some(res) = join_set.join_next().await {
        if let Ok(Ok(parsed)) = res {
            if let Some(analytics) = parsed.analytics {
                for row in analytics.data {
                    if let Some(ticker) = row.first().and_then(|v| v.as_str()) {
                        indexed_tickers.insert(ticker.to_string());
                    }
                }
            }
        }
    }

    if !indexed_tickers.is_empty() {
        if let Ok(mut guard) = indexed_tickers_cache().write() {
            *guard = Some((Instant::now(), indexed_tickers.clone()));
        }
    }

    indexed_tickers
}

/// Загрузка всех ликвидных акций с доски TQBR (с ненулевым дневным оборотом),
/// не входящих ни в один из отслеживаемых индексов
async fn fetch_other_stocks() -> Result<Vec<StockTile>> {
    let quotes_url = "https://iss.moex.com/iss/engines/stock/markets/shares/boards/TQBR/securities.json?iss.meta=off&iss.only=securities,marketdata&securities.columns=SECID,SHORTNAME,PREVPRICE&marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY";

    // Параллельно грузим доску TQBR и кэш тикеров из 11 индексов
    let (quotes_res, indexed_tickers) =
        tokio::join!(get_iss_json(quotes_url), get_all_indexed_tickers());
    let quotes_resp = quotes_res?;

    let mut sec_info: HashMap<String, (SharedString, f64)> = HashMap::new();
    if let Some(sec) = quotes_resp.securities {
        sec_info.reserve(sec.data.len());
        for row in sec.data {
            if let Some(secid) = row.first().and_then(|v| v.as_str()) {
                let name: SharedString = row
                    .get(1)
                    .and_then(|v| v.as_str())
                    .unwrap_or(secid)
                    .to_string()
                    .into();
                let prev = row.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);
                sec_info.insert(secid.to_string(), (name, prev));
            }
        }
    }

    let mut stocks = Vec::new();
    if let Some(md) = quotes_resp.marketdata {
        for row in md.data {
            let Some(secid) = row.first().and_then(|v| v.as_str()) else {
                continue;
            };
            if indexed_tickers.contains(secid) {
                continue;
            }
            let Some((name, prev_price)) = sec_info.get(secid) else {
                continue;
            };

            let volume_rub = row.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);
            if volume_rub <= 0.0 {
                continue;
            }

            let price = row.get(1).and_then(|v| v.as_f64()).unwrap_or(*prev_price);
            let change_pct = row.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);

            stocks.push(StockTile {
                ticker: secid.to_string().into(),
                name: name.clone(),
                price,
                change_pct,
                weight: 0.0,
                volume_rub,
            });
        }
    }

    stocks.sort_by(|a, b| {
        b.volume_rub
            .partial_cmp(&a.volume_rub)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(stocks)
}

/// Загрузка карточки произвольной бумаги с доски TQBR по тикеру
async fn fetch_single_stock(ticker: String) -> Result<Option<StockTile>> {
    let url = format!(
        "https://iss.moex.com/iss/engines/stock/markets/shares/boards/TQBR/securities/{ticker}.json?iss.meta=off&iss.only=securities,marketdata&securities.columns=SECID,SHORTNAME,PREVPRICE&marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY"
    );

    let resp = get_iss_json(&url).await?;
    let mut name: SharedString = ticker.clone().into();
    let mut prev_price = 0.0;
    let mut found_sec = false;

    if let Some(sec) = resp.securities {
        if let Some(row) = sec.data.first() {
            found_sec = true;
            if let Some(n) = row.get(1).and_then(|v| v.as_str()) {
                name = n.to_string().into();
            }
            if let Some(p) = row.get(2).and_then(|v| v.as_f64()) {
                prev_price = p;
            }
        }
    }

    if !found_sec {
        return Ok(None);
    }

    let mut price = prev_price;
    let mut change_pct = 0.0;
    let mut volume_rub = 0.0;

    if let Some(md) = resp.marketdata {
        if let Some(row) = md.data.first() {
            if let Some(last) = row.get(1).and_then(|v| v.as_f64()) {
                price = last;
            }
            change_pct = row.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);
            volume_rub = row.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);
        }
    }

    Ok(Some(StockTile {
        ticker: ticker.into(),
        name,
        price,
        change_pct,
        weight: 0.0,
        volume_rub,
    }))
}

fn month_short_ru(month: &str) -> &'static str {
    match month {
        "01" => "янв",
        "02" => "фев",
        "03" => "мар",
        "04" => "апр",
        "05" => "май",
        "06" => "июн",
        "07" => "июл",
        "08" => "авг",
        "09" => "сен",
        "10" => "окт",
        "11" => "ноя",
        "12" => "дек",
        _ => "",
    }
}

/// Загрузка свечей с пагинацией по `start` и точным календарным параметром `from`
async fn fetch_period_candles(ticker: String, period: ChartPeriod) -> Result<Vec<CandlePoint>> {
    let interval = period.iss_interval();
    let from_date = format_date_days_ago(period.lookback_days());

    let mut raw_rows: Vec<(String, f64)> = Vec::new();
    let mut start: usize = 0;

    for _page in 0..8 {
        let url = format!(
            "https://iss.moex.com/iss/engines/stock/markets/shares/boards/TQBR/securities/{ticker}/candles.json?iss.meta=off&iss.only=candles&candles.columns=begin,close&interval={interval}&from={from_date}&start={start}"
        );
        let resp = get_iss_json(&url).await?;
        let Some(candles) = resp.candles else {
            break;
        };
        let batch_len = candles.data.len();
        if batch_len == 0 {
            break;
        }
        raw_rows.reserve(batch_len);
        for row in candles.data {
            if let (Some(begin), Some(close)) = (
                row.first().and_then(|v| v.as_str()),
                row.get(1).and_then(|v| v.as_f64()),
            ) {
                raw_rows.push((begin.to_string(), close));
            }
        }
        start += batch_len;
        if batch_len < 500 {
            break;
        }
    }

    if period == ChartPeriod::Day {
        if let Some((last_begin, _)) = raw_rows.last() {
            let last_day = last_begin
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            if !last_day.is_empty() {
                raw_rows.retain(|(b, _)| b.starts_with(&last_day));
            }
        }
    }

    let mut points = Vec::with_capacity(raw_rows.len());
    for (begin, close) in raw_rows {
        let mut parts = begin.split_whitespace();
        let raw_date = parts.next().unwrap_or("");
        let raw_time = parts.next().unwrap_or("");

        let mut date_parts = raw_date.split('-');
        let year = date_parts.next().unwrap_or("");
        let month = date_parts.next().unwrap_or("");
        let day = date_parts.next().unwrap_or("");

        let full_date = if !year.is_empty() && !month.is_empty() && !day.is_empty() {
            format!("{day}.{month}.{year}")
        } else {
            raw_date.to_string()
        };

        let short_time = raw_time.get(0..5).unwrap_or("");
        let mon_ru = month_short_ru(month);

        let (x_label, period_group) = match period {
            ChartPeriod::Day => (short_time.to_string(), full_date.clone()),
            ChartPeriod::Week => {
                let lbl = if short_time.is_empty() {
                    format!("{day}.{month}")
                } else {
                    format!("{day}.{month} {short_time}")
                };
                let grp = format!("{mon_ru} {year}");
                (lbl, grp)
            }
            ChartPeriod::Month => {
                let lbl = format!("{} {mon_ru}", day.trim_start_matches('0'));
                let grp = format!("{mon_ru} {year}");
                (lbl, grp)
            }
            ChartPeriod::Year => {
                let lbl = format!("{} {mon_ru}", day.trim_start_matches('0'));
                (lbl, year.to_string())
            }
            ChartPeriod::FiveYears => {
                let short_y = year.get(2..4).unwrap_or(year);
                let lbl = format!("{mon_ru} '{short_y}");
                (lbl, year.to_string())
            }
        };

        points.push(CandlePoint {
            full_date: full_date.into(),
            period_group: period_group.into(),
            x_label: x_label.into(),
            close,
        });
    }

    Ok(points)
}

// --- 2. Точный Squarified Treemap (без клонирования строк при раскладке) ---

fn compute_treemap(stocks: &[StockTile], width: f32, height: f32) -> Vec<LayoutRect> {
    if stocks.is_empty() || width <= 1.0 || height <= 1.0 {
        return Vec::new();
    }

    let has_index_weights = stocks.iter().any(|s| s.weight > 0.0);
    let weights: Vec<f64> = if has_index_weights {
        stocks.iter().map(|s| s.weight).collect()
    } else {
        stocks.iter().map(|s| s.volume_rub).collect()
    };

    let total_weight: f64 = weights.iter().sum();
    if total_weight <= 0.0 {
        return Vec::new();
    }

    let total_area = (width * height) as f64;
    let areas: Vec<f64> = weights
        .iter()
        .map(|&w| (w / total_weight) * total_area)
        .collect();

    let mut result = Vec::with_capacity(stocks.len());
    squarify(&areas, 0.0, 0.0, width, height, &mut result);
    result
}

fn squarify(
    areas: &[f64],
    mut x: f32,
    mut y: f32,
    mut w: f32,
    mut h: f32,
    out: &mut Vec<LayoutRect>,
) {
    let mut idx = 0;
    while idx < areas.len() {
        let short_side = w.min(h) as f64;
        if short_side <= 0.0 {
            break;
        }

        let mut row_end = idx + 1;
        let mut row_sum = areas[idx];

        while row_end < areas.len() {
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
        let is_last_row = row_end == areas.len();
        let total_span = if horizontal { h } else { w };

        let row_thickness = if is_last_row {
            if horizontal { w } else { h }
        } else if total_span > 0.0 {
            ((row_sum / (total_span as f64)) as f32).min(if horizontal { w } else { h })
        } else {
            0.0
        };

        let mut offset = 0.0_f32;

        for i in idx..row_end {
            let is_last_in_row = i + 1 == row_end;
            let item_len = if is_last_in_row {
                (total_span - offset).max(0.0)
            } else if row_sum > 0.0 {
                (((areas[i] / row_sum) * (total_span as f64)) as f32)
                    .min((total_span - offset).max(0.0))
            } else {
                0.0
            };

            let (raw_x, raw_y, raw_w, raw_h) = if horizontal {
                (x, y + offset, row_thickness, item_len)
            } else {
                (x + offset, y, item_len, row_thickness)
            };

            let x1 = raw_x.round();
            let y1 = raw_y.round();
            let x2 = (raw_x + raw_w).round();
            let y2 = (raw_y + raw_h).round();

            out.push(LayoutRect {
                x: x1,
                y: y1,
                w: (x2 - x1).max(0.0),
                h: (y2 - y1).max(0.0),
                stock_idx: i,
            });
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

fn build_scaled_bottom_ticks(
    candles: &[CandlePoint],
    period: ChartPeriod,
) -> Vec<(f32, SharedString)> {
    let total = candles.len();
    if total == 0 {
        return Vec::new();
    }

    let mut raw_candidates: Vec<(usize, SharedString)> = Vec::new();
    let mut prev_key: Option<&str> = None;

    for (idx, point) in candles.iter().enumerate() {
        let key = match period {
            ChartPeriod::Day => point.full_date.as_ref(),
            _ => point.period_group.as_ref(),
        };
        if !key.is_empty() && prev_key != Some(key) {
            raw_candidates.push((idx, key.to_string().into()));
            prev_key = Some(key);
        }
    }

    let min_ratio_gap = 0.16_f32;
    let max_right_ratio = 0.88_f32;

    let mut result: Vec<(f32, SharedString)> = Vec::new();
    let mut last_ratio: Option<f32> = None;

    for (idx, label) in raw_candidates {
        let ratio = if total > 1 {
            (idx as f32) / ((total - 1) as f32)
        } else {
            0.0
        };

        if ratio > max_right_ratio {
            continue;
        }

        if let Some(prev_r) = last_ratio {
            if ratio - prev_r < min_ratio_gap {
                continue;
            }
        }

        result.push((ratio, label));
        last_ratio = Some(ratio);
    }

    result
}

// --- 3. Главное окно приложения ---

struct MoexMapApp {
    current_index: MarketIndex,
    stocks: Vec<StockTile>,
    cached_rects: Vec<LayoutRect>,
    status: SharedString,
    is_loading: bool,
    hovered_idx: Option<usize>,
    map_size: Size<Pixels>,
    // Поиск по тикеру
    search_input: Entity<InputState>,
    search_query: String,
    _search_sub: Subscription,
    // Встроенное модальное окно деталей акции
    selected_stock: Option<StockTile>,
    selected_period: ChartPeriod,
    candles: Vec<CandlePoint>,
    cached_bottom_ticks: Vec<(f32, SharedString)>,
    chart_status: SharedString,
    // Контроль отмены фоновых задач при закрытии окна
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
        self.selected_stock = Some(stock);
        self.load_selected_candles(cx);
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
                let is_same_context = view
                    .selected_stock
                    .as_ref()
                    .is_some_and(|s| s.ticker.as_ref() == ticker)
                    && view.selected_period == period;
                if !is_same_context {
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
        self.candles = Vec::new();
        self.cached_bottom_ticks = Vec::new();
        self.chart_status = "".into();
        cx.notify();
    }

    /// Встроенное модальное окно с информацией об акции, выбором периода и отмасштабированным графиком
    fn render_detail_overlay(&self, stock: &StockTile, cx: &mut Context<Self>) -> impl IntoElement {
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

        let x_ticks = match self.selected_period {
            ChartPeriod::Day => 6,
            ChartPeriod::Week => 5,
            ChartPeriod::Month => 6,
            ChartPeriod::Year => 6,
            ChartPeriod::FiveYears => 6,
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
                    .h(px(550.0))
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
                                        "Цена: {:.2} ₽ • Сегодня: {:+.2}% • {}: {:+.2}%",
                                        stock.price,
                                        stock.change_pct,
                                        self.selected_period.label(),
                                        display_change_pct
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
                                        .text_color(cx.theme().muted_foreground)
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
                                        .border_color(cx.theme().border)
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
                                                            .bg(cx.theme().muted_foreground),
                                                    )
                                                    .child(
                                                        div()
                                                            .pl_1()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(cx.theme().muted_foreground)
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
        let hovered_stock = self.hovered_idx.and_then(|idx| self.stocks.get(idx));
        let view_entity = cx.entity().clone();

        div()
            .v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(TitleBar::new().child(Label::new(format!("{}", self.current_index.title()))))
            // Верхняя панель: статус, информация при наведении, поиск по тикеру, кнопка обновления
            .child(
                div()
                    .h_flex()
                    .h(px(44.0))
                    .px_3()
                    .gap_3()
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
                                Button::new("refresh-btn")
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
            )
            // Панель переключения широких и отраслевых индексов
            .child(
                div()
                    .h_flex()
                    .px_3()
                    .py_1p5()
                    .gap_1p5()
                    .flex_wrap()
                    .items_center()
                    .bg(cx.theme().secondary)
                    .border_b_1()
                    .border_color(cx.theme().border)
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
            // Основная рабочая область (карта рынка + модальный оверлей сверху)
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
                            .bg(rgb(0x181a20))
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
                                                    .text_color(rgb(0xe0e4ec))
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
