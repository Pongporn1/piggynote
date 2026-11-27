//! ตรวจตัวเลขเงินในคำตอบของ AI ก่อนส่งให้ผู้ใช้ — "ตัวเลขทุกตัวต้องมีที่มา"
//!
//! ที่มาที่ยอมรับ (pool):
//! 1. ตัวเลขที่อยู่ในข้อมูลที่ส่งให้ AI จริงๆ (FACTS, สมุดบัญชี, ผลอ่านรูป, คำตัดสินของแอป, คำถาม/ประวัติแชต)
//! 2. ยอดรวมจากสมุดบัญชีแบบที่คนมักถาม: รายวัน, รายสัปดาห์, รายเดือน, เดือน×หมวด, เดือน×ชื่อรายการ, ชื่อรายการทั้งหมด
//! 3. ผลบวก/ลบของตัวเลขสรุป (เช่น เงินในมือ − ราคาของ) และหารเป็นรายวัน (÷2..31)
//!
//! ตัวเลขเงิน = มี ฿ นำหน้า หรือมี "บาท/baht" ตามหลัง (ไม่ตรวจเลขลอยๆ เช่น "8 ครั้ง")
//! Accept satang precision; only whole-baht replies may round by half a baht.

use crate::context::Tx;
use chrono::Datelike;
use std::collections::BTreeMap;

/// ตัวเลขทั้งหมดในข้อความ (1,234.50 → 1234.5)
pub fn numbers(text: &str) -> Vec<f64> {
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && (i == 0 || !c[i - 1].is_ascii_digit()) {
            let mut j = i;
            let mut s = String::new();
            while j < c.len() && (c[j].is_ascii_digit() || ((c[j] == ',' || c[j] == '.') && c.get(j + 1).is_some_and(|d| d.is_ascii_digit()))) {
                if c[j] != ',' {
                    s.push(c[j]);
                }
                j += 1;
            }
            // ไม่นับเลขที่เป็นส่วนของวันที่/เวลา/รหัส (2026-11-03, 12:05, a1b2c3) — จะได้ไม่ปล่อยยอดเงินเล็กๆ ที่แต่งขึ้นผ่านไป
            let glued = |k: Option<&char>| k.is_some_and(|ch| *ch == '-' || *ch == ':' || *ch == '/' || ch.is_ascii_alphabetic());
            let before = if i > 0 { c.get(i - 1) } else { None };
            let date_part = (glued(before) && !(before == Some(&'-') && (i < 2 || !c[i - 2].is_ascii_alphanumeric()))) || glued(c.get(j)) && c.get(j + 1).is_some_and(|d| d.is_ascii_alphanumeric());
            if let (Ok(v), false) = (s.parse::<f64>(), date_part) {
                out.push(v);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// ตัวเลข "เงิน" ในคำตอบ (หาด้วยตัวไฮไลต์ตัวเลขตัวเดียวกับหน้าแอป)
pub fn money_mentions(text: &str) -> Vec<f64> {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' => {}
            '\u{00a0}' | '\u{202f}' | '\u{2009}' | '\u{2007}' | '\u{200a}' => plain.push(' '),
            '\u{2011}' => plain.push('-'),
            _ => plain.push(c),
        }
    }
    let plain = plain.replace("**", "");
    piggy_core::highlight::split(&plain)
        .into_iter()
        .filter(|(s, m)| *m == piggy_core::highlight::Mark::Fact && (s.contains('฿') || s.contains("บาท") || s.to_lowercase().contains("baht")))
        .flat_map(|(s, _)| numbers(&s).into_iter().take(1))
        .filter(|v| *v >= 1.0)
        .collect()
}

pub struct Pool {
    vals: Vec<f64>,
}

impl Pool {
    /// `sources` = ข้อความทุกชิ้นที่ AI ได้เห็น, `summary` = ตัวเลขสรุปที่เอามาบวก/ลบ/หารกันได้, `txs` = สมุดบัญชี
    pub fn new(sources: &[&str], summary: &[&str], txs: &[Tx]) -> Pool {
        let mut vals: Vec<f64> = sources.iter().flat_map(|s| numbers(s)).collect();
        // ยอดรวมแบบที่คนมักถาม
        let mut groups: BTreeMap<String, f64> = BTreeMap::new();
        for t in txs {
            let k = &t.kind;
            let m = format!("{}-{:02}", t.date.year(), t.date.month());
            let wk = t.date.iso_week();
            let note = t.note.trim().to_lowercase();
            for key in [
                format!("{k}|d|{}", t.date),
                format!("{k}|w|{}-{}", wk.year(), wk.week()),
                format!("{k}|m|{m}"),
                format!("{k}|mc|{m}|{}", t.category),
                format!("{k}|mn|{m}|{note}"),
                format!("{k}|n|{note}"),
                format!("{k}|c|{}", t.category),
            ] {
                *groups.entry(key).or_default() += t.amount;
            }
        }
        vals.extend(groups.values());
        // ตัวเลขสรุป: บวก/ลบกันเป็นคู่ และหารเป็นรายวัน
        let mut s: Vec<f64> = summary.iter().flat_map(|x| numbers(x)).filter(|v| *v >= 1.0).collect();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        s.dedup_by(|a, b| (*a - *b).abs() < 0.005);
        s.truncate(400);
        let mut extra = vec![];
        for (i, a) in s.iter().enumerate() {
            for d in 2..=31 {
                extra.push(a / d as f64);
            }
            for b in &s[i + 1..] {
                extra.push(a + b);
                extra.push((a - b).abs());
            }
        }
        vals.extend(extra);
        vals.retain(|v| v.is_finite());
        vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Pool { vals }
    }

    /// ตัวเลขนี้มีที่มาไหม
    pub fn has(&self, x: f64) -> bool {
        if !x.is_finite() { return false; }
        let tol = if (x - x.round()).abs() < 0.000001 { 0.500001 } else { 0.005001 };
        let i = self.vals.partition_point(|v| *v < x - tol);
        self.vals.get(i).is_some_and(|v| (v - x).abs() <= tol)
    }

    /// ตัวเลขเงินในข้อความที่ไม่มีที่มา
    pub fn unknown(&self, text: &str) -> Vec<f64> {
        money_mentions(text).into_iter().filter(|x| !self.has(*x)).collect()
    }
}

/// ตัดประโยคที่มีตัวเลขไม่มีที่มาออก (ประโยคไทยมักจบด้วย ค่ะ/ครับ/นะ + เว้นวรรค)
pub fn drop_sentences(text: &str, bad: &[f64]) -> String {
    let mut parts: Vec<String> = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        cur.push(chars[i]);
        let end_mark = matches!(chars[i], '\n' | '!' | '?') || (chars[i] == '.' && chars.get(i + 1).map_or(true, |n| !n.is_ascii_digit()));
        let thai_end = chars[i] == ' ' && ["ค่ะ ", "คะ ", "ครับ ", "นะ ", "จ้า ", "เลย "].iter().any(|e| cur.ends_with(e));
        if end_mark || thai_end {
            parts.push(std::mem::take(&mut cur));
        }
        i += 1;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    let close = |a: f64, b: f64| (a - b).abs() <= 0.005001;
    parts
        .into_iter()
        .filter(|p| !money_mentions(p).iter().any(|x| bad.iter().any(|b| close(*x, *b))))
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn tx(amount: f64, note: &str, date: &str, cat: &str) -> Tx {
        Tx { id: format!("{note}{date}"), kind: "expense".into(), amount, category: cat.into(), note: note.into(), date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(), time: String::new(), source_key: String::new() }
    }

    #[test]
    fn finds_money_only() {
        assert_eq!(money_mentions("ใช้ไป **฿1,234** กินชานม 8 ครั้ง ราว 45 บาท ปี 2026"), vec![1234.0, 45.0]);
    }

    #[test]
    fn accepts_real_and_derived_numbers_but_not_made_up_ones() {
        let txs = vec![tx(45.0, "ชานม", "2026-11-03", "drink"), tx(45.0, "ชานม", "2026-11-10", "drink"), tx(50.0, "ข้าว", "2026-11-10", "food")];
        let facts = "money_in_hand_now=430 ; budget_for_today=150";
        let p = Pool::new(&[facts, "LEDGER ..."], &[facts], &txs);
        assert!(p.has(90.0)); // ชานมทั้งเดือน
        assert!(p.has(95.0)); // ใช้ไปวันที่ 10
        assert!(p.has(280.0)); // 430 − 150
        assert!(p.has(14.33)); // 430 ÷ 30
        assert!(!p.has(429.6)); // do not change satang amounts
        assert!(!p.has(777.0));
        assert_eq!(p.unknown("เดือนนี้ชานม **฿90** และแอบซื้อเพิ่ม ฿777 นะ"), vec![777.0]);
    }

    #[test]
    fn rejects_percentage_drift_and_preserves_satang() {
        let p = Pool::new(&["995.00 650.07 14.333333"], &[], &[]);
        assert!(!p.has(1000.0));
        assert!(p.has(650.07));
        assert!(!p.has(650.08));
        assert!(p.has(650.0)); // explicit whole-baht rounding
        assert!(p.has(14.33));
        assert!(!p.has(f64::NAN));
    }

    #[test]
    fn ignores_dates_times_and_refs() {
        assert_eq!(numbers("[a1b2c3d4] 2026-11-16 12:05 | -57 | food | ร้าน4มช"), vec![57.0, 4.0]);
        assert_eq!(numbers("money=430.07, left 1,250"), vec![430.07, 1250.0]);
    }

    #[test]
    fn drops_only_the_bad_sentence() {
        let t = "เดือนนี้ชานม ฿90 ค่ะ แต่ใช้กับเกมไป ฿777 นะ ลองลดลงหน่อย";
        assert_eq!(drop_sentences(t, &[777.0]), "เดือนนี้ชานม ฿90 ค่ะ ลองลดลงหน่อย");
    }

    #[test]
    fn catches_unicode_nbsp_and_zwsp_money() {
        let p = Pool::new(&["spent_today=130"], &[], &[]);
        assert_eq!(p.unknown("ลดชานมประหยัด ≈ 30\u{202f}บาท ต่อเดือน"), vec![30.0]);
        assert_eq!(money_mentions("เมื่อวาน 13\u{200b}0\u{202f}บาท และ 1,234\u{00a0}บาท"), vec![130.0, 1234.0]);
    }
}
