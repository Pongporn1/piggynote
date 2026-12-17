//! เดาใจ — ช่วยจดให้เร็วขึ้น โดยเรียนจากสิ่งที่ผู้ใช้เคยจดเอง
//!
//! 1. **เดาว่าตอนนี้จะจดอะไร** (`next`): ดูว่าปกติช่วงเวลานี้ของวัน (และวันธรรมดา/วันหยุด) เคยจดอะไร
//!    เช่น 8 โมงเช้าวันทำงาน → "กาแฟ ฿45" แตะเดียวจดได้ — ของที่จดไปแล้ววันนี้ (ตามจำนวนครั้งปกติ) จะไม่เสนอซ้ำ
//! 2. **เดาหมวดจากโน้ต** (`category_for`): พิมพ์ "ชาไทย" → เครื่องดื่ม — จากประวัติของผู้ใช้ก่อน แล้วค่อยใช้คำที่รู้จัก
//!
//! คำนวณในเครื่องล้วน ไม่ส่งข้อมูลไปไหน

use crate::model::{Kind, Tx};
use chrono::{Datelike, Duration, NaiveDate, Timelike};
use std::collections::HashMap;

/// สิ่งที่น่าจะจดตอนนี้
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    pub kind: Kind,
    pub note: String,
    pub category: String,
    /// ยอดที่น่าจะเป็น (ค่ากลางของ 5 ครั้งล่าสุด)
    pub amount: f64,
    /// คะแนนความน่าจะเป็น (ไว้เรียง)
    pub score: f64,
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// เวลาที่กดจด (นาทีของวัน ตามเวลาท้องถิ่น) — เฉพาะที่จดวันเดียวกับวันที่ซื้อ (จดย้อนหลังไม่ใช่เวลาซื้อ)
fn minute_of(t: &Tx, tz_offset_min: i32) -> Option<u32> {
    let at = chrono::DateTime::parse_from_rfc3339(t.created_at.as_deref()?).ok()?;
    let local = at.naive_utc() + Duration::minutes(tz_offset_min as i64);
    (local.date() == t.date).then(|| local.hour() * 60 + local.minute())
}

fn weekend(d: NaiveDate) -> bool {
    d.weekday().num_days_from_monday() >= 5 || crate::brain::is_holiday(d)
}

/// ระยะห่างของเวลาสองเวลาในวัน (นาที, วนรอบเที่ยงคืน)
fn gap(a: u32, b: u32) -> u32 {
    let d = (a % 1440).abs_diff(b % 1440);
    d.min(1440 - d)
}

/// เดาว่าตอนนี้ (`today` เวลา `minute`) น่าจะจดอะไร — สูงสุด `limit` อย่าง
///
/// คะแนน = ความถี่ (ครั้งต่อสัปดาห์ใน 60 วันล่าสุด) × ความเข้ากับเวลานี้ × ความเข้ากับชนิดวัน
/// - ต้องเคยจด "โน้ต + หมวด" เดียวกันอย่างน้อย 3 ครั้ง
/// - ความเข้ากับเวลา: สัดส่วนครั้งที่จดภายใน ±90 นาทีจากตอนนี้ (ไม่มีเวลาบันทึก = กลางๆ)
/// - วันนี้จดไปแล้วเท่าจำนวนครั้งปกติต่อวัน → ไม่เสนอ
pub fn next(txs: &[Tx], today: NaiveDate, minute: u32, tz_offset_min: i32, limit: usize) -> Vec<Guess> {
    let from = today - Duration::days(60);
    struct G<'a> {
        kind: Kind,
        note: &'a str,
        category: &'a str,
        hits: Vec<&'a Tx>,
    }
    let mut groups: HashMap<(Kind, String, &str), G> = HashMap::new();
    for t in txs.iter().filter(|t| !t.is_auto() && t.date >= from && t.date <= today) {
        let Some(note) = t.note.as_deref().filter(|n| !n.trim().is_empty()) else { continue };
        groups
            .entry((t.kind, norm(note), t.category.as_str()))
            .or_insert_with(|| G { kind: t.kind, note: note.trim(), category: &t.category, hits: vec![] })
            .hits
            .push(t);
    }
    let first = txs.iter().filter(|t| !t.is_auto()).map(|t| t.date).min().unwrap_or(today).max(from);
    let span_weeks = (((today - first).num_days() + 1) as f64 / 7.0).max(1.0);
    let is_weekend = weekend(today);
    let mut out: Vec<Guess> = groups
        .into_values()
        .filter(|g| g.hits.len() >= 3)
        .filter_map(|g| {
            let n = g.hits.len() as f64;
            // วันที่เคยจด: กี่ครั้งต่อวันที่จด
            let mut per_day: HashMap<NaiveDate, u32> = HashMap::new();
            for t in &g.hits {
                *per_day.entry(t.date).or_default() += 1;
            }
            let usual = {
                let mut c: Vec<u32> = per_day.values().copied().collect();
                c.sort_unstable();
                c[c.len() / 2]
            };
            if per_day.get(&today).copied().unwrap_or(0) >= usual {
                return None;
            }
            let stamped: Vec<u32> = g.hits.iter().filter_map(|t| minute_of(t, tz_offset_min)).collect();
            let time_fit = if stamped.len() >= 2 {
                stamped.iter().filter(|m| gap(**m, minute) <= 90).count() as f64 / stamped.len() as f64
            } else {
                0.3
            };
            // ไม่เคยจดช่วงนี้ของวันเลย → ไม่เสนอ (ตี 2 ไม่ควรเสนอ "ข้าวเที่ยง")
            if stamped.len() >= 2 && time_fit == 0.0 {
                return None;
            }
            let same_type = g.hits.iter().filter(|t| weekend(t.date) == is_weekend).count() as f64 / n;
            let mut recent: Vec<&&Tx> = g.hits.iter().collect();
            recent.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
            let mut last5: Vec<f64> = recent.iter().take(5).map(|t| t.amount).collect();
            last5.sort_by(|a, b| a.total_cmp(b));
            let amount = last5[last5.len() / 2];
            let score = n / span_weeks * (0.15 + time_fit) * (0.35 + same_type);
            Some(Guess { kind: g.kind, note: g.note.to_string(), category: g.category.to_string(), amount, score })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.note.cmp(&b.note)));
    out.truncate(limit);
    out
}

/// ตรวจว่าข้อความดูเหมือน "ชื่อบุคคลล้วนๆ" จากสลิปโอนเงิน (เช่น "นายสมชาย", "น.ส.อารยา", "Mr. John")
/// โดยไม่มีคำบ่งชี้ว่าซื้อ/จ่ายค่าอะไร — กันไม่ให้เผลอเดาหมวดจากคำที่ซ่อนในชื่อคน (เช่น "นายไก่", "น.ส.เค้ก", "นายสมชาย")
pub fn is_bare_person_name(s: &str) -> bool {
    let low = norm(s);
    if low.is_empty() {
        return false;
    }
    const TITLES: &[&str] = &[
        "นางสาว", "น.ส.", "น.ส ", "ด.ช.", "ด.ญ.", "นาย", "นาง",
        "mr.", "mr ", "mrs.", "mrs ", "ms.", "ms ", "miss ",
    ];
    let has_title = TITLES.iter().any(|p| low.starts_with(p));
    if !has_title {
        return false;
    }
    // ถ้าผู้ใช้ต่อท้ายว่าซื้อ/จ่ายค่าอะไรไว้ด้วย (เช่น "นายสมชาย ค่าหอ") ให้ถือว่าไม่ใช่ชื่อล้วน
    const ITEM_MARKERS: &[&str] = &["ค่า", "ซื้อ", "ร้าน", "จ่าย", "บิล", "fee", "bill", "shop", "rent"];
    !ITEM_MARKERS.iter().any(|m| low.contains(m))
}

/// ตรวจว่าคำ `needle` ตรงกับ `haystack` (ข้อความตัวพิมพ์เล็ก) โดยคำ ASCII ต้องอยู่ติดขอบคำ
/// กันไม่ให้ "tea" ไปชน "steam"/"create", "bus" ไปชน "business", "ais" ไปชน "praise"
fn word_matches(haystack: &str, needle: &str) -> bool {
    if !needle.is_ascii() {
        return haystack.contains(needle);
    }
    let bytes = haystack.as_bytes();
    let nlen = needle.len();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let after = abs + nlen;
        let after_ok = after == bytes.len() || !bytes[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// คำที่รู้จัก (ไทย/อังกฤษ) → หมวดรายจ่าย — ใช้เมื่อผู้ใช้ไม่เคยจดโน้ตนี้มาก่อน
/// หลีกเลี่ยงคำไทยสั้น 2 ตัวที่มักซ่อนในชื่อคน ("ชา", "ยา", "รถ", "นม", "น้ำ", "ซอง")
const WORDS: &[(&str, &[&str])] = &[
    ("drink", &[
        "กาแฟ", "ชานม", "ชาไทย", "ชาเขียว", "ชาเย็น", "ชามะนาว", "ชาดำ", "ชาไข่มุก", "มัทฉะ",
        "นมสด", "นมเย็น", "นมปั่น", "นมเปรี้ยว", "น้ำเปล่า", "น้ำดื่ม", "น้ำอัดลม", "น้ำปั่น",
        "น้ำผลไม้", "น้ำหวาน", "น้ำส้ม", "น้ำแดง", "น้ำเขียว", "น้ำแข็ง", "โค้ก", "เป๊ปซี่",
        "โกโก้", "ลาเต้", "อเมริกาโน่", "คาปูชิโน่", "มอคค่า", "เอสเพรสโซ่", "สมูทตี้",
        "พันธุ์ไทย", "อินทนิล", "เต่าบิน", "ออลล์คาเฟ่", "อเมซอน", "สตาร์บัค",
        "coffee", "tea", "matcha", "milk", "latte", "americano", "cocoa", "boba",
        "starbucks", "amazon", "cafe", "all cafe", "allcafe", "inthanin", "punthai", "taobin", "tao bin", "water",
    ]),
    ("food", &[
        "ข้าว", "ก๋วยเตี๋ยว", "บะหมี่", "ผัดไทย", "ผัดกะเพรา", "กะเพรา", "แกง", "ต้มยำ", "ส้มตำ",
        "หมูกระทะ", "ชาบู", "สุกี้", "บุฟเฟ่ต์", "พิซซ่า", "ซูชิ", "ราเมง", "สเต็ก", "ยำ",
        "โจ๊ก", "ต้มเลือดหมู", "ข้าวมันไก่", "ข้าวขาหมู", "ข้าวหมูแดง", "ข้าวแกง", "ตามสั่ง",
        "อาหาร", "มื้อเช้า", "มื้อเที่ยง", "มื้อเย็น", "กับข้าว", "เบอร์เกอร์", "ไก่ทอด", "หมูปิ้ง", "ลูกชิ้น",
        "lunch", "dinner", "breakfast", "rice", "noodle", "food", "pizza", "sushi", "ramen", "burger",
        "kfc", "mcdonald", "grabfood", "lineman", "foodpanda", "mk", "yayoi", "sizzler", "bonchon", "swensen",
    ]),
    ("snack", &[
        "ขนม", "เค้ก", "ไอติม", "ไอศกรีม", "ช็อกโกแลต", "ลูกอม", "มันฝรั่ง", "เบเกอรี่",
        "โดนัท", "ครัวซองต์", "ปังเย็น", "บิงซู", "บราวนี่", "คุกกี้", "ขนมปัง", "ผลไม้",
        "snack", "cake", "ice cream", "donut", "chips", "bakery", "croissant", "cookie", "dessert", "after you",
    ]),
    ("travel", &[
        "ค่ารถ", "รถไฟฟ้า", "รถเมล์", "รถตู้", "รถทัวร์", "รถไฟ", "สองแถว", "แท็กซี่", "วินมอไซค์", "ค่าวิน",
        "แกร็บ", "น้ำมัน", "เติมน้ำมัน", "ทางด่วน", "ค่าทางด่วน", "ตั๋วเครื่องบิน", "ค่าจอดรถ", "จอดรถ",
        "ล้างรถ", "ซ่อมรถ", "ปั๊ม", "ปตท", "บางจาก", "เชลล์", "ค่าเดินทาง", "ค่าโดยสาร",
        "bts", "mrt", "arl", "srt", "grab", "bolt", "taxi", "bus", "train", "flight", "fuel", "gas",
        "ptt", "bangchak", "shell", "caltex", "parking", "toll",
    ]),
    ("phone", &[
        "ค่าเน็ต", "อินเทอร์เน็ต", "เน็ตบ้าน", "ค่าโทร", "โทรศัพท์", "ซิม", "เติมเงินมือถือ", "เติมเน็ต",
        "ais", "true", "dtac", "nt", "3bb", "internet", "wifi", "mobile", "topup",
    ]),
    ("bills", &[
        "ค่าไฟ", "ค่าไฟฟ้า", "ค่าน้ำ", "ค่าน้ำประปา", "การไฟฟ้า", "กฟน", "กฟภ", "การประปา", "กปน", "กปภ",
        "ค่าส่วนกลาง", "ค่าขยะ", "บิล", "ใบแจ้งหนี้", "ประกัน", "ค่าประกัน",
        "electric", "electricity", "power bill", "water bill", "utility", "mea", "pea", "mwa", "pwa",
        "insurance", "netflix", "spotify", "youtube", "icloud",
        "google one", "chatgpt", "claude", "disney", "viu", "iqiyi", "canva", "adobe",
    ]),
    ("housing", &[
        "ค่าหอ", "ค่าห้อง", "ค่าเช่า", "ค่าคอนโด", "ค่าบ้าน", "ผ่อนบ้าน", "ผ่อนคอนโด", "หอพัก", "rent", "condo", "dorm",
    ]),
    ("health", &[
        "ค่ายา", "ร้านยา", "ซื้อยา", "ยาแก้", "ยาสามัญ", "วิตามิน", "อาหารเสริม", "หาหมอ", "ค่าหมอ",
        "คลินิก", "โรงพยาบาล", "ทำฟัน", "ขูดหินปูน", "ตรวจสุขภาพ", "กายภาพ", "ฟิตเนส", "วัตสัน", "บู๊ทส์",
        "pharmacy", "clinic", "hospital", "dental", "doctor", "medicine", "vitamin", "fitness", "gym", "watsons", "boots",
    ]),
    ("fun", &[
        "ดูหนัง", "ตั๋วหนัง", "โรงหนัง", "เมเจอร์", "เอสเอฟ", "เกม", "เติมเกม", "คอนเสิร์ต", "คาราโอเกะ",
        "เที่ยว", "บอร์ดเกม", "โบว์ลิ่ง", "สวนสนุก", "บาร์", "ผับ", "เบียร์", "เหล้า",
        "movie", "cinema", "major", "sf cinema", "game", "steam", "playstation", "nintendo", "concert", "karaoke",
    ]),
    ("shopping", &[
        "เสื้อผ้า", "เสื้อ", "กางเกง", "รองเท้า", "กระเป๋า", "นาฬิกา", "เครื่องสำอาง", "สกินแคร์",
        "น้ำหอม", "ตัดผม", "ทำผม", "ทำเล็บ", "ช้อปปิ้ง", "ช้อป", "ของแต่งห้อง", "มือถือ", "หูฟัง", "เคส",
        "shopee", "lazada", "tiktok shop", "uniqlo", "zara", "h&m", "eveandboy", "sephora", "central",
        "shirt", "shoes", "bag", "cosmetic", "skincare", "shopping",
    ]),
    ("education", &[
        "หนังสือ", "ค่าเทอม", "คอร์ส", "ค่าเรียน", "เรียนพิเศษ", "กวดวิชา", "ติว", "ปากกา", "สมุด", "เครื่องเขียน", "ซีเอ็ด", "นายอินทร์",
        "book", "course", "tuition", "udemy", "coursera", "stationery", "b2s", "kinokuniya",
    ]),
    ("household", &[
        "ผงซักฟอก", "น้ำยาซักผ้า", "น้ำยาล้างจาน", "สบู่", "แชมพู", "ยาสีฟัน", "ทิชชู่", "ของใช้",
        "ของใช้ในบ้าน", "ซักผ้า", "ซักอบรีด", "ซักรีด", "ตลาดสด", "ซูเปอร์", "เซเว่น", "โลตัส", "บิ๊กซี", "แม็คโคร", "ท็อปส์", "ซีเจ",
        "7-11", "7-eleven", "cp all", "lotus", "big c", "makro", "tops", "maxvalu", "cj more", "miniso", "mr.diy", "ikea", "homepro", "laundry",
    ]),
    ("gift", &[
        "ของขวัญ", "วันเกิด", "ใส่ซอง", "ซองช่วยงาน", "ซองงานแต่ง", "ซองทำบุญ", "ทำบุญ", "บริจาค", "พวงมาลัย", "ดอกไม้",
        "gift", "birthday", "donation", "charity", "wedding",
    ]),
];

/// คำที่รู้จัก → หมวดรายรับ
const INCOME_WORDS: &[(&str, &[&str])] = &[
    ("salary", &["เงินเดือน", "ค่าขนม", "โบนัส", "เบี้ยเลี้ยง", "ค่าแรง", "salary", "payroll", "bonus", "allowance"]),
    ("side", &["ฟรีแลนซ์", "รายได้เสริม", "ค่าจ้าง", "ขายของ", "ปันผล", "ดอกเบี้ย", "คอมมิชชั่น", "freelance", "dividend", "commission", "side"]),
    ("received", &["คืนเงิน", "โอนคืน", "ของขวัญ", "อั่งเปา", "แต๊ะเอีย", "แคชแบ็ค", "refund", "cashback", "gift"]),
];

/// เดาหมวดจากโน้ตที่พิมพ์ — คืน None ถ้าไม่มั่นใจ
///
/// 1. เคยจดโน้ตนี้เป๊ะๆ → หมวดที่ใช้บ่อยสุดกับโน้ตนี้ (ข้าม "other"/"other_in" ถ้ามีหมวดเฉพาะเจาะจงกว่า)
/// 2. โน้ตเก่าที่ขึ้นต้นด้วยคำนี้ หรือมีคำนี้อยู่ (อย่างน้อย 2 ตัวอักษร) → หมวดที่เจอบ่อยสุด
/// 3. คำที่รู้จัก (ข้ามถ้าเป็นชื่อบุคคลล้วนๆ เพื่อไม่ให้คำที่ซ่อนในชื่อคนพาเดาหมวดมั่ว)
pub fn category_for(note: &str, kind: Kind, txs: &[Tx]) -> Option<String> {
    let key = norm(note);
    if key.chars().count() < 2 {
        return None;
    }
    let tally = |pick: &dyn Fn(&str) -> bool| -> Option<String> {
        let mut c: HashMap<&str, u32> = HashMap::new();
        for t in txs.iter().filter(|t| t.kind == kind && !t.is_auto()) {
            if t.note.as_deref().is_some_and(|n| pick(&norm(n))) {
                *c.entry(t.category.as_str()).or_default() += 1;
            }
        }
        c.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|x| x.0.to_string())
    };
    if let Some(c) = tally(&|n| n == key) {
        return Some(c);
    }
    if let Some(c) = tally(&|n| n.starts_with(&key) || (key.chars().count() >= 3 && n.contains(&key))) {
        return Some(c);
    }
    if is_bare_person_name(&key) {
        return None;
    }
    let dict = match kind {
        Kind::Expense => WORDS,
        Kind::Income => INCOME_WORDS,
    };
    dict.iter()
        .flat_map(|(cat, words)| words.iter().filter(|w| word_matches(&key, w)).map(move |w| (*cat, w.chars().count())))
        .max_by_key(|x| x.1)
        .map(|x| x.0.to_string())
}

/// เดาหมวดสำหรับสลิปโอนเงิน/ใบเสร็จ (ลำดับความเชื่อถือ: บันทึกช่วยจำ memo > ชื่อร้าน/ผู้รับ > คำเดา AI > อื่นๆ)
/// ถ้าผู้รับเป็นชื่อบุคคลล้วนๆ และไม่มีบันทึกช่วยจำ จะไม่เชื่อคำเดาของ Vision AI (กันเลือกไอคอนมั่ว)
pub fn category_for_slip(
    merchant: Option<&str>,
    memo: Option<&str>,
    ai_category: Option<&str>,
    kind: Kind,
    txs: &[Tx],
) -> String {
    let fallback = crate::category::find_or_other(kind, "").id;
    let memo = memo.map(str::trim).filter(|s| !s.is_empty());
    let merchant = merchant.map(str::trim).filter(|s| !s.is_empty());

    if let Some(m) = memo {
        if let Some(c) = category_for(m, kind, txs) {
            if c != fallback {
                return c;
            }
        }
    }
    if let Some(m) = merchant {
        if let Some(c) = category_for(m, kind, txs) {
            if c != fallback {
                return c;
            }
        }
    }
    let bare_person = memo.is_none() && merchant.is_some_and(is_bare_person_name);
    if !bare_person {
        if let Some(raw) = ai_category.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(cat) = crate::category::find(kind, raw) {
                if cat.id != fallback {
                    return cat.id.to_string();
                }
            }
        }
    }
    fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    /// รายการที่จดตอน `hh:mm` เวลาไทย
    fn at(day: NaiveDate, hh: u32, mm: u32, amt: f64, cat: &str, note: &str) -> Tx {
        let utc = day.and_hms_opt(hh, mm, 0).unwrap() - Duration::hours(7);
        Tx { id: "x".into(), kind: Kind::Expense, amount: amt, category: cat.into(), note: Some(note.into()), date: day, created_at: Some(format!("{}Z", utc.format("%Y-%m-%dT%H:%M:%S"))), source_key: None }
    }

    fn life(today: NaiveDate) -> Vec<Tx> {
        let mut v = vec![];
        for i in 1..=28 {
            let day = today - Duration::days(i);
            if !weekend(day) {
                v.push(at(day, 8, 5, if i % 5 == 0 { 50.0 } else { 45.0 }, "drink", "กาแฟ"));
                v.push(at(day, 12, 20, 60.0, "food", "ข้าวมันไก่"));
            } else {
                v.push(at(day, 11, 0, 120.0, "food", "ชาบู"));
            }
        }
        v
    }

    #[test]
    fn guesses_by_time_of_day_and_kind_of_day() {
        let monday = d("2026-11-16");
        let txs = life(monday);
        // จันทร์ 8 โมง → กาแฟ ฿45 ก่อนอย่างอื่น
        let g = next(&txs, monday, 8 * 60, 420, 3);
        assert_eq!(g[0].note, "กาแฟ");
        assert_eq!((g[0].amount, g[0].category.as_str()), (45.0, "drink"));
        // เที่ยง → ข้าวมันไก่
        assert_eq!(next(&txs, monday, 12 * 60 + 15, 420, 1)[0].note, "ข้าวมันไก่");
        // เสาร์ 11 โมง → ชาบู
        assert_eq!(next(&txs, d("2026-11-21"), 11 * 60, 420, 1)[0].note, "ชาบู");
        // ตี 3 ไม่เคยจดอะไร → ไม่เสนอ
        assert!(next(&txs, monday, 3 * 60, 420, 3).is_empty());
        // จดกาแฟของวันนี้ไปแล้ว → ไม่เสนอซ้ำ
        let mut done = txs.clone();
        done.push(at(monday, 8, 1, 45.0, "drink", "กาแฟ"));
        assert!(next(&done, monday, 8 * 60 + 10, 420, 3).iter().all(|g| g.note != "กาแฟ"));
    }

    #[test]
    fn guesses_category_from_note() {
        let today = d("2026-11-16");
        let mut txs = life(today);
        txs.push(at(today, 9, 0, 89.0, "fun", "ชาบู")); // จดผิดครั้งเดียว ไม่ทำให้เดาผิด
        assert_eq!(category_for("กาแฟ", Kind::Expense, &txs).as_deref(), Some("drink"));
        assert_eq!(category_for("ชาบู", Kind::Expense, &txs).as_deref(), Some("food"));
        assert_eq!(category_for("ข้าวมัน", Kind::Expense, &txs).as_deref(), Some("food")); // ขึ้นต้นเหมือนของเก่า
        // ไม่เคยจด → ใช้คำที่รู้จัก
        assert_eq!(category_for("ชาไทยเย็น", Kind::Expense, &[]).as_deref(), Some("drink"));
        assert_eq!(category_for("ค่า BTS", Kind::Expense, &[]).as_deref(), Some("travel"));
        assert_eq!(category_for("Shopee รองเท้า", Kind::Expense, &[]).as_deref(), Some("shopping"));
        assert_eq!(category_for("ก", Kind::Expense, &[]), None);
        assert_eq!(category_for("อะไรก็ไม่รู้", Kind::Expense, &[]), None);
    }

    #[test]
    fn avoids_false_positives_on_thai_person_names_and_ascii_substrings() {
        // ชื่อบุคคลล้วนๆ ต้องไม่ชนคำย่อย 2 ตัว ("ชา", "ยา", "รถ", "นม", "ไก่", "เค้ก")
        for name in ["นายสมชาย ใจดี", "น.ส.อารยา สวัสดี", "นายสามารถ มั่นคง", "นายพนม วงศ์ดี", "น.ส.เค้ก ใจดี", "Mr. Somchai"] {
            assert!(is_bare_person_name(name), "{name} should be bare person name");
            assert_eq!(category_for(name, Kind::Expense, &[]), None, "{name} should not guess a category");
        }
        // ชื่อคนแต่มีระบุว่าจ่ายค่าอะไร → ต้องเดาได้
        assert!(!is_bare_person_name("นายสมชาย ค่าหอ"));
        assert_eq!(category_for("นายสมชาย ค่าหอ", Kind::Expense, &[]).as_deref(), Some("housing"));
        // ASCII word boundary: "steam" ไม่ใช่ "tea", "business" ไม่ใช่ "bus", "cabbage" ไม่ใช่ "bag"
        assert_eq!(category_for("Steam", Kind::Expense, &[]).as_deref(), Some("fun"));
        assert_eq!(category_for("Create Account", Kind::Expense, &[]), None);
        assert_eq!(category_for("Business Service", Kind::Expense, &[]), None);
        // คำเฉพาะของเครื่องดื่ม/ยา/เดินทางยังจับได้แม่น
        assert_eq!(category_for("ชานมไข่มุก", Kind::Expense, &[]).as_deref(), Some("drink"));
        assert_eq!(category_for("ค่ายาแก้ปวด", Kind::Expense, &[]).as_deref(), Some("health"));
        assert_eq!(category_for("ค่ารถเมล์", Kind::Expense, &[]).as_deref(), Some("travel"));
        assert_eq!(category_for("พันธุ์ไทย", Kind::Expense, &[]).as_deref(), Some("drink"));
    }

    #[test]
    fn slip_category_prioritizes_memo_and_blocks_ai_hallucination_for_person_transfers() {
        // โอนให้บุคคลโดยไม่มี memo: ไม่เชื่อ AI ที่เดามั่วเป็น "food"
        assert_eq!(category_for_slip(Some("นาย สมชาย ใจดี"), None, Some("food"), Kind::Expense, &[]), "other");
        // โอนให้บุคคลแต่มี memo บอกชัดว่าจ่ายอะไร: ใช้ memo เป็นหลัก
        assert_eq!(category_for_slip(Some("นาย สมชาย ใจดี"), Some("ค่าหอ"), Some("other"), Kind::Expense, &[]), "housing");
        assert_eq!(category_for_slip(Some("น.ส. อารยา ส"), Some("ชานมไข่มุก"), Some("health"), Kind::Expense, &[]), "drink");
        // ร้านค้าชัดเจน: เดาจากชื่อร้านได้ และถ้าไม่รู้จักร้านยอมรับ AI category
        assert_eq!(category_for_slip(Some("CAFE AMAZON 0412"), None, Some("other"), Kind::Expense, &[]), "drink");
        assert_eq!(category_for_slip(Some("XYZ Bistro"), None, Some("food"), Kind::Expense, &[]), "food");
        // รายรับตกกลับเป็น other_in
        assert_eq!(category_for_slip(Some("นาย สมชาย"), None, None, Kind::Income, &[]), "other_in");
        assert_eq!(category_for_slip(Some("บริษัท กขค"), Some("เงินเดือน"), None, Kind::Income, &[]), "salary");

        // Thai utility providers / phrases map to bills
        for note in ["ค่าไฟฟ้า", "กฟน", "กฟภ", "กปน", "กปภ", "ค่าน้ำประปา", "MEA", "PEA", "MWA", "PWA"] {
            assert_eq!(category_for(note, Kind::Expense, &[]).as_deref(), Some("bills"), "{note}");
        }
    }
}
