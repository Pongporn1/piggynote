//! สมองของแอป: คำนวณเงินคงเหลือ, เงินจะพอใช้ถึงวันไหน, งบต่อวัน และสถิติ
//! ทุกฟังก์ชันเป็น "pure function" (รับข้อมูลเข้า คืนผลลัพธ์ ไม่แตะเน็ต/หน้าจอ)
//! จึงเขียนเทสต์ได้ง่าย — ดูท้ายไฟล์

use crate::model::{Kind, Profile, Tx};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::HashMap;

/// จำนวนวันย้อนหลังที่ใช้หาค่าเฉลี่ยสำหรับพยากรณ์ (ใช้ล่าสุดจะแม่นกว่าใช้ทั้งหมด)
pub const FORECAST_WINDOW_DAYS: i64 = 14;

/// All-entry ledger total (including future entries). For cash now use cash::balance_as_of.
pub fn balance(profile: &Profile, txs: &[Tx]) -> f64 {
    profile.start_balance + net(txs)
}

/// รายรับรวม − รายจ่ายรวม
pub fn net(txs: &[Tx]) -> f64 {
    txs.iter()
        .map(|t| match t.kind {
            Kind::Income => t.amount,
            Kind::Expense => -t.amount,
        })
        .sum()
}

/// เวลาผู้ใช้พิมพ์ "ตอนนี้ฉันมีเงิน X" เราไม่ลบประวัติเก่า
/// แต่ย้อนคิดว่ายอดตั้งต้นควรเป็นเท่าไหร่ เพื่อให้เงินคงเหลือออกมาเป็น X พอดี
pub fn start_balance_for(desired_now: f64, txs: &[Tx]) -> f64 {
    desired_now - net(txs)
}

/// รวมรายจ่ายของวันหนึ่ง
/// (ไม่นับรายจ่ายประจำที่ลงอัตโนมัติ เช่น ค่าหอ — ไม่ใช่ "การใช้เงินรายวัน" และไม่ควรทำให้เกินงบวันนั้น)
pub fn spent_on(txs: &[Tx], day: NaiveDate) -> f64 {
    txs.iter()
        .filter(|t| t.kind == Kind::Expense && t.date == day && !t.is_auto())
        .map(|t| t.amount)
        .sum()
}

/// วันแรกที่มีรายจ่าย
fn first_expense_date(txs: &[Tx]) -> Option<NaiveDate> {
    txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto()).map(|t| t.date).min()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DailyAverage {
    /// ใช้เฉลี่ยวันละกี่บาท
    pub per_day: f64,
    /// คิดจากข้อมูลกี่วัน
    pub days: i64,
}

/// ค่าเฉลี่ยรายจ่ายต่อวันในช่วง `window` วันล่าสุด (นับวันนี้ด้วย)
/// ถ้าเพิ่งเริ่มใช้แอปได้ 3 วัน ก็หารด้วย 3 ไม่ใช่ 14 (ไม่งั้นค่าเฉลี่ยจะต่ำเกินจริง)
pub fn daily_average(txs: &[Tx], today: NaiveDate, window: i64) -> Option<DailyAverage> {
    let first = first_expense_date(txs)?;
    let from = today - Duration::days(window - 1);
    // วันที่เริ่มนับ = วันที่ช้ากว่าระหว่าง "วันแรกที่บันทึก" กับ "ต้นหน้าต่าง"
    let start = first.max(from);
    if start > today {
        return None; // มีแต่รายการในอนาคต
    }
    let days = (today - start).num_days() + 1;
    let total: f64 = txs
        .iter()
        .filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date >= start && t.date <= today)
        .map(|t| t.amount)
        .sum();
    Some(DailyAverage { per_day: total / days as f64, days })
}

/// ผลพยากรณ์ว่าเงินจะพอใช้ถึงวันไหน
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Forecast {
    /// เงินหมดแล้ว / ติดลบ
    Broke,
    /// ยังไม่มีข้อมูลรายจ่ายพอจะเดา
    NeedData,
    /// ใช้แทบไม่ถึงบาทต่อวัน — อยู่ได้ยาวมาก
    Forever,
    /// พอใช้ถึงวันที่ `until` (อีก `days` วันนับจากวันนี้)
    Until { until: NaiveDate, days: i64 },
}

/// ถ้าใช้วันละ `per_day` เงิน `balance` จะอยู่ได้อีกกี่วัน
pub fn forecast(balance: f64, per_day: Option<f64>, today: NaiveDate) -> Forecast {
    if !balance.is_finite() || balance <= 0.0 {
        return Forecast::Broke;
    }
    let Some(per_day) = per_day.filter(|p| p.is_finite()) else {
        return Forecast::NeedData;
    };
    if per_day < 1.0 {
        return Forecast::Forever;
    }
    // floor: ถ้าเหลือพอแค่ครึ่งวัน ถือว่าไม่ถึงวันนั้น
    let days = (balance / per_day).floor() as i64;
    if days > 3650 {
        return Forecast::Forever;
    }
    Forecast::Until { until: today + Duration::days(days), days }
}

/// แผนงบต่อวันเมื่อมีวันเป้าหมาย
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoalPlan {
    /// เหลืออีกกี่วัน (รวมวันนี้และวันเป้าหมาย)
    pub days: i64,
    /// ใช้ได้วันละเท่าไหร่ (คิดจากเงินตอนเช้าวันนี้)
    pub per_day: f64,
    /// วันนี้ยังใช้ได้อีกเท่าไหร่ (ติดลบ = เกินงบแล้ว)
    pub left_today: f64,
}

/// คำนวณงบต่อวันให้เงินพอถึงวันเป้าหมาย
/// `balance` คือเงินคงเหลือ "ตอนนี้" (หักที่ใช้ไปวันนี้แล้ว) จึงบวก `spent_today` คืน
/// เพื่อให้งบวันนี้ไม่ขยับไปมาทุกครั้งที่จดรายจ่าย
pub fn goal_plan(balance: f64, spent_today: f64, today: NaiveDate, goal: NaiveDate) -> Option<GoalPlan> {
    if goal < today {
        return None;
    }
    Some(crate::cash::Schedule::new(balance, today, goal, &[], &[], &[], &[]).allowance(spent_today))
}

/// ช่วงเวลาของหน้าสถิติ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Week,
    Month,
    All,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopItem {
    pub label: String,
    pub category: String,
    pub count: usize,
    pub total: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    pub total: f64,
    pub per_day: f64,
    /// จำนวนวันที่ใช้หาค่าเฉลี่ย
    pub days: i64,
    pub count: usize,
    /// วันที่ใช้เยอะที่สุด
    pub max_day: Option<(NaiveDate, f64)>,
    /// (รหัสหมวด, ยอดรวม) เรียงจากมากไปน้อย
    pub by_category: Vec<(String, f64)>,
    /// ยอดรายวัน สำหรับวาดกราฟ (7 หรือ 30 วันล่าสุด)
    pub daily: Vec<(NaiveDate, f64)>,
    /// ค่าเฉลี่ยตามวันในสัปดาห์ index 0 = จันทร์ ... 6 = อาทิตย์
    pub weekday_avg: [f64; 7],
    /// ของที่ซื้อบ่อยที่สุด
    pub top_items: Vec<TopItem>,
}

/// (ไม่นับรายจ่ายประจำที่ลงอัตโนมัติ — ดูยอดพวกนั้นได้ในสรุปรายเดือน)
pub fn stats(txs: &[Tx], today: NaiveDate, range: Range, category_name: impl Fn(&str) -> String) -> Option<Stats> {
    let first = first_expense_date(txs)?;
    if first > today {
        return None;
    }
    let span_all = (today - first).num_days() + 1;
    let days = match range {
        Range::Week => span_all.min(7),
        Range::Month => span_all.min(30),
        Range::All => span_all,
    };
    let from = today - Duration::days(days - 1);
    let in_range: Vec<&Tx> = txs
        .iter()
        .filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date >= from && t.date <= today)
        .collect();

    let total: f64 = in_range.iter().map(|t| t.amount).sum();

    // รวมยอดรายวันและรายหมวด
    let mut by_day: HashMap<NaiveDate, f64> = HashMap::new();
    let mut by_cat: HashMap<String, f64> = HashMap::new();
    for t in &in_range {
        *by_day.entry(t.date).or_default() += t.amount;
        *by_cat.entry(t.category.clone()).or_default() += t.amount;
    }
    let max_day = by_day
        .iter()
        .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(d, v)| (*d, *v));
    let mut by_category: Vec<(String, f64)> = by_cat.into_iter().collect();
    by_category.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));

    // กราฟ: สัปดาห์ = 7 แท่งเสมอ, นอกนั้น = 30 แท่ง
    let bars = if range == Range::Week { 7 } else { 30 };
    let daily = (0..bars)
        .rev()
        .map(|i| {
            let d = today - Duration::days(i);
            (d, spent_on(txs, d))
        })
        .collect();

    // ค่าเฉลี่ยตามวันในสัปดาห์: ผลรวมของวันนั้น ÷ จำนวนครั้งที่วันนั้นอยู่ในช่วง
    let mut wd_sum = [0.0; 7];
    let mut wd_count = [0u32; 7];
    let mut d = from;
    while d <= today {
        let i = d.weekday().num_days_from_monday() as usize;
        wd_sum[i] += by_day.get(&d).copied().unwrap_or(0.0);
        wd_count[i] += 1;
        d += Duration::days(1);
    }
    let mut weekday_avg = [0.0; 7];
    for i in 0..7 {
        if wd_count[i] > 0 {
            weekday_avg[i] = wd_sum[i] / wd_count[i] as f64;
        }
    }

    // ซื้ออะไรบ่อย: จับกลุ่มด้วยโน้ต (ตัวพิมพ์เล็ก/ใหญ่ถือว่าเหมือนกัน) ถ้าไม่มีโน้ตใช้ชื่อหมวด
    let mut groups: HashMap<String, TopItem> = HashMap::new();
    for t in &in_range {
        let label = match t.note.as_deref().map(str::trim) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => category_name(&t.category),
        };
        let key = label.to_lowercase();
        let e = groups.entry(key).or_insert_with(|| TopItem {
            label,
            category: t.category.clone(),
            count: 0,
            total: 0.0,
        });
        e.count += 1;
        e.total += t.amount;
    }
    let mut top_items: Vec<TopItem> = groups.into_values().collect();
    top_items.sort_by(|a, b| {
        b.count.cmp(&a.count).then(b.total.total_cmp(&a.total)).then(a.label.cmp(&b.label))
    });
    top_items.truncate(5);

    Some(Stats {
        total,
        per_day: total / days as f64,
        days,
        count: in_range.len(),
        max_day,
        by_category,
        daily,
        weekday_avg,
        top_items,
    })
}

/// โน้ตที่ใช้บ่อยในหมวดนี้ — เอาไว้ทำปุ่มลัดตอนจดรายการ
pub fn frequent_notes(txs: &[Tx], kind: Kind, category: &str, limit: usize) -> Vec<String> {
    let mut counts: HashMap<String, (String, usize)> = HashMap::new();
    for t in txs.iter().filter(|t| t.kind == kind && t.category == category) {
        if let Some(n) = t.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            let e = counts.entry(n.to_lowercase()).or_insert((n.to_string(), 0));
            e.1 += 1;
        }
    }
    let mut v: Vec<(String, usize)> = counts.into_values().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.into_iter().take(limit).map(|(n, _)| n).collect()
}

// ───────────────────────── สรุปรายเดือน ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct MonthSummary {
    pub year: i32,
    pub month: u32,
    pub income: f64,
    pub expense: f64,
    /// ในรายจ่ายนั้น เป็นรายจ่ายประจำ (ค่าหอ ค่าเน็ต ...) เท่าไหร่
    pub fixed: f64,
    /// หมวดที่ใช้มากสุด เรียงจากมากไปน้อย
    pub top: Vec<(String, f64)>,
    /// นับกี่วัน (ทั้งเดือน หรือถึงวันนี้ถ้าเป็นเดือนปัจจุบัน)
    pub days: i64,
    /// วันที่ไม่ใช้เงินเลย (ไม่นับรายจ่ายประจำ)
    pub no_spend_days: i64,
    /// ใช้เฉลี่ยวันละเท่าไหร่ (ไม่นับรายจ่ายประจำ)
    pub per_day: f64,
    /// รายจ่ายเดือนก่อน — ไว้เทียบ (None ถ้าเดือนก่อนไม่มีข้อมูลเลย)
    pub prev_expense: Option<f64>,
}

impl MonthSummary {
    /// เหลือเก็บ (รับ − จ่าย)
    pub fn saved(&self) -> f64 {
        self.income - self.expense
    }
    /// เปลี่ยนจากเดือนก่อนกี่ % (+ = ใช้มากขึ้น)
    pub fn change_pct(&self) -> Option<f64> {
        self.prev_expense.filter(|p| *p > 0.0).map(|p| (self.expense - p) / p * 100.0)
    }
}

fn month_bounds(year: i32, month: u32) -> Option<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    Some((first, NaiveDate::from_ymd_opt(ny, nm, 1)? - Duration::days(1)))
}

/// เดือนก่อนหน้า (ม.ค. → ธ.ค. ปีก่อน)
pub fn prev_month(year: i32, month: u32) -> (i32, u32) {
    if month <= 1 { (year.saturating_sub(1), 12) } else { (year, month.min(12) - 1) }
}

/// สรุปเดือนหนึ่ง — คืน None ถ้าเดือนนั้นไม่มีรายการเลย
pub fn month_summary(txs: &[Tx], year: i32, month: u32, today: NaiveDate) -> Option<MonthSummary> {
    let (first, last) = month_bounds(year, month)?;
    if first > today {
        return None;
    }
    let inside: Vec<&Tx> = txs.iter().filter(|t| t.date >= first && t.date <= last).collect();
    if inside.is_empty() {
        return None;
    }
    let (mut income, mut expense, mut fixed) = (0.0, 0.0, 0.0);
    let mut by_cat: HashMap<String, f64> = HashMap::new();
    let mut spend_days: HashMap<NaiveDate, f64> = HashMap::new();
    for t in &inside {
        match t.kind {
            Kind::Income => income += t.amount,
            Kind::Expense => {
                expense += t.amount;
                *by_cat.entry(t.category.clone()).or_default() += t.amount;
                if t.is_auto() {
                    fixed += t.amount;
                } else if t.date <= today {
                    *spend_days.entry(t.date).or_default() += t.amount;
                }
            }
        }
    }
    // เริ่มนับจากวันแรกที่จด ถ้าเริ่มใช้แอปกลางเดือน
    let start = txs.iter().map(|t| t.date).min().unwrap_or(first).max(first);
    let end = last.min(today);
    let days = ((end - start).num_days() + 1).max(1);
    let no_spend_days = (0..days).filter(|i| !spend_days.contains_key(&(start + Duration::days(*i)))).count() as i64;
    let mut top: Vec<(String, f64)> = by_cat.into_iter().collect();
    top.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let (py, pm) = prev_month(year, month);
    let prev_expense = month_bounds(py, pm).and_then(|(pf, pl)| {
        let v: Vec<&Tx> = txs.iter().filter(|t| t.date >= pf && t.date <= pl).collect();
        (!v.is_empty()).then(|| v.iter().filter(|t| t.kind == Kind::Expense).map(|t| t.amount).sum())
    });
    Some(MonthSummary {
        year,
        month,
        income,
        expense,
        fixed,
        top,
        days,
        no_spend_days,
        per_day: (expense - fixed) / days as f64,
        prev_expense,
    })
}

/// แปลงรายการเป็น CSV (เปิดใน Excel / Google Sheets ได้) — แถวแรกเป็นหัวตาราง
/// `cat_name` แปลงรหัสหมวดเป็นชื่อที่อ่านได้
pub fn to_csv(txs: &[Tx], cat_name: impl Fn(Kind, &str) -> String) -> String {
    fn cell(s: &str) -> String {
        // ครอบด้วย "" ถ้ามีจุลภาค เครื่องหมายคำพูด หรือขึ้นบรรทัดใหม่
        // และกันสูตร Excel (ขึ้นต้นด้วย = + - @ \t \r หรือช่องว่างนำหน้าสูตร) ไม่ให้ทำงานเอง
        let trimmed = s.trim_start();
        let risky = s.starts_with(['=', '+', '-', '@', '\t', '\r']) || trimmed.starts_with(['=', '+', '-', '@']);
        let s = if risky { format!("'{s}") } else { s.to_string() };
        if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    }
    let mut rows: Vec<&Tx> = txs.iter().collect();
    rows.sort_by(|a, b| a.date.cmp(&b.date).then(a.created_at.cmp(&b.created_at)));
    let mut out = String::from("date,type,category,amount,note,auto\n");
    for t in rows {
        let kind = match t.kind { Kind::Income => "income", Kind::Expense => "expense" };
        out += &format!(
            "{},{},{},{:.2},{},{}\n",
            t.date,
            kind,
            cell(&cat_name(t.kind, &t.category)),
            t.amount,
            cell(t.note.as_deref().unwrap_or("")),
            if t.is_auto() { "yes" } else { "" }
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn exp(date: &str, amount: f64, cat: &str, note: Option<&str>) -> Tx {
        Tx {
            id: format!("{date}-{amount}"),
            kind: Kind::Expense,
            amount,
            category: cat.into(),
            note: note.map(Into::into),
            date: d(date),
            created_at: None,
            source_key: None,
        }
    }
    fn inc(date: &str, amount: f64) -> Tx {
        Tx { kind: Kind::Income, ..exp(date, amount, "salary", None) }
    }

    #[test]
    fn balance_and_rebase() {
        let p = Profile { start_balance: 3000.0, ..Default::default() };
        let txs = vec![exp("2026-11-10", 100.0, "food", None), inc("2026-11-11", 500.0)];
        assert_eq!(balance(&p, &txs), 3400.0);
        // ผู้ใช้บอกว่า "ตอนนี้มี 2000" → ยอดตั้งต้นต้องเป็น 1600
        let sb = start_balance_for(2000.0, &txs);
        assert_eq!(balance(&Profile { start_balance: sb, ..p }, &txs), 2000.0);
    }

    #[test]
    fn example_from_user_3000_baht() {
        // มีเงิน 3,000 ใช้วันละ 150 มา 4 วัน (หักไปแล้ว 600 เหลือ 2,400)
        let today = d("2026-11-12");
        let txs: Vec<Tx> = ["2026-11-09", "2026-11-10", "2026-11-11", "2026-11-12"]
            .iter()
            .map(|x| exp(x, 150.0, "food", None))
            .collect();
        let p = Profile { start_balance: 3000.0, ..Default::default() };
        let bal = balance(&p, &txs);
        assert_eq!(bal, 2400.0);
        let avg = daily_average(&txs, today, FORECAST_WINDOW_DAYS).unwrap();
        assert_eq!(avg.days, 4); // หารด้วย 4 วันที่ใช้จริง ไม่ใช่ 14
        assert_eq!(avg.per_day, 150.0);
        // 2400 / 150 = 16 วัน → 28 พ.ย.
        assert_eq!(forecast(bal, Some(avg.per_day), today), Forecast::Until { until: d("2026-11-28"), days: 16 });
    }

    #[test]
    fn average_window_ignores_old_data() {
        let today = d("2026-11-30");
        let txs = vec![exp("2026-11-01", 5000.0, "shopping", None), exp("2026-11-30", 140.0, "food", None)];
        let avg = daily_average(&txs, today, 14).unwrap();
        assert_eq!(avg.days, 14);
        assert_eq!(avg.per_day, 10.0);
    }

    #[test]
    fn forecast_edge_cases() {
        let t = d("2026-11-12");
        assert_eq!(forecast(0.0, Some(10.0), t), Forecast::Broke);
        assert_eq!(forecast(100.0, None, t), Forecast::NeedData);
        assert_eq!(forecast(100.0, Some(0.0), t), Forecast::Forever);
        assert_eq!(forecast(99.0, Some(100.0), t), Forecast::Until { until: t, days: 0 });
        assert!(daily_average(&[], t, 14).is_none());
    }

    #[test]
    fn goal_plan_keeps_today_budget_stable() {
        let today = d("2026-11-12");
        let goal = d("2026-11-21"); // 10 วันรวมวันนี้
        // เช้านี้มี 3000 ใช้ไป 120 แล้ว → เหลือ 2880
        let g = goal_plan(2880.0, 120.0, today, goal).unwrap();
        assert_eq!(g.days, 10);
        assert_eq!(g.per_day, 300.0);
        assert_eq!(g.left_today, 180.0);
        assert!(goal_plan(100.0, 0.0, today, d("2026-11-01")).is_none());
    }

    #[test]
    fn stats_week() {
        let today = d("2026-11-15"); // อาทิตย์
        let txs = vec![
            exp("2026-11-14", 60.0, "food", Some("ข้าวมันไก่")),
            exp("2026-11-15", 60.0, "food", Some("ข้าวมันไก่ ")),
            exp("2026-11-15", 45.0, "drink", Some("ชานม")),
            exp("2026-11-13", 300.0, "shopping", None),
            exp("2026-10-01", 999.0, "fun", None), // อยู่นอกช่วง 7 วัน
        ];
        let s = stats(&txs, today, Range::Week, |c| c.to_string()).unwrap();
        assert_eq!(s.days, 7);
        assert_eq!(s.count, 4);
        assert_eq!(s.total, 465.0);
        assert_eq!(s.by_category[0], ("shopping".to_string(), 300.0));
        assert_eq!(s.max_day, Some((d("2026-11-13"), 300.0)));
        assert_eq!(s.daily.len(), 7);
        assert_eq!(s.daily[6], (today, 105.0));
        assert_eq!(s.top_items[0].label, "ข้าวมันไก่");
        assert_eq!(s.top_items[0].count, 2);
        assert_eq!(s.weekday_avg[4], 300.0); // ศุกร์
        assert_eq!(frequent_notes(&txs, Kind::Expense, "food", 3), vec!["ข้าวมันไก่".to_string()]);
    }

    #[test]
    fn month_summary_and_csv() {
        let mut rent = exp("2026-10-05", 3000.0, "housing", None);
        rent.source_key = Some("rec:x:2026-10".into());
        let txs = vec![
            exp("2026-09-20", 500.0, "food", None),
            inc("2026-10-01", 10000.0),
            rent,
            exp("2026-10-02", 200.0, "food", Some("ข้าว, ไข่")),
            exp("2026-10-03", 100.0, "fun", Some("=SUM(A1)")),
        ];
        let m = month_summary(&txs, 2026, 10, d("2026-11-13")).unwrap();
        assert_eq!((m.income, m.expense, m.fixed), (10000.0, 3300.0, 3000.0));
        assert_eq!(m.days, 31);
        assert_eq!(m.no_spend_days, 29);
        assert_eq!(m.top[0].0, "housing");
        assert_eq!(m.prev_expense, Some(500.0));
        assert!((m.change_pct().unwrap() - 560.0).abs() < 1e-9);
        assert_eq!(m.saved(), 6700.0);
        assert!(month_summary(&txs, 2026, 8, d("2026-11-13")).is_none());
        // เดือนนี้นับถึงวันนี้เท่านั้น / เดือนในอนาคตไม่มี
        assert!(month_summary(&txs, 2026, 12, d("2026-11-13")).is_none());
        let csv = to_csv(&txs, |_, c| c.to_string());
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "date,type,category,amount,note,auto");
        assert_eq!(lines[1], "2026-09-20,expense,food,500.00,,");
        assert!(csv.contains("\"ข้าว, ไข่\""));
        assert!(csv.contains(",'=SUM(A1),"));
        assert!(csv.contains("housing,3000.00,,yes"));
    }
}
