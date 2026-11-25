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

fn round_down(v: f64, step: f64) -> f64 {
    (v / step).floor() * step
}

/// วางแผนแบ่งเงิน
///
/// - `schedule`: ตารางเงินตั้งแต่วันนี้ถึงวันก่อนเงินรอบหน้า (รวมเงินที่เพิ่งเข้าแล้ว)
/// - `bills`: รายจ่ายประจำ/ที่วางแผนไว้ภายในช่วงนั้น
/// - `pace`: คาดว่าใช้วันละเท่าไหร่ (ไม่รู้ = ไม่ตรวจว่าพอไหม แค่ไม่หยอดเกิน 10%)
/// - เลือกเป้าที่ "ต้องออมต่อวันมากสุด" (ใกล้กำหนดสุด) ก่อน ไม่มีกำหนดเลย → เป้าที่ใกล้ครบที่สุด
pub fn plan(income: f64, schedule: &Schedule, bills: Vec<Bill>, goals: &[SavingsGoal], pace: Option<f64>, spent_today: f64) -> Split {
    let today = schedule.today;
    let base = schedule.allowance(spent_today).per_day;
    let mut open: Vec<&SavingsGoal> = goals.iter().filter(|g| g.target - g.saved >= 1.0).collect();
    open.sort_by(|a, b| {
        let need = |g: &SavingsGoal| goal_per_day(g, today).unwrap_or(0.0);
        need(b).total_cmp(&need(a)).then((a.target - a.saved).total_cmp(&(b.target - b.saved)))
    });
    let mut save = None;
    if let Some(g) = open.first() {
        // ไม่เกิน 10% ของที่เข้า ไม่เกินที่เป้าขาด ปัดลงเป็นหลักสิบ
        let cap = if income.is_finite() && income > 0.0 && g.target.is_finite() && g.saved.is_finite() {
            round_down((income * 0.10).min((g.target - g.saved).max(0.0)), 10.0)
        } else {
            0.0
        };
        // หยอดแล้วงบต่อวันต้องยังไม่ต่ำกว่าที่ใช้ปกติ (คำนวณแบบ O(1) กันลูปค้าง)
        let days = schedule.days().max(1) as f64;
        let amount = match pace.filter(|p| p.is_finite()) {
            Some(p) => {
                let headroom = ((base - p) * days).max(0.0);
                cap.min(round_down(headroom + 1e-9, 10.0))
            }
            None => cap,
        };
        if amount >= 10.0 {
            save = Some((g.id.clone(), g.name.clone(), amount));
        }
    }
    let saved = save.as_ref().map(|s| s.2).unwrap_or(0.0);
    let per_day = (base - saved / schedule.days().max(1) as f64).max(0.0).floor();
    let mut bills = bills;
    bills.sort_by(|a, b| a.date.cmp(&b.date).then(a.name.cmp(&b.name)));
    Split { income, bills, save, per_day, until: schedule.target, days: schedule.days() }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn only_big_incomes_get_a_plan() {
        assert!(worth_splitting(3000.0, Some(150.0)));
        assert!(!worth_splitting(200.0, None));
        assert!(!worth_splitting(400.0, Some(150.0)));
    }
}
