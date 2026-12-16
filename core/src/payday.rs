//! วันเงินเข้า: แบ่งเงินให้ในคลิกเดียว
//!
//! พอจดรายรับก้อนใหญ่ แอปเสนอแผนเดียวที่ทำได้จริง:
//! 1. **บิลที่ต้องจ่ายก่อนเงินรอบหน้า** — แค่บอกให้รู้ (สมองหักไว้ในคำทำนายอยู่แล้ว ไม่ต้องย้ายเงิน)
//! 2. **หยอดเป้าออม** — ไม่เกิน 10% ของเงินที่เข้า และต้องไม่ทำให้เงินไม่พอใช้ถึงรอบหน้า
//! 3. **งบต่อวันจนถึงรอบหน้า** — คิดจากเงินที่เหลือหลังหยอดออมแล้ว
//!
//! ยืนยันทีเดียว: หยอดเป้า + ตั้งงบต่อวัน

use crate::cash::Schedule;
use crate::discipline::{goal_per_day, SavingsGoal};
use chrono::NaiveDate;

/// บิลหนึ่งรายการที่จะถึงก่อนเงินรอบหน้า
#[derive(Debug, Clone, PartialEq)]
pub struct Bill {
    pub name: String,
    pub amount: f64,
    pub date: NaiveDate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Split {
    /// เงินที่เพิ่งเข้า
    pub income: f64,
    /// บิลก่อนเงินรอบหน้า (เรียงตามวันที่)
    pub bills: Vec<Bill>,
    /// หยอดเป้าไหน เท่าไหร่ (None = ไม่หยอด เพราะไม่มีเป้า หรือเงินไม่พอ)
    pub save: Option<(String, String, f64)>,
    /// งบต่อวันหลังหยอดออมแล้ว (ปัดลงเป็นบาทเต็ม)
    pub per_day: f64,
    /// ถึงวันไหน (วันก่อนเงินรอบหน้า)
    pub until: NaiveDate,
    pub days: i64,
}

/// เงินเข้าก้อนนี้ "ใหญ่พอ" จะเสนอแผนแบ่งไหม: อย่างน้อย ฿300 และไม่น้อยกว่า 3 วันของที่ใช้ปกติ
pub fn worth_splitting(income: f64, pace_per_day: Option<f64>) -> bool {
    income >= 300.0 && income >= pace_per_day.unwrap_or(0.0) * 3.0
}


/// วางแผนแบ่งเงิน
///
/// - `schedule`: ตารางเงินตั้งแต่วันนี้ถึงวันก่อนเงินรอบหน้า (รวมเงินที่เพิ่งเข้าแล้ว)
/// - `bills`: รายจ่ายประจำ/ที่วางแผนไว้ภายในช่วงนั้น
/// - `pace`: คาดว่าใช้วันละเท่าไหร่ (ไม่รู้ = ไม่ตรวจว่าพอไหม แค่ไม่หยอดเกิน 10%)
/// - เลือกเป้าที่ "ต้องออมต่อวันมากสุด" (ใกล้กำหนดสุด) ก่อน ไม่มีกำหนดเลย → เป้าที่ใกล้ครบที่สุด
pub fn plan(income: f64, schedule: &Schedule, bills: Vec<Bill>, goals: &[SavingsGoal], pace: Option<f64>, spent_today: f64) -> Split {
    let today = schedule.today;
    let mut open: Vec<&SavingsGoal> = goals.iter().filter(|g| g.target - g.saved >= 1.0).collect();
    open.sort_by(|a, b| {
        let need = |g: &SavingsGoal| goal_per_day(g, today).unwrap_or(0.0);
        need(b).total_cmp(&need(a)).then((a.target - a.saved).total_cmp(&(b.target - b.saved)))
    });
    let mut save = None;
    let mut after_schedule = schedule.clone();
    if let Some(g) = open.first() {
        // ไม่เกิน 10% ของที่เข้า ไม่เกินที่เป้าขาด ปัดลงเป็นหลักสิบ (คิดเป็นสตางค์กัน float drift)
        let cap_cents = if income.is_finite() && income > 0.0 && g.target.is_finite() && g.saved.is_finite() {
            let ten_pct = crate::cash::satang(income * 0.10);
            let left = (crate::cash::satang(g.target) - crate::cash::satang(g.saved)).max(0);
            ten_pct.min(left).max(0)
        } else {
            0
        };
        let cap_steps = cap_cents / 1000;
        let ok = |steps: i64| -> bool {
            let saved = (steps * 10) as f64;
            let after = schedule.with_balance_delta(-saved);
            if after.assess(0.0, spent_today).first_gap.is_some() {
                return false;
            }
            match pace.filter(|p| p.is_finite() && *p > 0.0) {
                Some(p) => after.allowance(spent_today).per_day + 1e-9 >= p,
                None => true,
            }
        };
        let mut lo = 0i64;
        let mut hi = if ok(0) { cap_steps } else { 0 };
        while lo < hi {
            let mid = lo + (hi - lo + 1) / 2;
            if ok(mid) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        if lo >= 1 {
            let amount = (lo * 10) as f64;
            after_schedule = schedule.with_balance_delta(-amount);
            save = Some((g.id.clone(), g.name.clone(), amount));
        }
    }
    let per_day = after_schedule.allowance(spent_today).per_day.max(0.0).floor();
    let mut bills = bills;
    bills.sort_by(|a, b| a.date.cmp(&b.date).then(a.name.cmp(&b.name)));
    Split { income, bills, save, per_day, until: schedule.target, days: schedule.days() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Recurring};
    use chrono::Duration;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn goal(id: &str, target: f64, saved: f64, deadline: Option<&str>) -> SavingsGoal {
        SavingsGoal { id: id.into(), name: id.into(), target, saved, deadline: deadline.map(d), icon: "star".into() }
    }

    #[test]
    fn splits_a_payday_into_save_and_daily_budget() {
        let today = d("2026-12-01");
        // เงินในมือ 3,000 (รวมที่เพิ่งเข้า) ถึง 30 ธ.ค. = 30 วัน · ค่าเน็ต 299 วันที่ 5
        let s = Schedule::new(3000.0, today, d("2026-12-30"), &[], &[], &[], &[]);
        let bills = vec![Bill { name: "ค่าเน็ต".into(), amount: 299.0, date: d("2026-12-05") }];
        let goals = [goal("phone", 1500.0, 400.0, Some("2026-12-31")), goal("trip", 5000.0, 0.0, None)];
        let p = plan(3000.0, &s, bills, &goals, Some(70.0), 0.0);
        // เป้าที่ใกล้กำหนดก่อน · 10% ของ 3,000 = 300
        assert_eq!(p.save, Some(("phone".into(), "phone".into(), 300.0)));
        // (3,000 − 300) ÷ 30 = 90
        assert_eq!((p.per_day, p.days), (90.0, 30));
        assert_eq!(p.bills.len(), 1);
    }

    #[test]
    fn never_saves_so_much_that_money_runs_short() {
        let today = d("2026-12-01");
        let s = Schedule::new(1000.0, today, today + Duration::days(9), &[], &[], &[], &[]);
        let goals = [goal("phone", 1500.0, 0.0, None)];
        // ใช้วันละ 95 ตามปกติ งบได้ 100 → หยอดได้ไม่เกิน (100 − 95) × 10 = 50
        let p = plan(1000.0, &s, vec![], &goals, Some(95.0), 0.0);
        assert_eq!(p.save.map(|s| s.2), Some(50.0));
        // ใช้วันละ 100 พอดี → ไม่หยอดเลย
        assert_eq!(plan(1000.0, &s, vec![], &goals, Some(100.0), 0.0).save, None);
        // เป้าเหลือแค่ 35 → หยอดแค่ 30 (ปัดหลักสิบ)
        let almost = [goal("phone", 1500.0, 1465.0, None)];
        assert_eq!(plan(1000.0, &s, vec![], &almost, None, 0.0).save.map(|s| s.2), Some(30.0));
        // ไม่มีเป้า → ไม่หยอด
        assert_eq!(plan(1000.0, &s, vec![], &[], None, 0.0).save, None);
    }

    #[test]
    fn cash_cliff_prevents_saving_past_near_term_bills_and_preserves_satang_precision() {
        let today = d("2026-12-01");
        let recs = [
            Recurring {
                id: "bill".into(),
                kind: Kind::Expense,
                name: "rent".into(),
                amount: 2000.0,
                day: 2,
                category: "housing".into(),
                start_date: today,
                active: true,
                last_posted: None,
            },
            Recurring {
                id: "sal".into(),
                kind: Kind::Income,
                name: "salary".into(),
                amount: 4000.0,
                day: 3,
                category: "salary".into(),
                start_date: today,
                active: true,
                last_posted: None,
            },
        ];
        let s = Schedule::new(2200.0, today, d("2026-12-30"), &[], &recs, &[], &[]);
        let goals = [goal("phone", 5000.0, 0.0, None)];
        // base allowance on Dec 1-2 = (2200 - 2000) / 2 = 100/day (Dec 3 salary brings +4000 afterwards)
        let p_pace = plan(2000.0, &s, vec![], &goals, Some(90.0), 0.0);
        assert_eq!(p_pace.save.map(|x| x.2), Some(20.0));
        assert_eq!(p_pace.per_day, 90.0);
        // Without pace floor, saving 200 leaves exact 0/day before Dec 2 rent (not 93/day)
        let p_free = plan(2000.0, &s, vec![], &goals, None, 0.0);
        assert_eq!(p_free.save.map(|x| x.2), Some(200.0));
        assert_eq!(p_free.per_day, 0.0);
        // Larger Dec 2 bill = 2100 → saving 200 would cause Dec 2 shortfall, capped at 100!
        let tight_rec = [Recurring { amount: 2100.0, ..recs[0].clone() }, recs[1].clone()];
        let s_tight = Schedule::new(2200.0, today, d("2026-12-30"), &[], &tight_rec, &[], &[]);
        let p_tight = plan(2000.0, &s_tight, vec![], &goals, None, 0.0);
        assert_eq!(p_tight.save.map(|x| x.2), Some(100.0));
        // Satang precision: 100.1 - 50.1 = 50.0 exact
        let s_dec = Schedule::new(100.1, today, today, &[], &[], &[], &[]);
        let p_dec = plan(500.0, &s_dec, vec![], &goals, Some(50.1), 0.0);
        assert_eq!(p_dec.save.map(|x| x.2), Some(50.0));
    }

    #[test]
    fn only_big_incomes_get_a_plan() {
        assert!(worth_splitting(3000.0, Some(150.0)));
        assert!(!worth_splitting(200.0, None));
        assert!(!worth_splitting(400.0, Some(150.0)));
    }
}
