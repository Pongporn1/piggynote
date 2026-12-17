//! จำลองผลกระทบของการ์ด Action ก่อนผู้ใช้กดยืนยัน (Impact Preview: before → after)
//!
//! ใช้คณิตศาสตร์สตางค์และ `cash::Schedule` ชุดเดียวกับหน้าหลัก เพื่อให้ตัวเลขก่อน/หลังตรงเป๊ะ

use crate::agent::{resolve, Action};
use crate::budget;
use crate::cash;
use crate::category;
use crate::discipline::{self, Planned, SavingsGoal};
use crate::model::{Kind, Loan, LoanDir, Profile, Recurring, Tx};
use crate::plan::{self, Projection};
use crate::utilities;
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    /// ปลอดภัยหรือทำให้สถานการณ์การเงินดีขึ้น
    Safe,
    /// กระทบงบรายวันหรือรันเวย์ลง แต่ยังไม่ขาดมือ
    Caution,
    /// ทำให้เงินติดลบ หรือทำให้ยอดขาดมือถึงวันเป้าหมายเพิ่มขึ้น
    Danger,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Impact {
    pub balance_before: f64,
    pub balance_after: f64,
    pub daily_before: Option<f64>,
    pub daily_after: Option<f64>,
    pub until_before: Option<NaiveDate>,
    pub until_after: Option<NaiveDate>,
    pub shortfall_before: f64,
    pub shortfall_after: f64,
    pub risk: Risk,
}

#[derive(Debug, Clone, Copy)]
struct Metrics {
    balance: f64,
    daily: Option<f64>,
    until: Option<NaiveDate>,
    shortfall: f64,
}

fn measure(
    profile: &Profile,
    txs: &[Tx],
    recs: &[Recurring],
    loans: &[Loan],
    today: NaiveDate,
    pace_per_day: Option<f64>,
) -> Metrics {
    let savings = discipline::savings_total(&profile.discipline);
    let balance = cash::balance_as_of(profile, txs, loans, savings, today);
    let reserved = utilities::reserved_kinds(txs, recs, &profile.discipline, today);
    let spent_today = budget::spent_on_excluding_utilities(txs, today, &reserved);
    let target = plan::target_date(profile.goal_date, recs, today);
    let planned_target = utilities::effective_planned(txs, recs, &profile.discipline, today, target);
    let schedule = cash::Schedule::new(balance, today, target, txs, recs, loans, &planned_target);
    let allow = schedule.allowance(spent_today);
    let daily = profile.daily_budget.or_else(|| {
        let v = if allow.days <= 1 { allow.per_day } else { allow.per_day.floor() };
        (v.is_finite() && v >= 0.0).then_some(v)
    });
    let avg = budget::daily_average_excluding_utilities(txs, today, budget::FORECAST_WINDOW_DAYS, &reserved)
        .map(|a| a.per_day);
    let scope = discipline::effective_daily_scope(profile);
    let pace = if scope.is_all() {
        profile.daily_budget.or(pace_per_day).or(avg)
    } else {
        pace_per_day.or(avg).or(profile.daily_budget)
    };
    let shortfall = schedule.assess(pace.unwrap_or(0.0), spent_today).shortfall;
    let horizon_end = today + Duration::days(365);
    let planned_horizon = utilities::effective_planned(txs, recs, &profile.discipline, today, horizon_end);
    let forecast = cash::Schedule::new(balance, today, horizon_end, txs, recs, loans, &planned_horizon);
    let until = match forecast.project(pace, spent_today) {
        Projection::Until { until, .. } => Some(until),
        Projection::Beyond { horizon } => Some(horizon),
        Projection::Broke => Some(today),
        Projection::NeedData => None,
    };
    Metrics { balance, daily, until, shortfall }
}

fn last_manual_idx(txs: &[Tx]) -> Option<usize> {
    txs.iter()
        .enumerate()
        .filter(|(_, t)| !t.is_auto() && !t.id.starts_with("local-"))
        .max_by(|(_, a), (_, b)| a.created_at.cmp(&b.created_at).then(a.date.cmp(&b.date)))
        .map(|(i, _)| i)
}

fn apply_one(
    profile: &mut Profile,
    txs: &mut Vec<Tx>,
    recs: &mut Vec<Recurring>,
    loans: &mut Vec<Loan>,
    action: &Action,
    today: NaiveDate,
    seq: &mut usize,
) -> bool {
    *seq += 1;
    let syn_id = format!("sim-{}", *seq);
    match action {
        Action::AddTx { kind, amount, category, note, date } => {
            txs.push(Tx {
                id: syn_id,
                kind: *kind,
                amount: *amount,
                category: category.clone(),
                note: note.clone(),
                date: date.unwrap_or(today),
                created_at: None,
                source_key: None,
            });
            true
        }
        Action::EditLastTx { amount, category, note } => {
            let Some(i) = last_manual_idx(txs) else { return false };
            if let Some(a) = amount {
                txs[i].amount = *a;
            }
            if let Some(c) = category {
                if category::find(txs[i].kind, c).is_some() {
                    txs[i].category = c.clone();
                }
            }
            if let Some(n) = note {
                txs[i].note = Some(n.clone());
            }
            true
        }
        Action::DeleteLastTx => {
            let Some(i) = last_manual_idx(txs) else { return false };
            txs.remove(i);
            true
        }
        Action::EditTx { target, kind, amount, category, note, date } => {
            let Some(id) = resolve(txs, target, |t| &t.id).map(|t| t.id.clone()) else { return false };
            if let Some(t) = txs.iter_mut().find(|t| t.id == id) {
                if let Some(k) = kind {
                    t.kind = *k;
                }
                if let Some(a) = amount {
                    t.amount = *a;
                }
                if let Some(c) = category {
                    t.category = category::find_or_other(t.kind, c).id.to_string();
                }
                if let Some(n) = note {
                    t.note = Some(n.clone());
                }
                if let Some(d) = date {
                    t.date = *d;
                }
                return true;
            }
            false
        }
        Action::DeleteTx { target } => {
            let Some(id) = resolve(txs, target, |t| &t.id).map(|t| t.id.clone()) else { return false };
            txs.retain(|t| t.id != id);
            true
        }
        Action::SetDailyBudget { amount } => {
            profile.daily_budget = *amount;
            true
        }
        Action::SetGoalDate { date } => {
            profile.goal_date = *date;
            true
        }
        Action::AddRecurring { kind, name, amount, day, category } => {
            recs.push(Recurring {
                id: syn_id,
                kind: *kind,
                name: name.clone(),
                amount: *amount,
                day: *day,
                category: category.clone(),
                start_date: today,
                active: true,
                last_posted: None,
            });
            true
        }
        Action::EditRecurring { target, kind, name, amount, day, category } => {
            let Some(id) = resolve(recs, target, |r| &r.id).map(|r| r.id.clone()) else { return false };
            if let Some(r) = recs.iter_mut().find(|r| r.id == id) {
                if let Some(k) = kind {
                    r.kind = *k;
                }
                if let Some(n) = name {
                    r.name = n.clone();
                }
                if let Some(a) = amount {
                    r.amount = *a;
                }
                if let Some(d) = day {
                    r.day = *d;
                }
                if let Some(c) = category {
                    r.category = category::find_or_other(r.kind, c).id.to_string();
                }
                return true;
            }
            false
        }
        Action::DeleteRecurring { target } => {
            let Some(id) = resolve(recs, target, |r| &r.id).map(|r| r.id.clone()) else { return false };
            recs.retain(|r| r.id != id);
            true
        }
        Action::AddPlanned { name, amount, date, category } => {
            profile.discipline.planned.push(Planned {
                id: syn_id,
                name: name.clone(),
                amount: *amount,
                date: *date,
                category: category.clone().unwrap_or_else(|| "other".into()),
            });
            true
        }
        Action::DeletePlanned { target } => {
            let Some(id) = resolve(&profile.discipline.planned, target, |p| &p.id).map(|p| p.id.clone()) else { return false };
            profile.discipline.planned.retain(|p| p.id != id);
            true
        }
        Action::AddLoan { direction, person, amount, due, paid_for } => {
            let nl = crate::model::NewLoan {
                direction: *direction,
                person: person.clone(),
                amount: *amount,
                date: today,
                due_date: *due,
                note: paid_for.clone(),
            };
            loans.push(Loan {
                id: syn_id.clone(),
                direction: *direction,
                person: person.clone(),
                amount: *amount,
                paid: 0.0,
                date: today,
                due_date: *due,
                note: paid_for.clone(),
                settled: false,
            });
            if *direction == LoanDir::Borrow {
                if let Some(what) = paid_for.as_deref() {
                    if let Some(exp) = crate::model::paid_for_expense(&nl, what, "other".into()) {
                        txs.push(Tx {
                            id: format!("{syn_id}-exp"),
                            kind: exp.kind,
                            amount: exp.amount,
                            category: exp.category,
                            note: exp.note,
                            date: exp.date,
                            created_at: None,
                            source_key: None,
                        });
                    }
                }
            }
            true
        }
        Action::RepayLoan { target, amount } => {
            let Some(id) = resolve(loans, target, |l| &l.id).map(|l| l.id.clone()) else { return false };
            if let Some(l) = loans.iter_mut().find(|l| l.id == id) {
                let left_c = (cash::satang(l.amount) - cash::satang(l.paid)).max(0);
                if left_c <= 0 {
                    return false;
                }
                let add_c = amount.map(|a| cash::satang(a).min(left_c)).unwrap_or(left_c);
                let paid_c = (cash::satang(l.paid) + add_c).min(cash::satang(l.amount));
                let settled = paid_c >= cash::satang(l.amount);
                l.paid = if settled { l.amount } else { cash::baht(paid_c) };
                l.settled = settled;
                return true;
            }
            false
        }
        Action::EditLoan { target, amount, due, .. } => {
            let Some(id) = resolve(loans, target, |l| &l.id).map(|l| l.id.clone()) else { return false };
            if let Some(l) = loans.iter_mut().find(|l| l.id == id) {
                if let Some(a) = amount {
                    l.amount = *a;
                }
                if let Some(d) = due {
                    l.due_date = Some(*d);
                }
                return true;
            }
            false
        }
        Action::DeleteLoan { target } => {
            let Some(id) = resolve(loans, target, |l| &l.id).map(|l| l.id.clone()) else { return false };
            loans.retain(|l| l.id != id);
            true
        }
        Action::AddSavingsGoal { name, target, deadline } => {
            profile.discipline.goals.push(SavingsGoal {
                id: syn_id,
                name: name.clone(),
                target: *target,
                saved: 0.0,
                deadline: *deadline,
                icon: "star".into(),
            });
            false // starting at ฿0 saved doesn't change cash yet
        }
        Action::SavingsMove { target, amount } => {
            let Some(id) = resolve(&profile.discipline.goals, target, |g| &g.id).map(|g| g.id.clone()) else { return false };
            if let Some(g) = profile.discipline.goals.iter_mut().find(|g| g.id == id) {
                let next_c = (cash::satang(g.saved) + cash::satang(*amount)).clamp(0, 10_000_000_000);
                g.saved = cash::baht(next_c);
                return true;
            }
            false
        }
        Action::CompleteSavingsGoal { target, log_expense } => {
            let Some(g) = resolve(&profile.discipline.goals, target, |g| &g.id).cloned() else { return false };
            profile.discipline.goals.retain(|x| x.id != g.id);
            if *log_expense == Some(true) && g.saved > 0.0 {
                txs.push(Tx {
                    id: format!("{syn_id}-goal"),
                    kind: Kind::Expense,
                    amount: g.saved,
                    category: "other".into(),
                    note: Some(g.name),
                    date: today,
                    created_at: None,
                    source_key: None,
                });
            }
            true
        }
        Action::DeleteSavingsGoal { target } => {
            let Some(id) = resolve(&profile.discipline.goals, target, |g| &g.id).map(|g| g.id.clone()) else { return false };
            profile.discipline.goals.retain(|g| g.id != id);
            true
        }
        Action::DecideWish { target, buy } => {
            if !*buy {
                return false;
            }
            let Some(w) = resolve(&profile.discipline.wishlist, target, |w| &w.id).cloned() else { return false };
            txs.push(Tx {
                id: format!("{syn_id}-wish"),
                kind: Kind::Expense,
                amount: w.price,
                category: w.category,
                note: Some(w.name),
                date: today,
                created_at: None,
                source_key: None,
            });
            true
        }
        Action::SetBalance { amount } => {
            let savings = discipline::savings_total(&profile.discipline);
            profile.start_balance = cash::start_balance_for(*amount, txs, loans, savings, today);
            true
        }
        Action::ApplyPlan { steps, .. } => {
            let mut any = false;
            for step in steps {
                if apply_one(profile, txs, recs, loans, step, today, seq) {
                    any = true;
                }
            }
            any
        }
        _ => false,
    }
}

/// จำลองผลกระทบของการ์ด 1 ใบหรือทั้งชุดต่อเงินในมือ งบต่อวัน รันเวย์ และยอดขาดมือ
/// คืน `None` ถ้าไม่มีผลกระทบต่อตัวเลขการเงิน (เช่น เปลี่ยนธีม เปิดหน้า หรือบันทึกลงความจำ)
pub fn preview(
    profile: &Profile,
    txs: &[Tx],
    recs: &[Recurring],
    loans: &[Loan],
    actions: &[Action],
    today: NaiveDate,
    pace_per_day: Option<f64>,
) -> Option<Impact> {
    if actions.is_empty() {
        return None;
    }
    let before = measure(profile, txs, recs, loans, today, pace_per_day);
    let mut sim_profile = profile.clone();
    let mut sim_txs = txs.to_vec();
    let mut sim_recs = recs.to_vec();
    let mut sim_loans = loans.to_vec();
    let mut seq = 0usize;
    let mut changed_any = false;
    for a in actions {
        if apply_one(&mut sim_profile, &mut sim_txs, &mut sim_recs, &mut sim_loans, a, today, &mut seq) {
            changed_any = true;
        }
    }
    if !changed_any {
        return None;
    }
    let after = measure(&sim_profile, &sim_txs, &sim_recs, &sim_loans, today, pace_per_day);
    let bal_diff = (after.balance - before.balance).abs();
    let daily_diff = match (before.daily, after.daily) {
        (Some(a), Some(b)) => (a - b).abs(),
        (None, None) => 0.0,
        _ => 1.0,
    };
    let short_diff = (after.shortfall - before.shortfall).abs();
    if bal_diff < 0.005 && daily_diff < 0.005 && before.until == after.until && short_diff < 0.005 {
        return None;
    }

    let risk = if after.balance < -0.005
        || after.shortfall > before.shortfall + 1.0
        || (after.shortfall > 0.01 && after.balance < before.balance - 0.005)
    {
        Risk::Danger
    } else if after.balance < before.balance - 0.005
        && (after.shortfall > 0.01
            || matches!((before.until, after.until), (Some(b), Some(a)) if a < b)
            || matches!((before.daily, after.daily), (Some(b), Some(a)) if a + 10.0 < b))
    {
        Risk::Caution
    } else {
        Risk::Safe
    };

    Some(Impact {
        balance_before: before.balance,
        balance_after: after.balance,
        daily_before: before.daily,
        daily_after: after.daily,
        until_before: before.until,
        until_after: after.until,
        shortfall_before: before.shortfall,
        shortfall_after: after.shortfall,
        risk,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn simulates_expense_repay_loan_and_bundled_plan_accurately() {
        let today = d("2026-11-10");
        let mut profile = Profile {
            start_balance: 3000.0,
            goal_date: Some(d("2026-11-30")),
            ..Default::default()
        };
        profile.discipline.goals.push(SavingsGoal {
            id: "g1111111-aaaa".into(),
            name: "ฉุกเฉิน".into(),
            target: 5000.0,
            saved: 500.0,
            deadline: None,
            icon: "star".into(),
        });
        let loans = vec![Loan {
            id: "l1111111-bbbb".into(),
            direction: LoanDir::Borrow,
            person: "นิว".into(),
            amount: 1000.0,
            paid: 0.0,
            date: d("2026-11-01"),
            due_date: Some(d("2026-11-20")),
            note: None,
            settled: false,
        }];
        // Balance now: 3000 + 1000 (borrowed) - 500 (saved) = 3500
        // Expense 4000 -> negative balance -> Danger!
        let big = Action::AddTx {
            kind: Kind::Expense,
            amount: 4000.0,
            category: "shopping".into(),
            note: Some("ของแพง".into()),
            date: Some(today),
        };
        let imp = preview(&profile, &[], &[], &loans, &[big], today, Some(100.0)).unwrap();
        assert_eq!(imp.balance_before, 3500.0);
        assert_eq!(imp.balance_after, -500.0);
        assert_eq!(imp.risk, Risk::Danger);

        // Repay 500 of borrowed loan -> balance drops from 3500 to 3000, due outflow shrinks too
        let repay = Action::RepayLoan { target: "l1111111".into(), amount: Some(500.0) };
        let imp_r = preview(&profile, &[], &[], &loans, &[repay], today, Some(100.0)).unwrap();
        assert_eq!(imp_r.balance_before, 3500.0);
        assert_eq!(imp_r.balance_after, 3000.0);

        // Bundled ApplyPlan: move 500 to savings + set daily budget 100
        let bundle = Action::ApplyPlan {
            title: "เก็บออม+คุมงบ".into(),
            steps: vec![
                Action::SavingsMove { target: "g1111111".into(), amount: 500.0 },
                Action::SetDailyBudget { amount: Some(100.0) },
            ],
        };
        let imp_b = preview(&profile, &[], &[], &loans, &[bundle], today, Some(100.0)).unwrap();
        assert_eq!(imp_b.balance_before, 3500.0);
        assert_eq!(imp_b.balance_after, 3000.0);
        assert_eq!(imp_b.daily_after, Some(100.0));

        // Non-financial action returns None
        assert!(preview(&profile, &[], &[], &loans, &[Action::SetTheme { theme: "dark".into() }], today, Some(100.0)).is_none());
    }
}
