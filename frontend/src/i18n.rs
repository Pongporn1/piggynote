//! สองภาษา ไทย/อังกฤษ + การจัดรูปแบบเงินและวันที่
//!
//! วิธีใช้: `tr(lang, "บันทึก", "Save")` — เขียนทั้งสองภาษาไว้ตรงที่ใช้เลย อ่านง่าย ไม่ต้องเปิดไฟล์แปลแยก

use chrono::{Datelike, NaiveDate};
use leptos::prelude::{ArcRwSignal, Get, Set};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Th,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Th => "th",
            Lang::En => "en",
        }
    }
    pub fn from_code(s: &str) -> Lang {
        if s == "en" { Lang::En } else { Lang::Th }
    }
}

/// เลือกข้อความตามภาษา
pub fn tr(l: Lang, th: &'static str, en: &'static str) -> &'static str {
    match l {
        Lang::Th => th,
        Lang::En => en,
    }
}

thread_local! {
    /// ซ่อนตัวเลขเงินอยู่ไหม (ตั้งจาก AppState::toggle_hide) — ใช้ ArcRwSignal เพื่ออัปเดตเฉพาะตัวเลขโดยไม่รีเมานต์ทั้งหน้า
    static HIDDEN: ArcRwSignal<bool> = ArcRwSignal::new(false);
}

pub fn set_hidden(b: bool) {
    HIDDEN.with(|h| h.set(b));
}

pub fn is_hidden() -> bool {
    HIDDEN.with(|h| h.get())
}

/// 1234.5 → "฿1,234.50", 60 → "฿60" (ถ้าซ่อนอยู่ → "฿•••")
pub fn money(v: f64) -> String {
    if is_hidden() {
        return "฿•••".into();
    }
    money_raw(v)
}

/// ยอดเงินตัวโตบนหน้าแรก: เศษสตางค์ตัวเล็กลง (เช่น ฿430<small>.07</small>) เพื่อให้ตัวเลขหลักตัวโตได้เต็มที่
/// คืน (HTML, ความกว้างโดยประมาณเป็น "จำนวนตัวอักษรขนาดเต็ม") — มีแต่ตัวเลข/สัญลักษณ์ ไม่มีข้อความจากผู้ใช้ จึงใส่เป็น HTML ได้ปลอดภัย
pub fn money_big(v: f64) -> (String, f64) {
    let s = money(v);
    match s.find('.') {
        Some(i) => {
            let (main, cents) = s.split_at(i);
            (format!("{main}<small class=\"cents\">{cents}</small>"), main.chars().count() as f64 + cents.chars().count() as f64 * 0.5)
        }
        None => (s.clone(), s.chars().count() as f64),
    }
}

/// แสดงตัวเลขจริงเสมอ (ใช้ในช่องกรอกตัวเลข)
pub fn money_raw(v: f64) -> String {
    if !v.is_finite() {
        return "฿0".into();
    }
    let cents = (v.abs() * 100.0).round() as i64;
    let neg = v < 0.0 && cents > 0;
    let (whole, frac) = (cents / 100, cents % 100);
    // ใส่ลูกน้ำทุกสามหลักจากขวา
    let digits = whole.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let frac = if frac == 0 { String::new() } else { format!(".{frac:02}") };
    format!("{}฿{out}{frac}", if neg { "-" } else { "" })
}

/// ย่อเลขสำหรับป้ายบนกราฟ: 1500 → "1.5k"
pub fn short_num(v: f64) -> String {
    if is_hidden() {
        return "•".into();
    }
    if !v.is_finite() {
        return "0".into();
    }
    if v >= 1000.0 {
        format!("{:.1}k", v / 1000.0).replace(".0k", "k")
    } else {
        format!("{}", v.round() as i64)
    }
}

const TH_MONTH: [&str; 12] = ["ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค."];
const EN_MONTH: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
// index 0 = จันทร์ (ตรงกับ chrono num_days_from_monday)
const TH_WD: [&str; 7] = ["จ.", "อ.", "พ.", "พฤ.", "ศ.", "ส.", "อา."];
const EN_WD: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const TH_WD_FULL: [&str; 7] = ["วันจันทร์", "วันอังคาร", "วันพุธ", "วันพฤหัสบดี", "วันศุกร์", "วันเสาร์", "วันอาทิตย์"];
const EN_WD_FULL: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// ชื่อเดือนเต็ม + ปี เช่น "ตุลาคม 2569" / "October 2026"
pub fn month_name(l: Lang, year: i32, month: u32) -> String {
    const TH: [&str; 12] = ["มกราคม", "กุมภาพันธ์", "มีนาคม", "เมษายน", "พฤษภาคม", "มิถุนายน", "กรกฎาคม", "สิงหาคม", "กันยายน", "ตุลาคม", "พฤศจิกายน", "ธันวาคม"];
    const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let i = (month.clamp(1, 12) - 1) as usize;
    match l {
        Lang::Th => format!("{} {}", TH[i], year + 543),
        Lang::En => format!("{} {}", EN[i], year),
    }
}

/// ชื่อเดือนแบบสั้น เช่น "ต.ค." / "Oct"
pub fn month_short(l: Lang, month: u32) -> &'static str {
    let i = (month.clamp(1, 12) - 1) as usize;
    match l {
        Lang::Th => TH_MONTH[i],
        Lang::En => EN_MONTH[i],
    }
}

pub fn weekday_short(l: Lang, i: usize) -> &'static str {
    match l { Lang::Th => TH_WD[i], Lang::En => EN_WD[i] }
}
pub fn weekday_full(l: Lang, i: usize) -> &'static str {
    match l { Lang::Th => TH_WD_FULL[i], Lang::En => EN_WD_FULL[i] }
}

/// "12 พ.ย." / "12 Nov"
pub fn date_short(l: Lang, d: NaiveDate) -> String {
    let m = d.month0() as usize;
    match l {
        Lang::Th => format!("{} {}", d.day(), TH_MONTH[m]),
        Lang::En => format!("{} {}", d.day(), EN_MONTH[m]),
    }
}

/// "พฤ. 12 พ.ย." / "Thu 12 Nov"
pub fn date_long(l: Lang, d: NaiveDate) -> String {
    let w = d.weekday().num_days_from_monday() as usize;
    format!("{} {}", weekday_short(l, w), date_short(l, d))
}

/// วันนี้ตามเวลาในเครื่องผู้ใช้ (เช่นเวลาไทย) — ไม่ใช้ UTC เพื่อไม่ให้ตี 1 กลายเป็นเมื่อวาน
pub fn today() -> NaiveDate {
    let now = js_sys::Date::new_0();
    NaiveDate::from_ymd_opt(now.get_full_year() as i32, now.get_month() + 1, now.get_date())
        .unwrap_or_default()
}

/// "ตอนนี้" สำหรับสมองหมู: วันที่ + นาทีของวัน + เขตเวลาของเครื่อง
pub fn clock() -> piggy_core::brain::Clock {
    let now = js_sys::Date::new_0();
    piggy_core::brain::Clock {
        today: today(),
        minute: now.get_hours() * 60 + now.get_minutes(),
        // getTimezoneOffset คืน "UTC − เวลาท้องถิ่น" เป็นนาที (ไทย = −420) → กลับเครื่องหมาย
        tz_offset_min: -(now.get_timezone_offset() as i32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn money_format() {
        assert_eq!(money(3000.0), "฿3,000");
        assert_eq!(money(1234567.5), "฿1,234,567.50");
        assert_eq!(money(-45.0), "-฿45");
        assert_eq!(money(0.0), "฿0");
        assert_eq!(short_num(1500.0), "1.5k");
        assert_eq!(short_num(2000.0), "2k");
        assert_eq!(money_raw(-0.001), "฿0");
        assert_eq!(money_raw(f64::NAN), "฿0");
        assert_eq!(money_raw(f64::INFINITY), "฿0");
        assert_eq!(short_num(f64::NAN), "0");
    }
}
