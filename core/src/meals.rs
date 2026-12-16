//! One-day grocery plans built from observed retail package prices.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    pub url: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Product {
    pub name: String,
    pub cents: u32,
    pub url: String,
}

pub fn is_request(q: &str) -> bool {
    let q = normalized(q);
    if has(&q, &["ใช้ไป", "ซื้อไป", "กินไป", "จ่ายไป", "บันทึก", "จด", "ตั้งงบ", "ตั้ง งบ", "spent", "did i eat", "log ", "record ", "set my budget", "set a budget"]) {
        return false;
    }
    let food = has(&q, &["กิน", "อาหาร", "มื้อ", "มาม่า", "food", "meal", " eat", "eat "]);
    let planning = has(&q, &["จัดอาหาร", "จัดมื้อ", "จัดเมนู", "จัดสามมื้อ", "จัด 3 มื้อ", "แผนอาหาร", "แผนมื้อ", "กินอะไร", "กินได้", "กินยังไง", "หาอาหาร", "หาของกิน", "plan ", "meal plan", "cheap meal", "what can i eat", "what should i eat"]);
    let getting_by = has(&q, &["อยู่ได้", "อยู่รอด", "ให้รอด", "ให้พอ", "พอทั้งวัน", "ประหยัด", "ถูกที่สุด", "น้อยที่สุด", "cheapest", "get through", "make it through", "stretch"]);
    let food_budget = has(&q, &["งบอาหาร", "meal budget", "food budget"])
        && !has(&q, &["เดือน", "สัปดาห์", "เมื่อวาน", "week", "month", "yesterday"]);
    (food && (planning || getting_by || food_budget))
        || (getting_by && has(&q, &["1 วัน", "1วัน", "หนึ่งวัน", "ทั้งวัน", "1 day", "one day"])
            && (budget(&q).is_some() || minimum_only(&q)))
}

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

pub fn minimum_only(q: &str) -> bool {
    let q = normalized(q).replace(',', "");
    has(&q, &["น้อยที่สุด", "ถูกที่สุด", "cheapest", "lowest cost", "as little as possible"])
        && money_tokens(&q).next().is_none()
}

fn normalized(q: &str) -> String {
    q.to_lowercase().chars().map(|c| {
        if ('๐'..='๙').contains(&c) { (b'0' + (c as u32 - '๐' as u32) as u8) as char } else { c }
    }).collect()
}

fn numeric_tokens(q: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    q.char_indices().filter_map(|(i, ch)| {
        if !ch.is_ascii_digit() || q[..i].ends_with(|c: char| c.is_ascii_digit() || c == '.') {
            return None;
        }
        let len = q[i..].bytes().take_while(|c| c.is_ascii_digit() || *c == b'.').count();
        Some((q[..i].trim_end(), &q[i..i + len], q[i + len..].trim_start()))
    })
}

fn money_tokens(q: &str) -> impl Iterator<Item = (&str, &str)> {
    numeric_tokens(q).filter_map(|(head, amount, tail)| {
        let label = head.trim_end_matches(['-', '+', '−']).trim_end();
        (tail.starts_with("บาท") || tail.starts_with("baht") || label.ends_with('฿')
            || ["งบ", "งบอาหาร", "budget", "budget of"].iter().any(|s| label.ends_with(s)))
            .then_some((head, amount))
    })
}

/// Read an explicitly labelled amount, never the 1 in "1 day" or the 7 in "7-11".
pub fn budget(q: &str) -> Option<u32> {
    let q = normalized(q).replace(',', "");
    let mut values = vec![];
    for (head, amount) in money_tokens(&q) {
        if head.ends_with(['-', '−']) { return None; }
        let n = amount.parse::<f64>().ok()?;
        if !(1.0..=10_000.0).contains(&n) { return None; }
        values.push((n * 100.0).round() as u32);
    }
    values.sort(); values.dedup();
    (values.len() == 1).then(|| values[0])
}

pub fn restrictions(q: &str) -> bool {
    ["แพ้", "ไม่กิน", "ไม่ทาน", "มังส", "วีแกน", "ฮาลาล", "allerg", "without", "vegetarian", "vegan", "halal"].iter().any(|s| q.to_lowercase().contains(s))
}

pub fn one_day(q: &str) -> bool {
    let q = normalized(q);
    if has(&q, &["สองวัน", "สามวัน", "สี่วัน", "ห้าวัน", "หลายวัน", "สัปดาห์", "เดือน", "week", "month", " days", "วันครึ่ง"]) { return false; }
    let mut numbers = numeric_tokens(&q);
    numbers.all(|(_, n, tail)| {
        let is_day_unit = (tail.starts_with("วัน") && !tail.starts_with("วันนี้")) || tail.starts_with("day");
        !is_day_unit || n.parse::<f64>().ok() == Some(1.0)
    })
}

pub fn one_person(q: &str) -> bool {
    let q = normalized(q);
    if has(&q, &["สองคน", "สามคน", "หลายคน", "ทั้งครอบครัว", "for two", "for three", "for four", "for the family"]) { return false; }
    let mut numbers = numeric_tokens(&q);
    numbers.all(|(_, n, tail)| {
        (!tail.starts_with("คน") && !tail.starts_with("people") && !tail.starts_with("persons")) || n == "1"
    })
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    s.split_once(start)?.1.split_once(end).map(|p| p.0)
}
fn clean(s: &str) -> String {
    s.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Conservative parser for public retailer product cards. Ignore unrecognized markup,
/// ranges, crossed-out prices and conditional coupons rather than guessing.
pub fn products(html: &str) -> Vec<Product> {
    let mut out = vec![];
    for card in html.split("<div class=\"product-item ").skip(1).take(90) {
        let Some(name) = between(card, "item-description-cls-mobile\">", "<").map(clean) else { continue };
        let Some(path) = between(card, "class=\"productlink\" href=\"", "\"") else { continue };
        if !path.starts_with("/p/") || path.contains(['"', '<', '>', '\\']) { continue; }
        if name.is_empty() || card.contains("class=\"out-of-stock") { continue; }
        let Some(price_area) = card.split_once("class=\"price price-cls-mobile\"").map(|p| p.1) else { continue };
        let Some(raw) = between(price_area, "<strong>", "</strong>") else { continue };
        let number = raw.trim().strip_prefix('฿').unwrap_or("").trim().replace(',', "");
        let Ok(price) = number.parse::<f64>() else { continue };
        if !price.is_finite() || !(1.0..=500.0).contains(&price) || name.len() > 600 || name.contains(['<','>']) { continue; }
        let p = Product { name, cents: (price * 100.0).round() as u32, url: format!("https://www.allonline.7eleven.co.th{path}") };
        if !out.iter().any(|x: &Product| x.url == p.url) { out.push(p); }
    }
    out
}

pub fn single_ready(p: &Product) -> bool {
    !has(&p.name, &["แพ็ก", "แพ็ค", "ยกลัง", "ซอง)", "ลัง", "กิโล", "ดิบ", "ผง", "ไข่เหลว", "พาสเจอร์ไรซ์", "กึ่งสำเร็จ", "กึ่งสําเร็จ", "ข้าวสาร", "แช่แข็ง"])
}
fn main_meal(p: &Product) -> bool {
    single_ready(p)
        && !has(&p.name, &["น้ำพริก", "สเปรด", "แครกเกอร์", "รสข้าว", "ซุปก้อน", "เครื่องปรุง", "โจ๊กคัพ", "ข้าวต้มคัพ"])
        && has(&p.name, &["ข้าว", "เส้นหมี่", "สปาเก็ตตี้", "รามยอน", "เกี๊ยวน้ำ", "สุกี้", "โจ๊ก", "บะหมี่แห้ง"])
        && has(&p.name, &["หมู", "ไก่", "ปลา", "กุ้ง", "ไข่", "หอย", "เนื้อ"])
}
fn breakfast(p: &Product) -> bool {
    single_ready(p) && has(&p.name, &["ขนมปัง", "แซนด์วิช", "แซนวิช"])
        && !has(&p.name, &["แยม", "สเปรด", "เลมอนพัฟ", "คุกกี้", "บิสกิต", "ครัม", "เกล็ด", "ทูน่าแซนวิช"])
}

fn protein(p: &Product) -> bool {
    single_ready(p) && !main_meal(p)
        && !has(&p.name, &["สเปรด", "เครื่อง", "รสไข่", "รสปลา", "รสทูน่า", "รสปลาซาร์ดีน"])
        && has(&p.name, &["ไข่ต้ม", "ไข่ตุ๋นพร้อม", "ปลากระป๋อง", "ปลาซาร์ดีน", "ทูน่า", "ปลาแมคเคอเรล"])
}

fn cup_servings(p: &Product) -> Option<u32> {
    if !has(&p.name, &["มาม่าคัพ", "ยำยำคัพ", "นิสชินคัพ", "บะหมี่คัพ", "มาม่าคัพเล็ก"]) || p.name.contains("ยกลัง") {
        return None;
    }
    let pack = p.name.split_once("แพ็ก").or_else(|| p.name.split_once("แพ็ค"));
    match pack {
        Some((_, rest)) => {
            let rest = rest.trim_start();
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let n: u32 = rest[..digits].parse().ok()?;
            ((2..=6).contains(&n) && ["ถ้วย", "ชิ้น"].iter().any(|unit| rest[digits..].trim_start().starts_with(unit))).then_some(n)
        }
        None if single_ready(p) => Some(1),
        None => None,
    }
}

pub fn food_option(p: &Product) -> bool {
    main_meal(p) || breakfast(p) || protein(p) || cup_servings(p).is_some()
}

#[derive(Debug)]
pub struct Purchase { pub product: Product, pub packs: u32, pub used: u32, pub per_pack: u32 }

#[derive(Debug)]
pub struct Plan {
    pub meals: Vec<Vec<Product>>,
    pub basket: Vec<Purchase>,
    pub food: u32,
    pub reserve: u32,
    pub total: u32,
}

fn basket_plan(meals: [&[&Product]; 3]) -> Option<Plan> {
    let mut basket: Vec<Purchase> = vec![];
    for p in meals.iter().flat_map(|items| items.iter()) {
        if let Some(item) = basket.iter_mut().find(|item| item.product.url == p.url) {
            item.used += 1;
            item.packs = item.used.div_ceil(item.per_pack);
        } else {
            basket.push(Purchase { product: (*p).clone(), packs: 1, used: 1, per_pack: cup_servings(p).unwrap_or(1) });
        }
    }
    let food = u32::try_from(basket.iter().map(|item| u64::from(item.packs) * u64::from(item.product.cents)).sum::<u64>()).ok()?;
    let reserve = 1000;
    let total = food.checked_add(reserve)?;
    Some(Plan { meals: meals.iter().map(|items| items.iter().map(|p| (*p).clone()).collect()).collect(), basket, food, reserve, total })
}

pub fn plan(catalog: &[Product], budget: u32) -> Option<Plan> {
    let side = catalog.iter().filter(|p| protein(p)).min_by_key(|p| p.cents);
    let rice = catalog.iter().filter(|p| single_ready(p) && !main_meal(p)
        && has(&p.name, &["ข้าวสวยพร้อม", "ข้าวสวยหุงสุก", "ข้าวหอมมะลิหุงสุก"])).min_by_key(|p| p.cents);
    let cost = |items: &[&Product]| items.iter().map(|p| u64::from(p.cents)).sum::<u64>();
    let main = catalog.iter().filter(|p| main_meal(p)).min_by_key(|p| p.cents).map(|p| vec![p]);
    let main = main.into_iter().chain(rice.zip(side).map(|(rice, side)| vec![rice, side])).min_by_key(|items| cost(items));
    let morning = catalog.iter().filter(|p| breakfast(p)).min_by_key(|p| p.cents).map(|p| [p]);
    // Three meals never consume more than three cups. Keep the cheapest purchase for each usable pack size.
    let cups: Vec<_> = (1..=3).filter_map(|size| catalog.iter().filter(|p| cup_servings(p).is_some_and(|n| n.min(3) == size))
        .min_by_key(|p| p.cents).map(|p| [p])).collect();
    let choices: Vec<(&[&Product], bool)> = main.iter().map(|items| (items.as_slice(), true))
        .chain(cups.iter().map(|items| (items.as_slice(), false))).collect();
    let breakfasts = choices.iter().copied().chain(morning.iter().map(|items| (items.as_slice(), false)));
    let mut best = None::<Plan>;
    for (early, early_main) in breakfasts {
        for &(lunch, lunch_main) in &choices {
            for &(dinner, dinner_main) in &choices {
                let candidate = if early_main || lunch_main || dinner_main {
                    basket_plan([early, lunch, dinner])
                } else {
                    side.and_then(|side| basket_plan([early, &[lunch[0], side], dinner]))
                };
                if let Some(candidate) = candidate.filter(|candidate| candidate.total <= budget && best.as_ref().is_none_or(|p| candidate.total < p.total)) {
                    best = Some(candidate);
                }
            }
        }
    }
    best
}

pub fn money(c: u32) -> String { format!("฿{}.{:02}", c / 100, c % 100) }

/// Targets are spending ceilings, deliberately NOT advertised as observed product prices.
pub fn targets(b: u32, th: bool) -> String {
    if b < 5000 {
        return if th { "งบนี้ตึงมาก ยังยืนยันแผนซื้อพร้อมกินครบสามมื้อไม่ได้ ส่งราคาของร้านที่ไปได้หรือของที่มีอยู่มาให้ช่วยจัดใหม่ได้ค่ะ".into() }
            else { "This budget is very tight; I cannot confirm three ready-to-eat meals. Share local prices or food already available so the plan can be recalculated.".into() };
    }
    let reserve = 1000.min(b / 5);
    let available = u64::from(b - reserve);
    let a = (available * 25 / 90) as u32;
    let lunch = (available * 30 / 90) as u32;
    let dinner = (available as u32).saturating_sub(a).saturating_sub(lunch);
    if th { format!("แผนเลือกของหน้าร้าน — **ตัวเลขต่อไปนี้เป็นเพดานงบที่ตั้งให้ ไม่ใช่ราคาสินค้าที่ตรวจพบ**:\nเช้า: ขนมปังหรือแซนด์วิชพร้อมกิน รวมไม่เกิน **{}**\nกลางวัน: ข้าวสุก + ไข่ต้มพร้อมกิน รวมไม่เกิน **{}**\nเย็น: ข้าวสุก + ปลากระป๋องเปิดง่าย รวมไม่เกิน **{}**\nกันค่าน้ำ **{}** · รวมเพดาน **{}**\nถ้าราคาที่ชั้นเกินเพดาน อย่าเพิ่งซื้อ ส่งรูปป้ายราคาให้ช่วยจัดใหม่ค่ะ", money(a), money(lunch), money(dinner), money(reserve), money(b)) }
    else { format!("In-store spending targets — these are caps, NOT verified product prices:\nBreakfast: ready-to-eat bread/sandwich, up to {}\nLunch: cooked rice + ready-to-eat boiled egg, up to {}\nDinner: cooked rice + easy-open canned fish, up to {}\nWater reserve {} · total cap {}. If shelf prices exceed these caps, share a price-tag photo to revise the plan.", money(a), money(lunch), money(dinner), money(reserve), money(b)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(n: &str, c: u32) -> Product { Product { name:n.into(), cents:c, url:format!("https://example.test/{n}") } }
    #[test] fn explicit_budget_not_store_number_or_day_count() {
        let supplied = "ผมอยากให้เงิน100บาทอยู่ได้1วันต้องกินอะไรบ้างครับ";
        assert!(is_request(supplied));
        assert_eq!(budget(supplied), Some(10_000));
        assert!(is_request("มี100บาทอยากกินให้พอ1วันใน7-11"));
        assert_eq!(budget("มี100บาทอยากกินให้พอ1วันใน7-11"), Some(10000));
        assert_eq!(budget("จัดอาหารงบ 100.50 บาท 1 วัน"), Some(10050));
        assert_eq!(budget("7-11 กิน 1 วัน"), None);
        assert_eq!(budget("อาหารงบ 100 บาท หรือ 200 บาท"), None);
        assert_eq!(budget("อาหารงบ 0 บาท"), None);
        assert_eq!(budget("อาหารงบ -100 บาท"), None);
        assert!(!is_request("เดือนนี้กินอาหารเกินงบไปเท่าไหร่"));
        assert!(!is_request("วันนี้กินไปกี่บาท"));
        assert!(!is_request("ตั้งงบอาหารเดือนนี้ 2000 บาท"));
        assert!(!is_request("เดือนนี้งบอาหารเท่าไร"));
        assert!(minimum_only("หามื้อที่ถูกที่สุดสำหรับ 1 วันใน 7-11"));
        assert!(is_request("ช่วยหาทางอยู่ได้ใน 1 วันด้วยเงินที่น้อยที่สุด"));
        assert!(!minimum_only("จัดมื้อถูกที่สุด งบ 100 บาท หรือ 200 บาท"));
    }

    #[test]
    fn shares_a_noodle_pack_at_full_checkout_price() {
        let catalog = [p("มาม่าคัพเล็ก รสหมูสับ (แพ็ก 3 ถ้วย)", 3100), p("ทูน่าในน้ำเกลือ", 4100), p("ข้าวไก่", 4900)];
        let day = plan(&catalog, 10_000).unwrap();
        assert_eq!((day.food, day.total), (7_200, 8_200));
        let cups = day.basket.iter().find(|p| p.per_pack == 3).unwrap();
        assert_eq!((cups.packs, cups.used), (1, 3));
        assert!(plan(&catalog, 8_199).is_none());
        assert!(plan(&catalog[..1], 10_000).is_none());

        let different_pack_sizes = [p("มาม่าคัพ (แพ็ก 2 ถ้วย)", 1600), p("นิสชินคัพ", 1000), p("ทูน่าในน้ำเกลือ", 4100)];
        let day = plan(&different_pack_sizes, 10_000).unwrap();
        assert_eq!(day.food, 6_700);
    }
    #[test] fn no_budget_overruns_or_pack_price_division() {
        let pack=p("ขนมปัง (แพ็ก 6 ชิ้น)",6000);
        assert!(!single_ready(&pack));
        let c=vec![pack,p("แซนด์วิชพร้อมกิน",2000),p("ข้าวไก่ไข่ดาว",3500)];
        let x=plan(&c,10000).unwrap();
        assert_eq!((x.food,x.reserve,x.total),(9000,1000,10000));
        assert!(plan(&c,9999).is_none());
        assert!(plan(&[p("ขนมปัง",1000)],10000).is_none());
        let simple=vec![p("ข้าวสวยหุงสุก",1500),p("ไข่ต้มพร้อมกิน",1500)];
        let combined=plan(&simple,10000).unwrap();
        assert_eq!(combined.meals[0].len(),2);
        assert_eq!(combined.total,10000);
    }
    #[test] fn parse_current_markup_without_old_prices_or_ranges() {
        let card=|price:&str| format!("<div class=\"product-item col-xs-6\"><a class=\"productlink\" href=\"/p/rice/1/\"><div class=\"item description item-description-cls-mobile\">ข้าวไก่ 250 กรัม</div><div class=\"price price-cls-mobile\"><strong>{price}</strong><s>฿ 80</s>");
        assert_eq!(products(&card("฿ 35"))[0].cents,3500);
        assert!(products(&card("฿ 35 ~ 80")).is_empty());
        assert!(products("<html>layout changed</html>").is_empty());
    }
    #[test] fn explicit_limits_and_dietary_restrictions() {
        assert!(restrictions("แพ้ไข่ ไม่กินหมู"));
        assert!(one_day("งบ 100 วันนี้กินอะไรดี"));
        assert!(!one_day("งบ 100 2 วัน"));
        assert!(!one_day("จัดอาหาร 100 บาท 2 วัน"));
        assert!(!one_day("จัดอาหาร 100 บาท 14 วัน"));
        assert!(!one_day("food plan 100 baht for 1.5 days"));
        assert!(!one_day("จัดอาหารงบ 100 บาท ๒ วัน"));
        assert!(!one_person("จัดอาหาร 100 บาท 1 วัน สำหรับ ๒ คน"));
        assert!(one_person("meals for 1 person on a budget of 100 baht"));
        assert!(targets(10000,true).contains("ไม่ใช่ราคาสินค้า"));
        assert!(targets(2000,true).contains("ยังยืนยัน"));
    }
}
