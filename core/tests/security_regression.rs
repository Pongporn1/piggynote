//! Security, panic-safety, and validation regression tests for `piggy-core`.
use chrono::NaiveDate;
use piggy_core::agent::{self, Action};
use piggy_core::discipline::{self, Challenge, ChallengeKind, Discipline, SavingsGoal, Wish, WishStatus};
use piggy_core::model::{self, Kind, LoanDir, NewLoan, NewRecurring, NewTx, Profile, Recurring, Tx};
use piggy_core::routine::AutoLog;
use piggy_core::{brain, budget, cash, guess, lookup, meals, payday, plan};

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

#[test]
fn agent_extract_handles_unicode_case_fold_length_changes_without_panic() {
    // 'İ' (2 bytes) lowercases to "i\u{307}" (3 bytes); 'ẞ' (3 bytes) lowercases to "ß" (2 bytes)
    for sample in [
        "İstanbul <actions>[{\"do\":\"open\",\"screen\":\"stats\"}]</actions>",
        "İstanbul <actions>[{\"do\":\"open\",\"screen\":\"stats\"}]</actions>ก",
        "ẞ<actions>[{\"do\":\"open\",\"screen\":\"home\"}]</actions>",
        "ก<ACTIONS>[{\"do\":\"add_tx\",\"kind\":\"expense\",\"amount\":50,\"category\":\"food\",\"note\":\"İstanbul\"}]</ACTIONS>ข",
    ] {
        let (text, acts) = agent::extract(sample);
        assert_eq!(acts.len(), 1, "sample={sample}");
        assert!(!text.contains("<actions>"), "text={text}");
    }
}

#[test]
fn agent_validation_matches_model_and_discipline_contracts() {
    let today = d("2026-11-17");
    // Sub-satang amounts rejected
    assert!(agent::check(Action::AddTx { kind: Kind::Expense, amount: 0.004, category: "food".into(), note: None, date: None }, today).is_err());
    // Name capped at 40 chars (matches model/discipline)
    let long_name = "ก".repeat(60);
    let checked = agent::check(Action::AddRecurring { kind: Kind::Expense, name: long_name, amount: 100.0, day: 5, category: "bills".into() }, today).unwrap();
    if let Action::AddRecurring { name, amount, day, category, kind } = checked {
        assert_eq!(name.chars().count(), 40);
        assert!(model::validate_recurring(&NewRecurring { kind, name, amount, day, category, start_date: today }).is_ok());
    } else {
        panic!("unexpected variant");
    }
    let long_55 = "ก".repeat(55);
    let mut dis_check = Discipline::default();
    if let Action::AddPlanned { name, amount, date, category } =
        agent::check(Action::AddPlanned { name: long_55.clone(), amount: 500.0, date: today, category: Some("bills".into()) }, today).unwrap()
    {
        assert_eq!(name.chars().count(), 40);
        dis_check.planned.push(piggy_core::discipline::Planned {
            id: "p1".into(), name, amount, date, category: category.unwrap_or_else(|| "other".into()),
        });
    }
    if let Action::AddWish { name, price } =
        agent::check(Action::AddWish { name: long_55.clone(), price: 999.0 }, today).unwrap()
    {
        assert_eq!(name.chars().count(), 40);
        dis_check.wishlist.push(Wish { id: "w1".into(), name, price, category: "shopping".into(), added_ms: 1.0, status: WishStatus::Waiting });
    }
    if let Action::AddSavingsGoal { name, target, deadline } =
        agent::check(Action::AddSavingsGoal { name: long_55, target: 2000.0, deadline: None }, today).unwrap()
    {
        assert_eq!(name.chars().count(), 40);
        dis_check.goals.push(SavingsGoal { id: "g1".into(), name, target, saved: 0.0, deadline, icon: "star".into() });
    }
    assert!(discipline::validate(&dis_check).is_ok());
    // Invalid edit categories rejected
    assert!(agent::check(Action::EditLastTx { amount: None, category: Some("   ".into()), note: None }, today).is_err());
    assert!(agent::check(Action::EditLastTx { amount: None, category: Some("rockets".into()), note: None }, today).is_err());
    assert!(agent::check(Action::EditTx { target: "a1b2c3d4".into(), kind: Some(Kind::Expense), amount: None, category: Some("salary".into()), note: None, date: None }, today).is_err());
    assert!(agent::check(Action::EditTx { target: "a1b2c3d4".into(), kind: Some(Kind::Income), amount: None, category: Some("salary".into()), note: None, date: None }, today).is_ok());
    // baht formatting rounding and non-finite safety
    assert_eq!(agent::describe(&Action::SetDailyBudget { amount: Some(10.996) }, true), "ตั้งงบวันละ ฿11");
    assert_eq!(agent::describe(&Action::SetBalance { amount: f64::NEG_INFINITY }, true), "ปรับเงินในมือตอนนี้เป็น ฿0");
}

#[test]
fn model_and_discipline_validators_reject_dos_dates_and_unbounded_fields() {
    let valid_day = d("2026-11-17");
    let extreme_past = NaiveDate::from_ymd_opt(1, 1, 1).unwrap();
    let extreme_future = NaiveDate::from_ymd_opt(9999, 12, 31).unwrap();

    // NewTx date bounds
    let base_tx = NewTx { kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: valid_day };
    assert!(model::validate_new_tx(&base_tx).is_ok());
    assert!(model::validate_new_tx(&NewTx { date: extreme_past, ..base_tx.clone() }).is_err());
    assert!(model::validate_new_tx(&NewTx { date: extreme_future, ..base_tx }).is_err());

    // Profile lang=None omits "lang" in JSON (avoids NOT NULL constraint error)
    let p_none = Profile { lang: None, ..Default::default() };
    assert!(!serde_json::to_string(&p_none).unwrap().contains("\"lang\""));
    assert!(model::validate_profile(&Profile { goal_date: Some(extreme_future), ..Default::default() }).is_err());

    // Recurring & Loan date bounds
    assert!(model::validate_recurring(&NewRecurring { kind: Kind::Income, name: "sal".into(), amount: 100.0, day: 1, category: "salary".into(), start_date: extreme_past }).is_err());
    assert!(model::validate_loan(&NewLoan { direction: LoanDir::Borrow, person: "A".into(), amount: 100.0, date: extreme_past, due_date: None, note: None }).is_err());

    // Discipline bounds on previously unvalidated fields
    let dis = Discipline { no_spend: vec![valid_day; 151], ..Default::default() };
    assert!(discipline::validate(&dis).is_err());

    let dis = Discipline { auto_no: vec!["k".into(); 101], ..Default::default() };
    assert!(discipline::validate(&dis).is_err());

    let mut dis = Discipline::default();
    dis.auto_log.push(AutoLog { key: "k".into(), kind: Kind::Expense, note: "coffee".into(), category: "rockets".into(), amount: 50.0, weekend: false, after: 500 });
    assert!(discipline::validate(&dis).is_err());

    let mut dis = Discipline::default();
    dis.auto_log.push(AutoLog { key: "k".into(), kind: Kind::Expense, note: "coffee".into(), category: "drink".into(), amount: 50.0, weekend: false, after: 1500 });
    assert!(discipline::validate(&dis).is_err());

    let mut dis = Discipline::default();
    dis.wishlist.push(Wish { id: "w1".into(), name: "item".into(), price: 100.0, category: "rockets".into(), added_ms: 1.0, status: WishStatus::Waiting });
    assert!(discipline::validate(&dis).is_err());

    let mut dis = Discipline::default();
    dis.wishlist.push(Wish { id: "w1".into(), name: "item".into(), price: 100.0, category: "shopping".into(), added_ms: f64::NAN, status: WishStatus::Waiting });
    assert!(discipline::validate(&dis).is_err());

    let mut dis = Discipline::default();
    dis.goals.push(SavingsGoal { id: "g1".into(), name: "trip".into(), target: 1000.0, saved: 0.0, deadline: None, icon: "<script>".into() });
    assert!(discipline::validate(&dis).is_err());

    let dis = Discipline {
        challenge: Some(Challenge { kind: ChallengeKind::NoSpendDays, week: valid_day, target: 0.0, category: None }),
        ..Default::default()
    };
    assert!(discipline::validate(&dis).is_err());

    let dis = Discipline {
        payees: vec![piggy_core::payee::PayeeLink { p: "abc".into(), id: "t1".into(), raw: "ABC".into(), acct: String::new() }; piggy_core::payee::MAX_LINKS + 1],
        ..Default::default()
    };
    assert!(discipline::validate(&dis).is_err());

    let dis = Discipline {
        payees: vec![piggy_core::payee::PayeeLink { p: "abc".into(), id: "t1\n".into(), raw: "ABC".into(), acct: String::new() }],
        ..Default::default()
    };
    assert!(discipline::validate(&dis).is_err());
}

#[test]
fn panic_guards_across_plan_cash_brain_budget_payday_guess_meals_lookup() {
    let today = d("2026-11-17");

    // plan::days_in_month & pay_date never panic on invalid day/month/extreme year
    assert_eq!(plan::days_in_month(2026, 0), 31);
    assert_eq!(plan::days_in_month(2026, 13), 31);
    let _ = plan::days_in_month(262143, 12);
    assert_eq!(plan::pay_date(2026, 11, 0), d("2026-11-01"));

    // Thai Buddhist Era leap year parsing
    let leap_ok = plan::parse_receipt_json(r#"{"total": 50, "date": "2567-02-29"}"#).unwrap();
    assert_eq!(leap_ok.date, Some(d("2024-02-29")));
    let leap_bad = plan::parse_receipt_json(r#"{"total": 50, "date": "2568-02-29"}"#).unwrap();
    assert_eq!(leap_bad.date, None);

    // cash::Schedule survives extreme target without overflow or huge loop
    let rec = Recurring { id: "r1".into(), kind: Kind::Income, name: "sal".into(), amount: 10_000.0, day: 0, category: "salary".into(), start_date: today, active: true, last_posted: None };
    let sched = cash::Schedule::new(1_000_000_000.0, today, NaiveDate::MAX, &[], &[rec], &[], &[]);
    let _ = sched.allowance(0.0);

    // brain::week_report returns None when week_start > through
    let tx = Tx { id: "1".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: Some("ข้าว".into()), date: today, created_at: None, source_key: None };
    assert!(brain::week_report(std::slice::from_ref(&tx), d("2026-11-20"), today, None, &[], &[], 420).is_none());

    // budget::forecast handles NaN/Inf, prev_month handles 0, to_csv blocks formula injection
    assert_eq!(budget::forecast(f64::NAN, Some(100.0), today), budget::Forecast::Broke);
    assert_eq!(budget::forecast(100.0, Some(f64::NAN), today), budget::Forecast::NeedData);
    assert_eq!(budget::forecast(100.0, Some(f64::INFINITY), today), budget::Forecast::NeedData);
    assert_eq!(budget::prev_month(2026, 0), (2025, 12));
    let csv = budget::to_csv(&[
        Tx { note: Some("\t=CMD|'/C calc'!A0".into()), ..tx.clone() },
        Tx { note: Some("  =1+1".into()), ..tx.clone() },
    ], |_, c| c.into());
    assert!(csv.contains("'\t=CMD"));
    assert!(csv.contains("'  =1+1"));

    // payday::plan never hangs on Inf/huge income
    let g = SavingsGoal { id: "g".into(), name: "g".into(), target: f64::INFINITY, saved: 0.0, deadline: None, icon: "star".into() };
    let s = cash::Schedule::new(1000.0, today, d("2026-11-26"), &[], &[], &[], &[]);
    assert_eq!(payday::plan(f64::INFINITY, &s, vec![], &[g], Some(100.0), 0.0).save, None);

    // guess::next does not panic on minute >= 1440
    let _ = guess::next(std::slice::from_ref(&tx), today, 2000, 420, 3);

    // meals::targets does not overflow u32 on huge budgets
    assert!(!meals::targets(200_000_000, true).is_empty());

    // lookup::month_facts handles month=0 and future months safely
    assert!(lookup::month_facts(std::slice::from_ref(&tx), 2026, 0, today, true).is_none());
    let fut = Tx { date: d("2026-12-05"), ..tx };
    assert!(lookup::month_facts(&[fut], 2026, 12, today, true).is_none());

    // NoSpendDays excludes today once user already spent today
    let week = d("2026-11-09");
    let sun = d("2026-11-15");
    let spent_sun = vec![
        Tx { id: "a".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: d("2026-11-09"), created_at: None, source_key: None },
        Tx { id: "b".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: d("2026-11-10"), created_at: None, source_key: None },
        Tx { id: "c".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: d("2026-11-11"), created_at: None, source_key: None },
        Tx { id: "d".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: d("2026-11-12"), created_at: None, source_key: None },
        Tx { id: "e".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: d("2026-11-13"), created_at: None, source_key: None },
        Tx { id: "f".into(), kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: sun, created_at: None, source_key: None },
    ];
    let ch = Challenge { kind: ChallengeKind::NoSpendDays, week, target: 2.0, category: None };
    assert_eq!(discipline::challenge_progress(&ch, &spent_sun, sun, 200.0).won, Some(false));
}
