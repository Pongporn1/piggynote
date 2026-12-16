//! คุณฮูกค้นแฟ้ม: "วันที่ 3 พ.ย. ใช้ไปเท่าไหร่" / "ตุลาคมปีนี้" / "ปี 2568" → ยอดของช่วงนั้น
//!
//! แปลงคำถามเป็นช่วงวันที่ในเครื่อง (ไม่ใช้ AI → เร็ว แม่นยำ ใช้ได้แม้ไม่มีเน็ต)
//! แล้วสรุปยอดจากรายการจริง พร้อมรายการประกอบให้เปิดดู
//!
//! รองรับ: วันนี้ / เมื่อวาน / เมื่อวานซืน / อาทิตย์นี้ / อาทิตย์ที่แล้ว / เดือนนี้ / เดือนที่แล้ว / ปีนี้ / ปีที่แล้ว
//!        ชื่อเดือนไทยเต็ม-ย่อ-อังกฤษ, ปี พ.ศ. หรือ ค.ศ., "วันที่ 5", "5 พ.ย.", 5/11, 5/11/2568, 2026-11-05

use crate::{cash, category, Kind, Tx};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Day(NaiveDate),
    /// วันจันทร์ถึงวันอาทิตย์
    Week(NaiveDate),
    Month(i32, u32),
    Year(i32),
}

impl Span {
    /// วันแรก, วันสุดท้าย (รวม)
    pub fn bounds(self) -> (NaiveDate, NaiveDate) {
        match self {
            Span::Day(d) => (d, d),
            Span::Week(mon) => (mon, mon + Duration::days(6)),
            Span::Month(y, m) => {
                let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(NaiveDate::MIN);
                let next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) };
                (first, next.map(|n| n - Duration::days(1)).unwrap_or(first))
            }
            Span::Year(y) => (
                NaiveDate::from_ymd_opt(y, 1, 1).unwrap_or(NaiveDate::MIN),
                NaiveDate::from_ymd_opt(y, 12, 31).unwrap_or(NaiveDate::MIN),
            ),
        }
    }
}

const TH_MONTHS: [&str; 12] = ["มกราคม", "กุมภาพันธ์", "มีนาคม", "เมษายน", "พฤษภาคม", "มิถุนายน", "กรกฎาคม", "สิงหาคม", "กันยายน", "ตุลาคม", "พฤศจิกายน", "ธันวาคม"];
const TH_SHORT: [&str; 12] = ["ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค."];
const EN_MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

fn is_thai_letter(c: char) -> bool {
    ('\u{0E01}'..='\u{0E4E}').contains(&c)
}

fn is_may_modal(words: &[&str], idx: usize) -> bool {
    let prev = idx.checked_sub(1).and_then(|i| words.get(i).copied());
    let next = words.get(idx + 1).copied();
    if matches!(prev, Some("in" | "for" | "during" | "of" | "since" | "from" | "on")) {
        return false;
    }
    matches!(
        next,
        Some("i" | "we" | "you" | "he" | "she" | "they" | "it" | "there" | "not" | "be" | "have" | "get" | "need" | "want" | "buy")
    ) || matches!(prev, Some("i" | "we" | "you" | "he" | "she" | "they" | "it" | "that" | "which" | "who"))
}

/// หาเดือนจากชื่อ (ไทยเต็ม / ย่อมีหรือไม่มีจุด / อังกฤษเต็ม / อังกฤษ 3 ตัว)
fn find_month(q: &str) -> Option<u32> {
    for (i, m) in TH_MONTHS.iter().enumerate() {
        if q.contains(m) {
            return Some(i as u32 + 1);
        }
    }
    // ย่อแบบไม่มีจุดต้องเช็กทีหลัง และกันไม่ให้ติดกับอักษรไทยข้างหน้า/หลัง (เช่น "มีค่าใช้จ่าย", "มีคน")
    for (i, m) in TH_SHORT.iter().enumerate() {
        if q.contains(m) {
            return Some(i as u32 + 1);
        }
        let bare = m.replace('.', "");
        if bare.chars().count() >= 3 {
            for (idx, _) in q.match_indices(&bare) {
                let before_th = q[..idx].chars().next_back().is_some_and(is_thai_letter);
                let after_th = q[idx + bare.len()..].chars().next().is_some_and(is_thai_letter);
                if !before_th && !after_th {
                    return Some(i as u32 + 1);
                }
            }
        }
    }
    let words: Vec<&str> = q.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).collect();
    for (i, m) in EN_MONTHS.iter().enumerate() {
        for (wi, w) in words.iter().enumerate() {
            if (*w == *m || (w.len() == 3 && *w == &m[..3])) && !(i == 4 && is_may_modal(&words, wi)) {
                return Some(i as u32 + 1);
            }
        }
    }
    None
}

fn to_ascii_digits(q: &str) -> String {
    q.chars()
        .map(|c| match c {
            '๐'..='๙' => char::from_digit(c as u32 - '๐' as u32, 10).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// ตัวเลขทั้งหมดในข้อความ (ดัชนีอ้างอิงสตริง ASCII `digits`)
fn numbers_ascii(digits: &str) -> Vec<(usize, u32, usize)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut start = 0;
    for (i, c) in digits.char_indices() {
        if c.is_ascii_digit() {
            if cur.is_empty() {
                start = i;
            }
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse() {
                out.push((start, n, cur.len()));
            }
            cur.clear();
        }
    }
    if let Ok(n) = cur.parse() {
        out.push((start, n, cur.len()));
    }
    out
}

fn is_money_or_count(digits: &str, start: usize, len: usize) -> bool {
    let before = digits[..start].trim_end();
    if before.ends_with('฿') {
        return true;
    }
    let after = digits[start + len..].trim_start();
    const SUFFIXES: [&str; 26] = [
        "บาท", "บ.", "baht", "thb", "฿", "มื้อ", "แก้ว", "ครั้ง", "ชิ้น", "รายการ", "คน", "อัน", "ขวด", "จาน",
        "ชาม", "ชุด", "ถ้วย", "กล่อง", "ใบ", "เครื่อง", "times", "meals", "meal", "cups", "cup", "items",
    ];
    SUFFIXES.iter().any(|s| after.starts_with(s))
}

/// ปี: 4 หลัก (พ.ศ. > 2400 → ลบ 543)
fn as_year(n: u32) -> Option<i32> {
    match n {
        2400..=2700 => Some(n as i32 - 543),
        1900..=2399 => Some(n as i32),
        _ => None,
    }
}

/// แปลงคำถามเป็นช่วงวันที่ — None ถ้าไม่มีอะไรบอกเวลาเลย
pub fn parse(question: &str, today: NaiveDate) -> Option<Span> {
    let q = question.trim().to_lowercase();
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let has = |ws: &[&str]| ws.iter().any(|w| q.contains(w));

    // 1) คำเรียกช่วงเวลา
    if has(&["เมื่อวานซืน", "day before yesterday"]) {
        return Some(Span::Day(today - Duration::days(2)));
    }
    if has(&["เมื่อวาน", "yesterday"]) {
        return Some(Span::Day(today - Duration::days(1)));
    }
    if has(&["วันนี้", "today"]) {
        return Some(Span::Day(today));
    }
    if has(&["อาทิตย์ที่แล้ว", "อาทิตย์ก่อน", "สัปดาห์ที่แล้ว", "สัปดาห์ก่อน", "last week"]) {
        return Some(Span::Week(monday - Duration::days(7)));
    }
    if has(&["อาทิตย์นี้", "สัปดาห์นี้", "this week"]) {
        return Some(Span::Week(monday));
    }

    // 2) วันที่แบบตัวเลข: 2026-11-05 / 5/11/2568 / 5/11
    let digits_only = to_ascii_digits(&q);
    let nums = numbers_ascii(&digits_only);
    let has_date_cue = has(&["วันที่", "วัน ที่"]);
    for sep in ['-', '/', '.'] {
        let parts: Vec<&str> = digits_only
            .split(|c: char| !(c.is_ascii_digit() || c == sep))
            .filter(|p| p.contains(sep))
            .collect();
        for p in parts {
            if sep == '-' && p == "7-11" && !has_date_cue {
                continue;
            }
            let v: Vec<u32> = p.split(sep).filter_map(|x| x.parse().ok()).collect();
            let date = match (sep, v.as_slice()) {
                (_, [y, m, d]) if *y > 31 => as_year(*y).and_then(|y| NaiveDate::from_ymd_opt(y, *m, *d)),
                (_, [d, m, y]) => as_year(*y).and_then(|y| NaiveDate::from_ymd_opt(y, *m, *d)),
                // "1.5" ปะปนกับเงินทศนิยม ("งบ 1.5 บาท", "ใช้ไป 2.11") — คนไทยเขียนวันที่แบบจุดสองชุดแทบไม่มี
                // จึงรับเฉพาะแบบมีปีครบ (5.11.2568) ส่วนสองชุดให้เป็นเงิน ไม่ตีความเป็นวัน
                ('.', _) => None,
                (_, [29, 2]) => (0..=4).find_map(|back| {
                    NaiveDate::from_ymd_opt(today.year() - back, 2, 29).filter(|x| *x <= today)
                }),
                (_, [d, m]) if *m <= 12 => {
                    let mut dt = NaiveDate::from_ymd_opt(today.year(), *m, *d);
                    if dt.is_some_and(|x| x > today) {
                        dt = NaiveDate::from_ymd_opt(today.year() - 1, *m, *d);
                    }
                    dt
                }
                _ => None,
            };
            if let Some(d) = date {
                return Some(Span::Day(d));
            }
        }
    }

    // 3) ชื่อเดือน + ปี + วันที่
    let year = nums.iter().find_map(|(pos, n, len)| {
        (*len == 4 && !is_money_or_count(&digits_only, *pos, *len)).then(|| as_year(*n)).flatten()
    });
    let rel_year = if has(&["ปีที่แล้ว", "ปีก่อน", "last year"]) {
        Some(today.year() - 1)
    } else if has(&["ปีนี้", "this year"]) {
        Some(today.year())
    } else {
        None
    };
    let explicit_month = find_month(&q);
    let month = explicit_month.or_else(|| {
        if has(&["เดือนที่แล้ว", "เดือนก่อน", "last month"]) {
            Some(if today.month() == 1 { 12 } else { today.month() - 1 })
        } else if has(&["เดือนนี้", "this month"]) {
            Some(today.month())
        } else {
            None
        }
    });
    let last_month_jan = has(&["เดือนที่แล้ว", "เดือนก่อน", "last month"]) && today.month() == 1 && explicit_month.is_none();
    let day = if explicit_month.is_some() || has(&["วันที่", "วัน ที่", "the "]) || q.trim().chars().all(|c| c.is_ascii_digit() || c.is_whitespace()) {
        nums.iter().find_map(|(pos, n, len)| {
            (*len <= 2 && (1..=31).contains(n) && !is_money_or_count(&digits_only, *pos, *len)).then_some(*n)
        })
    } else {
        None
    };

    if let Some(m) = month {
        // ไม่บอกปี: ใช้ปีนี้ ถ้าเดือนนั้นยังมาไม่ถึง ใช้ปีที่แล้ว
        let y = year.or(rel_year).unwrap_or_else(|| {
            if last_month_jan || m > today.month() { today.year() - 1 } else { today.year() }
        });
        if let Some(d) = day {
            if let Some(dt) = NaiveDate::from_ymd_opt(y, m, d) {
                return Some(Span::Day(dt));
            }
            if m == 2 && d == 29 && year.is_none() && rel_year.is_none() {
                if let Some(dt) = (1..=4).find_map(|back| NaiveDate::from_ymd_opt(y - back, 2, 29)) {
                    return Some(Span::Day(dt));
                }
            }
            return None;
        }
        return Some(Span::Month(y, m));
    }
    if let Some(y) = year.or(rel_year) {
        return Some(Span::Year(y));
    }
    // "วันที่ 5" อย่างเดียว → วันที่ 5 ของเดือนนี้ (ถ้ายังไม่ถึง = เดือนที่แล้ว)
    if has(&["วันที่", "วัน ที่", "the "]) || q.trim().chars().all(|c| c.is_ascii_digit() || c.is_whitespace()) {
        if let Some(d) = day {
            let mut dt = NaiveDate::from_ymd_opt(today.year(), today.month(), d);
            if dt.is_none_or(|x| x > today) {
                let (py, pm) = if today.month() == 1 { (today.year() - 1, 12) } else { (today.year(), today.month() - 1) };
                dt = NaiveDate::from_ymd_opt(py, pm, d);
            }
            return dt.map(Span::Day);
        }
    }
    None
}

/// สรุปยอดของช่วงหนึ่ง
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub span: Span,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub spent: f64,
    pub income: f64,
    pub count: usize,
    /// วันที่มีรายจ่าย
    pub active_days: usize,
    /// ใช้เฉลี่ยต่อวัน (นับถึงวันนี้ถ้าช่วงยังไม่จบ)
    pub per_day: f64,
    /// หมวดที่ใช้มากสุด (id หมวด, ยอด) เรียงมากไปน้อย
    pub top: Vec<(String, f64)>,
    /// รายจ่ายก้อนใหญ่สุด
    pub biggest: Option<Tx>,
    /// รายการทั้งหมดในช่วง (ใหม่ → เก่า)
    pub items: Vec<Tx>,
}

pub fn report(txs: &[Tx], span: Span, today: NaiveDate) -> Report {
    let (from, to) = span.bounds();
    let upper = if from <= today { to.min(today) } else { to };
    let mut items: Vec<Tx> = txs.iter().filter(|t| t.date >= from && t.date <= upper).cloned().collect();
    items.sort_by_key(|a| std::cmp::Reverse(a.date));
    let spent_c: i64 = items.iter().filter(|t| t.kind == Kind::Expense).map(|t| cash::satang(t.amount)).sum();
    let income_c: i64 = items.iter().filter(|t| t.kind == Kind::Income).map(|t| cash::satang(t.amount)).sum();
    let mut by_cat = BTreeMap::<String, i64>::new();
    for t in items.iter().filter(|t| t.kind == Kind::Expense) {
        *by_cat.entry(t.category.clone()).or_default() += cash::satang(t.amount);
    }
    let mut top: Vec<(String, i64)> = by_cat.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let days: std::collections::BTreeSet<NaiveDate> = items.iter().filter(|t| t.kind == Kind::Expense).map(|t| t.date).collect();
    let end = to.min(today);
    let span_days = if end >= from { (end - from).num_days() + 1 } else { 0 };
    let biggest = items.iter().filter(|t| t.kind == Kind::Expense).max_by_key(|t| cash::satang(t.amount)).cloned();
    Report {
        span,
        from,
        to,
        spent: cash::baht(spent_c),
        income: cash::baht(income_c),
        count: items.len(),
        active_days: days.len(),
        per_day: if span_days > 0 { cash::baht(spent_c) / span_days as f64 } else { 0.0 },
        top: top.into_iter().take(4).map(|(c, a)| (c, cash::baht(a))).collect(),
        biggest,
        items,
    }
}

/// ชื่อหมวดสำหรับแสดงผล
pub fn cat_label(id: &str, th: bool) -> &'static str {
    let c = category::find_or_other(Kind::Expense, id);
    if th { c.th } else { c.en }
}

/// ข้อเท็จจริงของเดือนหนึ่ง (เทียบเดือนก่อน) ให้ AI เล่าเป็นเรื่องราว — ตัวเลขทุกตัวคิดที่นี่ AI ห้ามคิดเอง
/// None ถ้าเดือนนั้นไม่มีรายการเลย
pub fn month_facts(txs: &[Tx], y: i32, m: u32, today: NaiveDate, th: bool) -> Option<String> {
    if !(1..=12).contains(&m) {
        return None;
    }
    let cur = report(txs, Span::Month(y, m), today);
    if cur.count == 0 || cur.from > today {
        return None;
    }
    let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let prev = report(txs, Span::Month(py, pm), today);
    let b = |v: f64| format!("{v:.0}");
    let finished = cur.to < today;
    let days = ((cur.to.min(today) - cur.from).num_days() + 1).max(1);
    let mut f = vec![
        format!("month={y}-{m:02} ({})", if finished { "complete month" } else { "in progress, so far" }),
        format!("days_counted={days}"),
        format!("spent={} income={} saved={}", b(cur.spent), b(cur.income), b(cur.income - cur.spent)),
        format!("avg_spent_per_day={}", b(cur.per_day)),
        format!("days_with_no_spending={}", days as usize - cur.active_days.min(days as usize)),
    ];
    if prev.count > 0 {
        f.push(format!("previous_month: spent={} income={} avg_per_day={}", b(prev.spent), b(prev.income), b(prev.per_day)));
        if prev.per_day > 0.0 {
            f.push(format!("avg_per_day_change_pct={:+.0}", (cur.per_day - prev.per_day) / prev.per_day * 100.0));
        }
    } else {
        f.push("previous_month: no data".into());
    }
    let cats = |r: &Report| r.top.iter().map(|(c, a)| format!("{}={}", cat_label(c, th), b(*a))).collect::<Vec<_>>().join(", ");
    f.push(format!("top_categories: {}", cats(&cur)));
    if prev.count > 0 {
        f.push(format!("previous_top_categories: {}", cats(&prev)));
    }
    // ของที่ซื้อบ่อย (ตามชื่อในโน้ต) เดือนนี้ vs เดือนก่อน
    let items = |r: &Report| {
        let mut m: BTreeMap<String, (u32, i64)> = BTreeMap::new();
        for t in r.items.iter().filter(|t| t.kind == Kind::Expense) {
            if let Some(n) = t.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                let e = m.entry(n.to_lowercase().chars().take(30).collect()).or_default();
                e.0 += 1;
                e.1 += cash::satang(t.amount);
            }
        }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then(a.0.cmp(&b.0)));
        v
    };
    let ci = items(&cur);
    let pi: BTreeMap<String, (u32, i64)> = items(&prev).into_iter().collect();
    f.push(format!(
        "frequent_items (name x times = total; prev month in brackets): {}",
        ci.iter().take(8).map(|(n, (c, a))| {
            let p = pi.get(n).map(|(pc, pa)| format!(" [prev x{pc} = {}]", b(cash::baht(*pa)))).unwrap_or_else(|| " [new]".into());
            format!("{n} x{c} = {}{p}", b(cash::baht(*a)))
        }).collect::<Vec<_>>().join("; ")
    ));
    if let Some(t) = &cur.biggest {
        f.push(format!("biggest_expense: {} {} on {}", t.note.clone().unwrap_or_else(|| cat_label(&t.category, th).into()), b(t.amount), t.date));
    }
    // วันธรรมดา vs เสาร์อาทิตย์ (เฉลี่ยต่อวัน)
    let (mut wd, mut we, mut nwd, mut nwe) = (0i64, 0i64, 0i64, 0i64);
    let mut d = cur.from;
    while d <= cur.to.min(today) {
        let spent: i64 = cur.items.iter().filter(|t| t.kind == Kind::Expense && t.date == d).map(|t| cash::satang(t.amount)).sum();
        if d.weekday().number_from_monday() >= 6 { we += spent; nwe += 1 } else { wd += spent; nwd += 1 }
        d += Duration::days(1);
    }
    if nwd > 0 && nwe > 0 {
        f.push(format!("avg_per_weekday={} avg_per_weekend_day={}", b(cash::baht(wd) / nwd as f64), b(cash::baht(we) / nwe as f64)));
    }
    Some(f.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }
    const TODAY: (i32, u32, u32) = (2026, 11, 16); // วันจันทร์

    fn p(q: &str) -> Option<Span> {
        parse(q, d(TODAY.0, TODAY.1, TODAY.2))
    }

    #[test]
    fn relative_words() {
        assert_eq!(p("วันนี้ใช้ไปเท่าไหร่"), Some(Span::Day(d(2026, 11, 16))));
        assert_eq!(p("เมื่อวาน"), Some(Span::Day(d(2026, 11, 15))));
        assert_eq!(p("เมื่อวานซืนจ่ายอะไรบ้าง"), Some(Span::Day(d(2026, 11, 14))));
        assert_eq!(p("อาทิตย์ที่แล้ว"), Some(Span::Week(d(2026, 11, 9))));
        assert_eq!(p("เดือนนี้ใช้ไปกี่บาท"), Some(Span::Month(2026, 11)));
        assert_eq!(p("เดือนที่แล้ว"), Some(Span::Month(2026, 10)));
        assert_eq!(p("ปีนี้ใช้ไปเท่าไหร่แล้ว"), Some(Span::Year(2026)));
        assert_eq!(p("last year"), Some(Span::Year(2025)));
    }

    #[test]
    fn decimal_amounts_are_not_dates() {
        // เงินทศนิยมแบบจุดเคยถูกตีความเป็นวันที่ ("1.5" → 1 พ.ค.) แล้ว AI รายงานสมุดวันผิด
        assert_eq!(p("งบ 1.5 บาท"), None);
        assert_eq!(p("ใช้ไป 2.11 บาท"), None);
        // วันที่แบบจุดที่มีปีครบยังอ่านได้ (พ.ศ. 2569 = ค.ศ. 2026) และรูปแบบ / กับ - เหมือนเดิม
        assert_eq!(p("ใช้วันที่ 5.11.2569"), Some(Span::Day(d(2026, 11, 5))));
        assert_eq!(p("ใช้วันที่ 5/11"), Some(Span::Day(d(2026, 11, 5))));
        assert_eq!(p("ใช้วันที่ 5-11"), Some(Span::Day(d(2026, 11, 5))));
    }

    #[test]
    fn month_names_and_years() {
        assert_eq!(p("ตุลาคมใช้ไปเท่าไหร่"), Some(Span::Month(2026, 10)));
        assert_eq!(p("ต.ค. 2568"), Some(Span::Month(2025, 10)));
        // เดือนที่ยังมาไม่ถึงปีนี้ → ปีที่แล้ว
        assert_eq!(p("ธันวาคม"), Some(Span::Month(2025, 12)));
        assert_eq!(p("พฤศจิกายนปีที่แล้ว"), Some(Span::Month(2025, 11)));
        assert_eq!(p("ปี 2568"), Some(Span::Year(2025)));
        assert_eq!(p("2025"), Some(Span::Year(2025)));
        assert_eq!(p("march 2026"), Some(Span::Month(2026, 3)));
    }

    #[test]
    fn specific_days() {
        assert_eq!(p("วันที่ 3 พ.ย. ใช้ไปเท่าไหร่"), Some(Span::Day(d(2026, 11, 3))));
        assert_eq!(p("5 ตุลาคม 2569"), Some(Span::Day(d(2026, 10, 5))));
        assert_eq!(p("วันที่ 5"), Some(Span::Day(d(2026, 11, 5))));
        // วันที่ 20 ของเดือนนี้ยังมาไม่ถึง → เดือนที่แล้ว
        assert_eq!(p("วันที่ 20"), Some(Span::Day(d(2026, 10, 20))));
        assert_eq!(p("5/11"), Some(Span::Day(d(2026, 11, 5))));
        assert_eq!(p("5/11/2568"), Some(Span::Day(d(2025, 11, 5))));
        assert_eq!(p("2026-01-09"), Some(Span::Day(d(2026, 1, 9))));
        assert_eq!(p("วันที่ ๗ เดือนนี้"), Some(Span::Day(d(2026, 11, 7))));
        assert_eq!(p("กาแฟ"), None);
    }

    #[test]
    fn non_date_phrases_and_leap_edges() {
        assert_eq!(p("7-11 ใช้ไปเท่าไหร่"), None);
        assert_eq!(p("ซื้อของ 2000 บาท"), None);
        assert_eq!(p("2500 บาท"), None);
        assert_eq!(p("มีค่าใช้จ่ายอะไรบ้าง"), None);
        assert_eq!(p("มีคนยืมเงิน"), None);
        assert_eq!(p("May I buy coffee?"), None);
        assert_eq!(p("spending in may"), Some(Span::Month(2026, 5)));
        assert_eq!(p("เดือนนี้กินข้าว 3 มื้อหมดไปเท่าไหร่"), Some(Span::Month(2026, 11)));
        assert_eq!(p("29/2"), Some(Span::Day(d(2024, 2, 29))));
        assert_eq!(p("31 พ.ย."), None);
    }

    #[test]
    fn report_totals() {
        let tx = |id: &str, k: Kind, a: f64, c: &str, dt: NaiveDate| Tx { id: id.into(), kind: k, amount: a, category: c.into(), note: None, date: dt, created_at: None, source_key: None };
        let txs = vec![
            tx("1", Kind::Expense, 50.0, "food", d(2026, 11, 3)),
            tx("2", Kind::Expense, 25.5, "drink", d(2026, 11, 3)),
            tx("3", Kind::Income, 1000.0, "salary", d(2026, 11, 1)),
            tx("4", Kind::Expense, 300.0, "shopping", d(2026, 10, 30)),
        ];
        let today = d(2026, 11, 16);
        let r = report(&txs, Span::Day(d(2026, 11, 3)), today);
        assert_eq!((r.spent, r.count, r.active_days), (75.5, 2, 1));
        let m = report(&txs, Span::Month(2026, 11), today);
        assert_eq!((m.spent, m.income), (75.5, 1000.0));
        assert!((m.per_day - 75.5 / 16.0).abs() < 1e-9);
        assert_eq!(m.top[0].0, "food");
        let y = report(&txs, Span::Year(2026), today);
        assert_eq!(y.spent, 375.5);
        assert_eq!(y.biggest.unwrap().id, "4");
        // ข้อเท็จจริงรายเดือนให้ AI เล่า
        let f = month_facts(&txs, 2026, 11, today, true).unwrap();
        assert!(f.contains("spent=76 income=1000 saved=924"), "{f}");
        assert!(f.contains("previous_month: spent=300"), "{f}");
        assert!(f.contains("in progress"), "{f}");
        assert!(month_facts(&txs, 2026, 5, today, true).is_none());
    }

    #[test]
    fn report_excludes_future_entries_for_in_progress_span() {
        let tx = |id: &str, k: Kind, a: f64, c: &str, dt: NaiveDate| Tx { id: id.into(), kind: k, amount: a, category: c.into(), note: None, date: dt, created_at: None, source_key: None };
        let today = d(2026, 11, 10);
        let txs = vec![
            tx("1", Kind::Expense, 100.0, "food", d(2026, 11, 2)),
            tx("2", Kind::Expense, 5000.0, "shopping", d(2026, 11, 25)),
        ];
        let m = report(&txs, Span::Month(2026, 11), today);
        assert_eq!(m.spent, 100.0);
        assert_eq!(m.count, 1);
        assert!((m.per_day - 10.0).abs() < 1e-9);
    }
}
