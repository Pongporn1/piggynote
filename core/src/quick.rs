//! จดเร็วแบบพิมพ์ภาษาตัวเอง
//!
//! 1. **หลายรายการบรรทัดเดียว** (`split_items`): "กาแฟ 45 ข้าว 50 วิน 20" → 3 รายการ
//! 2. **จำราคาประจำ** (`usual_amount`): พิมพ์ "ข้าวแม่" → ฿60 ถ้า 3 ครั้งล่าสุดจ่ายเท่ากัน
//!
//! คำนวณในเครื่องล้วน

use crate::model::{Kind, Tx};

/// แปลงคำว่าเงินเป็นตัวเลข: "45", "1,200", "฿45", "45บ", "45บาท", "45.50"
fn money(token: &str) -> Option<f64> {
    let t = token.trim().trim_start_matches('฿').trim_end_matches("บาท").trim_end_matches('บ').trim_end_matches(".-").replace(',', "");
    if t.is_empty() || !t.chars().next()?.is_ascii_digit() || !t.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| *v > 0.0 && *v <= 10_000_000.0)
}

/// แยกข้อความเป็นรายการ (ชื่อ, ยอด) — คั่นด้วยช่องว่าง จุลภาค หรือขึ้นบรรทัดใหม่
///
/// แต่ละรายการ = คำ (หนึ่งคำหรือมากกว่า) ตามด้วยจำนวนเงิน — "ค่า BTS 47" ได้ "ค่า BTS"
/// ตัวเลขที่เป็นส่วนหนึ่งของชื่อ เช่น "7-11" ไม่ถือเป็นเงิน (มีตัวอักษรปน)
/// ถ้ามีคำที่ไม่มีราคาตามท้าย หรือมีเลขโดดๆ ไม่มีชื่อ → คืนว่าง (ไม่เดา ป้องกันจดผิด)
pub fn split_items(text: &str) -> Vec<(String, f64)> {
    // จุลภาคระหว่างตัวเลข (1,200) เป็นหลักพัน ไม่ใช่ตัวคั่นรายการ
    let chars: Vec<char> = text.chars().collect();
    let cleaned: String = chars
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let digit = |j: Option<usize>| j.and_then(|j| chars.get(j)).is_some_and(|c| c.is_ascii_digit());
            if *c == ',' && digit(i.checked_sub(1)) && digit(Some(i + 1)) { '\u{0}' } else { *c }
        })
        .filter(|c| *c != '\u{0}')
        .collect();
    let mut out = vec![];
    let mut name: Vec<&str> = vec![];
    for tok in cleaned.split(|c: char| c.is_whitespace() || c == ',' || c == '+' || c == '/').filter(|t| !t.is_empty()) {
        match money(tok) {
            Some(v) => {
                if name.is_empty() {
                    return vec![];
                }
                out.push((name.join(" "), v));
                name.clear();
            }
            None => name.push(tok),
        }
    }
    if !name.is_empty() {
        return vec![];
    }
    out
}

/// ราคาประจำของโน้ตนี้: 3 ครั้งล่าสุด (ที่จดเอง) จ่ายเท่ากัน → ยอดนั้น
pub fn usual_amount(note: &str, kind: Kind, txs: &[Tx]) -> Option<f64> {
    let key = note.trim().to_lowercase();
    if key.chars().count() < 2 {
        return None;
    }
    let mut same: Vec<&Tx> = txs
        .iter()
        .filter(|t| t.kind == kind && !t.is_auto() && t.note.as_deref().is_some_and(|n| n.trim().to_lowercase() == key))
        .collect();
    same.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
    let last: Vec<f64> = same.iter().take(3).map(|t| t.amount).collect();
    (last.len() == 3 && last.iter().all(|a| (a - last[0]).abs() < 0.005)).then(|| last[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn splits_one_line_into_items() {
        assert_eq!(split_items("กาแฟ 45 ข้าว 50 วิน 20"), vec![("กาแฟ".into(), 45.0), ("ข้าว".into(), 50.0), ("วิน".into(), 20.0)]);
        assert_eq!(split_items("ค่า BTS 47, ข้าวมันไก่ ฿60"), vec![("ค่า BTS".into(), 47.0), ("ข้าวมันไก่".into(), 60.0)]);
        assert_eq!(split_items("ชานม 45บาท\nเซเว่น 1,200"), vec![("ชานม".into(), 45.0), ("เซเว่น".into(), 1200.0)]);
        assert_eq!(split_items("7-11 89"), vec![("7-11".into(), 89.0)]);
        assert_eq!(split_items("กาแฟ 45.50"), vec![("กาแฟ".into(), 45.5)]);
        // ไม่ชัด → ไม่เดา
        assert!(split_items("กาแฟ 45 ข้าว").is_empty());
        assert!(split_items("45 50").is_empty());
        assert!(split_items("ข้าวมันไก่").is_empty());
        assert!(split_items("").is_empty());
    }

    #[test]
    fn remembers_the_usual_price() {
        let day = |n: u32| NaiveDate::from_ymd_opt(2026, 11, n).unwrap();
        let tx = |n: u32, amt: f64, note: &str| Tx { id: "x".into(), kind: Kind::Expense, amount: amt, category: "food".into(), note: Some(note.into()), date: day(n), created_at: None, source_key: None };
        let txs = vec![tx(10, 60.0, "ข้าวแม่"), tx(12, 60.0, "ข้าวแม่ "), tx(14, 60.0, "ข้าวแม่"), tx(15, 45.0, "ชานม"), tx(16, 50.0, "ชานม"), tx(17, 45.0, "ชานม")];
        assert_eq!(usual_amount("ข้าวแม่", Kind::Expense, &txs), Some(60.0));
        assert_eq!(usual_amount("ชานม", Kind::Expense, &txs), None); // ราคาไม่คงที่
        assert_eq!(usual_amount("ข้าวแม่", Kind::Income, &txs), None);
        assert_eq!(usual_amount("ข", Kind::Expense, &txs), None);
    }
}
