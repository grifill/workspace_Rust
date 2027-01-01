use gpui_kit::{Rgba, SharedString, rgb};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub bg_primary: Rgba,
    pub bg_secondary: Rgba,
    pub border: Rgba,
    pub text_primary: Rgba,
    pub text_muted: Rgba,
    pub map_bg: Rgba,
    pub tile_neutral: (f32, f32, f32),
    pub hover_border: Rgba,
}

pub fn light_palette() -> ThemePalette {
    ThemePalette {
        bg_primary: rgb(0xf4f4f5),
        bg_secondary: rgb(0xffffff),
        border: rgb(0xe4e4e7),
        text_primary: rgb(0x09090b),
        text_muted: rgb(0x71717a),
        map_bg: rgb(0xe4e4e7),
        tile_neutral: (
            0x64 as f32 / 255.0,
            0x74 as f32 / 255.0,
            0x8b as f32 / 255.0,
        ),
        hover_border: rgb(0x09090b),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketIndex {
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
    pub const ALL: [Self; 12] = [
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

    pub const INDEXED: [Self; 11] = [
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

    pub fn code(self) -> &'static str {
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

    pub fn short_label(self) -> &'static str {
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

    pub fn title(self) -> &'static str {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartPeriod {
    Day,
    Week,
    Month,
    Year,
    FiveYears,
}

impl ChartPeriod {
    pub const ALL: [Self; 5] = [
        Self::Day,
        Self::Week,
        Self::Month,
        Self::Year,
        Self::FiveYears,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "За день",
            Self::Week => "За неделю",
            Self::Month => "За месяц",
            Self::Year => "За год",
            Self::FiveYears => "За 5 лет",
        }
    }

    pub fn iss_interval(self) -> u32 {
        match self {
            Self::Day => 10,
            Self::Week | Self::Month => 60,
            Self::Year => 24,
            Self::FiveYears => 7,
        }
    }

    pub fn lookback_days(self) -> u64 {
        match self {
            Self::Day => 5,
            Self::Week => 8,
            Self::Month => 31,
            Self::Year => 366,
            Self::FiveYears => 1827,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StockTile {
    pub ticker: SharedString,
    pub name: SharedString,
    pub price: f64,
    pub change_pct: f64,
    pub weight: f64,
    pub volume_rub: f64,
}

#[derive(Clone, Debug, Default)]
pub struct StockMetrics {
    pub lot_size: i64,
    pub day_low: f64,
    pub day_high: f64,
    pub market_cap_rub: f64,
}

impl StockMetrics {
    pub fn format_line(&self) -> String {
        let range = if self.day_low > 0.0 && self.day_high > 0.0 {
            format!("{:.2} — {:.2} ₽", self.day_low, self.day_high)
        } else {
            "—".to_string()
        };
        let lot = if self.lot_size > 0 {
            format!("{} шт.", self.lot_size)
        } else {
            "—".to_string()
        };
        let cap = if self.market_cap_rub >= 1e12 {
            format!("{:.2} трлн ₽", self.market_cap_rub / 1e12)
        } else if self.market_cap_rub >= 1e9 {
            format!("{:.2} млрд ₽", self.market_cap_rub / 1e9)
        } else if self.market_cap_rub > 0.0 {
            format!("{:.2} млн ₽", self.market_cap_rub / 1e6)
        } else {
            "—".to_string()
        };
        format!("Диапазон дня: {range} • Лот: {lot} • Капитализация: {cap}")
    }
}

#[derive(Clone, Debug)]
pub struct CandlePoint {
    pub full_date: SharedString,
    pub period_group: SharedString,
    pub x_label: SharedString,
    pub close: f64,
}

#[derive(Clone, Debug)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub stock_idx: usize,
}

pub fn format_date_days_ago(days_ago: u64) -> String {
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

pub fn color_for_change(pct: f64) -> Rgba {
    let clamped = pct.clamp(-3.0, 3.0) as f32;
    let n = light_palette().tile_neutral;
    let (r, g, b) = if clamped > 0.0 {
        let t = clamped / 3.0;
        let trg = (
            0x2e as f32 / 255.0,
            0xcc as f32 / 255.0,
            0x59 as f32 / 255.0,
        );
        (
            n.0 + (trg.0 - n.0) * t,
            n.1 + (trg.1 - n.1) * t,
            n.2 + (trg.2 - n.2) * t,
        )
    } else if clamped < 0.0 {
        let t = -clamped / 3.0;
        let trg = (
            0xf6 as f32 / 255.0,
            0x35 as f32 / 255.0,
            0x38 as f32 / 255.0,
        );
        (
            n.0 + (trg.0 - n.0) * t,
            n.1 + (trg.1 - n.1) * t,
            n.2 + (trg.2 - n.2) * t,
        )
    } else {
        n
    };
    Rgba { r, g, b, a: 1.0 }
}

pub fn compute_treemap(stocks: &[StockTile], width: f32, height: f32) -> Vec<LayoutRect> {
    if stocks.is_empty() || width <= 1.0 || height <= 1.0 {
        return Vec::new();
    }
    let has_w = stocks.iter().any(|s| s.weight > 0.0);
    let weights: Vec<f64> = if has_w {
        stocks.iter().map(|s| s.weight).collect()
    } else {
        stocks.iter().map(|s| s.volume_rub).collect()
    };
    let total_w: f64 = weights.iter().sum();
    if total_w <= 0.0 {
        return Vec::new();
    }
    let total_area = (width * height) as f64;
    let areas: Vec<f64> = weights
        .iter()
        .map(|&w| (w / total_w) * total_area)
        .collect();
    let mut out = Vec::with_capacity(stocks.len());
    squarify(&areas, 0.0, 0.0, width, height, &mut out);
    out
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
        let side = w.min(h) as f64;
        if side <= 0.0 {
            break;
        }
        let mut end = idx + 1;
        let mut sum = areas[idx];
        while end < areas.len() {
            let next = sum + areas[end];
            if worst_ratio(&areas[idx..end], sum, side)
                >= worst_ratio(&areas[idx..=end], next, side)
            {
                sum = next;
                end += 1;
            } else {
                break;
            }
        }
        let horiz = w >= h;
        let span = if horiz { h } else { w };
        let thick = if end == areas.len() {
            if horiz { w } else { h }
        } else {
            ((sum / span as f64) as f32).min(if horiz { w } else { h })
        };
        let mut off = 0.0_f32;
        for i in idx..end {
            let len = if i + 1 == end {
                (span - off).max(0.0)
            } else {
                (((areas[i] / sum) * span as f64) as f32).min((span - off).max(0.0))
            };
            let (rx, ry, rw, rh) = if horiz {
                (x, y + off, thick, len)
            } else {
                (x + off, y, len, thick)
            };
            let (x1, y1, x2, y2) = (rx.round(), ry.round(), (rx + rw).round(), (ry + rh).round());
            out.push(LayoutRect {
                x: x1,
                y: y1,
                w: (x2 - x1).max(0.0),
                h: (y2 - y1).max(0.0),
                stock_idx: i,
            });
            off += len;
        }
        if horiz {
            x += thick;
            w = (w - thick).max(0.0);
        } else {
            y += thick;
            h = (h - thick).max(0.0);
        }
        idx = end;
    }
}

fn worst_ratio(row: &[f64], sum: f64, side: f64) -> f64 {
    if row.is_empty() || sum <= 0.0 || side <= 0.0 {
        return f64::MAX;
    }
    let (s2, sum2) = (side * side, sum * sum);
    row.iter().filter(|&&a| a > 0.0).fold(0.0_f64, |acc, &a| {
        acc.max((s2 * a / sum2).max(sum2 / (s2 * a)))
    })
}

pub fn build_scaled_bottom_ticks(
    candles: &[CandlePoint],
    period: ChartPeriod,
) -> Vec<(f32, SharedString)> {
    let total = candles.len();
    if total == 0 {
        return Vec::new();
    }
    let mut raw = Vec::new();
    let mut prev: Option<&str> = None;
    for (i, pt) in candles.iter().enumerate() {
        let key = match period {
            ChartPeriod::Day => pt.full_date.as_ref(),
            _ => pt.period_group.as_ref(),
        };
        if !key.is_empty() && prev != Some(key) {
            raw.push((i, SharedString::from(key.to_string())));
            prev = Some(key);
        }
    }
    let mut res = Vec::new();
    let mut last_r: Option<f32> = None;
    for (i, lbl) in raw {
        let r = if total > 1 {
            i as f32 / (total - 1) as f32
        } else {
            0.0
        };
        if r > 0.88 || last_r.is_some_and(|p| r - p < 0.16) {
            continue;
        }
        res.push((r, lbl));
        last_r = Some(r);
    }
    res
}
