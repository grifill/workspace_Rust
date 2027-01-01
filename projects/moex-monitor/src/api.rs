use crate::models::{
    CandlePoint, ChartPeriod, MarketIndex, StockMetrics, StockTile, format_date_days_ago,
};
use anyhow::{Context as _, Result};
use gpui_kit::SharedString;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

pub fn tokio_rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Runtime::new().expect("Не удалось создать Tokio Runtime"))
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) Chrome/131.0.0.0 Safari/537.36")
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

fn moex_url(path: &str, query: &str) -> String {
    let host = ["iss", "moex", "com"].join(".");
    format!("https://{host}/iss/{path}?{query}")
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
        .send()
        .await
        .with_context(|| format!("Запрос к {url}"))?;
    let status = resp.status();
    let bytes = resp.bytes().await?;
    if !status.is_success() {
        anyhow::bail!("HTTP {status}");
    }
    let trimmed = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|p| &bytes[p..])
        .unwrap_or(&bytes);
    serde_json::from_slice::<IssResponse>(trimmed).context("Некорректный JSON от MOEX ISS")
}

pub async fn fetch_index_stocks(index: MarketIndex) -> Result<Vec<StockTile>> {
    if index == MarketIndex::Other {
        return fetch_other_stocks().await;
    }
    let index_url = moex_url(
        &format!(
            "statistics/engines/stock/markets/index/analytics/{}.json",
            index.code()
        ),
        "iss.meta=off&iss.only=analytics&analytics.columns=ticker,shortnames,weight&limit=100",
    );
    let quotes_url = moex_url(
        "engines/stock/markets/shares/boards/TQBR/securities.json",
        "iss.meta=off&iss.only=securities,marketdata&securities.columns=SECID,PREVPRICE&marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY",
    );
    let (ir, qr) = tokio::join!(get_iss_json(&index_url), get_iss_json(&quotes_url));
    let (index_resp, quotes_resp) = (ir?, qr?);

    let mut weights: HashMap<String, (SharedString, f64)> = HashMap::new();
    if let Some(a) = index_resp.analytics {
        for r in a.data {
            if let (Some(t), Some(w)) = (
                r.first().and_then(|v| v.as_str()),
                r.get(2).and_then(|v| v.as_f64()),
            ) {
                let name = r
                    .get(1)
                    .and_then(|v| v.as_str())
                    .unwrap_or(t)
                    .to_string()
                    .into();
                weights.insert(t.to_string(), (name, w));
            }
        }
    }
    let mut prev: HashMap<String, f64> = HashMap::new();
    if let Some(s) = quotes_resp.securities {
        for r in s.data {
            if let (Some(id), Some(p)) = (
                r.first().and_then(|v| v.as_str()),
                r.get(1).and_then(|v| v.as_f64()),
            ) {
                prev.insert(id.to_string(), p);
            }
        }
    }
    let mut stocks = Vec::with_capacity(weights.len());
    if let Some(md) = quotes_resp.marketdata {
        for r in md.data {
            let Some(id) = r.first().and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some((name, weight)) = weights.get(id) {
                let price = r
                    .get(1)
                    .and_then(|v| v.as_f64())
                    .or_else(|| prev.get(id).copied())
                    .unwrap_or(0.0);
                stocks.push(StockTile {
                    ticker: id.to_string().into(),
                    name: name.clone(),
                    price,
                    change_pct: r.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0),
                    weight: *weight,
                    volume_rub: r.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0),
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
    if let Ok(g) = indexed_tickers_cache().read() {
        if let Some((ts, set)) = g.as_ref() {
            if ts.elapsed() < Duration::from_secs(600) {
                return set.clone();
            }
        }
    }
    let mut js = tokio::task::JoinSet::new();
    for idx in MarketIndex::INDEXED {
        let code = idx.code();
        js.spawn(async move {
            let url = moex_url(
                &format!("statistics/engines/stock/markets/index/analytics/{code}.json"),
                "iss.meta=off&iss.only=analytics&analytics.columns=ticker&limit=100",
            );
            get_iss_json(&url).await
        });
    }
    let mut set = HashSet::with_capacity(120);
    while let Some(res) = js.join_next().await {
        if let Ok(Ok(p)) = res {
            if let Some(a) = p.analytics {
                for r in a.data {
                    if let Some(t) = r.first().and_then(|v| v.as_str()) {
                        set.insert(t.to_string());
                    }
                }
            }
        }
    }
    if !set.is_empty() {
        if let Ok(mut g) = indexed_tickers_cache().write() {
            *g = Some((Instant::now(), set.clone()));
        }
    }
    set
}

async fn fetch_other_stocks() -> Result<Vec<StockTile>> {
    let quotes_url = moex_url(
        "engines/stock/markets/shares/boards/TQBR/securities.json",
        "iss.meta=off&iss.only=securities,marketdata&securities.columns=SECID,SHORTNAME,PREVPRICE&marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY",
    );
    let (qr, indexed) = tokio::join!(get_iss_json(&quotes_url), get_all_indexed_tickers());
    let quotes_resp = qr?;
    let mut info: HashMap<String, (SharedString, f64)> = HashMap::new();
    if let Some(s) = quotes_resp.securities {
        for r in s.data {
            if let Some(id) = r.first().and_then(|v| v.as_str()) {
                info.insert(
                    id.to_string(),
                    (
                        r.get(1)
                            .and_then(|v| v.as_str())
                            .unwrap_or(id)
                            .to_string()
                            .into(),
                        r.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0),
                    ),
                );
            }
        }
    }
    let mut stocks = Vec::new();
    if let Some(md) = quotes_resp.marketdata {
        for r in md.data {
            let Some(id) = r.first().and_then(|v| v.as_str()) else {
                continue;
            };
            if indexed.contains(id) {
                continue;
            }
            let Some((name, prev)) = info.get(id) else {
                continue;
            };
            let vol = r.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);
            if vol <= 0.0 {
                continue;
            }
            stocks.push(StockTile {
                ticker: id.to_string().into(),
                name: name.clone(),
                price: r.get(1).and_then(|v| v.as_f64()).unwrap_or(*prev),
                change_pct: r.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0),
                weight: 0.0,
                volume_rub: vol,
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

pub async fn fetch_single_stock(ticker: String) -> Result<Option<StockTile>> {
    let url = moex_url(
        &format!("engines/stock/markets/shares/boards/TQBR/securities/{ticker}.json"),
        "iss.meta=off&iss.only=securities,marketdata&securities.columns=SECID,SHORTNAME,PREVPRICE&marketdata.columns=SECID,LAST,LASTTOPREVPRICE,VALTODAY",
    );
    let resp = get_iss_json(&url).await?;
    let mut name: SharedString = ticker.clone().into();
    let mut price = 0.0;
    let mut found = false;
    if let Some(s) = resp.securities {
        if let Some(r) = s.data.first() {
            found = true;
            if let Some(n) = r.get(1).and_then(|v| v.as_str()) {
                name = n.to_string().into();
            }
            if let Some(p) = r.get(2).and_then(|v| v.as_f64()) {
                price = p;
            }
        }
    }
    if !found {
        return Ok(None);
    }
    let (mut chg, mut vol) = (0.0, 0.0);
    if let Some(md) = resp.marketdata {
        if let Some(r) = md.data.first() {
            if let Some(l) = r.get(1).and_then(|v| v.as_f64()) {
                price = l;
            }
            chg = r.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);
            vol = r.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);
        }
    }
    Ok(Some(StockTile {
        ticker: ticker.into(),
        name,
        price,
        change_pct: chg,
        weight: 0.0,
        volume_rub: vol,
    }))
}

pub async fn fetch_stock_metrics(ticker: String, fallback_price: f64) -> Result<StockMetrics> {
    let url = moex_url(
        &format!("engines/stock/markets/shares/boards/TQBR/securities/{ticker}.json"),
        "iss.meta=off&iss.only=securities,marketdata&securities.columns=LOTSIZE,ISSUESIZE&marketdata.columns=LOW,HIGH,LAST,ISSUECAPITALIZATION",
    );
    let resp = get_iss_json(&url).await?;
    let mut m = StockMetrics::default();
    let (mut issue_size, mut last_price) = (0.0, fallback_price);
    if let Some(s) = resp.securities {
        if let Some(r) = s.data.first() {
            m.lot_size = r.first().and_then(|v| v.as_i64()).unwrap_or(0);
            issue_size = r.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0);
        }
    }
    if let Some(md) = resp.marketdata {
        if let Some(r) = md.data.first() {
            m.day_low = r.first().and_then(|v| v.as_f64()).unwrap_or(0.0);
            m.day_high = r.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0);
            if let Some(l) = r.get(2).and_then(|v| v.as_f64()) {
                last_price = l;
            }
            m.market_cap_rub = r.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);
        }
    }
    if m.market_cap_rub <= 0.0 && issue_size > 0.0 && last_price > 0.0 {
        m.market_cap_rub = issue_size * last_price;
    }
    Ok(m)
}
fn month_short_ru(m: &str) -> &'static str {
    match m {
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
pub async fn fetch_period_candles(ticker: String, period: ChartPeriod) -> Result<Vec<CandlePoint>> {
    let interval = period.iss_interval();
    let from = format_date_days_ago(period.lookback_days());
    let mut rows = Vec::new();
    let mut start = 0usize;
    for _ in 0..8 {
        let url = moex_url(
            &format!("engines/stock/markets/shares/boards/TQBR/securities/{ticker}/candles.json"),
            &format!(
                "iss.meta=off&iss.only=candles&candles.columns=begin,close&interval={interval}&from={from}&start={start}"
            ),
        );
        let resp = get_iss_json(&url).await?;
        let Some(c) = resp.candles else { break };
        let len = c.data.len();
        if len == 0 {
            break;
        }
        for r in c.data {
            if let (Some(b), Some(cl)) = (
                r.first().and_then(|v| v.as_str()),
                r.get(1).and_then(|v| v.as_f64()),
            ) {
                rows.push((b.to_string(), cl));
            }
        }
        start += len;
        if len < 500 {
            break;
        }
    }
    if period == ChartPeriod::Day {
        if let Some((last_b, _)) = rows.last() {
            let day = last_b.split_whitespace().next().unwrap_or("").to_string();
            if !day.is_empty() {
                rows.retain(|(b, _)| b.starts_with(&day));
            }
        }
    }
    let mut pts = Vec::with_capacity(rows.len());
    for (b, close) in rows {
        let mut p = b.split_whitespace();
        let (rd, rt) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        let mut dp = rd.split('-');
        let (y, m, d) = (
            dp.next().unwrap_or(""),
            dp.next().unwrap_or(""),
            dp.next().unwrap_or(""),
        );
        let full = if !y.is_empty() && !m.is_empty() && !d.is_empty() {
            format!("{d}.{m}.{y}")
        } else {
            rd.to_string()
        };
        let st = rt.get(0..5).unwrap_or("");
        let mon = month_short_ru(m);
        let (xl, grp) = match period {
            ChartPeriod::Day => (st.to_string(), full.clone()),
            ChartPeriod::Week => (
                if st.is_empty() {
                    format!("{d}.{m}")
                } else {
                    format!("{d}.{m} {st}")
                },
                format!("{mon} {y}"),
            ),
            ChartPeriod::Month => (
                format!("{} {mon}", d.trim_start_matches('0')),
                format!("{mon} {y}"),
            ),
            ChartPeriod::Year => (
                format!("{} {mon}", d.trim_start_matches('0')),
                y.to_string(),
            ),
            ChartPeriod::FiveYears => (
                format!("{mon} '{} ", y.get(2..4).unwrap_or(y))
                    .trim()
                    .to_string(),
                y.to_string(),
            ),
        };
        pts.push(CandlePoint {
            full_date: full.into(),
            period_group: grp.into(),
            x_label: xl.into(),
            close,
        });
    }
    Ok(pts)
}
