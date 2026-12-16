//! Dated cash flow shared by the budget, coach and forecast.
//! Amounts cross the public boundary in baht; all ledger arithmetic uses satang.
//! Scheduled income is available on its date (intraday arrival time is unknown).
use crate::{budget::GoalPlan, discipline::Planned, model::{Kind, Loan, LoanDir, Profile, Recurring, Tx}, plan};
use chrono::{Duration, NaiveDate};
use std::collections::{BTreeMap, HashSet};

pub fn satang(baht: f64) -> i64 { (baht * 100.0).round() as i64 }
pub fn baht(satang: i64) -> f64 { satang as f64 / 100.0 }

/// Future entries are commitments, not cash already received or paid.
pub fn balance_as_of(profile: &Profile, txs: &[Tx], loans: &[Loan], savings: f64, today: NaiveDate) -> f64 {
    let ledger: i64 = txs.iter().filter(|t| t.date <= today).map(|t| signed(t.kind, t.amount)).sum();
    let loans: i64 = loans.iter().filter(|l| !l.settled && l.date <= today).map(|l| {
        let a = (satang(l.amount) - satang(l.paid)).max(0);
        if l.direction == LoanDir::Borrow { a } else { -a }
    }).sum();
    baht(satang(profile.start_balance) + ledger + loans - satang(savings))
}

pub fn start_balance_for(desired: f64, txs: &[Tx], loans: &[Loan], savings: f64, today: NaiveDate) -> f64 {
    baht(satang(desired) - satang(balance_as_of(&Profile::default(), txs, loans, savings, today)))
}

fn signed(kind: Kind, amount: f64) -> i64 {
    if kind == Kind::Income { satang(amount) } else { -satang(amount) }
}

#[derive(Debug, Clone)]
pub struct Schedule {
    pub today: NaiveDate,
    pub target: NaiveDate,
    balance: i64,
    events: BTreeMap<NaiveDate, i64>,
    future_inflows: BTreeMap<NaiveDate, i64>,
    /// Known future manual spending replaces that part of predicted daily spending.
    known_daily: BTreeMap<NaiveDate, i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Assessment {
    /// Smallest extra cash needed now to avoid any negative daily closing balance.
    pub shortfall: f64,
    pub first_gap: Option<NaiveDate>,
}

impl Schedule {
    pub fn new(balance: f64, today: NaiveDate, target: NaiveDate, txs: &[Tx], recs: &[Recurring], loans: &[Loan], planned: &[Planned]) -> Self {
        let target = target.max(today);
        let mut s = Self { today, target, balance: satang(balance), events: BTreeMap::new(), future_inflows: BTreeMap::new(), known_daily: BTreeMap::new() };
        let keys: HashSet<&str> = txs.iter().filter_map(|t| t.source_key.as_deref()).collect();
        for t in txs.iter().filter(|t| t.date > today && t.date <= target) {
            s.add_flow(t.date, signed(t.kind, t.amount));
            if t.kind == Kind::Expense && !t.is_auto() {
                *s.known_daily.entry(t.date).or_default() += satang(t.amount);
            }
        }
        let max_rec_target = target.min(today + Duration::days(3650));
        for r in recs.iter().filter(|r| r.active) {
            let mut date = plan::next_pay_date(r, today);
            while date <= max_rec_target {
                if !keys.contains(plan::source_key(&r.id, date).as_str()) {
                    s.add_flow(date, signed(r.kind, r.amount));
                }
                let next = plan::next_pay_date(r, date);
                if next <= date {
                    break;
                }
                date = next;
            }
        }
        // A plan stays pending until explicitly removed or marked paid by the UI.
        for p in planned.iter().filter(|p| p.date <= target) {
            *s.events.entry(p.date.max(today)).or_default() -= satang(p.amount);
        }
        for l in loans.iter().filter(|l| !l.settled && l.date > today && l.date <= target) {
            let a = (satang(l.amount) - satang(l.paid)).max(0);
            s.add_flow(l.date, if l.direction == LoanDir::Borrow { a } else { -a });
        }
        for l in loans.iter().filter(|l| !l.settled && l.direction == LoanDir::Borrow) {
            if let Some(date) = l.due_date {
                let date = date.max(l.date).max(today);
                if date <= target { *s.events.entry(date).or_default() -= satang(l.outstanding()); }
            }
        }
        s
    }

    fn add_flow(&mut self, day: NaiveDate, amount: i64) {
        *self.events.entry(day).or_default() += amount;
        if day > self.today && amount > 0 {
            *self.future_inflows.entry(day).or_default() += amount;
        }
    }

    pub fn has_future_inflows(&self) -> bool { !self.future_inflows.is_empty() }

    pub fn without_future_income(mut self) -> Self {
        for (day, amount) in std::mem::take(&mut self.future_inflows) {
            *self.events.entry(day).or_default() -= amount;
        }
        self
    }

    pub(crate) fn event_without_future_income(&self, day: NaiveDate) -> i64 {
        self.event(day) - self.future_inflows.get(&day).copied().unwrap_or(0)
    }

    pub fn days(&self) -> i64 { (self.target - self.today).num_days() + 1 }
    pub fn event(&self, day: NaiveDate) -> i64 { self.events.get(&day).copied().unwrap_or(0) }
    pub fn events(&self) -> impl Iterator<Item = (NaiveDate, f64)> + '_ {
        self.events.iter().map(|(day, amount)| (*day, baht(*amount)))
    }
    pub fn known_spending(&self, day: NaiveDate) -> f64 { baht(self.known_daily.get(&day).copied().unwrap_or(0)) }
    pub fn balance(&self) -> i64 { self.balance }

    pub fn with_balance_delta(&self, delta_baht: f64) -> Self {
        let mut s = self.clone();
        s.balance = s.balance.saturating_add(satang(delta_baht));
        s
    }

    /// Never refund spending already made today, or let later income hide an earlier gap.
    pub fn assess(&self, per_day: f64, spent_today: f64) -> Assessment {
        let rate = satang(per_day).max(0);
        let spent = satang(spent_today).max(0);
        let mut cash = self.balance.saturating_add(self.event(self.today)).saturating_sub((rate - spent).max(0));
        let mut lowest = 0i64;
        let mut first_gap = None;
        let mut check = |day, balance: i64| {
            lowest = lowest.min(balance);
            if balance < 0 && first_gap.is_none() { first_gap = Some(day); }
        };
        check(self.today, cash);
        let mut previous = self.today;
        // Between known events cash falls linearly. Check the crossing and closing
        // balance analytically instead of looping over years of empty calendar days.
        for (&day, &event) in self.events.range((std::ops::Bound::Excluded(self.today), std::ops::Bound::Included(self.target))) {
            let empty_days = (day - previous).num_days() - 1;
            if rate > 0 && empty_days > 0 {
                let covered = (cash.max(0) / rate).min(empty_days);
                if covered < empty_days {
                    check(previous + Duration::days(covered + 1), cash.saturating_sub(rate.saturating_mul(covered + 1)));
                }
                cash = cash.saturating_sub(rate.saturating_mul(empty_days));
                check(day - Duration::days(1), cash);
            }
            cash = cash.saturating_add(event).saturating_sub((rate - self.known_daily.get(&day).copied().unwrap_or(0)).max(0));
            check(day, cash);
            previous = day;
        }
        let empty_days = (self.target - previous).num_days();
        if rate > 0 && empty_days > 0 {
            let covered = (cash.max(0) / rate).min(empty_days);
            if covered < empty_days {
                check(previous + Duration::days(covered + 1), cash.saturating_sub(rate.saturating_mul(covered + 1)));
            }
            cash = cash.saturating_sub(rate.saturating_mul(empty_days));
            check(self.target, cash);
        }
        Assessment { shortfall: baht(lowest.saturating_neg()), first_gap }
    }

    /// Maximum constant daily envelope, including today and the target date.
    /// Binary search checks every prefix, to the nearest satang rounded down.
    pub fn allowance(&self, spent_today: f64) -> GoalPlan {
        let mut assets = self.balance.max(0).saturating_add(satang(spent_today).max(0));
        for &a in self.events.values().filter(|a| **a > 0) {
            assets = assets.saturating_add(a);
        }
        for &a in self.known_daily.values() {
            assets = assets.saturating_add(a);
        }
        let (mut lo, mut hi) = (0_i64, assets.saturating_add(1));
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            if self.assess(baht(mid), spent_today).first_gap.is_none() { lo = mid; } else { hi = mid; }
        }
        GoalPlan { days: self.days(), per_day: baht(lo), left_today: baht(lo.saturating_sub(satang(spent_today))) }
    }

    pub fn project(&self, per_day: Option<f64>, spent_today: f64) -> plan::Projection {
        if self.balance + self.event(self.today) <= 0 { return plan::Projection::Broke; }
        let rate = per_day.filter(|p| p.is_finite() && *p > 0.0);
        match self.assess(rate.unwrap_or(0.0), spent_today).first_gap {
            None if rate.is_none() => plan::Projection::NeedData,
            None => plan::Projection::Beyond { horizon: self.target },
            Some(day) => {
                let until = (day - Duration::days(1)).max(self.today);
                plan::Projection::Until { until, days: (until - self.today).num_days() }
            }
        }
    }
}
