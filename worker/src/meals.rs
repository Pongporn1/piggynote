//! Retrieves public prices without sending the account or question to the retailer.
use futures_util::{future::{select, Either}, StreamExt};
use piggy_core::meals::{self, Plan, Product, Source};
use std::{cell::RefCell, collections::HashMap};
use worker::*;

const STORE: &str = "https://www.allonline.7eleven.co.th";
const PAGES: [&str; 2] = [
    "/supermarket/fresh-and-frozen-food/chilled-food/?sortBy=price",
    "/supermarket/seasoning-and-dry-food/ready-to-eat/?sortBy=price",
];
const SEARCH: [&str; 5] = ["แซนด์วิช", "ข้าวสวย", "ไข่ต้ม", "ปลากระป๋อง", "มาม่าคัพ"];
#[derive(Clone, serde::Deserialize)]
struct PriceList {
    checked_at: chrono::DateTime<chrono::FixedOffset>,
    products: Vec<Product>,
}

#[derive(Clone)]
struct Catalog {
    last_attempt: f64,
    prices: PriceList,
    current: bool,
}

thread_local! { static CATALOG: RefCell<Option<Catalog>> = const { RefCell::new(None) }; }

fn reference_prices() -> PriceList {
    // Public ALL Online listing pages inspected at the recorded time. Keep the date visible in replies.
    serde_json::from_str(include_str!("meals_snapshot.json")).expect("valid reference prices")
}

async fn page(url: Url) -> Vec<Product> {
    let read = Box::pin(async move {
        let mut resp = Fetch::Url(url).send().await.ok()?;
        if resp.status_code() != 200 { return None; }
        let mut bytes = vec![];
        let mut stream = resp.stream().ok()?;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.ok()?;
            if bytes.len() + chunk.len() > 1_000_000 { return None; }
            bytes.extend_from_slice(&chunk);
        }
        Some(meals::products(std::str::from_utf8(&bytes).ok()?))
    });
    let timer = Box::pin(Delay::from(std::time::Duration::from_secs(6)));
    match select(read, timer).await {
        Either::Left((Some(p), _)) => p,
        _ => vec![],
    }
}

async fn catalog() -> Catalog {
    let now = Date::now().as_millis() as f64;
    let cached = CATALOG.with(|c| c.borrow().clone());
    if let Some(c) = &cached {
        let ttl = if c.current { 900_000.0 } else { 300_000.0 };
        if now - c.last_attempt < ttl { return c.clone(); }
    }
    let queries = SEARCH.into_iter().filter_map(|term| {
        let mut url = Url::parse(&format!("{STORE}/search/")).ok()?;
        url.query_pairs_mut().append_pair("q", term).append_pair("sortBy", "price");
        Some(url)
    });
    let pages = PAGES.into_iter().filter_map(|p| Url::parse(&format!("{STORE}{p}")).ok());
    let urls: Vec<Url> = pages.chain(queries).collect();
    let mut products = Vec::<Product>::new();
    for chunk in urls.chunks(4) {
        let results = futures_util::future::join_all(chunk.iter().cloned().map(page)).await;
        for p in results.into_iter().flatten() {
            if !products.iter().any(|old| old.url == p.url) { products.push(p); }
        }
    }
    let current = products.iter().any(meals::food_option);
    let prices = if current {
        let bangkok = chrono::FixedOffset::east_opt(7 * 3600).expect("Bangkok UTC offset");
        let checked_at = chrono::DateTime::from_timestamp_millis(now as i64).expect("current date").with_timezone(&bangkok);
        PriceList { checked_at, products }
    } else {
        cached.map(|c| c.prices).unwrap_or_else(reference_prices)
    };
    let catalog = Catalog { last_attempt: now, prices, current };
    CATALOG.with(|c| *c.borrow_mut() = Some(catalog.clone()));
    catalog
}

fn response(text: String, sources: Vec<Source>, who: &str) -> Result<Response> {
    crate::supa::json_response(200, serde_json::to_string(&serde_json::json!({
        "reply": text, "mood": "thinking", "actions": [], "model": "food", "sources": sources,
        "turns": [{"who": who, "mood": "thinking", "text": text}]
    }))?)
}

fn describe_plan(plan: &Plan, budget: Option<u32>, th: bool, lines: &mut Vec<String>, sources: &mut Vec<Source>) {
    lines.push(if th { "**ชุดที่จ่ายน้อยที่สุดจากราคาที่พบ**" } else { "**Lowest checkout total I found**" }.into());
    let mut seen = HashMap::new();
    for (label, items) in (if th { ["เช้า", "กลางวัน", "เย็น"] } else { ["Breakfast", "Lunch", "Dinner"] }).into_iter().zip(&plan.meals) {
        let mut checkout = 0;
        let names = items.iter().map(|p| {
            let item = plan.basket.iter().find(|item| item.product.url == p.url).expect("meal item in basket");
            let used = seen.entry(p.url.as_str()).or_insert(0u32);
            if *used % item.per_pack == 0 { checkout += p.cents; }
            *used += 1;
            if item.per_pack > 1 {
                let name = p.name.split_once("(แพ็ก").map_or(p.name.as_str(), |(name, _)| name.trim());
                if th { format!("{name} · 1 ถ้วยจากแพ็ก") } else { format!("{name} · 1 cup from pack") }
            } else { p.name.clone() }
        }).collect::<Vec<_>>().join(" + ");
        let charge = if th { "จ่ายเพิ่ม" } else { "additional checkout cost" };
        lines.push(format!("**{label}** {names} · {charge} {}", meals::money(checkout)));
    }
    lines.push(if th { "**หยิบอะไรบ้าง**" } else { "**Shopping list**" }.into());
    for item in &plan.basket {
        let p = &item.product;
        lines.push(format!("• {} × {} · {}", p.name, item.packs, meals::money(item.packs * p.cents)));
        sources.push(Source { name: p.name.clone(), url: p.url.clone() });
    }
    lines.push(if th { format!("จ่ายค่าอาหาร **{}** + กันงบน้ำ **{}** = **{}**", meals::money(plan.food), meals::money(plan.reserve), meals::money(plan.total)) }
        else { format!("Food **{}** + water allowance **{}** = **{}**.", meals::money(plan.food), meals::money(plan.reserve), meals::money(plan.total)) });
    if let Some(b) = budget {
        lines.push(if th { format!("เหลือจากงบ **{}**", meals::money(b - plan.total)) } else { format!("**{}** left in the budget.", meals::money(b - plan.total)) });
    }
    if plan.basket.iter().any(|item| item.product.name.contains("คัพ")) {
        lines.push(if th { "ถ้าเลือกมาม่าคัพ เตรียมน้ำร้อนสำหรับแต่ละมื้อด้วยนะ" } else { "Cup noodles need hot water at each meal." }.into());
    }
}

pub async fn answer(question: &str, th: bool, who: &str) -> Result<Response> {
    if !meals::one_day(question) || !meals::one_person(question) {
        return response(if th { "จัดให้ครั้งละ 1 คน 1 วันนะ ลองบอกงบของคนเดียว เช่น ‘จัดอาหาร 1 วัน งบ 100 บาท’" }
            else { "I can plan for one person for one day. Try giving me a budget for one person." }.into(), vec![], who);
    }
    let budget = meals::budget(question);
    if budget.is_none() && !meals::minimum_only(question) {
        return response(if th { "มีงบอาหารสำหรับ 1 คน 1 วันเท่าไหร่คะ? เช่น ‘จัดอาหาร 1 วัน งบ 100 บาท’" }
            else { "What is your food budget for one person for one day? Try ‘plan meals for one day on 100 baht’." }.into(), vec![], who);
    }
    if meals::restrictions(question) {
        return response(if th { "ข้อมูลร้านยังยืนยันสารก่อภูมิแพ้หรือข้อจำกัดอาหารไม่ได้ค่ะ ถ้ารู้ว่ากินอะไรได้ ส่งราคาและชื่อของที่เลือกมาให้ช่วยรวมงบได้นะ" }
            else { "This catalog does not verify allergens or dietary suitability. Share the names and prices of foods you know are suitable and I can help total them." }.into(), vec![], who);
    }

    let catalog = catalog().await;
    let products = &catalog.prices.products;
    let mut sources = vec![];
    let mut lines = vec![match (th, budget) {
        (true, Some(b)) => format!("มาจัด 3 มื้อสำหรับ 1 คน งบ **{}** กันนะ", meals::money(b)),
        (false, Some(b)) => format!("Let's plan three meals for one on **{}**.", meals::money(b)),
        (true, None) => "มาหาชุดประหยัดสำหรับ 1 คน 3 มื้อกันนะ".into(),
        (false, None) => "Let's find the cheapest set I can verify for three meals for one.".into(),
    }];
    let time = catalog.prices.checked_at.format("%Y-%m-%d %H:%M");
    if !catalog.current {
        lines.push(if th { format!("**ใช้ราคาอ้างอิง** · รอบนี้ดึงราคาสดไม่ได้ นี่คือราคาที่เคยพบจาก ALL Online เมื่อ {time} เวลาไทย เช็กราคาก่อนจ่ายนะ") }
            else { format!("**Reference prices** · Live lookup was unavailable. These are ALL Online prices observed at {time} Thailand time. Check the price before paying.") });
    }
    let best = meals::plan(products, u32::MAX);
    if let Some(plan) = best.as_ref().filter(|p| budget.is_none_or(|b| p.total <= b)) {
        describe_plan(plan, budget, th, &mut lines, &mut sources);
    } else {
        lines.push(match (th, products.is_empty()) {
            (true, true) => "รอบนี้ดึงราคาจากร้านไม่สำเร็จ เลยยังยืนยันราคาสินค้าไม่ได้ค่ะ",
            (false, true) => "I couldn't retrieve the retailer's product prices this time.",
            (true, false) => "จากราคาที่พบรอบนี้ ยังไม่มีชุดที่จัดได้ครบสามมื้อในงบค่ะ",
            (false, false) => "I couldn't find a full three-meal set within this budget.",
        }.into());
        if let (Some(p), Some(b)) = (&best, budget) {
            lines.push(if th { format!("ชุดต่ำสุดที่เจอรวมงบน้ำอยู่ที่ **{}** เกินงบ **{}**", meals::money(p.total), meals::money(p.total - b)) }
                else { format!("The cheapest set I found with the water allowance is **{}**, or **{}** over budget.", meals::money(p.total), meals::money(p.total - b)) });
        }
        let mut choices: Vec<_> = products.iter().filter(|p| meals::food_option(p) && budget.is_none_or(|b| p.cents <= b)).collect();
        choices.sort_by_key(|p| p.cents);
        if !choices.is_empty() {
            lines.push(if th { "**สินค้าบางรายการที่พบ**" } else { "**Some products I found**" }.into());
            for p in choices.into_iter().take(3) {
                lines.push(format!("• {} · {}", p.name, meals::money(p.cents)));
                sources.push(Source { name: p.name.clone(), url: p.url.clone() });
            }
        }
        if let Some(b) = budget { lines.push(meals::targets(b, th)); }
    }
    if catalog.current {
        lines.push(if th { format!("ราคา ALL Online ที่ตรวจเมื่อ {time} เวลาไทย · ราคาและสต็อกหน้าร้านอาจต่างกัน · ยังไม่รวมค่าส่งหรือค่าเดินทาง") }
            else { format!("ALL Online prices checked {time} Thailand time. Branch prices and stock may vary. Delivery and travel are extra.") });
    } else {
        lines.push(if th { "งบนี้ยังไม่รวมค่าส่งหรือค่าเดินทาง และสต็อกอาจต่างกันตามสาขา" } else { "Delivery and travel are extra, and stock may vary by branch." }.into());
    }
    lines.push(if th { "ใช้เป็นไอเดียซื้ออาหารระยะสั้น ปรับปริมาณตามที่ตัวเองต้องการนะ" }
        else { "Use this as a short-term shopping guide and adjust portions to your needs." }.into());
    response(lines.join("\n"), sources, who)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_prices_produce_a_linked_budget_when_live_lookup_fails() {
        let prices = super::reference_prices();
        let plan = super::meals::plan(&prices.products, 10_000).unwrap();
        let mut lines = Vec::new();
        let mut sources = Vec::new();
        super::describe_plan(&plan, Some(10_000), true, &mut lines, &mut sources);
        assert_eq!(plan.total, 8_200);
        assert_eq!(sources.len(), 2);
        assert!(lines.iter().any(|line| line.contains("เหลือจากงบ **฿18.00**")));
    }
}
