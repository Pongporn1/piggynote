use chrono::{Duration, NaiveDate};
use piggy_core::{brain, cash::{self, Schedule}, coach, discipline::{About, Planned}, Kind, Loan, LoanDir, Profile, Recurring, Tx};

fn day() -> NaiveDate { NaiveDate::from_ymd_opt(2026, 11, 16).unwrap() }
fn tx(date: NaiveDate, kind: Kind, amount: f64) -> Tx {
    Tx { id: date.to_string(), kind, amount, category: if kind == Kind::Income { "salary" } else { "food" }.into(), note: None, date, created_at: None, source_key: None }
}
fn pending(date: NaiveDate, amount: f64) -> Planned {
    Planned { id: "p".into(), name: "bill".into(), amount, date, category: "bills".into() }
}
fn history(n: i64) -> Vec<Tx> { (1..=n).map(|i| tx(day() - Duration::days(i), Kind::Expense, 100.0)).collect() }
fn think(txs: &[Tx], horizon_days: i64) -> brain::Mind {
    brain::think(brain::World { txs, clock: brain::Clock::end_of(day()), balance: 10000.0, recs: &[], loans: &[], planned: &[], about: &About::default(), no_spend: &[], horizon_days }).unwrap()
}

#[test]
fn screenshot_budget_is_exact_to_the_satang() {
    let s = Schedule::new(650.05, day(), day() + Duration::days(4), &[], &[], &[], &[]);
    assert_eq!(s.allowance(0.0).per_day, 130.01);
    assert_eq!(s.assess(130.01, 0.0).shortfall, 0.0);
    assert_eq!(s.assess(130.02, 0.0).shortfall, 0.05);
    let p = coach::scheduled(&history(7), &s, 0.0, coach::Context { expected_per_day: Some(269.0), ..Default::default() }).unwrap();
    assert_eq!((p.days, p.allowed_per_day, p.shortfall), (5, 130.01, 694.95));
}

#[test]
fn future_entries_enter_cash_only_on_their_date_and_reset_preserves_them() {
    let t = [tx(day(), Kind::Expense, 12.34), tx(day() + Duration::days(2), Kind::Income, 1000.0)];
    let p = Profile { start_balance: 100.0, ..Default::default() };
    assert_eq!(cash::balance_as_of(&p, &t, &[], 0.0, day()), 87.66);
    assert_eq!(cash::balance_as_of(&p, &t, &[], 0.0, day() + Duration::days(2)), 1087.66);
    let p = Profile { start_balance: cash::start_balance_for(500.0, &t, &[], 0.0, day()), ..Default::default() };
    assert_eq!(cash::balance_as_of(&p, &t, &[], 0.0, day()), 500.0);
    assert_eq!(cash::balance_as_of(&p, &t, &[], 0.0, day() + Duration::days(2)), 1500.0);
}

#[test]
fn already_posted_future_recurring_entry_is_not_credited_twice() {
    let r = Recurring { id: "salary".into(), kind: Kind::Income, name: "salary".into(), amount: 1000.0, day: 20, start_date: day(), category: "salary".into(), active: true, last_posted: None };
    let mut t = tx(day() + Duration::days(4), Kind::Income, 1000.0);
    t.source_key = Some("rec:salary:2026-11".into());
    let s = Schedule::new(100.0, day(), t.date, &[t.clone()], &[r], &[], &[]);
    assert_eq!(s.event(t.date), 100000);
    assert_eq!(s.allowance(0.0).per_day, 25.0);
}

#[test]
fn scheduled_manual_purchase_replaces_predicted_spending_for_that_day() {
    let t = tx(day() + Duration::days(1), Kind::Expense, 80.0);
    let s = Schedule::new(200.0, day(), t.date, &[t], &[], &[], &[]);
    assert_eq!(s.allowance(0.0).per_day, 100.0);
    assert_eq!(s.assess(100.0, 0.0).shortfall, 0.0);
    let s = Schedule::new(200.0, day(), day() + Duration::days(1), &[tx(day() + Duration::days(1), Kind::Expense, 150.0)], &[], &[], &[]);
    assert_eq!(s.allowance(0.0).per_day, 50.0);
}

#[test]
fn pending_bill_does_not_vanish_at_midnight_and_paid_bill_is_not_reserved_twice() {
    let p = pending(day(), 500.0);
    for now in [day(), day() + Duration::days(1)] {
        assert_eq!(Schedule::new(1000.0, now, now, &[], &[], &[], std::slice::from_ref(&p)).allowance(0.0).per_day, 500.0);
    }
    // UI records the expense and removes the pending plan when marking it paid.
    let p = Profile { start_balance: 1000.0, ..Default::default() };
    let t = [tx(day(), Kind::Expense, 500.0)];
    let b = cash::balance_as_of(&p, &t, &[], 0.0, day());
    assert_eq!(Schedule::new(b, day(), day(), &t, &[], &[], &[]).event(day()), 0);
}

#[test]
fn existing_cash_deficit_requires_rescue_even_without_spending_history() {
    let s = Schedule::new(-500.0, day(), day() + Duration::days(4), &[], &[], &[], &[]);
    let p = coach::scheduled(&[], &s, 0.0, coach::Context::default()).unwrap();
    assert_eq!(p.shortfall, 500.0);
    assert_eq!(p.covered, 0.0);
    assert!(p.rescue.iter().any(|r| matches!(r, coach::Rescue::ExtraIncome { amount } if *amount == 500.0)));
}

#[test]
fn known_future_shortfall_is_reported_without_a_spending_estimate() {
    let s = Schedule::new(100.0, day(), day() + Duration::days(5), &[], &[], &[], &[pending(day() + Duration::days(2), 500.0)]);
    assert_eq!(s.assess(0.0, 0.0).shortfall, 400.0);
    assert!(matches!(s.project(None, 0.0), piggy_core::plan::Projection::Until { until, .. } if until == day() + Duration::days(1)));
}

#[test]
fn today_overspending_cannot_be_refunded_to_fund_tomorrow() {
    let s = Schedule::new(100.0, day(), day() + Duration::days(4), &[], &[], &[], &[]);
    let p = s.allowance(500.0);
    assert_eq!((p.per_day, p.left_today), (25.0, -475.0));
    assert!(s.assess(p.per_day, 500.0).first_gap.is_none());
}

#[test]
fn same_day_goal_and_leap_year_goal_include_both_ends() {
    assert_eq!(Schedule::new(12.34, day(), day(), &[], &[], &[], &[]).allowance(0.0).per_day, 12.34);
    let start = NaiveDate::from_ymd_opt(2028, 2, 28).unwrap();
    let s = Schedule::new(300.0, start, NaiveDate::from_ymd_opt(2028, 3, 1).unwrap(), &[], &[], &[], &[]);
    assert_eq!((s.days(), s.allowance(0.0).per_day), (3, 100.0));
}

#[test]
fn future_borrowing_and_due_date_are_both_respected() {
    let l = Loan { id: "l".into(), direction: LoanDir::Borrow, person: "friend".into(), amount: 1000.0, paid: 0.0, date: day() + Duration::days(1), due_date: Some(day() + Duration::days(2)), note: None, settled: false };
    assert_eq!(cash::balance_as_of(&Profile::default(), &[], std::slice::from_ref(&l), 0.0, day()), 0.0);
    let s = Schedule::new(100.0, day(), day() + Duration::days(2), &[], &[], &[l], &[]);
    assert_eq!(s.event(day() + Duration::days(1)), 100000);
    assert_eq!(s.event(day() + Duration::days(2)), -100000);
    assert_eq!(s.allowance(0.0).per_day, 33.33);
}

#[test]
fn preliminary_sparse_and_stale_forecasts_do_not_publish_percentages() {
    assert!(think(&history(7), 30).chance_until(day(), day() + Duration::days(1)).is_none());
    let sparse = [tx(day() - Duration::days(90), Kind::Expense, 100.0), tx(day() - Duration::days(1), Kind::Expense, 100.0)];
    let m = think(&sparse, 30);
    // จดแค่ 2 วันใน 90 วัน: วันที่ว่างไม่ถูกนับเป็น ฿0 แล้ว จึงยังไม่พอสอบตัวเอง
    assert!(m.learned.mape.is_none());
    assert!(m.chance_until(day(), day() + Duration::days(1)).is_none());
    let m = think(&history(70), 30);
    assert_eq!(m.chance_until(day(), day() + Duration::days(1)), Some(100.0));
    assert!(m.chance_until(day() + Duration::days(1), day() + Duration::days(2)).is_none());
}

#[test]
fn forecast_horizon_is_bounded_and_repeatable() {
    let t = history(70);
    let m = think(&t, -1);
    assert_eq!(m.horizon, day() + Duration::days(1));
    assert_eq!(m, think(&t, -1));
    assert_eq!(think(&t, 100000).horizon, day() + Duration::days(3650));
}

#[test]
fn holiday_does_not_move_the_calendar_week_start() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(); // Thursday, Constitution Day
    let t: Vec<_> = (1..=40).map(|i| tx(today - Duration::days(i), Kind::Expense, 100.0)).collect();
    let (start, end) = brain::report_target(&t, today).unwrap();
    // ม้วนคัมภีร์: ออกเสาร์ 5 ธ.ค. สรุป เสาร์ 28 พ.ย. – ศุกร์ 4 ธ.ค.
    assert_eq!(start, NaiveDate::from_ymd_opt(2026, 11, 28).unwrap());
    assert_eq!(end, NaiveDate::from_ymd_opt(2026, 12, 4).unwrap());
}

/// Independent daily ledger oracle for the optimized event/segment calculation.
#[test]
fn optimized_path_matches_daily_oracle_and_allowance_is_maximal() {
    let mut seed = 42_u64;
    let mut rand = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1); (seed >> 32) as i64 };
    for _ in 0..500 {
        let days = rand() % 31 + 1;
        let initial = rand() % 100000 - 5000;
        let spent = rand() % 20000;
        let rate = rand() % 20000;
        let entries: Vec<_> = (1..days).filter_map(|i| {
            let n = rand();
            (n % 3 == 0).then(|| tx(day() + Duration::days(i), if n % 2 == 0 { Kind::Income } else { Kind::Expense }, cash::baht(n % 30000)))
        }).collect();
        let plans: Vec<_> = (0..days).filter_map(|i| { let n = rand(); (n % 5 == 0).then(|| pending(day() + Duration::days(i), cash::baht(n % 10000))) }).collect();
        let s = Schedule::new(cash::baht(initial), day(), day() + Duration::days(days - 1), &entries, &[], &[], &plans);
        let mut cash = initial;
        let mut lowest = 0;
        let mut first = None;
        for i in 0..days {
            let date = day() + Duration::days(i);
            let known: i64 = entries.iter().filter(|t| t.date == date && t.kind == Kind::Expense).map(|t| cash::satang(t.amount)).sum();
            let signed: i64 = entries.iter().filter(|t| t.date == date).map(|t| if t.kind == Kind::Income { cash::satang(t.amount) } else { -cash::satang(t.amount) }).sum();
            let bills: i64 = plans.iter().filter(|p| p.date == date).map(|p| cash::satang(p.amount)).sum();
            cash += signed - bills - (rate - if i == 0 { spent } else { known }).max(0);
            lowest = lowest.min(cash);
            if cash < 0 && first.is_none() { first = Some(date); }
        }
        let actual = s.assess(cash::baht(rate), cash::baht(spent));
        assert_eq!((actual.first_gap, cash::satang(actual.shortfall)), (first, -lowest));
        let budget = s.allowance(cash::baht(spent)).per_day;
        if s.assess(0.0, cash::baht(spent)).first_gap.is_none() {
            assert!(s.assess(budget, cash::baht(spent)).first_gap.is_none());
            assert!(s.assess(budget + 0.01, cash::baht(spent)).first_gap.is_some());
        } else { assert_eq!(budget, 0.0); }
        // Extra committed spending cannot increase the safe allowance.
        let mut more = plans.clone(); more.push(pending(day(), 50.0));
        assert!(Schedule::new(cash::baht(initial), day(), s.target, &entries, &[], &[], &more).allowance(cash::baht(spent)).per_day <= budget);
    }
}

/// ยืม/ให้ยืม: เงินในมือต้องเปลี่ยนเฉพาะตอนเงินเข้า-ออกจริง
/// เคสจริงของบอน: เพื่อนจ่ายค่าตัดผม 200 ให้ก่อน → เงินในมือต้องไม่เพิ่ม · คืนเพื่อนเมื่อไหร่ค่อยลด 200
#[test]
fn loans_move_cash_only_when_money_really_moves() {
    use piggy_core::model::{paid_for_expense, NewLoan};
    let p = Profile { start_balance: 1000.0, ..Default::default() };
    let loan = |dir, amount: f64, paid: f64| Loan { id: "l".into(), direction: dir, person: "ต้น".into(), amount, paid, date: day(), due_date: None, note: None, settled: paid >= amount };
    let bal = |txs: &[Tx], loans: &[Loan]| cash::balance_as_of(&p, txs, loans, 0.0, day());

    // ยืมเป็นเงินสด: ได้เงินมาจริง +200 → คืนครบ กลับเท่าเดิม
    assert_eq!(bal(&[], &[loan(LoanDir::Borrow, 200.0, 0.0)]), 1200.0);
    assert_eq!(bal(&[], &[loan(LoanDir::Borrow, 200.0, 50.0)]), 1150.0);
    assert_eq!(bal(&[], &[loan(LoanDir::Borrow, 200.0, 200.0)]), 1000.0);

    // ให้ยืม: เงินออก −110 → เขาคืนครบ กลับเท่าเดิม
    assert_eq!(bal(&[], &[loan(LoanDir::Lend, 110.0, 0.0)]), 890.0);
    assert_eq!(bal(&[], &[loan(LoanDir::Lend, 110.0, 110.0)]), 1000.0);

    // เขาจ่ายค่าของให้แทน: ยืม +200 กับรายจ่าย −200 หักกันพอดี → เงินในมือไม่เปลี่ยน
    let nl = NewLoan { direction: LoanDir::Borrow, person: "ต้น".into(), amount: 200.0, date: day(), due_date: None, note: None };
    let e = paid_for_expense(&nl, "ตัดผม", "other".into()).expect("ยืมแบบจ่ายแทน ต้องได้รายจ่ายคู่กัน");
    assert_eq!((e.kind, e.amount, e.date), (Kind::Expense, 200.0, day()));
    assert_eq!(e.note.as_deref(), Some("ตัดผม (ต้น จ่ายให้ก่อน)"));
    let spent = Tx { id: "e".into(), kind: e.kind, amount: e.amount, category: e.category.clone(), note: e.note.clone(), date: e.date, created_at: None, source_key: None };
    assert_eq!(bal(std::slice::from_ref(&spent), &[loan(LoanDir::Borrow, 200.0, 0.0)]), 1000.0);
    // คืนเพื่อนครบ → ตอนนี้เงินออกจริง −200
    assert_eq!(bal(&[spent], &[loan(LoanDir::Borrow, 200.0, 200.0)]), 800.0);

    // ให้ยืม หรือไม่ได้บอกว่าจ่ายค่าอะไร → ไม่ต้องจดรายจ่ายเพิ่ม
    assert!(paid_for_expense(&NewLoan { direction: LoanDir::Lend, ..nl.clone() }, "ตัดผม", "other".into()).is_none());
    assert!(paid_for_expense(&nl, "  ", "other".into()).is_none());
}

#[test]
fn settled_and_overpaid_loans_never_corrupt_balance() {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
    let profile = Profile { start_balance: 1000.0, ..Default::default() };
    let loans = vec![
        Loan {
            id: "l1".into(),
            direction: LoanDir::Borrow,
            person: "A".into(),
            amount: 100.0,
            paid: 99.996, // settled via 0.005 tolerance
            date: chrono::NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
            due_date: None,
            note: None,
            settled: true,
        },
        Loan {
            id: "l2".into(),
            direction: LoanDir::Lend,
            person: "B".into(),
            amount: 50.0,
            paid: 60.0, // overpaid should clamp to 0, not invert
            date: chrono::NaiveDate::from_ymd_opt(2026, 11, 2).unwrap(),
            due_date: None,
            note: None,
            settled: false,
        },
    ];
    assert_eq!(cash::balance_as_of(&profile, &[], &loans, 0.0, today), 1000.0);
}
