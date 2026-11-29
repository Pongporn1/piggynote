//! Regression cases from the original forecast audit, exercised through the shared cash engine.
use chrono::{Duration, NaiveDate};
use piggy_core::{brain, budget, cash, coach, discipline::{About, Planned}, model, plan, Kind, Loan, LoanDir, Profile, Recurring, Tx};

fn d(s: &str) -> NaiveDate { NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap() }
fn expense(day: NaiveDate, amount: f64) -> Tx {
    Tx { id: day.to_string(), kind: Kind::Expense, amount, category: "food".into(), note: None, date: day, created_at: None, source_key: None }
}
fn history(today: NaiveDate, amount: f64) -> Vec<Tx> {
    (1..=7).map(|i| expense(today - Duration::days(i), amount)).collect()
}
fn salary(day: u32, amount: f64) -> Recurring {
    Recurring { id:"salary".into(), kind:Kind::Income, name:"salary".into(), amount, day, category:"salary".into(), start_date:d("2026-01-01"), active:true, last_posted:None }
}
fn mind(txs: &[Tx], today: NaiveDate, balance: f64, minute: u32, recs: &[Recurring]) -> brain::Mind {
    brain::think(brain::World { txs, clock:brain::Clock{today,minute,tz_offset_min:420}, balance, recs, loans:&[], planned:&[], about:&About::default(), no_spend:&[], horizon_days:30 }).unwrap()
}

#[test]
fn screenshot_coach_and_goal_must_agree_when_today_has_no_expenses() {
    let today=d("2026-11-16"); let goal=d("2026-11-20");
    let txs=history(today,269.0);
    let a=coach::plan(&txs,today,goal,650.05,coach::Context{expected_per_day:Some(269.0),..Default::default()}).unwrap();
    let b=cash::Schedule::new(650.05,today,goal,&[],&[],&[],&[]).allowance(0.0);
    println!("coach={} / {} days; goal={} / {} days",a.allowed_per_day,a.days,b.per_day,b.days);
    assert!((a.allowed_per_day-b.per_day).abs()<0.005,"same target, different allowance");
}

#[test]
fn goal_allowance_must_not_spend_salary_before_it_arrives() {
    let today=d("2026-11-16"); let goal=d("2026-11-20"); let recs=[salary(20,1000.0)];
    let schedule=cash::Schedule::new(100.0,today,goal,&[],&recs,&[],&[]);
    let b=schedule.allowance(0.0);
    let path=schedule.project(Some(b.per_day),0.0);
    assert_eq!(b.per_day,25.0);
    println!("balance=100, salary=1000 on 20 Nov; allowance={}, simulated={path:?}",b.per_day);
    assert!(matches!(path,plan::Projection::Until{until,..} if until>=goal) || matches!(path,plan::Projection::Beyond{..}),"recommended goal budget exhausts cash before payday");
}

#[test]
fn coach_must_warn_about_a_cash_gap_before_payday() {
    let today=d("2026-11-16"); let goal=d("2026-11-20"); let recs=[salary(20,1000.0)]; let txs=history(today,100.0);
    let schedule=cash::Schedule::new(100.0,today,goal,&txs,&recs,&[],&[]);
    let warning=coach::scheduled(&txs,&schedule,0.0,coach::Context{expected_per_day:Some(100.0),..Default::default()});
    let projection=plan::project(100.0,Some(100.0),today,&recs,&[],&[],30);
    println!("projection={projection:?}; coach warning exists={}",warning.is_some());
    assert!(warning.is_some(),"coach says no cuts needed while cash runs out before income");
}

#[test]
fn negative_available_money_must_count_the_existing_deficit() {
    let today=d("2026-11-16"); let goal=d("2026-11-20");
    let a=coach::plan(&history(today,100.0),today,goal,-500.0,coach::Context{expected_per_day:Some(100.0),..Default::default()}).unwrap();
    // Even if today is omitted (the existing coach convention), four days of
    // spending + an already-known 500 deficit require at least 900 extra.
    println!("reported shortfall={}, required at least=900",a.shortfall);
    assert!(a.shortfall>=900.0,"known obligations disappeared when allowance was clamped to zero");
}

#[test]
fn unpaid_planned_expenses_must_remain_due_on_and_after_the_date() {
    let today=d("2026-11-16"); let goal=d("2026-11-20");
    let mut outcomes = Vec::new();
    for date in [today,today-Duration::days(1)] {
        let pending=[Planned{id:"bill".into(),name:"unpaid bill".into(),amount:500.0,date,category:"bills".into()}];
        let amount=plan::money_until(1000.0,today,goal,&[],&[],&pending);
        let events=plan::cash_events(&[],&[],&pending,today,goal);
        println!("pending_date={date}, available={amount}, events={events:?}");
        outcomes.push(amount);
    }
    assert!(outcomes.iter().all(|amount| (amount-500.0).abs()<0.005),"unpaid planned expense vanished on/after its due date");
}

#[test]
fn tomorrow_income_must_not_rescue_insolvency_today() {
    let today=d("2026-11-16"); let txs=history(today,100.0); let recs=[salary(17,1000.0)];
    let m=mind(&txs,today,50.0,360,&recs);
    println!("balance=50, expected remaining today={}, projection={:?}, tomorrow chance={:?}",m.today_more,m.projection,m.chance_until(today,today+Duration::days(1)));
    assert!(matches!(m.projection,plan::Projection::Until{days:0,..}|plan::Projection::Broke),"cash crosses below zero today, but future income hides it");
}

#[test]
fn cash_on_hand_does_not_last_a_year_just_because_income_is_scheduled() {
    let today = d("2026-11-29");
    let mut txs = (1..=6).map(|i| expense(today - Duration::days(i), 40.0)).collect::<Vec<_>>();
    txs.push(expense(today, 110.0));
    let recs = [salary(30, 2_000.0), Recurring {
        id: "internet".into(), kind: Kind::Expense, name: "internet".into(), category: "bills".into(), ..salary(1, 302.0)
    }];
    let forecast = brain::think(brain::World {
        txs: &txs, clock: brain::Clock { today, minute: 19 * 60 + 46, tz_offset_min: 420 },
        balance: 107.0, recs: &recs, loans: &[], planned: &[], about: &About::default(), no_spend: &[], horizon_days: 365,
    }).unwrap();
    assert!(forecast.has_future_inflows);
    assert!(!forecast.has_forecast_history());
    assert!(matches!(forecast.projection, plan::Projection::Beyond { .. }));
    assert_eq!(forecast.cash_projection, plan::Projection::Until { until: d("2026-11-30"), days: 1 });
    let goal = cash::Schedule::new(107.0, today, d("2026-11-30"), &txs, &recs, &[], &[]);
    assert_eq!(goal.allowance(110.0).per_day, 217.0);
    assert_eq!(goal.without_future_income().allowance(110.0).per_day, 107.0);
}

#[test]
fn ignoring_future_income_still_counts_a_bill_on_the_same_day() {
    let today = d("2026-11-29");
    let tomorrow = d("2026-11-30");
    let recs = [salary(30, 2_000.0), Recurring {
        id: "bill".into(), kind: Kind::Expense, name: "bill".into(), category: "bills".into(), ..salary(30, 302.0)
    }];
    let flow = cash::Schedule::new(107.0, today, tomorrow, &[], &recs, &[], &[]);
    assert_eq!(flow.event(tomorrow), 169_800);
    let cash_only = flow.without_future_income();
    assert_eq!(cash_only.event(tomorrow), -30_200);
    assert_eq!(cash_only.assess(0.0, 0.0).first_gap, Some(tomorrow));
}

#[test]
fn future_dated_income_must_not_inflate_cash_on_hand() {
    let today=d("2026-11-16");
    let tx=Tx{kind:Kind::Income,category:"salary".into(),..expense(today+Duration::days(10),1000.0)};
    let input=model::NewTx{kind:tx.kind,amount:tx.amount,category:tx.category.clone(),note:None,date:tx.date};
    assert!(model::validate_new_tx(&input).is_ok(),"future entries are accepted");
    let p=Profile{start_balance:100.0,..Default::default()};
    let b=cash::balance_as_of(&p,&[tx],&[],0.0,today);
    println!("cash now with an accepted future salary entry={b}");
    assert!((b-100.0).abs()<0.005,"future income counted as money already received");
}

#[test]
fn recurring_bills_are_not_counted_twice_in_average() {
    let today=d("2026-11-16"); let mut txs=history(today,100.0);
    let mut rent=expense(today-Duration::days(1),3000.0);rent.source_key=Some("rec:rent:2026-11".into());txs.push(rent);
    assert_eq!(budget::daily_average(&txs,today-Duration::days(1),14).unwrap().per_day,100.0);
}

#[test]
fn uncertain_lent_money_is_not_assumed_to_return_on_the_due_date() {
    let today=d("2026-11-16");let loan=Loan{id:"l".into(),direction:LoanDir::Lend,person:"friend".into(),amount:500.0,paid:0.0,date:today,due_date:Some(today+Duration::days(1)),note:None,settled:false};
    assert_eq!(plan::money_until(100.0,today,today+Duration::days(5),&[],&[loan],&[]),100.0);
}

#[test]
fn zero_spending_is_reported_as_insufficient_data_not_guaranteed_safety() {
    let today=d("2026-11-16");let txs=history(today,0.0);let m=mind(&txs,today,100.0,1439,&[]);
    assert_eq!(m.projection,plan::Projection::NeedData);
}

#[test]
fn chance_beyond_the_simulated_horizon_must_not_claim_zero_percent() {
    let today=d("2026-11-16"); let txs:Vec<_>=(1..=70).map(|i| expense(today-Duration::days(i),100.0)).collect();
    let m=mind(&txs,today,1_000_000.0,1439,&[]); // helper simulates 30 days.
    assert_eq!(m.chance_until(today,today+Duration::days(29)),Some(100.0));
    let target=today+Duration::days(35);
    let chance=m.chance_until(today,target);
    println!("projection={:?}, chance 35 days away={chance:?}, simulated horizon=30 days",m.projection);
    assert!(chance.is_none(),"out-of-range probability must be unknown, not falsely zero");
}
