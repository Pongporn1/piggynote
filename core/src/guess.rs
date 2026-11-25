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

/// คำที่รู้จัก (ไทย/อังกฤษ) → หมวดรายจ่าย — ใช้เมื่อผู้ใช้ไม่เคยจดโน้ตนี้มาก่อน
const WORDS: &[(&str, &[&str])] = &[
    ("drink", &["กาแฟ", "ชา", "นม", "น้ำ", "โกโก้", "ลาเต้", "อเมริกาโน่", "สมูทตี้", "coffee", "tea", "latte", "boba", "starbucks", "amazon", "cafe"]),
    ("food", &["ข้าว", "ก๋วยเตี๋ยว", "ผัด", "แกง", "ต้ม", "ส้มตำ", "หมูกระทะ", "ชาบู", "บุฟเฟ่ต์", "พิซซ่า", "ไก่", "หมู", "อาหาร", "มื้อ", "กับข้าว", "เบอร์เกอร์", "lunch", "dinner", "breakfast", "rice", "noodle", "food", "kfc", "mcdonald"]),
    ("snack", &["ขนม", "เค้ก", "ไอติม", "ไอศกรีม", "ช็อก", "ลูกอม", "มันฝรั่ง", "เบเกอรี่", "โดนัท", "snack", "cake", "ice cream", "donut", "chips"]),
    ("travel", &["รถ", "bts", "mrt", "วิน", "แท็กซี่", "แกร็บ", "grab", "bolt", "taxi", "น้ำมัน", "ทางด่วน", "ตั๋ว", "เรือ", "รถเมล์", "bus", "train", "fuel", "gas"]),
    ("phone", &["เน็ต", "โทร", "ซิม", "เติมเงิน", "ais", "true", "dtac", "internet", "wifi"]),
    ("bills", &["ค่าไฟ", "ค่าน้ำ", "บิล", "electric", "water bill", "netflix", "spotify", "youtube", "icloud", "google one"]),
    ("housing", &["ค่าหอ", "ค่าห้อง", "ค่าเช่า", "rent", "หอพัก"]),
    ("health", &["ยา", "หมอ", "คลินิก", "โรงพยาบาล", "ทำฟัน", "pharmacy", "clinic", "hospital", "vitamin"]),
    ("fun", &["หนัง", "เกม", "คอนเสิร์ต", "คาราโอเกะ", "เที่ยว", "movie", "game", "steam", "concert"]),
    ("shopping", &["เสื้อ", "รองเท้า", "กระเป๋า", "shopee", "lazada", "ช้อป", "เครื่องสำอาง", "shirt", "shoes", "bag"]),
    ("education", &["หนังสือ", "ค่าเทอม", "คอร์ส", "เรียน", "ปากกา", "สมุด", "book", "course", "tuition"]),
    ("household", &["ผงซักฟอก", "สบู่", "แชมพู", "ทิชชู่", "ของใช้", "7-11", "เซเว่น", "lotus", "big c", "makro"]),
    ("gift", &["ของขวัญ", "วันเกิด", "ซอง", "gift", "birthday"]),
];

/// เดาหมวดจากโน้ตที่พิมพ์ — คืน None ถ้าไม่มั่นใจ
///
/// 1. เคยจดโน้ตนี้เป๊ะๆ → หมวดที่ใช้บ่อยสุดกับโน้ตนี้
/// 2. โน้ตเก่าที่ขึ้นต้นด้วยคำนี้ หรือมีคำนี้อยู่ (อย่างน้อย 2 ตัวอักษร) → หมวดที่เจอบ่อยสุด
/// 3. คำที่รู้จัก เช่น "ชา" → เครื่องดื่ม (เลือกคำที่ยาวสุดที่เจอ "ข้าวมันไก่" ชนะ "ไก่" ไม่ได้ แต่ทั้งคู่เป็นอาหาร)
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
    if kind != Kind::Expense {
        return None;
    }
    WORDS
        .iter()
        .flat_map(|(cat, words)| words.iter().filter(|w| key.contains(*w)).map(move |w| (*cat, w.chars().count())))
        .max_by_key(|x| x.1)
        .map(|x| x.0.to_string())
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
}
