//! จดจำและพยากรณ์บิลค่าน้ำ-ค่าไฟรายเดือน จากสมุดรายการจริง (`transactions`)
//!
//! - จำแนกรายการค่าน้ำ / ค่าไฟ อัตโนมัติ (กันคำลวง เช่น ค่าน้ำมัน, น้ำดื่ม, รถไฟฟ้า, บิลรวมค่าน้ำค่าไฟ)
//! - สรุปยอดเดือนนี้ เทียบเดือนที่แล้ว พร้อมส่วนต่าง (บาท / %) และประวัติย้อนหลังสูงสุด 6 เดือน
//! - กันเงินสำรองในคำทำนายกระแสเงินสดล่วงหน้าอิงยอดเดือนที่แล้ว (ถ้าเดือนนี้ยังไม่จ่าย และไม่ได้ตั้งประจำไว้)

use crate::discipline::{Discipline, Planned};
use crate::model::{Kind, Recurring, Tx};
use crate::{budget, cash, plan};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UtilityKind {
    Electricity,
    Water,
}

impl UtilityKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Electricity => "electric",
            Self::Water => "water",
        }
    }

    pub fn default_note_th(self) -> &'static str {
        match self {
            Self::Electricity => "ค่าไฟ",
            Self::Water => "ค่าน้ำ",
        }
    }

    pub fn default_note_en(self) -> &'static str {
        match self {
            Self::Electricity => "Electricity",
            Self::Water => "Water",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UtilityMonth {
    pub year: i32,
    pub month: u32,
    pub total: f64,
    pub count: usize,
    pub latest_date: NaiveDate,
    pub tx_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UtilityStatus {
    pub kind: UtilityKind,
    pub this_month: Option<UtilityMonth>,
    pub last_month: Option<UtilityMonth>,
    /// เดือนล่าสุดก่อนหน้านี้ (แม้จะห่างไปมากกว่า 1 เดือน เช่น 2 เดือนก่อน)
    pub latest_prior: Option<UtilityMonth>,
    /// ประวัติเดือนที่มีข้อมูล (สูงสุด 6 เดือนล่าสุด เรียงเก่า -> ใหม่)
    pub recent_months: Vec<UtilityMonth>,
    /// เดือนนี้ - เดือนที่แล้ว (บาท; + = แพงขึ้น, - = ถูกลง)
    pub diff: Option<f64>,
    /// เปลี่ยนแปลงจากเดือนที่แล้ว (%)
    pub diff_pct: Option<f64>,
    /// วันที่มักจ่ายในแต่ละเดือน (1..=31)
    pub typical_day: u32,
    /// มีรายการประจำ (Recurring) ครอบคลุมอยู่แล้วหรือไม่
    pub covered_by_recurring: bool,
    /// ยอดกันสำรองสำหรับเดือนนี้ในคำทำนาย (วันที่คาดว่าจะจ่าย, ยอดจากเดือนที่แล้ว)
    pub pending_reserve: Option<(NaiveDate, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UtilityOverview {
    pub electricity: UtilityStatus,
    pub water: UtilityStatus,
}

impl UtilityOverview {
    pub fn by_kind(&self, kind: UtilityKind) -> &UtilityStatus {
        match kind {
            UtilityKind::Electricity => &self.electricity,
            UtilityKind::Water => &self.water,
        }
    }

    pub fn has_any(&self) -> bool {
        self.electricity.has_history() || self.water.has_history()
    }
}

impl UtilityStatus {
    pub fn has_history(&self) -> bool {
        self.this_month.is_some()
            || self.last_month.is_some()
            || self.latest_prior.is_some()
            || !self.recent_months.is_empty()
    }
}

fn ascii_word_matches(haystack: &str, needle: &str) -> bool {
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

/// ตัดคำที่มีคำว่า "น้ำ" หรือ "ไฟ" แต่ไม่ใช่บิลสาธารณูปโภคออกก่อนตรวจจับ
fn strip_false_positives(low: &str) -> String {
    const FALSE_POSITIVES: &[&str] = &[
        "ค่าน้ำมัน",
        "น้ำมัน",
        "น้ำดื่ม",
        "น้ำเปล่า",
        "น้ำแข็ง",
        "น้ำหวาน",
        "น้ำอัดลม",
        "น้ำปั่น",
        "น้ำผลไม้",
        "น้ำส้ม",
        "น้ำแดง",
        "น้ำเขียว",
        "น้ำยา",
        "น้ำหอม",
        "น้ำใจ",
        "น้ำจิ้ม",
        "น้ำซุป",
        "น้ำตก",
        "น้ำพริก",
        "น้ำปลา",
        "น้ำตาล",
        "น้ำเชื่อม",
        "น้ำเกลือ",
        "รถไฟฟ้า",
        "ไฟแช็ก",
        "ไฟฉาย",
        "กาน้ำ",
        "หม้อไฟฟ้า",
    ];
    let mut s = low.to_string();
    for fp in FALSE_POSITIVES {
        if s.contains(fp) {
            s = s.replace(fp, " ");
        }
    }
    s
}

/// จำแนกข้อความ (โน้ต / ชื่อรายการ) + หมวด ว่าเป็นค่าไฟหรือค่าน้ำหรือไม่
/// ถ้าข้อความระบุทั้งค่าน้ำและค่าไฟรวมกันในก้อนเดียว จะคืน `None` เพื่อไม่ให้นับยอดปนกัน
pub fn classify_text(note: Option<&str>, category: &str) -> Option<UtilityKind> {
    let raw = note?.trim();
    if raw.is_empty() {
        return None;
    }
    let low = raw.to_lowercase();
    let cleaned = strip_false_positives(&low);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let is_bills = category == "bills";

    const ELEC_PHRASES: &[&str] = &[
        "ค่าไฟฟ้า",
        "ค่าไฟ",
        "บิลค่าไฟ",
        "บิลไฟ",
        "การไฟฟ้า",
        "กฟน",
        "กฟภ",
        "electricity",
        "electric bill",
        "power bill",
    ];
    const ELEC_ASCII: &[&str] = &["mea", "pea"];

    const WATER_PHRASES: &[&str] = &[
        "ค่าน้ำประปา",
        "ค่าน้ำ",
        "บิลค่าน้ำ",
        "บิลน้ำ",
        "การประปา",
        "ประปา",
        "กปน",
        "กปภ",
        "water bill",
    ];
    const WATER_ASCII: &[&str] = &["mwa", "pwa"];

    let elec_hit = ELEC_PHRASES.iter().any(|p| cleaned.contains(p))
        || ELEC_ASCII.iter().any(|w| ascii_word_matches(&cleaned, w))
        || (is_bills
            && (cleaned.contains("ไฟฟ้า")
                || ascii_word_matches(&cleaned, "electric")
                || trimmed == "ไฟ"));

    let water_hit = WATER_PHRASES.iter().any(|p| cleaned.contains(p))
        || WATER_ASCII.iter().any(|w| ascii_word_matches(&cleaned, w))
        || (is_bills && (trimmed == "น้ำ" || ascii_word_matches(&cleaned, "water")));

    match (elec_hit, water_hit) {
        (true, false) => Some(UtilityKind::Electricity),
        (false, true) => Some(UtilityKind::Water),
        _ => None,
    }
}

pub fn classify(tx: &Tx) -> Option<UtilityKind> {
    if tx.kind != Kind::Expense {
        return None;
    }
    classify_text(tx.note.as_deref(), &tx.category)
}

pub fn covered_by_recurring(kind: UtilityKind, recs: &[Recurring]) -> bool {
    recs.iter()
        .filter(|r| r.active && r.kind == Kind::Expense)
        .any(|r| classify_text(Some(&r.name), &r.category) == Some(kind))
}

fn next_ym(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year.saturating_add(1), 1)
    } else {
        (year, month + 1)
    }
}

fn has_manual_planned_in_month(kind: UtilityKind, planned: &[Planned], year: i32, month: u32) -> bool {
    planned.iter().any(|p| {
        p.date.year() == year
            && p.date.month() == month
            && classify_text(Some(&p.name), &p.category) == Some(kind)
    })
}

fn build_status(
    kind: UtilityKind,
    txs: &[Tx],
    recs: &[Recurring],
    discipline: &Discipline,
    today: NaiveDate,
) -> UtilityStatus {
    let cur_ym = (today.year(), today.month());
    let prev_ym = budget::prev_month(today.year(), today.month());

    struct Acc {
        total_c: i64,
        count: usize,
        latest_date: NaiveDate,
        tx_ids: Vec<String>,
    }

    let mut by_ym: BTreeMap<(i32, u32), Acc> = BTreeMap::new();
    let mut pay_days: Vec<(NaiveDate, u32)> = Vec::new();

    for t in txs {
        if classify(t) != Some(kind) {
            continue;
        }
        let ym = (t.date.year(), t.date.month());
        if ym > cur_ym {
            continue;
        }
        pay_days.push((t.date, t.date.day()));
        let c = cash::satang(t.amount);
        by_ym
            .entry(ym)
            .and_modify(|e| {
                e.total_c = e.total_c.saturating_add(c);
                e.count += 1;
                if t.date > e.latest_date {
                    e.latest_date = t.date;
                }
                e.tx_ids.push(t.id.clone());
            })
            .or_insert_with(|| Acc {
                total_c: c,
                count: 1,
                latest_date: t.date,
                tx_ids: vec![t.id.clone()],
            });
    }

    let to_month = |ym: (i32, u32), acc: &Acc| UtilityMonth {
        year: ym.0,
        month: ym.1,
        total: cash::baht(acc.total_c),
        count: acc.count,
        latest_date: acc.latest_date,
        tx_ids: acc.tx_ids.clone(),
    };

    let this_month = by_ym.get(&cur_ym).map(|a| to_month(cur_ym, a));
    let last_month = by_ym.get(&prev_ym).map(|a| to_month(prev_ym, a));

    let cutoff_year = today.year() - 1;
    let latest_prior = by_ym
        .iter()
        .rev()
        .find(|(&(y, m), _)| (y, m) < cur_ym && (y > cutoff_year || (y == cutoff_year && m >= today.month())))
        .map(|(&ym, a)| to_month(ym, a));

    let all_months: Vec<UtilityMonth> = by_ym.iter().map(|(&ym, a)| to_month(ym, a)).collect();
    let skip = all_months.len().saturating_sub(6);
    let recent_months = all_months.into_iter().skip(skip).collect();

    let (diff, diff_pct) = match (&this_month, &last_month) {
        (Some(cur), Some(prev)) => {
            let d = cash::baht(cash::satang(cur.total) - cash::satang(prev.total));
            let pct = (prev.total > 0.0).then_some(d / prev.total * 100.0);
            (Some(d), pct)
        }
        _ => (None, None),
    };

    let configured_day = match kind {
        UtilityKind::Electricity => discipline.utilities.electricity_day,
        UtilityKind::Water => discipline.utilities.water_day,
    };
    let typical_day = if let Some(d) = configured_day {
        d.clamp(1, 31)
    } else if !pay_days.is_empty() {
        pay_days.sort_by_key(|x| x.0);
        let tail_start = pay_days.len().saturating_sub(6);
        let mut days: Vec<u32> = pay_days[tail_start..].iter().map(|x| x.1).collect();
        days.sort_unstable();
        days[days.len() / 2]
    } else {
        25
    };

    let covered = covered_by_recurring(kind, recs);
    let pending_reserve = if discipline.utilities.reserve_in_forecast
        && !covered
        && this_month.is_none()
        && !has_manual_planned_in_month(kind, &discipline.planned, today.year(), today.month())
    {
        last_month.as_ref().filter(|p| p.total > 0.0).map(|prev| {
            let due = plan::pay_date(today.year(), today.month(), typical_day).max(today);
            (due, prev.total)
        })
    } else {
        None
    };

    UtilityStatus {
        kind,
        this_month,
        last_month,
        latest_prior,
        recent_months,
        diff,
        diff_pct,
        typical_day,
        covered_by_recurring: covered,
        pending_reserve,
    }
}

pub fn overview(txs: &[Tx], recs: &[Recurring], discipline: &Discipline, today: NaiveDate) -> UtilityOverview {
    UtilityOverview {
        electricity: build_status(UtilityKind::Electricity, txs, recs, discipline, today),
        water: build_status(UtilityKind::Water, txs, recs, discipline, today),
    }
}

/// หมวดค่าน้ำ/ค่าไฟที่ระบบกำลังกันเงินสำรองล่วงหน้าอยู่ (ไว้หักออกจากค่าเฉลี่ยรายวันและวันนี้ เพื่อไม่ให้นับซ้ำ)
pub fn reserved_kinds(
    txs: &[Tx],
    recs: &[Recurring],
    discipline: &Discipline,
    today: NaiveDate,
) -> Vec<UtilityKind> {
    if !discipline.utilities.reserve_in_forecast {
        return Vec::new();
    }
    let ov = overview(txs, recs, discipline, today);
    let mut out = Vec::new();
    for st in [&ov.electricity, &ov.water] {
        if !st.covered_by_recurring && (st.this_month.is_some() || st.last_month.is_some()) {
            out.push(st.kind);
        }
    }
    out
}

/// สร้างรายการ `Planned` สังเคราะห์สำหรับกันเงินสำรองค่าน้ำ/ค่าไฟในช่วง `(today..=target]`
pub fn forecast_reserves(
    txs: &[Tx],
    recs: &[Recurring],
    discipline: &Discipline,
    today: NaiveDate,
    target: NaiveDate,
) -> Vec<Planned> {
    if !discipline.utilities.reserve_in_forecast {
        return Vec::new();
    }
    let max_target = target.min(today + Duration::days(3650));
    if max_target < today {
        return Vec::new();
    }
    let ov = overview(txs, recs, discipline, today);
    let mut out = Vec::new();

    for st in [&ov.electricity, &ov.water] {
        if st.covered_by_recurring {
            continue;
        }
        let (mut y, mut m, amount) = if let Some(cur) = &st.this_month {
            if cur.total <= 0.0 {
                continue;
            }
            let (ny, nm) = next_ym(today.year(), today.month());
            (ny, nm, cur.total)
        } else if let Some(prev) = &st.last_month {
            if prev.total <= 0.0 {
                continue;
            }
            (today.year(), today.month(), prev.total)
        } else {
            continue;
        };

        loop {
            let raw_due = plan::pay_date(y, m, st.typical_day);
            let due = if (y, m) == (today.year(), today.month()) {
                raw_due.max(today)
            } else {
                raw_due
            };
            if due > max_target {
                break;
            }
            if !has_manual_planned_in_month(st.kind, &discipline.planned, y, m) {
                out.push(Planned {
                    id: format!("util:{}:{y:04}-{m:02}", st.kind.id()),
                    name: st.kind.default_note_th().into(),
                    amount,
                    date: due,
                    category: "bills".into(),
                });
            }
            (y, m) = next_ym(y, m);
        }
    }
    out.sort_by_key(|p| p.date);
    out
}

pub fn effective_planned(
    txs: &[Tx],
    recs: &[Recurring],
    discipline: &Discipline,
    today: NaiveDate,
    target: NaiveDate,
) -> Vec<Planned> {
    let mut out = discipline.planned.clone();
    out.extend(forecast_reserves(txs, recs, discipline, today, target));
    out
}

pub fn is_reserved_tx(tx: &Tx, reserved: &[UtilityKind]) -> bool {
    !reserved.is_empty()
        && !tx.is_auto()
        && classify(tx).is_some_and(|k| reserved.contains(&k))
}

/// คืนรายการสำหรับใช้เทรน `brain::think` โดยตัดรายการค่าน้ำค่าไฟในอดีตที่ระบบกันสำรองแยกไว้แล้วออก
/// (รายการลงวันอนาคตเกิน `today` และรายการอื่นยังอยู่ครบ)
pub fn txs_for_forecast(txs: &[Tx], reserved: &[UtilityKind], today: NaiveDate) -> Vec<Tx> {
    if reserved.is_empty() {
        return txs.to_vec();
    }
    txs.iter()
        .filter(|t| !(t.date <= today && is_reserved_tx(t, reserved)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cash;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn exp(id: &str, date: &str, amount: f64, cat: &str, note: Option<&str>) -> Tx {
        Tx {
            id: id.into(),
            kind: Kind::Expense,
            amount,
            category: cat.into(),
            note: note.map(String::from),
            date: d(date),
            created_at: None,
            source_key: None,
        }
    }

    #[test]
    fn classifies_utilities_and_rejects_false_positives_and_combined() {
        assert_eq!(classify_text(Some("ค่าไฟเดือนนี้"), "bills"), Some(UtilityKind::Electricity));
        assert_eq!(classify_text(Some("MEA"), "other"), Some(UtilityKind::Electricity));
        assert_eq!(classify_text(Some("การไฟฟ้าส่วนภูมิภาค PEA"), "bills"), Some(UtilityKind::Electricity));
        assert_eq!(classify_text(Some("ค่าน้ำประปา"), "bills"), Some(UtilityKind::Water));
        assert_eq!(classify_text(Some("MWA กปน."), "other"), Some(UtilityKind::Water));
        assert_eq!(classify_text(Some("ไฟ"), "bills"), Some(UtilityKind::Electricity));
        assert_eq!(classify_text(Some("น้ำ"), "bills"), Some(UtilityKind::Water));

        // False positives
        for note in [
            "ค่าน้ำมัน",
            "เติมน้ำมัน ปตท",
            "น้ำดื่ม",
            "น้ำเปล่า 7-11",
            "รถไฟฟ้า BTS",
            "ไฟแช็ก",
            "กาน้ำร้อน",
            "น้ำ",
            "ไฟ",
        ] {
            let cat = if note == "น้ำ" || note == "ไฟ" { "food" } else { "travel" };
            assert_eq!(classify_text(Some(note), cat), None, "false positive for {note}");
        }
        // Combined utility note -> None
        assert_eq!(classify_text(Some("ค่าน้ำค่าไฟ"), "bills"), None);
        assert_eq!(classify_text(Some("ค่าน้ำ + ค่าไฟ"), "bills"), None);
    }

    #[test]
    fn overview_handles_year_boundary_diffs_and_history() {
        let today = d("2026-01-17");
        let txs = vec![
            exp("e1", "2025-11-25", 900.0, "bills", Some("ค่าไฟ")),
            exp("e2", "2025-12-25", 1000.0, "bills", Some("ค่าไฟ")),
            exp("e3", "2026-01-10", 1250.0, "bills", Some("MEA")),
            exp("w1", "2025-10-20", 150.0, "bills", Some("ค่าน้ำ")),
        ];
        let disc = Discipline::default();
        let ov = overview(&txs, &[], &disc, today);

        assert_eq!(ov.electricity.this_month.as_ref().map(|m| m.total), Some(1250.0));
        assert_eq!(ov.electricity.last_month.as_ref().map(|m| m.total), Some(1000.0));
        assert_eq!(ov.electricity.diff, Some(250.0));
        assert!((ov.electricity.diff_pct.unwrap() - 25.0).abs() < 1e-9);
        assert_eq!(ov.electricity.recent_months.len(), 3);
        assert_eq!(ov.electricity.pending_reserve, None); // already paid in Jan

        // Water had no Dec 2025 bill, only Oct 2025 -> latest_prior is Oct 2025, no pending_reserve
        assert_eq!(ov.water.this_month, None);
        assert_eq!(ov.water.last_month, None);
        assert_eq!(ov.water.latest_prior.as_ref().map(|m| (m.year, m.month, m.total)), Some((2025, 10, 150.0)));
        assert_eq!(ov.water.pending_reserve, None);
    }

    #[test]
    fn paying_utility_bill_matching_last_month_preserves_daily_allowance() {
        let today = d("2026-12-17");
        let target = d("2026-12-31");
        let disc = Discipline::default();
        let txs_before = vec![
            exp("e_nov", "2026-11-25", 1000.0, "bills", Some("ค่าไฟ")),
            exp("f1", "2026-12-16", 100.0, "food", Some("ข้าว")),
        ];
        let bal_before = 5000.0;
        let reserved_before = reserved_kinds(&txs_before, &[], &disc, today);
        let planned_before = effective_planned(&txs_before, &[], &disc, today, target);
        let spent_before = budget::spent_on_excluding_utilities(&txs_before, today, &reserved_before);
        let allow_before = cash::Schedule::new(bal_before, today, target, &txs_before, &[], &[], &planned_before)
            .allowance(spent_before)
            .per_day;

        // Now user pays today's ฿1,000 electricity bill -> cash drops by 1000, this_month is paid
        let mut txs_after = txs_before.clone();
        txs_after.push(exp("e_dec", "2026-12-17", 1000.0, "bills", Some("ค่าไฟ")));
        let bal_after = 4000.0;
        let reserved_after = reserved_kinds(&txs_after, &[], &disc, today);
        let planned_after = effective_planned(&txs_after, &[], &disc, today, target);
        let spent_after = budget::spent_on_excluding_utilities(&txs_after, today, &reserved_after);
        let allow_after = cash::Schedule::new(bal_after, today, target, &txs_after, &[], &[], &planned_after)
            .allowance(spent_after)
            .per_day;

        assert_eq!(allow_before, allow_after);

        // Also when typical_day is earlier in the month (e.g. day 10 < today 17)
        let mut disc_early = disc.clone();
        disc_early.utilities.electricity_day = Some(10);
        let p_early = effective_planned(&txs_before, &[], &disc_early, today, target);
        assert_eq!(p_early[0].date, today);
        let allow_early = cash::Schedule::new(bal_before, today, target, &txs_before, &[], &[], &p_early)
            .allowance(spent_before)
            .per_day;
        assert_eq!(allow_early, allow_after);
    }

    #[test]
    fn recurring_and_manual_planned_prevent_duplicate_utility_reserve() {
        let today = d("2026-12-10");
        let target = d("2026-12-31");
        let txs = vec![
            exp("e1", "2026-11-20", 1200.0, "bills", Some("ค่าไฟ")),
            exp("w1", "2026-11-20", 200.0, "bills", Some("ค่าน้ำ")),
        ];
        let recs = vec![Recurring {
            id: "r1".into(),
            kind: Kind::Expense,
            name: "ค่าไฟหอ".into(),
            amount: 1200.0,
            day: 20,
            category: "bills".into(),
            start_date: d("2026-01-01"),
            active: true,
            last_posted: None,
        }];
        let mut disc = Discipline::default();
        disc.planned.push(Planned {
            id: "p1".into(),
            name: "ค่าน้ำ ธ.ค.".into(),
            amount: 220.0,
            date: d("2026-12-22"),
            category: "bills".into(),
        });
        let reserves = forecast_reserves(&txs, &recs, &disc, today, target);
        assert!(reserves.is_empty(), "expected no duplicate reserves, got {reserves:?}");
    }
}
