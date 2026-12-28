use serde_json::Value;
use std::error::Error;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // Собираем домен через join, чтобы избежать искажения строки при копировании
    let host = ["iss", "moex", "com"].join(".");
    let engine = "stock";
    let market = "shares";
    let board = "TQBR";
    let ticker = "SBER";

    // Запрашиваем оба блока: securities (для PREVPRICE) и marketdata (для LAST)
    let url = format!(
        "https://{host}/iss/engines/{engine}/markets/{market}/boards/{board}/securities/{ticker}.json\
         ?iss.meta=off\
         &iss.only=securities,marketdata\
         &securities.columns=SECID,PREVPRICE\
         &marketdata.columns=LAST,UPDATETIME"
    );

    let response: Value = reqwest::get(&url).await?.json().await?;

    // Данные из блока securities (цена закрытия предыдущего торгового дня)
    let sec_row = &response["securities"]["data"][0];
    let secid = sec_row[0].as_str().unwrap_or(ticker);
    let prev_price = sec_row[1].as_f64();

    // Данные из блока marketdata (текущие торги)
    let md_row = &response["marketdata"]["data"][0];
    let last_price = md_row[0].as_f64();
    let update_time = md_row[1].as_str().unwrap_or("н/д");

    println!("Тикер: {}", secid);

    match last_price {
        Some(price) => {
            println!("Текущая цена (LAST): {:.2} ₽", price);
            println!("Время обновления (МСК): {}", update_time);
        }
        None => match prev_price {
            Some(close_price) => {
                println!(
                    "Торги закрыты. Цена закрытия (PREVPRICE): {:.2} ₽",
                    close_price
                );
            }
            None => {
                println!("Данные о ценах временно недоступны.");
            }
        },
    }

    Ok(())
}
