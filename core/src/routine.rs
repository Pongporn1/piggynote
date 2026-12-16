//! กิจวัตรการใช้เงิน — "รู้ใจ" จากสิ่งที่ผู้ใช้เคยจดเอง (คำนวณในเครื่องล้วน ไม่ใช้ AI)
//!
//! 1. **ลืมจดไหม** (`missing`): ของที่ปกติซื้อเกือบทุกวัน (ชนิดวันเดียวกัน) แต่วันนี้ยังไม่เห็น
//!    และเลยเวลาที่มักซื้อมาแล้ว → ถาม "ลืมจดข้าวเที่ยง ฿50 หรือเปล่า?"
//! 2. **จดให้เอง** (`steady`): ของที่ซื้อ "แทบทุกวัน ราคาเดิม" มาหลายสัปดาห์ → เสนอครั้งเดียวว่าให้จดให้อัตโนมัติไหม
//! 3. **เวลาที่มักจด** (`usual_log_minute`): ไว้ส่งแจ้งเตือนตอนที่ผู้ใช้สะดวกจริง แทนเวลาตายตัว
//!
//! "ชนิดวัน" = วันทำงาน หรือ วันหยุด (เสาร์–อาทิตย์และวันหยุดราชการ) — คนส่วนใหญ่ใช้เงินต่างกันชัดเจน

use crate::model::{Kind, Tx};
use chrono::{Datelike, Duration, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

/// ดูย้อนหลังกี่วัน
pub const WINDOW: i64 = 42;

/// กิจวัตรหนึ่งอย่าง (ของเดิม หมวดเดิม ในวันชนิดเดียวกัน)
#[derive(Debug, Clone, PartialEq)]
pub struct Habit {
    pub kind: Kind,
    pub note: String,
    pub category: String,
    /// ยอดที่น่าจะเป็น (ค่ากลางของ 5 ครั้งล่าสุด)
    pub amount: f64,
    /// วันหยุด (true) หรือ วันทำงาน (false)
    pub weekend: bool,
    /// เวลาที่มักจด (นาทีของวัน) — None = ไม่รู้ (จดย้อนหลังเป็นส่วนใหญ่)
    pub minute: Option<u32>,
    /// สัดส่วนวัน (ชนิดเดียวกัน) ที่ซื้อ ตั้งแต่ครั้งแรกที่เห็น — 1.0 = ซื้อทุกวัน
    pub rate: f64,
    /// จำนวนวันที่ซื้อ (ชนิดวันนี้)
    pub days: usize,
    /// ราคาแทบไม่เปลี่ยน (5 ครั้งล่าสุดห่างจากค่ากลางไม่เกิน 10%)
    pub steady_price: bool,
    /// เห็นครั้งแรกกี่วันก่อน
    pub age_days: i64,
}

impl Habit {
    /// กุญแจไว้จำว่าผู้ใช้ตอบอะไรกับกิจวัตรนี้ไปแล้ว
    pub fn key(&self) -> String {
        habit_key(self.kind, &self.note, &self.category, self.weekend)
    }
}

pub fn habit_key(kind: Kind, note: &str, category: &str, weekend: bool) -> String {
    let k = if kind == Kind::Income { "i" } else { "e" };
    format!("{k}|{}|{category}|{}", norm(note), if weekend { "we" } else { "wd" })
}

/// กิจวัตรที่ผู้ใช้อนุญาตให้ "จดให้เอง" (เก็บในโปรไฟล์ ใช้ได้ทุกเครื่อง)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoLog {
    pub key: String,
    pub kind: Kind,
    pub note: String,
    pub category: String,
    pub amount: f64,
    /// วันหยุด (true) หรือ วันทำงาน (false)
    pub weekend: bool,
    /// จดให้หลังเวลานี้ (นาทีของวัน) — ตั้งจากเวลาที่ผู้ใช้มักซื้อ + 30 นาที
    pub after: u32,
}

impl AutoLog {
    pub fn from_habit(h: &Habit) -> Self {
        AutoLog {
            key: h.key(),
            kind: h.kind,
            note: h.note.clone(),
            category: h.category.clone(),
            amount: h.amount,
            weekend: h.weekend,
            after: (h.minute.unwrap_or(12 * 60) + 30).min(23 * 60),
        }
    }
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

pub fn is_weekend(d: NaiveDate) -> bool {
    d.weekday().num_days_from_monday() >= 5 || crate::brain::is_holiday(d)
}

/// เวลาที่กดจด (นาทีของวัน ตามเวลาท้องถิ่น) — เฉพาะที่จดวันเดียวกับวันที่ซื้อ (จดย้อนหลังไม่ใช่เวลาซื้อ)
pub fn minute_of(t: &Tx, tz_offset_min: i32) -> Option<u32> {
    let at = chrono::DateTime::parse_from_rfc3339(t.created_at.as_deref()?).ok()?;
    let local = at.naive_utc() + Duration::minutes(tz_offset_min as i64);
    (local.date() == t.date).then(|| local.hour() * 60 + local.minute())
}

fn median_u32(mut v: Vec<u32>) -> Option<u32> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(v[v.len() / 2])
}

/// รายการที่ใช้เรียนรู้: จดเอง (ไม่นับรายการประจำที่ลงอัตโนมัติ) ภายใน WINDOW วันก่อนวันนี้
/// วันนี้ไม่นับ — วันนี้คือวันที่กำลังถามว่า "ลืมจดไหม"
fn learn_from(txs: &[Tx], today: NaiveDate) -> impl Iterator<Item = &Tx> {
    let from = today - Duration::days(WINDOW);
    txs.iter().filter(move |t| !t.is_auto() && t.date >= from && t.date < today)
}

/// กิจวัตรทั้งหมดของ "ชนิดวัน" ที่ระบุ — เรียงจากสม่ำเสมอที่สุด
///
/// - ต้องเห็นอย่างน้อย 4 วัน (ของชนิดวันนั้น)
/// - rate = วันที่ซื้อ ÷ วันชนิดเดียวกันทั้งหมดตั้งแต่ครั้งแรกที่เห็น (ไม่นับวันที่ไม่มีข้อมูลเลย
///   เพราะวันที่ไม่ได้จดอะไรเลยอาจเป็นวันที่ลืมจด ไม่ใช่วันที่ไม่ได้ซื้อ — ยกเว้นวันที่ผู้ใช้ยืนยันว่าไม่ได้ใช้เงิน)
pub fn habits(txs: &[Tx], today: NaiveDate, weekend: bool, tz_offset_min: i32, no_spend: &[NaiveDate]) -> Vec<Habit> {
    // วันที่ "มีข้อมูล" = มีรายการที่จดเองอย่างน้อยหนึ่งรายการ หรือยืนยันว่าไม่ได้ใช้เงิน
    let mut active: BTreeSet<NaiveDate> = learn_from(txs, today).filter(|t| t.kind == Kind::Expense).map(|t| t.date).collect();
    active.extend(no_spend.iter().copied().filter(|d| *d < today && *d >= today - Duration::days(WINDOW)));
    active.retain(|d| is_weekend(*d) == weekend);

    struct G<'a> {
        kind: Kind,
        note: &'a str,
        category: &'a str,
        hits: Vec<&'a Tx>,
    }
    let mut groups: HashMap<(Kind, String, &str), G> = HashMap::new();
    for t in learn_from(txs, today).filter(|t| is_weekend(t.date) == weekend) {
        let Some(note) = t.note.as_deref().filter(|n| !n.trim().is_empty()) else { continue };
        groups
            .entry((t.kind, norm(note), t.category.as_str()))
            .or_insert_with(|| G { kind: t.kind, note: note.trim(), category: &t.category, hits: vec![] })
            .hits
            .push(t);
    }
    let mut out: Vec<Habit> = groups
        .into_values()
        .filter_map(|g| {
            let days: BTreeSet<NaiveDate> = g.hits.iter().map(|t| t.date).collect();
            if days.len() < 4 {
                return None;
            }
            let first = *days.iter().next()?;
            let possible = active.iter().filter(|d| **d >= first).count().max(days.len());
            let rate = days.len() as f64 / possible as f64;
            let mut recent: Vec<&&Tx> = g.hits.iter().collect();
            recent.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
            let mut last5: Vec<f64> = recent.iter().take(5).map(|t| t.amount).collect();
            last5.sort_by(|a, b| a.total_cmp(b));
            let amount = last5[last5.len() / 2];
            let steady_price = last5.len() >= 4 && last5.iter().all(|a| (a - amount).abs() <= amount * 0.1 + 0.001);
            let minute = {
                let stamped: Vec<u32> = g.hits.iter().filter_map(|t| minute_of(t, tz_offset_min)).collect();
                // ต้องรู้เวลาจากอย่างน้อยครึ่งหนึ่งของครั้งที่ซื้อ ไม่งั้นถือว่าไม่รู้
                if stamped.len() * 2 >= g.hits.len() { median_u32(stamped) } else { None }
            };
            Some(Habit {
                kind: g.kind,
                note: g.note.to_string(),
                category: g.category.to_string(),
                amount,
                weekend,
                minute,
                rate,
                days: days.len(),
                steady_price,
                age_days: (today - first).num_days(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.rate.total_cmp(&a.rate).then(b.days.cmp(&a.days)).then(a.note.cmp(&b.note)));
    out
}

/// ถูกจดไปแล้ววันนี้ไหม (โน้ตเดียวกัน ไม่สนตัวพิมพ์เล็กใหญ่)
fn logged_today(txs: &[Tx], today: NaiveDate, kind: Kind, note: &str) -> bool {
    let n = norm(note);
    txs.iter().any(|t| t.date == today && t.kind == kind && t.note.as_deref().is_some_and(|x| norm(x) == n))
}

/// วันนี้ "น่าจะลืมจด" อะไร — สูงสุด `limit` อย่าง
///
/// - ปกติซื้ออย่างน้อย 60% ของวันชนิดเดียวกัน
/// - เลยเวลาที่มักซื้อมาแล้ว 1 ชั่วโมง (ไม่รู้เวลา → ถามหลัง 2 ทุ่ม)
/// - วันนี้ยังไม่ได้จด และผู้ใช้ยังไม่ได้ตอบว่า "วันนี้ไม่ได้ซื้อ" (`answered` = กุญแจที่ตอบไปแล้ววันนี้)
/// - วันนี้ยืนยันว่าไม่ได้ใช้เงิน → ไม่ถาม
pub fn missing(txs: &[Tx], today: NaiveDate, minute: u32, tz_offset_min: i32, no_spend: &[NaiveDate], answered: &[String], limit: usize) -> Vec<Habit> {
    if no_spend.contains(&today) {
        return vec![];
    }
    let mut out: Vec<Habit> = habits(txs, today, is_weekend(today), tz_offset_min, no_spend)
        .into_iter()
        .filter(|h| h.kind == Kind::Expense && h.rate >= 0.6)
        .filter(|h| minute >= h.minute.map(|m| m + 60).unwrap_or(20 * 60))
        .filter(|h| !logged_today(txs, today, h.kind, &h.note))
        .filter(|h| !answered.contains(&h.key()))
        .collect();
    out.truncate(limit);
    out
}

/// กิจวัตรที่ "สม่ำเสมอมาก" พอจะเสนอให้จดให้อัตโนมัติ (ยังไม่เคยเสนอ/ตั้งไว้)
///
/// ต้องซื้อ ≥ 85% ของวันชนิดเดียวกัน, อย่างน้อย 8 วัน, เห็นมาแล้ว ≥ 3 สัปดาห์, ราคาแทบไม่เปลี่ยน และรู้เวลาที่มักซื้อ
pub fn steady(txs: &[Tx], today: NaiveDate, tz_offset_min: i32, no_spend: &[NaiveDate], skip: &[String]) -> Option<Habit> {
    [false, true]
        .into_iter()
        .flat_map(|we| habits(txs, today, we, tz_offset_min, no_spend))
        .filter(|h| h.kind == Kind::Expense && h.rate >= 0.85 && h.days >= 8 && h.age_days >= 21 && h.steady_price && h.minute.is_some())
        .find(|h| !skip.contains(&h.key()))
}

/// รายการที่ถึงเวลา "จดให้เอง" วันนี้ (ยังไม่ได้จด ไม่ได้บอกว่าวันนี้ไม่ซื้อ และไม่ใช่วันที่ยืนยันว่าไม่ได้ใช้เงิน)
pub fn due_autos<'a>(autos: &'a [AutoLog], txs: &[Tx], today: NaiveDate, minute: u32, no_spend: &[NaiveDate], skipped_today: &[String]) -> Vec<&'a AutoLog> {
    if no_spend.contains(&today) {
        return vec![];
    }
    let we = is_weekend(today);
    autos
        .iter()
        .filter(|a| a.weekend == we && minute >= a.after)
        .filter(|a| !skipped_today.contains(&a.key))
        .filter(|a| !logged_today(txs, today, a.kind, &a.note))
        .collect()
}

/// เวลาที่ผู้ใช้มักจด "รายการสุดท้ายของวัน" (นาทีของวัน) — ไว้ส่งแจ้งเตือนตอนที่สะดวกจริง
/// ต้องมีอย่างน้อย 5 วันที่รู้เวลา ไม่งั้น None (ใช้เวลาเริ่มต้นไปก่อน)
pub fn usual_log_minute(txs: &[Tx], today: NaiveDate, tz_offset_min: i32) -> Option<u32> {
    let from = today - Duration::days(30);
    let mut last: HashMap<NaiveDate, u32> = HashMap::new();
    for t in txs.iter().filter(|t| !t.is_auto() && t.date >= from && t.date < today) {
        if let Some(m) = minute_of(t, tz_offset_min) {
            let e = last.entry(t.date).or_insert(m);
            *e = (*e).max(m);
        }
    }
    if last.len() < 5 {
        return None;
    }
    median_u32(last.into_values().collect())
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

    /// 5 สัปดาห์: วันทำงาน กาแฟ 8:05 ฿45 ทุกวัน · ข้าวมันไก่ 12:20 (ขาดบ้าง ราคาไม่คงที่) · จดสรุปตอน 21:30
    /// วันหยุด ชาบู 11 โมง บางวัน
    fn life(today: NaiveDate) -> Vec<Tx> {
        let mut v = vec![];
        for i in 1..=35 {
            let day = today - Duration::days(i);
            if !is_weekend(day) {
                v.push(at(day, 8, 5, 45.0, "drink", "กาแฟ"));
                if i % 4 != 0 {
                    v.push(at(day, 12, 20, if i % 3 == 0 { 55.0 } else { 60.0 }, "food", "ข้าวมันไก่"));
                }
                v.push(at(day, 21, 30, 20.0, "snack", if i % 2 == 0 { "ขนม" } else { "ไอติม" }));
            } else if i % 2 == 0 {
                v.push(at(day, 11, 0, 299.0, "food", "ชาบู"));
            }
        }
        v
    }

    #[test]
    fn finds_daily_habits_per_kind_of_day() {
        let wed = d("2026-11-18");
        let h = habits(&life(wed), wed, false, 420, &[]);
        let coffee = h.iter().find(|h| h.note == "กาแฟ").unwrap();
        assert!((coffee.rate - 1.0).abs() < 1e-9 && coffee.steady_price);
        assert_eq!((coffee.amount, coffee.minute), (45.0, Some(8 * 60 + 5)));
        let rice = h.iter().find(|h| h.note == "ข้าวมันไก่").unwrap();
        assert!(rice.rate > 0.6 && rice.rate < 0.85, "{}", rice.rate);
        // ชาบูเป็นของวันหยุด ไม่ใช่กิจวัตรวันทำงาน
        assert!(h.iter().all(|h| h.note != "ชาบู"));
        assert!(habits(&life(wed), wed, true, 420, &[]).iter().any(|h| h.note == "ชาบู"));
    }

    #[test]
    fn asks_about_forgotten_items_only_after_their_usual_time() {
        let wed = d("2026-11-18");
        let txs = life(wed);
        // 8 โมงครึ่ง ยังไม่ถึงเวลาถาม (ปกติซื้อ 8:05 + รอ 1 ชั่วโมง)
        assert!(missing(&txs, wed, 8 * 60 + 30, 420, &[], &[], 3).is_empty());
        // 10 โมง ยังไม่เห็นกาแฟ → ถาม
        let m = missing(&txs, wed, 10 * 60, 420, &[], &[], 3);
        assert_eq!(m.iter().map(|h| h.note.as_str()).collect::<Vec<_>>(), vec!["กาแฟ"]);
        // บ่ายสอง → ถามทั้งกาแฟและข้าว (ข้าวซื้อ 75% ของวัน)
        let m = missing(&txs, wed, 14 * 60, 420, &[], &[], 3);
        assert_eq!(m.len(), 2);
        // จดกาแฟแล้ว → ไม่ถามกาแฟ
        let mut done = txs.clone();
        done.push(at(wed, 8, 0, 45.0, "drink", "กาแฟ"));
        assert!(missing(&done, wed, 14 * 60, 420, &[], &[], 3).iter().all(|h| h.note != "กาแฟ"));
        // ตอบไปแล้วว่าวันนี้ไม่ได้ซื้อ → ไม่ถามซ้ำ
        let key = m[0].key();
        assert!(missing(&txs, wed, 14 * 60, 420, &[], std::slice::from_ref(&key), 3).iter().all(|h| h.key() != key));
        // วันนี้ยืนยันว่าไม่ได้ใช้เงิน → ไม่ถามอะไรเลย
        assert!(missing(&txs, wed, 14 * 60, 420, &[wed], &[], 3).is_empty());
        // ขนม/ไอติมสลับกัน ไม่มีอันไหนถึง 60% → ไม่ถาม
        assert!(missing(&txs, wed, 23 * 60, 420, &[], &[], 5).iter().all(|h| h.category != "snack"));
    }

    #[test]
    fn offers_auto_logging_only_for_very_steady_habits() {
        let wed = d("2026-11-18");
        let txs = life(wed);
        let s = steady(&txs, wed, 420, &[], &[]).unwrap();
        assert_eq!((s.note.as_str(), s.amount, s.weekend), ("กาแฟ", 45.0, false));
        // ปฏิเสธแล้ว → ไม่เสนอซ้ำ (ข้าวราคาไม่คงที่และซื้อไม่ทุกวัน → ไม่เสนอ)
        assert!(steady(&txs, wed, 420, &[], &[s.key()]).is_none());
        // ข้อมูลแค่สัปดาห์เดียว → ยังไม่เสนอ
        let short: Vec<Tx> = txs.iter().filter(|t| t.date >= wed - Duration::days(7)).cloned().collect();
        assert!(steady(&short, wed, 420, &[], &[]).is_none());

        let auto = AutoLog::from_habit(&s);
        assert_eq!(auto.after, 8 * 60 + 35);
        let autos = vec![auto.clone()];
        assert!(due_autos(&autos, &txs, wed, 8 * 60, &[], &[]).is_empty());
        assert_eq!(due_autos(&autos, &txs, wed, 9 * 60, &[], &[]).len(), 1);
        // วันหยุดไม่จด กาแฟของวันทำงาน
        assert!(due_autos(&autos, &txs, d("2026-11-21"), 9 * 60, &[], &[]).is_empty());
        // จดเองแล้ว / บอกว่าวันนี้ไม่ซื้อ → ไม่จดซ้ำ
        let mut done = txs.clone();
        done.push(at(wed, 8, 0, 50.0, "drink", "กาแฟ"));
        assert!(due_autos(&autos, &done, wed, 9 * 60, &[], &[]).is_empty());
        assert!(due_autos(&autos, &txs, wed, 9 * 60, &[], std::slice::from_ref(&auto.key)).is_empty());
    }

    #[test]
    fn learns_when_the_user_usually_logs() {
        let wed = d("2026-11-18");
        assert_eq!(usual_log_minute(&life(wed), wed, 420), Some(21 * 60 + 30));
        assert_eq!(usual_log_minute(&[], wed, 420), None);
    }
}
