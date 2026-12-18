//! โค้ชหมู — เมื่อแนวโน้มเงินจะไม่พอ บอก "แผน" ที่ทำตามได้จริง ไม่ใช่แค่ "ลดหมวดนี้วันละ X"
//!
//! แผนประกอบด้วยขั้นย่อยที่รวมกันแล้วปิดช่องว่างได้มากที่สุด เรียงจากทำง่าย → ทำยาก:
//! 1. **ซื้อของที่ซื้อซ้ำให้น้อยครั้งลง** (เช่น ชานมสัปดาห์ละ 7 แก้ว → 4 แก้ว) — ง่ายสุด เพราะเป็นการตัดสินใจครั้งละเรื่อง
//! 2. **ลดหมวดไม่จำเป็นที่เหลือ** ไม่เกินครึ่งหนึ่ง (ให้ยังมีความสุขได้บ้าง แผนที่โหดเกินไปคนเลิกทำ)
//! 3. **จ่ายต่อครั้งให้ถูกลงในหมวดจำเป็น** (เช่น ข้าวมื้อละ ฿85 → ฿65) ไม่เกิน 25% — ไม่ได้ให้อด แค่เลือกร้าน
//!
//! ถ้าทำครบแล้วยังไม่พอ จะบอกตรงๆ ว่าขาดอีกเท่าไหร่ และเสนอทางอื่น: ใช้เงินในกระปุกออม, ทวงเงินที่ให้ยืม,
//! หารายได้เพิ่ม — พร้อมบอกว่าถ้าทำตามแผนอย่างเดียว เงินจะพอถึงวันไหน

use crate::model::{Kind, Tx};
use crate::plan::ESSENTIAL;
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// ดูพฤติกรรมย้อนหลังกี่วัน
const WINDOW: i64 = 14;
/// หมวดจำเป็นที่ "เลือกจ่ายถูกลงได้" (ค่าหอ ค่าเน็ต ค่ารักษา ลดไม่ได้ด้วยการเลือกร้าน)
const NEGOTIABLE: [&str; 2] = ["food", "travel"];

/// หนึ่งขั้นของแผน — เก็บเป็นข้อมูล หน้าจอค่อยแปลเป็นประโยคไทย/อังกฤษ
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Step {
    /// ซื้อ `label` ให้น้อยลง: จากสัปดาห์ละ `from_week` ครั้ง เหลือ `to_week` ครั้ง (ครั้งละราว `price`)
    Fewer { label: String, category: String, price: f64, from_week: u32, to_week: u32, save_per_day: f64 },
    /// ลดทั้งหมวด: ตอนนี้ใช้วันละ `now_per_day`
    Trim { category: String, now_per_day: f64, save_per_day: f64 },
    /// จ่ายต่อครั้งให้ถูกลง: เฉลี่ยครั้งละ `from` → `to`
    Cheaper { category: String, from: f64, to: f64, save_per_day: f64 },
}

/// ชนิดของขั้น (ไว้จำว่าผู้ใช้ทำแบบไหนได้จริง)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Fewer,
    Trim,
    Cheaper,
}

const DEFAULT_ORDER: [StepKind; 3] = [StepKind::Fewer, StepKind::Trim, StepKind::Cheaper];

impl Step {
    pub fn kind(&self) -> StepKind {
        match self {
            Step::Fewer { .. } => StepKind::Fewer,
            Step::Trim { .. } => StepKind::Trim,
            Step::Cheaper { .. } => StepKind::Cheaper,
        }
    }

    /// ผู้ใช้ทำตามขั้นนี้ได้ไหม ในช่วง `from`–`to` (นับเฉพาะรายจ่ายที่จดเอง)
    /// - ซื้อน้อยครั้งลง: ซื้อไม่เกินที่ตั้งไว้ (เทียบเป็นต่อสัปดาห์)
    /// - ลดทั้งหมวด: ใช้ต่อวันลดลงได้อย่างน้อย 80% ของที่ตั้งเป้า
    /// - เลือกร้านถูกลง: จ่ายต่อครั้งเฉลี่ยไม่เกินเป้า + 5%
    pub fn kept(&self, txs: &[Tx], from: NaiveDate, to: NaiveDate) -> bool {
        let days = ((to - from).num_days() + 1).max(1) as f64;
        let mine = |c: &str| -> Vec<&Tx> {
            txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.category == c && t.date >= from && t.date <= to).collect()
        };
        match self {
            Step::Fewer { label, category, to_week, .. } => {
                let n = mine(category).iter().filter(|t| t.note.as_deref().is_some_and(|n| n.trim().to_lowercase() == label.trim().to_lowercase())).count() as f64;
                n / days * 7.0 <= *to_week as f64 + 0.5
            }
            Step::Trim { category, now_per_day, save_per_day } => {
                let per_day = mine(category).iter().map(|t| t.amount).sum::<f64>() / days;
                per_day <= now_per_day - save_per_day * 0.8
            }
            Step::Cheaper { category, to, .. } => {
                let v = mine(category);
                v.is_empty() || v.iter().map(|t| t.amount).sum::<f64>() / v.len() as f64 <= to * 1.05
            }
        }
    }

    pub fn save_per_day(&self) -> f64 {
        match self {
            Step::Fewer { save_per_day, .. } | Step::Trim { save_per_day, .. } | Step::Cheaper { save_per_day, .. } => *save_per_day,
        }
    }
}

/// แผนนี้ทำยากแค่ไหน (ดูจากว่าต้องลดกี่ % ของที่ใช้อยู่)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    /// ลดไม่ถึง 15%
    Easy,
    /// 15–35%
    Medium,
    /// 35–60%
    Hard,
    /// เกิน 60% หรือลดจนสุดแล้วยังไม่พอ — ต้องใช้ทางอื่นช่วย
    NotEnough,
}

/// ทางเลือกอื่นนอกจากการลดรายจ่าย
#[derive(Debug, Clone, PartialEq)]
pub enum Rescue {
    /// ดึงจากกระปุกออม `amount` บาท
    UseSavings { amount: f64 },
    /// ทวงเงินที่ให้คนอื่นยืมไว้ (รวม `amount`)
    CollectLoans { amount: f64 },
    /// หารายได้เพิ่ม / ขอค่าขนมเพิ่ม `amount` บาท
    ExtraIncome { amount: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// วันที่อยากให้เงินพอ
    pub target: NaiveDate,
    /// Days remaining, including today and the target date.
    pub days: i64,
    /// ใช้ได้วันละเท่าไหร่ถึงจะพอ
    pub allowed_per_day: f64,
    /// ตอนนี้ใช้วันละเท่าไหร่
    pub current_per_day: f64,
    /// ต้องลดรวมวันละเท่าไหร่
    pub need_cut: f64,
    /// ถ้าไม่ทำอะไรเลย จะขาดรวมกี่บาทก่อนถึงวันเป้าหมาย
    pub shortfall: f64,
    pub steps: Vec<Step>,
    /// ทำครบทุกขั้นแล้วประหยัดได้วันละเท่าไหร่ (ไม่เกิน need_cut)
    pub covered: f64,
    /// ทำครบแล้วยังขาดวันละเท่าไหร่
    pub still_short: f64,
    pub effort: Effort,
    /// ถ้าทำตามแผน (อย่างเดียว) เงินจะพอถึงวันไหน
    pub reach: NaiveDate,
    /// ทางเลือกเสริมเมื่อยังขาด
    pub rescue: Vec<Rescue>,
}

impl Plan {
    /// แผนปิดช่องว่างได้กี่ % (0–1)
    pub fn coverage(&self) -> f64 {
        if self.need_cut <= 0.0 { 1.0 } else { (self.covered / self.need_cut).clamp(0.0, 1.0) }
    }
}

/// ข้อมูลเสริมที่ช่วยให้แผนตรงกับสถานการณ์จริง
#[derive(Debug, Clone, Copy, Default)]
pub struct Context {
    /// สมองหมูคาดว่าจะใช้วันละเท่าไหร่ (ถ้ามี ใช้แทนค่าเฉลี่ย 14 วัน ให้ตรงกับการ์ด "พอใช้ถึง")
    pub expected_per_day: Option<f64>,
    /// เงินในกระปุกออม
    pub savings: f64,
    /// เงินที่คนอื่นยังไม่คืนเรา
    pub owed_to_me: f64,
    /// ลำดับขั้นที่จะลองก่อน (จาก `preferred_order`) — None = ลำดับปกติ
    pub order: Option<[StepKind; 3]>,
}

/// เรียงชนิดขั้นตามที่ผู้ใช้ "ทำได้จริง" บ่อยสุดในอดีต (โอกาสสำเร็จแบบเผื่อข้อมูลน้อย: (สำเร็จ+1) ÷ (ครั้ง+2))
/// เสมอกัน → ใช้ลำดับปกติ (ง่าย → ยาก)
pub fn preferred_order(history: &[(StepKind, bool)]) -> [StepKind; 3] {
    let rate = |k: StepKind| {
        let (ok, n): (f64, f64) = history.iter().filter(|h| h.0 == k).fold((0.0, 0.0), |a, h| (a.0 + if h.1 { 1.0 } else { 0.0 }, a.1 + 1.0));
        (ok + 1.0) / (n + 2.0)
    };
    let mut order = DEFAULT_ORDER;
    order.sort_by(|a, b| rate(*b).total_cmp(&rate(*a)));
    order
}

fn round5_down(v: f64) -> f64 {
    (v / 5.0).floor() * 5.0
}

/// วางแผนให้เงินพอถึง `target` — คืน None ถ้าไม่ต้องลดอะไร
/// `money` = เงินที่ใช้ได้จนถึงวันเป้าหมาย (รวมรายรับที่จะเข้า หักรายจ่ายประจำและหนี้แล้ว)
pub fn plan(txs: &[Tx], today: NaiveDate, target: NaiveDate, money: f64, ctx: Context) -> Option<Plan> {
    let schedule = crate::cash::Schedule::new(money, today, target, &[], &[], &[], &[]);
    scheduled(txs, &schedule, 0.0, ctx)
}

/// Coaching and the goal card share the same cash path and daily allowance.
pub fn scheduled(txs: &[Tx], schedule: &crate::cash::Schedule, spent_today: f64, ctx: Context) -> Option<Plan> {
    let (today, target) = (schedule.today, schedule.target);
    let manual = |t: &&Tx| t.kind == Kind::Expense && !t.is_auto();
    let first = txs.iter().filter(manual).filter(|t| t.date <= today).map(|t| t.date).min().unwrap_or(today);
    let start = first.max(today - Duration::days(WINDOW - 1));
    if start > today {
        return None;
    }
    let data_days = ((today - start).num_days() + 1) as f64;
    let recent: Vec<&Tx> = txs.iter().filter(manual).filter(|t| t.date >= start && t.date <= today).collect();
    let observed: f64 = recent.iter().map(|t| t.amount).sum::<f64>() / data_days;
    let current = ctx.expected_per_day.filter(|e| *e > 0.0).unwrap_or(observed);

    let days = schedule.days();
    let allowed = schedule.allowance(spent_today).per_day;
    let baseline = schedule.assess(current, spent_today);
    let fixed_gap = schedule.assess(0.0, spent_today).shortfall;
    let need_cut = (current - allowed).max(0.0) + fixed_gap / days as f64;
    // ต่างกันนิดเดียว (ไม่ถึง 2%) ไม่ต้องเตือนให้รำคาญ
    if baseline.shortfall < 0.01 || (fixed_gap < 0.01 && (need_cut <= 1.0 || need_cut < current * 0.02)) {
        return None;
    }

    let mut steps: Vec<Step> = Vec::new();
    let mut remaining = need_cut;

    // ยอดต่อวันของแต่ละหมวด (จะหักส่วนที่ขั้น 1 จัดการไปแล้วออก กันนับซ้ำ)
    let mut cat_per_day: HashMap<&str, f64> = HashMap::new();
    for t in &recent {
        *cat_per_day.entry(t.category.as_str()).or_default() += t.amount / data_days;
    }

    // ── ขั้น 1: ของไม่จำเป็นที่ซื้อซ้ำ → ซื้อให้น้อยครั้งลง (ไม่เกินครึ่ง) ──
    struct Group<'a> {
        label: String,
        category: &'a str,
        count: u32,
        total: f64,
    }
    let mut groups: HashMap<(String, &str), Group> = HashMap::new();
    for t in recent.iter().filter(|t| !ESSENTIAL.contains(&t.category.as_str())) {
        let Some(label) = t.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) else { continue };
        let g = groups
            .entry((label.to_lowercase(), t.category.as_str()))
            .or_insert_with(|| Group { label: label.to_string(), category: t.category.as_str(), count: 0, total: 0.0 });
        g.count += 1;
        g.total += t.amount;
    }
    let mut repeats: Vec<Group> = groups.into_values().filter(|g| g.count >= 3).collect();
    repeats.sort_by(|a, b| b.total.total_cmp(&a.total).then(a.label.cmp(&b.label)));
    // ทำทีละขั้นตามลำดับที่ผู้ใช้ "ทำได้จริง" บ่อยสุด (ดู `preferred_order`) — ค่าเริ่มต้น: ซื้อน้อยครั้งลง → ลดทั้งหมวด → เลือกร้านถูกลง
    let mut trimmed: Vec<&str> = vec![];
    for kind in ctx.order.unwrap_or(DEFAULT_ORDER) {
        match kind {
            StepKind::Fewer => {
                    for g in repeats.drain(..).take(2) {
                        if trimmed.contains(&g.category) {
                            continue; // ลดทั้งหมวดไปแล้ว ไม่นับซ้ำ
                        }
                        if remaining < 1.0 {
                            break;
                        }
                        let price = g.total / g.count as f64;
                        let from_week = (g.count as f64 / data_days * 7.0).round() as u32;
                        if from_week < 2 || price <= 0.0 {
                            continue;
                        }
                        // ลดเท่าที่จำเป็น แต่ไม่เกินครึ่งหนึ่งของที่เคยซื้อ
                        let needed = (remaining * 7.0 / price).ceil() as u32;
                        let cut = needed.clamp(1, from_week - from_week / 2);
                        let save = cut as f64 * price / 7.0;
                        *cat_per_day.entry(g.category).or_default() -= g.total / data_days;
                        steps.push(Step::Fewer { label: g.label, category: g.category.to_string(), price, from_week, to_week: from_week - cut, save_per_day: save });
                        remaining -= save;
                    }
            }
            StepKind::Trim => {
                    // ── ขั้น 2: หมวดไม่จำเป็นที่เหลือ → ลดไม่เกินครึ่ง ──
                    let mut flex: Vec<(&str, f64)> =
                        cat_per_day.iter().filter(|(c, v)| !ESSENTIAL.contains(*c) && **v >= 5.0).map(|(c, v)| (*c, *v)).collect();
                    flex.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
                    for (c, v) in flex.into_iter().take(2) {
                        let save = (v * 0.5).min(remaining);
                        if save < 3.0 {
                            continue;
                        }
                        trimmed.push(c);
                        steps.push(Step::Trim { category: c.to_string(), now_per_day: v, save_per_day: save });
                        remaining -= save;
                    }
            }
            StepKind::Cheaper => {
                    // ── ขั้น 3: หมวดจำเป็นที่เลือกร้านได้ → จ่ายต่อครั้งถูกลง (ไม่เกิน 25%) ──
                    for c in NEGOTIABLE {
                        if remaining < 3.0 {
                            break;
                        }
                        let of_cat: Vec<&&Tx> = recent.iter().filter(|t| t.category == c).collect();
                        let per_day = of_cat.iter().map(|t| t.amount).sum::<f64>() / data_days;
                        if of_cat.len() < 3 || per_day <= 0.0 {
                            continue;
                        }
                        let from = of_cat.iter().map(|t| t.amount).sum::<f64>() / of_cat.len() as f64;
                        // กินข้าววันปกติราคาประหยัดอยู่แล้ว (< 70 บาท/มื้อ) → ห้ามบอกให้ลดค่าอาหาร เพื่อไม่ให้กระทบการกินอยู่
                        if c == "food" && from < 70.0 {
                            continue;
                        }
                        let times_per_day = of_cat.len() as f64 / data_days;
                        let pct = (remaining / per_day).min(0.25);
                        // ปัดเป้าลงเป็นเลขจำง่าย (ลงท้าย 0 หรือ 5) และไม่ตั้งเป้ามื้อข้าวต่ำกว่าขั้นต่ำที่กินอิ่มได้จริง
                        let min_to = if c == "food" { 55.0 } else { 5.0 };
                        let mut to = round5_down(from * (1.0 - pct)).max(min_to);
                        // การปัดลงต้องไม่ทำให้ลดเกิน 25% (เช่น 73 → 50 แรงไป ให้เป็น 55)
                        if to < from * 0.75 {
                            to += 5.0;
                        }
                        if from - to < 3.0 {
                            continue;
                        }
                        let save = ((from - to) * times_per_day).min(remaining);
                        if save < 3.0 {
                            continue;
                        }
                        steps.push(Step::Cheaper { category: c.to_string(), from, to, save_per_day: save });
                        remaining -= save;
                    }
            }
        }
    }

    let covered = (need_cut - remaining.max(0.0)).min(current);
    let after = schedule.assess((current - covered).max(0.0), spent_today);
    let still_short = after.shortfall / days as f64;
    let ratio = need_cut / current.max(0.01);
    let effort = if still_short > 1.0 || ratio > 0.6 {
        Effort::NotEnough
    } else if ratio > 0.35 {
        Effort::Hard
    } else if ratio > 0.15 {
        Effort::Medium
    } else {
        Effort::Easy
    };
    // ทำตามแผนแล้วเงินอยู่ได้ถึงวันไหน
    let reach = after.first_gap.map(|d| (d - Duration::days(1)).max(today)).unwrap_or(target);
    let gap = after.shortfall;
    let mut rescue = Vec::new();
    if gap >= 1.0 {
        // ปิดส่วนที่ขาดทีละทาง: กระปุกออม → ทวงเงินที่ให้ยืม → ที่ยังเหลือค่อยหารายได้เพิ่ม
        // (เดิมบอก "หารายได้เพิ่ม" เท่ากับยอดที่ขาดทั้งก้อน ทั้งที่ทวงเงินคืนก็ช่วยไปส่วนหนึ่งแล้ว)
        let mut left = gap;
        if ctx.savings >= 1.0 {
            let use_ = ctx.savings.min(left);
            rescue.push(Rescue::UseSavings { amount: use_ });
            left -= use_;
        }
        if ctx.owed_to_me >= 1.0 && left >= 1.0 {
            let get = ctx.owed_to_me.min(left);
            rescue.push(Rescue::CollectLoans { amount: get });
            left -= get;
        }
        if left >= 1.0 {
            rescue.push(Rescue::ExtraIncome { amount: left });
        }
    }
    Some(Plan {
        target,
        days,
        allowed_per_day: allowed,
        current_per_day: current,
        need_cut,
        shortfall: baseline.shortfall,
        steps,
        covered,
        still_short,
        effort,
        reach,
        rescue,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn exp(date: &str, amount: f64, cat: &str, note: Option<&str>) -> Tx {
        Tx { id: "x".into(), kind: Kind::Expense, amount, category: cat.into(), note: note.map(String::from), date: d(date), created_at: None, source_key: None }
    }
    /// 7 วัน: ข้าว 2 มื้อ มื้อละ 80, ชานมวันละแก้ว 50, ช้อปปิ้งวันละ 40 → รวมวันละ 250
    fn week() -> Vec<Tx> {
        let mut txs = Vec::new();
        for day in 8..=14 {
            let date = format!("2026-11-{day:02}");
            txs.push(exp(&date, 80.0, "food", Some("ข้าว")));
            txs.push(exp(&date, 80.0, "food", None));
            txs.push(exp(&date, 50.0, "drink", Some("ชานม")));
            txs.push(exp(&date, 40.0, "shopping", None));
        }
        txs
    }

    #[test]
    fn small_gap_is_closed_by_buying_less_often() {
        // 17 inclusive days, 3,910 cash: 230/day, a 20/day cut.
        let p = plan(&week(), d("2026-11-14"), d("2026-11-30"), 3910.0, Context::default()).unwrap();
        assert_eq!((p.days, p.allowed_per_day, p.current_per_day, p.need_cut), (17, 230.0, 250.0, 20.0));
        assert_eq!(p.shortfall, 340.0);
        // ชานมสัปดาห์ละ 7 แก้ว → ลด 3 แก้ว (3×50/7 = 21.4 ≥ 20) ก็พอ ไม่ต้องแตะอย่างอื่น
        assert_eq!(p.steps.len(), 1);
        assert!(matches!(&p.steps[0], Step::Fewer { label, from_week: 7, to_week: 4, .. } if label == "ชานม"));
        assert_eq!((p.still_short, p.effort, p.reach), (0.0, Effort::Easy, d("2026-11-30")));
        assert!(p.rescue.is_empty());
        assert_eq!(p.coverage(), 1.0);
    }

    #[test]
    fn bigger_gap_adds_trim_then_cheaper_meals() {
        // ได้วันละ 180 → ต้องลด 70
        let p = plan(&week(), d("2026-11-14"), d("2026-11-30"), 3060.0, Context::default()).unwrap();
        assert_eq!(p.need_cut, 70.0);
        // 1) ชานมลดได้สูงสุด 4 แก้ว (ครึ่งหนึ่ง) = 28.6/วัน  2) ช้อปปิ้งลดครึ่ง = 20  3) ข้าวมื้อละ 80 → ถูกลง
        assert!(matches!(&p.steps[0], Step::Fewer { from_week: 7, to_week: 3, .. }));
        assert!(matches!(&p.steps[1], Step::Trim { category, save_per_day, .. } if category == "shopping" && *save_per_day == 20.0));
        let Step::Cheaper { category, from, to, save_per_day } = &p.steps[2] else { panic!("{:?}", p.steps) };
        assert_eq!((category.as_str(), *from, *to), ("food", 80.0, 65.0));
        // เหลือต้องลด 21.4 → ข้าวถูกลงมื้อละ 15 × 2 มื้อ = 30 แต่นับแค่ที่ต้องใช้
        assert!((save_per_day - (70.0 - 4.0 * 50.0 / 7.0 - 20.0)).abs() < 1e-9);
        assert!(p.still_short < 1e-9 && p.effort == Effort::Medium);
        // ไม่มีขั้นไหนให้ลดหมวดจำเป็นที่เลือกไม่ได้
        assert!(p.steps.iter().all(|s| !matches!(s, Step::Trim { category, .. } if ESSENTIAL.contains(&category.as_str()))));
    }

    #[test]
    fn says_so_honestly_when_cutting_is_not_enough() {
        // ได้วันละ 50 → ต้องลด 200 จาก 250: ลดจนสุดก็ไม่พอ
        let ctx = Context { savings: 500.0, owed_to_me: 110.0, expected_per_day: None, order: None };
        let p = plan(&week(), d("2026-11-14"), d("2026-11-30"), 850.0, ctx).unwrap();
        assert_eq!(p.effort, Effort::NotEnough);
        assert!(p.still_short > 100.0 && p.coverage() < 0.5);
        // ทำตามแผนแล้วอยู่ได้ไม่ถึงเป้า
        assert!(p.reach > d("2026-11-14") && p.reach < d("2026-11-30"));
        let gap = p.still_short * 17.0;
        // กระปุก 500 + ทวงคืน 110 ช่วยไปแล้ว → หารายได้เพิ่มแค่ส่วนที่เหลือ (ไม่ใช่ทั้งก้อน)
        assert_eq!(p.rescue, vec![Rescue::UseSavings { amount: 500.0 }, Rescue::CollectLoans { amount: 110.0 }, Rescue::ExtraIncome { amount: gap - 610.0 }]);
        // ขาดน้อยกว่าที่ทวงคืนได้ → ทวงแค่เท่าที่ขาด และไม่ต้องหารายได้เพิ่ม
        let small = Context { savings: 0.0, owed_to_me: 1_000_000.0, expected_per_day: None, order: None };
        let q = plan(&week(), d("2026-11-14"), d("2026-11-30"), 850.0, small).unwrap();
        let g = q.still_short * 17.0;
        assert_eq!(q.rescue, vec![Rescue::CollectLoans { amount: g }]);
        // ข้าวลดไม่เกิน 25%: 80 → 60
        assert!(p.steps.iter().any(|s| matches!(s, Step::Cheaper { to, .. } if *to == 60.0)));
        // มื้อละ 73 → เป้า 55 (ไม่ปัดลงไปถึง 50 ซึ่งเกิน 25%)
        let odd: Vec<Tx> = week().into_iter().map(|mut t| { if t.category == "food" { t.amount = 73.0; } t }).collect();
        let p = plan(&odd, d("2026-11-14"), d("2026-11-30"), 850.0, ctx).unwrap();
        assert!(p.steps.iter().any(|s| matches!(s, Step::Cheaper { to, .. } if *to == 55.0)));
    }

    #[test]
    fn no_plan_when_money_is_enough_and_uses_brain_pace() {
        assert!(plan(&week(), d("2026-11-14"), d("2026-11-20"), 100_000.0, Context::default()).is_none());
        // ต่างกันไม่ถึง 2% → ไม่เตือน
        assert!(plan(&week(), d("2026-11-14"), d("2026-11-30"), 4200.0, Context::default()).is_none());
        // สมองคาดว่าจะใช้ 300/วัน (เช่น ใกล้สุดสัปดาห์) → ใช้ค่านั้นแทนค่าเฉลี่ย 250
        let ctx = Context { expected_per_day: Some(300.0), ..Default::default() };
        assert_eq!(plan(&week(), d("2026-11-14"), d("2026-11-30"), 3910.0, ctx).unwrap().need_cut, 70.0);
        assert!(plan(&[], d("2026-11-14"), d("2026-11-30"), 10.0, Context::default()).is_none());
    }

    #[test]
    fn learns_which_kind_of_step_you_actually_keep() {
        // เคยทำ "ลดทั้งหมวด" ได้ 2/2 ครั้ง แต่ "ซื้อน้อยครั้งลง" พลาด 2/2 → ลองลดทั้งหมวดก่อน
        let hist = [(StepKind::Fewer, false), (StepKind::Fewer, false), (StepKind::Trim, true), (StepKind::Trim, true)];
        let order = preferred_order(&hist);
        assert_eq!(order[0], StepKind::Trim);
        assert_eq!(order[2], StepKind::Fewer);
        assert_eq!(preferred_order(&[]), DEFAULT_ORDER);
        let base = plan(&week(), d("2026-11-14"), d("2026-11-30"), 850.0, Context::default()).unwrap();
        let mine = plan(&week(), d("2026-11-14"), d("2026-11-30"), 850.0, Context { order: Some(order), ..Default::default() }).unwrap();
        assert_eq!(base.steps[0].kind(), StepKind::Fewer);
        assert_eq!(mine.steps[0].kind(), StepKind::Trim);
        // ลดทั้งหมวดไปแล้ว ไม่ซ้ำด้วย "ซื้อน้อยครั้งลง" ในหมวดเดียวกัน
        let trimmed: Vec<&String> = mine.steps.iter().filter_map(|s| match s { Step::Trim { category, .. } => Some(category), _ => None }).collect();
        assert!(mine.steps.iter().all(|s| !matches!(s, Step::Fewer { category, .. } if trimmed.contains(&category))));
    }

    #[test]
    fn checks_whether_a_step_was_kept() {
        let tx = |day: &str, amt: f64, cat: &str, note: &str| Tx { id: "x".into(), kind: Kind::Expense, amount: amt, category: cat.into(), note: Some(note.into()), date: d(day), created_at: None, source_key: None };
        let week2 = vec![tx("2026-11-16", 45.0, "drink", "ชานม"), tx("2026-11-18", 45.0, "drink", "ชานม"), tx("2026-11-17", 60.0, "food", "ข้าว")];
        let (from, to) = (d("2026-11-16"), d("2026-11-22"));
        assert!(Step::Fewer { label: "ชานม".into(), category: "drink".into(), price: 45.0, from_week: 6, to_week: 3, save_per_day: 19.0 }.kept(&week2, from, to));
        assert!(!Step::Fewer { label: "ชานม".into(), category: "drink".into(), price: 45.0, from_week: 6, to_week: 1, save_per_day: 32.0 }.kept(&week2, from, to));
        assert!(Step::Cheaper { category: "food".into(), from: 80.0, to: 60.0, save_per_day: 20.0 }.kept(&week2, from, to));
        assert!(!Step::Trim { category: "drink".into(), now_per_day: 20.0, save_per_day: 10.0 }.kept(&week2, from, to));
        // เก็บ/อ่านกลับเป็น JSON ได้ (เครื่องจำแผนที่เคยโชว์)
        let s = Step::Trim { category: "fun".into(), now_per_day: 30.0, save_per_day: 15.0 };
        let back: Step = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn never_tells_frugal_eaters_to_cut_affordable_meals() {
        // กินข้าวมื้อละ 50 บาทอยู่แล้ว + มีชานม/ช้อปปิ้ง และงบตึงมาก → โค้ชต้องไม่เสนอให้ลดราคาค่าอาหาร
        let mut txs = Vec::new();
        for day in 8..=14 {
            let date = format!("2026-11-{day:02}");
            txs.push(exp(&date, 50.0, "food", Some("ข้าว")));
            txs.push(exp(&date, 50.0, "food", Some("ข้าวเย็น")));
            txs.push(exp(&date, 50.0, "drink", Some("ชานม")));
            txs.push(exp(&date, 40.0, "shopping", None));
        }
        let p = plan(&txs, d("2026-11-14"), d("2026-11-30"), 850.0, Context::default()).unwrap();
        assert!(!p.steps.iter().any(|s| matches!(s, Step::Cheaper { category, .. } if category == "food")), "{:?}", p.steps);
        assert!(!p.steps.is_empty());
    }
}
