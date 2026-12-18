//! เครื่องตรวจจับสัญญาณเชิงรุกของ AI Agent (Proactive Triggers Engine)
//!
//! ทำงานแบบ deterministic ใน `piggy-core` (ใช้ร่วมกันทั้งหน้าเว็บ Home และ Worker Push)
//! 1. **Cash-Cliff**: บิลประจำ / รายจ่ายล่วงหน้า / หนี้ที่จะครบกำหนดใน 7 วัน ทำให้เงินมีโอกาสขาดมือ → เสนอปรับงบต่อวันทันที
//! 2. **Payday Autopilot**: เพิ่งมีรายรับก้อนใหญ่เข้าวันนี้หรือเมื่อวาน → เสนอแผนแบ่งเงิน (หยอดเป้าออม + ตั้งงบต่อวันปลอดภัย) ใน 1 แตะ
//! 3. **Watchdog**: จับรายการประจำซ้ำ, ค่าบริการรายเดือนที่ยังไม่ตั้งประจำ, และหมวดฟุ่มเฟือยที่สัปดาห์นี้พุ่ง → เสนอการ์ดแก้ทันที

use crate::agent::{short_ref, Action, Screen};
use crate::{alerts, budget, cash, category, discipline, payday, plan, utilities, Kind, Loan, Profile, Recurring, Tx};
use chrono::{Datelike, Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    CashCliff,
    PaydayAutopilot,
    Watchdog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    High = 0,
    Medium = 1,
    Low = 2,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    pub id: String,
    pub kind: TriggerKind,
    pub urgency: Urgency,
    pub title_th: String,
    pub title_en: String,
    pub body_th: String,
    pub body_en: String,
    pub action_label_th: String,
    pub action_label_en: String,
    pub action: Action,
}

fn baht(v: f64) -> String {
    let total_c = cash::satang(v.abs());
    let whole = total_c / 100;
    let frac = total_c % 100;
    let s = whole.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    let sign = if v < 0.0 && total_c > 0 { "-" } else { "" };
    format!("฿{sign}{out}{}", if frac > 0 { format!(".{frac:02}") } else { String::new() })
}

fn date_th(d: NaiveDate) -> String {
    const M: [&str; 12] = ["ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค."];
    format!("{} {}", d.day(), M[d.month0() as usize])
}

/// ตรวจหาสถานการณ์ที่ควรเตือนเชิงรุกพร้อม Action Card ที่กดทำได้ใน 1 แตะ (เรียงจากด่วนสุด, สูงสุด 3 รายการ)
pub fn scan(
    profile: &Profile,
    txs: &[Tx],
    recs: &[Recurring],
    loans: &[Loan],
    today: NaiveDate,
    pace_per_day: Option<f64>,
) -> Vec<Trigger> {
    let mut out: Vec<Trigger> = Vec::new();
    let savings = discipline::savings_total(&profile.discipline);
    let balance = cash::balance_as_of(profile, txs, loans, savings, today);
    let reserved = utilities::reserved_kinds(txs, recs, &profile.discipline, today);
    let spent_today = budget::spent_on_excluding_utilities(txs, today, &reserved);
    let avg = budget::daily_average_excluding_utilities(txs, today, budget::FORECAST_WINDOW_DAYS, &reserved)
        .map(|a| a.per_day);
    let scope = discipline::effective_daily_scope(profile);
    let pace = if scope.is_all() {
        profile.daily_budget.or(pace_per_day).or(avg)
    } else {
        pace_per_day.or(avg).or(profile.daily_budget)
    };

    // ── 1) Cash-Cliff: เช็ก 7 วันข้างหน้าว่ามีบิล/หนี้/รายจ่ายล่วงหน้าทำให้เงินขาดมือไหม ──
    let horizon_7 = today + Duration::days(7);
    let planned_7 = utilities::effective_planned(txs, recs, &profile.discipline, today, horizon_7);
    let sched_7 = cash::Schedule::new(balance, today, horizon_7, txs, recs, loans, &planned_7);
    let assess_7 = sched_7.assess(pace.unwrap_or(0.0), spent_today);
    if let Some(gap_day) = assess_7.first_gap {
        let has_outflow_by_gap = sched_7.events().any(|(d, amt)| d >= today && d <= gap_day && amt < -0.01);
        let bill_deepens_gap = sched_7.events().any(|(d, amt)| d >= today && amt < -0.01) && {
            let base_assess = cash::Schedule::new(balance, today, horizon_7, txs, &[], &[], &[])
                .assess(pace.unwrap_or(0.0), spent_today);
            assess_7.shortfall >= base_assess.shortfall + 10.0
        };
        if assess_7.shortfall >= 10.0 && (has_outflow_by_gap || bill_deepens_gap) {
            let target = plan::target_date(profile.goal_date, recs, today);
            let planned_target = utilities::effective_planned(txs, recs, &profile.discipline, today, target);
            let full_sched = cash::Schedule::new(balance, today, target, txs, recs, loans, &planned_target);
            let cliff_sched = cash::Schedule::new(balance, today, gap_day, txs, recs, loans, &planned_7);
            let safe_daily = cliff_sched
                .allowance(spent_today)
                .per_day
                .min(full_sched.allowance(spent_today).per_day)
                .floor();
            let days_away = (gap_day - today).num_days().max(0);
            let suggest_budget = scope.is_all()
                && safe_daily >= 10.0
                && profile.daily_budget.is_none_or(|cur| safe_daily <= cur - 1.0);
            let (action, lbl_th, lbl_en) = if suggest_budget {
                (
                    Action::SetDailyBudget { amount: Some(safe_daily) },
                    format!("ตั้งงบวันละ {}", baht(safe_daily)),
                    format!("Set daily budget {}", baht(safe_daily)),
                )
            } else {
                (
                    Action::Open { screen: Screen::Recurring },
                    "ตรวจบิลที่ใกล้ถึง".into(),
                    "Review upcoming bills".into(),
                )
            };
            let when_th = if days_away == 0 {
                "วันนี้".into()
            } else if days_away == 1 {
                "พรุ่งนี้".into()
            } else {
                format!("อีก {days_away} วัน ({})", date_th(gap_day))
            };
            let when_en = if days_away == 0 {
                "today".into()
            } else if days_away == 1 {
                "tomorrow".into()
            } else {
                format!("in {days_away}d ({})", gap_day.format("%-d %b"))
            };
            let scope_th = if profile.goal_date.is_some_and(|g| gap_day > g) {
                "ในช่วง 7 วันข้างหน้า"
            } else {
                "ก่อนถึงวันเป้าหมาย"
            };
            let scope_en = if profile.goal_date.is_some_and(|g| gap_day > g) {
                "within the next 7 days"
            } else {
                "before your target date"
            };
            let (body_th, body_en) = if suggest_budget {
                (
                    format!(
                        "มีบิล/รายจ่ายรอตัด ทำให้มีโอกาสขาดมือราว {} {scope_th} ลองลดงบรายวันให้ปลอดภัยก่อนบิลตัดนะ",
                        baht(assess_7.shortfall)
                    ),
                    format!(
                        "Projected shortfall of {} {scope_en} ahead of upcoming bills — lower your daily budget to stay safe.",
                        baht(assess_7.shortfall)
                    ),
                )
            } else {
                (
                    format!(
                        "มีบิล/รายจ่ายรอตัด ทำให้มีโอกาสขาดมือราว {} {scope_th} ลองตรวจบิลและกันเงินสำรองไว้ก่อนถึงวันตัดนะ",
                        baht(assess_7.shortfall)
                    ),
                    format!(
                        "Projected shortfall of {} {scope_en} ahead of upcoming bills — review your schedule and set cash aside early.",
                        baht(assess_7.shortfall)
                    ),
                )
            };
            out.push(Trigger {
                id: format!("cliff:{gap_day}"),
                kind: TriggerKind::CashCliff,
                urgency: Urgency::High,
                title_th: format!("ระวังเงินขาดมือ{when_th}"),
                title_en: format!("Cash-cliff risk {when_en}"),
                body_th,
                body_en,
                action_label_th: lbl_th,
                action_label_en: lbl_en,
                action,
            });
        }
    }

    // ── 2) Payday Autopilot: เพิ่งมีรายรับก้อนใหญ่เข้าวันนี้หรือเมื่อวาน ──
    let recent_payday = txs
        .iter()
        .filter(|t| t.kind == Kind::Income && t.date >= today - Duration::days(1) && t.date <= today)
        .filter(|t| payday::worth_splitting(t.amount, pace))
        .max_by(|a, b| a.date.cmp(&b.date).then(a.amount.total_cmp(&b.amount)));
    if let Some(inc) = recent_payday {
        let target = plan::target_date(profile.goal_date, recs, today);
        let planned_target = utilities::effective_planned(txs, recs, &profile.discipline, today, target);
        let sched = cash::Schedule::new(balance, today, target, txs, recs, loans, &planned_target);
        let mut bills: Vec<payday::Bill> = Vec::new();
        for r in recs.iter().filter(|r| r.active && r.kind == Kind::Expense) {
            let d = plan::next_pay_date(r, today);
            if d <= target {
                bills.push(payday::Bill { name: r.name.clone(), amount: r.amount, date: d });
            }
        }
        for pl in &planned_target {
            if pl.date >= today && pl.date <= target {
                bills.push(payday::Bill { name: pl.name.clone(), amount: pl.amount, date: pl.date });
            }
        }
        let split = payday::plan(inc.amount, &sched, bills, &profile.discipline.goals, pace, spent_today);
        let mut steps: Vec<Action> = Vec::new();
        if let Some((gid, _, amt)) = &split.save {
            if *amt >= 10.0 {
                steps.push(Action::SavingsMove { target: short_ref(gid), amount: *amt });
            }
        }
        if scope.is_all()
            && split.per_day >= 10.0
            && profile.daily_budget.is_none_or(|b| (b - split.per_day).abs() >= 1.0)
        {
            steps.push(Action::SetDailyBudget { amount: Some(split.per_day) });
        }
        if !steps.is_empty() {
            let save_desc_th = match &split.save {
                Some((_, name, amt)) => format!("หยอดเป้า \"{name}\" {} + ", baht(*amt)),
                None => String::new(),
            };
            let save_desc_en = match &split.save {
                Some((_, name, amt)) => format!("save {} into \"{name}\" + ", baht(*amt)),
                None => String::new(),
            };
            let action = if steps.len() == 1 {
                steps.pop().expect("len 1")
            } else {
                Action::ApplyPlan {
                    title: "แผนแบ่งเงินวันเงินออก".into(),
                    steps,
                }
            };
            out.push(Trigger {
                id: format!("payday:{}:{}", inc.date, cash::satang(inc.amount)),
                kind: TriggerKind::PaydayAutopilot,
                urgency: Urgency::Medium,
                title_th: format!("เงินเข้า {} — แบ่งเงินอัตโนมัติไหม?", baht(inc.amount)),
                title_en: format!("Income {} received — auto-split?", baht(inc.amount)),
                body_th: format!(
                    "กันบิลไว้แล้ว แนะนำ{save_desc_th}ตั้งงบวันละ {} ให้พอถึง {}",
                    baht(split.per_day),
                    date_th(split.until)
                ),
                body_en: format!(
                    "Bills reserved: {save_desc_en}set daily budget to {} until {}",
                    baht(split.per_day),
                    split.until.format("%-d %b")
                ),
                action_label_th: "ใช้แผนนี้เลย".into(),
                action_label_en: "Apply split plan".into(),
                action,
            });
        }
    }

    // ── 3) Watchdog: บิลประจำซ้ำ / ค่าบริการที่ยังไม่ตั้งประจำ / หมวดฟุ่มเฟือยพุ่ง ──
    let active_recs: Vec<&Recurring> = recs.iter().filter(|r| r.active).collect();
    'dup_search: for i in 0..active_recs.len() {
        for j in (i + 1)..active_recs.len() {
            let (a, b) = (active_recs[i], active_recs[j]);
            let same_kind = a.kind == b.kind;
            let same_day = a.day == b.day;
            let same_name = a.name.trim().eq_ignore_ascii_case(b.name.trim());
            let same_amt = (a.amount - b.amount).abs() <= 1.0;
            if same_kind && ((same_name && same_amt) || (same_day && same_amt && a.category == b.category)) {
                out.push(Trigger {
                    id: format!("wd:duprec:{}", short_ref(&b.id)),
                    kind: TriggerKind::Watchdog,
                    urgency: if b.kind == Kind::Expense { Urgency::High } else { Urgency::Medium },
                    title_th: format!("พบรายการประจำซ้ำ: \"{}\"", b.name),
                    title_en: format!("Duplicate recurring item: \"{}\"", b.name),
                    body_th: format!(
                        "มีรายการ \"{}\" {} ทุกวันที่ {} ซ้ำกัน 2 รายการ อาจทำให้คำนวณบิลคลาดเคลื่อน",
                        b.name,
                        baht(b.amount),
                        b.day
                    ),
                    body_en: format!(
                        "\"{}\" ({} on day {}) appears twice and may skew cash forecasts.",
                        b.name,
                        baht(b.amount),
                        b.day
                    ),
                    action_label_th: "ลบตัวที่ซ้ำออก".into(),
                    action_label_en: "Remove duplicate".into(),
                    action: Action::DeleteRecurring { target: short_ref(&b.id) },
                });
                break 'dup_search;
            }
        }
    }

    let rec_names: Vec<String> = active_recs.iter().map(|r| r.name.clone()).collect();
    let alert_list = alerts::scan(txs, &rec_names, today);
    for a in alert_list {
        match a {
            alerts::Alert::Subscription { name, amount, months, category: cat } => {
                let day = today.day().clamp(1, 28);
                out.push(Trigger {
                    id: format!("wd:sub:{}", name.to_lowercase()),
                    kind: TriggerKind::Watchdog,
                    urgency: Urgency::Low,
                    title_th: format!("พบค่าบริการรายเดือน: \"{name}\""),
                    title_en: format!("Recurring charge spotted: \"{name}\""),
                    body_th: format!(
                        "จ่าย \"{name}\" ราว {} ติดต่อกัน {months} เดือนแล้ว — ตั้งเป็นรายการประจำให้แอปกันยอดล่วงหน้าไหม?",
                        baht(amount)
                    ),
                    body_en: format!(
                        "Paid \"{name}\" (~{}) for {months} months — track it as a monthly bill?",
                        baht(amount)
                    ),
                    action_label_th: "ตั้งเป็นบิลประจำ".into(),
                    action_label_en: "Add recurring bill".into(),
                    action: Action::AddRecurring {
                        kind: Kind::Expense,
                        name,
                        amount: cash::baht(cash::satang(amount)),
                        day,
                        category: cat,
                    },
                });
                break;
            }
            alerts::Alert::Spike { category: cat, this_week, usual }
                // เตือนเฉพาะหมวดฟุ่มเฟือย/เลือกได้ ไม่เตือนเรื่องอาหารจำเป็นหรือสุขภาพ (Life & Wellbeing First)
                if matches!(cat.as_str(), "drink" | "snack" | "shopping" | "fun")
                    && !profile.discipline.category_limits.contains_key(&cat) =>
            {
                let c = category::find_or_other(Kind::Expense, &cat);
                let suggested = ((usual * 4.0) / 50.0).ceil().max(2.0) * 50.0;
                let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
                out.push(Trigger {
                    id: format!("wd:spike:{cat}:{monday}"),
                    kind: TriggerKind::Watchdog,
                    urgency: Urgency::Low,
                    title_th: format!("สัปดาห์นี้หมวด{}พุ่งขึ้น", c.th),
                    title_en: format!("{} spending spiked this week", c.en),
                    body_th: format!(
                        "7 วันล่าสุดใช้ไป {} (ปกติราว {}/สัปดาห์) ตั้งงบหมวดนี้ช่วยเบรกไหม?",
                        baht(this_week),
                        baht(usual)
                    ),
                    body_en: format!(
                        "Spent {} over the last 7 days (usual {}/wk). Set a monthly cap?",
                        baht(this_week),
                        baht(usual)
                    ),
                    action_label_th: format!("ตั้งงบ {}/เดือน", baht(suggested)),
                    action_label_en: format!("Set {}/mo cap", baht(suggested)),
                    action: Action::SetCategoryLimit { category: cat, amount: Some(suggested) },
                });
                break;
            }
            _ => {}
        }
    }

    out.sort_by_key(|t| t.urgency);
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert(t.id.clone()));
    out.truncate(3);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discipline::SavingsGoal;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn detects_cash_cliff_payday_autopilot_and_duplicate_recurring() {
        let today = d("2026-11-10");
        // 1) Cash-Cliff: balance 2000, rent 3000 due in 3 days (Nov 13) -> High urgency CashCliff
        let profile = Profile { start_balance: 2000.0, goal_date: Some(d("2026-11-30")), daily_budget: Some(150.0), ..Default::default() };
        let rent = Recurring {
            id: "r1111111-aaaa".into(),
            kind: Kind::Expense,
            name: "ค่าหอ".into(),
            amount: 3000.0,
            day: 13,
            category: "housing".into(),
            start_date: d("2026-01-01"),
            active: true,
            last_posted: None,
        };
        let triggers = scan(&profile, &[], std::slice::from_ref(&rent), &[], today, Some(150.0));
        assert!(triggers.iter().any(|t| t.kind == TriggerKind::CashCliff && t.urgency == Urgency::High), "{triggers:?}");

        // 2) Payday Autopilot: salary 15,000 received today + open savings goal -> ApplyPlan or SavingsMove+SetDailyBudget
        let mut p2 = Profile { start_balance: 1000.0, goal_date: Some(d("2026-11-30")), ..Default::default() };
        p2.discipline.goals.push(SavingsGoal {
            id: "g1111111-aaaa".into(),
            name: "ฉุกเฉิน".into(),
            target: 10000.0,
            saved: 0.0,
            deadline: None,
            icon: "star".into(),
        });
        let salary = Tx {
            id: "t1".into(),
            kind: Kind::Income,
            amount: 15000.0,
            category: "salary".into(),
            note: Some("เงินเดือน".into()),
            date: today,
            created_at: None,
            source_key: None,
        };
        let t2 = scan(&p2, &[salary], std::slice::from_ref(&rent), &[], today, Some(200.0));
        let payday_tr = t2.iter().find(|t| t.kind == TriggerKind::PaydayAutopilot).expect("payday trigger");
        assert!(matches!(payday_tr.action, Action::ApplyPlan { .. }), "{payday_tr:?}");

        // 3) Watchdog duplicate recurring
        let rent_dup = Recurring { id: "r2222222-bbbb".into(), ..rent.clone() };
        let t3 = scan(&Profile { start_balance: 20000.0, ..Default::default() }, &[], &[rent, rent_dup], &[], today, Some(100.0));
        assert!(
            t3.iter().any(|t| t.kind == TriggerKind::Watchdog && matches!(t.action, Action::DeleteRecurring { .. })),
            "{t3:?}"
        );

        // 4) No bogus CashCliff budget increase when user has a stricter scoped food budget and no upcoming bill before gap
        let mut scoped = Profile {
            start_balance: 280.0,
            goal_date: Some(d("2026-11-12")),
            daily_budget: Some(150.0),
            ..Default::default()
        };
        scoped.discipline.daily_budget_scope = discipline::DailyBudgetScope::FoodDrinkSnack;
        let future_inc = Recurring {
            id: "inc1".into(),
            kind: Kind::Income,
            name: "พ่อให้เงิน".into(),
            amount: 1000.0,
            day: 12,
            category: "other_in".into(),
            start_date: d("2026-01-01"),
            active: true,
            last_posted: None,
        };
        let t4 = scan(&scoped, &[], &[future_inc], &[], today, Some(379.0));
        assert!(
            !t4.iter().any(|t| t.kind == TriggerKind::CashCliff),
            "should not trigger CashCliff without an upcoming outflow before gap: {t4:?}"
        );
    }
}
