use chrono::NaiveDate;
use plotters::prelude::*;
use std::error::Error;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // 1. Загружаем данные по драгметаллам с сайта ЦБ РФ за 10 лет
    let host = ["www", "cbr", "ru"].join(".");
    let url =
        format!("https://{host}/scripts/xml_metall.asp?date_req1=28/12/2016&date_req2=28/12/2026");

    println!("Загрузка данных ЦБ РФ...");
    let xml_text = reqwest::get(&url).await?.text().await?;
    let doc = roxmltree::Document::parse(&xml_text)?;

    let mut data: Vec<(NaiveDate, f64)> = Vec::new();

    for node in doc.descendants().filter(|n| n.has_tag_name("Record")) {
        // Code == "1" соответствует золоту
        if node.attribute("Code") == Some("1") {
            let date_str = node.attribute("Date").unwrap_or_default();
            if let Ok(date) = NaiveDate::parse_from_str(date_str, "%d.%m.%Y") {
                if let Some(buy_node) = node.children().find(|n| n.has_tag_name("Buy")) {
                    if let Some(price_str) = buy_node.text() {
                        if let Ok(price) = price_str.replace(',', ".").parse::<f64>() {
                            data.push((date, price));
                        }
                    }
                }
            }
        }
    }

    if data.is_empty() {
        return Err("Не удалось получить данные по золоту".into());
    }

    // Сортируем по дате на случай, если порядок в XML нарушен
    data.sort_by_key(|k| k.0);

    // 2. Определяем границы осей X (даты) и Y (цена в рублях)
    let min_date = data.first().unwrap().0;
    let max_date = data.last().unwrap().0;

    let min_price = data.iter().map(|d| d.1).fold(f64::INFINITY, f64::min) * 0.95;
    let max_price = data.iter().map(|d| d.1).fold(f64::NEG_INFINITY, f64::max) * 1.05;

    // 3. Настраиваем холст 1280x720 и сохраняем в PNG
    let output_file = "gold_10y.png";
    let root = BitMapBackend::new(output_file, (1280, 720)).into_drawing_area();
    root.fill(&WHITE)?;

    let mut chart = ChartBuilder::on(&root)
        .caption(
            "Учетная цена золота ЦБ РФ (₽ за 1 грамм, 2016–2026)",
            ("sans-serif", 28).into_font(),
        )
        .margin(20)
        .x_label_area_size(45)
        .y_label_area_size(70)
        .build_cartesian_2d(min_date..max_date, min_price..max_price)?;

    chart
        .configure_mesh()
        .x_labels(10)
        .x_label_formatter(&|d| d.format("%Y").to_string())
        .y_label_formatter(&|p| format!("{:.0} ₽", p))
        .light_line_style(WHITE.mix(0.8))
        .draw()?;

    // Рисуем линию цены золотисто-янтарным цветом
    let gold_color = RGBColor(218, 165, 32);
    chart.draw_series(LineSeries::new(
        data.into_iter(),
        gold_color.stroke_width(2),
    ))?;

    root.present()?;
    println!("График успешно сохранен в файл: {}", output_file);

    Ok(())
}
