//! คุณฮูกเตือนรายการแปลกๆ — ตรวจในเครื่องด้วยสูตรตายตัว (ไม่ใช้ AI → แม่นยำ อธิบายได้ ไม่เปลืองโควต้า)
//!
//! 1. จดซ้ำ: วันเดียวกัน ยอดเท่ากัน หมวดเดียวกัน โน้ตเดียวกัน
//! 2. ยอดสูงผิดปกติ: แพงกว่าปกติของหมวดนั้นมาก (≥ 3 เท่าของค่ากลาง และเกินค่ากลาง ≥ ฿300)
//! 3. ค่าบริการรายเดือนที่ยังไม่ได้ตั้งเป็นรายการประจำ: ชื่อเดิม ยอดใกล้เคียง จ่ายทุกเดือน ≥ 3 เดือน
//! 4. หมวดที่สัปดาห์นี้พุ่ง: 7 วันล่าสุด ≥ 2 เท่าของเฉลี่ยต่อสัปดาห์ และเกิน ≥ ฿200
//!
//! ทุกเรื่องมี `key` ไว้จำว่าผู้ใช้กด "รับทราบ" แล้ว (จะได้ไม่เตือนซ้ำ)

use crate::{cash, Kind, Tx};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Alert {
    /// รายการที่น่าจะจดซ้ำ (`b` คือรายการที่เพิ่มทีหลัง)
    Duplicate { a: Tx, b: Tx },
    /// ยอดสูงผิดปกติเมื่อเทียบกับหมวดเดียวกัน
    Unusual { tx: Tx, typical: f64 },
    /// จ่ายแบบเดียวกันทุกเดือน แต่ยังไม่ได้ตั้งเป็นรายการประจำ
    Subscription { name: String, amount: f64, months: usize, category: String },
    /// หมวดที่ 7 วันล่าสุดใช้มากกว่าปกติมาก
    Spike { category: String, this_week: f64, usual: f64 },
}

impl Alert {
    /// ไว้จำว่ารับทราบแล้ว
    pub fn key(&self, today: NaiveDate) -> String {
        match self {
            Alert::Duplicate { a, b } => format!("dup:{}:{}", a.id, b.id),
            Alert::Unusual { tx, .. } => format!("big:{}", tx.id),
            Alert::Subscription { name, .. } => format!("sub:{name}"),
            // พุ่งสัปดาห์ไหน → เตือนใหม่ได้ทุกสัปดาห์ (นับตามวันจันทร์)
            Alert::Spike { category, .. } => {
                format!("spike:{category}:{}", today - Duration::days(today.weekday().num_days_from_monday() as i64))
            }
        }
    }
}

fn note_key(t: &Tx) -> String {
    t.note.as_deref().unwrap_or("").trim().to_lowercase()
}

fn median(v: &mut [i64]) -> i64 {
    v.sort_unstable();
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2 }
}

/// ตรวจทั้งหมด เรียงเรื่องสำคัญก่อน (จดซ้ำ → ยอดแปลก → พุ่ง → ค่าบริการ)
/// `recurring_names` = ชื่อรายการประจำที่ตั้งไว้แล้ว (จะไม่เตือนซ้ำว่าเป็นค่าบริการ)
pub fn scan(txs: &[Tx], recurring_names: &[String], today: NaiveDate) -> Vec<Alert> {
    let exp: Vec<&Tx> = txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date <= today).collect();
    let mut out = Vec::new();

    // 1) จดซ้ำ (14 วันล่าสุด)
    let recent: Vec<&&Tx> = exp.iter().filter(|t| t.date > today - Duration::days(14)).collect();
    let mut groups: BTreeMap<(NaiveDate, i64, String, String), Vec<&Tx>> = BTreeMap::new();
    for t in &recent {
        groups.entry((t.date, cash::satang(t.amount), t.category.clone(), note_key(t))).or_default().push(t);
    }
    for (_, g) in groups {
        if g.len() >= 2 {
            let mut g = g;
            g.sort_by(|x, y| x.created_at.cmp(&y.created_at).then(x.id.cmp(&y.id)));
            out.push(Alert::Duplicate { a: g[0].clone(), b: g[g.len() - 1].clone() });
        }
    }

    // 2) ยอดสูงผิดปกติ (14 วันล่าสุด เทียบกับ 120 วันก่อนหน้าในหมวดเดียวกัน)
    for t in &recent {
        let mut hist: Vec<i64> = exp
            .iter()
            .filter(|h| h.category == t.category && h.id != t.id && h.date < t.date && h.date >= t.date - Duration::days(120))
            .map(|h| cash::satang(h.amount))
            .collect();
        if hist.len() < 5 {
            continue;
        }
        let med = median(&mut hist);
        let amt = cash::satang(t.amount);
        if amt >= med * 3 && amt - med >= 30_000 {
            out.push(Alert::Unusual { tx: (**t).clone(), typical: cash::baht(med) });
        }
    }

    // 3) หมวดที่ 7 วันล่าสุดพุ่ง (เทียบเฉลี่ย 8 สัปดาห์ก่อนหน้า ต้องมีข้อมูลย้อนหลัง ≥ 4 สัปดาห์)
    if let Some(first) = exp.iter().map(|t| t.date).min() {
        let week_start = today - Duration::days(6);
        let hist_start = week_start - Duration::days(56);
        let weeks = ((week_start - first.max(hist_start)).num_days() as f64 / 7.0).floor();
        if weeks >= 4.0 {
            let mut now: BTreeMap<&str, i64> = BTreeMap::new();
            let mut before: BTreeMap<&str, i64> = BTreeMap::new();
            for t in &exp {
                if t.date >= week_start {
                    *now.entry(t.category.as_str()).or_default() += cash::satang(t.amount);
                } else if t.date >= hist_start {
                    *before.entry(t.category.as_str()).or_default() += cash::satang(t.amount);
                }
            }
            for (cat, n) in now {
                let usual = before.get(cat).copied().unwrap_or(0) as f64 / weeks;
                if n as f64 >= usual * 2.0 && n as f64 - usual >= 20_000.0 && usual > 0.0 {
                    out.push(Alert::Spike { category: cat.to_string(), this_week: cash::baht(n), usual: (usual / 100.0).round() });
                }
            }
        }
    }

    // 4) ค่าบริการรายเดือน: ชื่อเดียวกัน ยอดต่างกันไม่เกิน 10% จ่ายเดือนละครั้ง ≥ 3 เดือน (ล่าสุดภายใน 40 วัน)
    let known: Vec<String> = recurring_names.iter().map(|n| n.trim().to_lowercase()).collect();
    let mut by_name: BTreeMap<String, Vec<&Tx>> = BTreeMap::new();
    for t in exp.iter().filter(|t| t.date > today - Duration::days(130)) {
        let k = note_key(t);
        if k.chars().count() >= 2 {
            by_name.entry(k).or_default().push(t);
        }
    }
    for (name, list) in by_name {
        if known.iter().any(|k| !k.is_empty() && (name.contains(k.as_str()) || k.contains(name.as_str()))) {
            continue;
        }
        let last = list.iter().map(|t| t.date).max().unwrap_or(today);
        if last < today - Duration::days(40) {
            continue;
        }
        let mut months: BTreeMap<(i32, u32), Vec<i64>> = BTreeMap::new();
        for t in &list {
            months.entry((t.date.year(), t.date.month())).or_default().push(cash::satang(t.amount));
        }
        // ต้องจ่ายเดือนละครั้ง (เดือนไหนจ่ายหลายครั้ง = ของกินของใช้ทั่วไป ไม่ใช่ค่าบริการ)
        if months.len() < 3 || months.values().any(|v| v.len() > 1) {
            continue;
        }
        let amounts: Vec<i64> = months.values().map(|v| v[0]).collect();
        let (lo, hi) = (*amounts.iter().min().unwrap_or(&0), *amounts.iter().max().unwrap_or(&0));
        if lo <= 0 || (hi - lo) as f64 > lo as f64 * 0.10 {
            continue;
        }
        let last_tx = list.iter().max_by_key(|t| t.date).unwrap();
        out.push(Alert::Subscription {
            name: last_tx.note.clone().unwrap_or(name).trim().to_string(),
            amount: cash::baht(*amounts.last().unwrap_or(&lo)),
            months: months.len(),
            category: last_tx.category.clone(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn tx(id: &str, amt: f64, cat: &str, note: &str, date: &str) -> Tx {
        Tx { id: id.into(), kind: Kind::Expense, amount: amt, category: cat.into(), note: Some(note.into()).filter(|n: &String| !n.is_empty()), date: d(date), created_at: None, source_key: None }
    }
    const TODAY: &str = "2026-11-16";

    /// ใช้ข้าววันละ ~50 มา 70 วัน (ฐานข้อมูลปกติ)
    fn base() -> Vec<Tx> {
        (1..=70).map(|i| tx(&format!("b{i}"), 45.0 + (i % 3) as f64 * 5.0, "food", "ข้าว", &(d(TODAY) - Duration::days(i)).to_string())).collect()
    }

    #[test]
    fn finds_duplicate() {
        let mut v = base();
        v.push(tx("x1", 35.0, "drink", "ชาไทย", "2026-11-15"));
        v.push(tx("x2", 35.0, "drink", "ชาไทย", "2026-11-15"));
        let a = scan(&v, &[], d(TODAY));
        assert!(a.iter().any(|a| matches!(a, Alert::Duplicate { a, b } if a.id == "x1" && b.id == "x2")), "{a:?}");
        // คนละวัน = ไม่ซ้ำ
        let mut w = base();
        w.push(tx("y1", 35.0, "drink", "ชาไทย", "2026-11-14"));
        w.push(tx("y2", 35.0, "drink", "ชาไทย", "2026-11-15"));
        assert!(!scan(&w, &[], d(TODAY)).iter().any(|a| matches!(a, Alert::Duplicate { .. })));
    }

    #[test]
    fn finds_unusual_amount() {
        let mut v = base();
        v.push(tx("big", 1200.0, "food", "บุฟเฟ่ต์", "2026-11-14"));
        let a = scan(&v, &[], d(TODAY));
        assert!(a.iter().any(|a| matches!(a, Alert::Unusual { tx, typical } if tx.id == "big" && (*typical - 50.0).abs() < 6.0)), "{a:?}");
        // แพงขึ้นนิดหน่อย = ปกติ
        let mut w = base();
        w.push(tx("ok", 120.0, "food", "ข้าว", "2026-11-14"));
        assert!(!scan(&w, &[], d(TODAY)).iter().any(|a| matches!(a, Alert::Unusual { .. })));
    }

    #[test]
    fn finds_subscription_not_yet_recurring() {
        let mut v = base();
        for (i, date) in ["2026-08-15", "2026-09-15", "2026-10-15", "2026-11-15"].iter().enumerate() {
            v.push(tx(&format!("g{i}"), 189.0, "bills", "Google One", date));
        }
        let a = scan(&v, &[], d(TODAY));
        assert!(a.iter().any(|a| matches!(a, Alert::Subscription { name, months: 4, .. } if name == "Google One")), "{a:?}");
        // ตั้งเป็นรายการประจำแล้ว → ไม่เตือน
        assert!(!scan(&v, &["google one".into()], d(TODAY)).iter().any(|a| matches!(a, Alert::Subscription { .. })));
        // ข้าว (กินทุกวัน) ไม่ใช่ค่าบริการ
        assert!(!scan(&base(), &[], d(TODAY)).iter().any(|a| matches!(a, Alert::Subscription { .. })));
    }

    #[test]
    fn finds_weekly_spike() {
        let mut v = base();
        for i in 0..4 {
            v.push(tx(&format!("s{i}"), 150.0, "shopping", "ช้อปปี้", &(d(TODAY) - Duration::days(i)).to_string()));
        }
        for i in 0..8 {
            v.push(tx(&format!("h{i}"), 60.0, "shopping", "ของใช้", &(d(TODAY) - Duration::days(10 + i * 7)).to_string()));
        }
        let a = scan(&v, &[], d(TODAY));
        assert!(a.iter().any(|a| matches!(a, Alert::Spike { category, this_week, .. } if category == "shopping" && *this_week == 600.0)), "{a:?}");
        // ข้าวที่กินปกติทุกวัน ไม่พุ่ง
        assert!(!a.iter().any(|a| matches!(a, Alert::Spike { category, .. } if category == "food")));
    }

    #[test]
    fn clean_history_has_no_alerts() {
        assert!(scan(&base(), &[], d(TODAY)).is_empty());
    }
}
