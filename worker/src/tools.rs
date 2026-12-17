//! Read-only Tool Loop ของ AI Agent — ให้ LLM เรียกเครื่องคิดเลข Rust (`piggy-core`) ได้จริง
//!
//! 1. เมื่อคำถามต้องวิเคราะห์ เปรียบเทียบ จำลอง what-if หรือเช็กความเสี่ยงกระแสเงินสด
//!    `ask.rs` จะแนบ `catalog(today)` ให้โมเดล
//! 2. โมเดลส่ง `<tools>[...]</tools>` (สูงสุด 3 คำสั่งต่อรอบ, รันได้สูงสุด 2 รอบ)
//! 3. `execute()` คำนวณด้วย `piggy_core::{cash, budget, plan, discipline, payday, alerts}`
//!    ด้วยหน่วยสตางค์จริง (read-only 100% ไม่แก้ฐานข้อมูล)
//! 4. ผลลัพธ์ทั้งหมดถูกส่งกลับเข้า `verify::Pool` เพื่อรับรองตัวเลขทุกตัวในคำตอบสุดท้าย

use crate::context::{self, Data};
use chrono::{Datelike, Duration, NaiveDate};
use piggy_core::{alerts, budget, cash, category, discipline, payday, plan, utilities, Kind, Loan, LoanDir, Profile, Tx};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX_CALLS_PER_ROUND: usize = 3;
pub const MAX_TOOL_ROUNDS: usize = 2;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum ToolCall {
    /// ค้นหาและรวมยอดรายการตามช่วงวัน หมวด ชนิด และคำค้นในโน้ต
    QueryLedger {
        #[serde(default)]
        from: Option<NaiveDate>,
        #[serde(default)]
        to: Option<NaiveDate>,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        category: Option<String>,
        #[serde(default)]
        query: Option<String>,
    },
    /// เทียบรายจ่าย/รายรับระหว่างช่วงเวลา A กับช่วงเวลา B (ยอดรวม เฉลี่ยต่อวัน เปลี่ยนแปลง % และหมวดที่ต่างสุด)
    ComparePeriods {
        from_a: NaiveDate,
        to_a: NaiveDate,
        from_b: NaiveDate,
        to_b: NaiveDate,
        #[serde(default)]
        category: Option<String>,
    },
    /// จำลอง What-If ด้วย cash::Schedule จริง (เช่น ถ้าซื้อของ X บาท / ตั้งงบวันละ Y / เป้าถึงวันที่ Z)
    SimulateWhatIf {
        #[serde(default)]
        extra_expense: Option<f64>,
        #[serde(default)]
        extra_income: Option<f64>,
        #[serde(default)]
        daily_budget: Option<f64>,
        #[serde(default)]
        goal_date: Option<NaiveDate>,
    },
    /// ตรวจความเสี่ยงกระแสเงินสดล่วงหน้า (บิล/หนี้ใกล้ครบกำหนด, จุดเงินขาดมือ, บิลซ้ำ, งบหมวดเกิน)
    CheckCashRisks {
        #[serde(default)]
        horizon_days: Option<i64>,
    },
    /// คำนวณแผนแบ่งเงินเมื่อได้เงินเดือน/เงินก้อน (เก็บออม + งบต่อวันปลอดภัย)
    PaydaySplit {
        #[serde(default)]
        amount: Option<f64>,
    },
}

/// คำอธิบายเครื่องมือ read-only ที่แนบใน system prompt สำหรับคำถามเชิงวิเคราะห์
pub fn catalog(today: NaiveDate) -> String {
    format!(
        "READ-ONLY CALCULATOR TOOLS (optional, max {MAX_CALLS_PER_ROUND} calls per round): \
if you need exact filtered totals, period-vs-period comparison, what-if cash-flow simulation, upcoming cash-cliff risks, or a payday split that is NOT already in FACTS/ALL_DATA, \
reply with ONLY <tools>[...]</tools> (no prose yet) and the app will run exact Rust calculations and return [TOOL_RESULTS] before your final reply. Today is {today}. Available tools:\n\
- {{\"tool\":\"query_ledger\",\"from\":\"YYYY-MM-DD|null\",\"to\":\"YYYY-MM-DD|null\",\"kind\":\"expense|income|null\",\"category\":\"ID|null\",\"query\":\"text|null\"}}\n\
- {{\"tool\":\"compare_periods\",\"from_a\":\"YYYY-MM-DD\",\"to_a\":\"YYYY-MM-DD\",\"from_b\":\"YYYY-MM-DD\",\"to_b\":\"YYYY-MM-DD\",\"category\":\"ID|null\"}}\n\
- {{\"tool\":\"simulate_what_if\",\"extra_expense\":N|null,\"extra_income\":N|null,\"daily_budget\":N|null,\"goal_date\":\"YYYY-MM-DD|null\"}}\n\
- {{\"tool\":\"check_cash_risks\",\"horizon_days\":14}}\n\
- {{\"tool\":\"payday_split\",\"amount\":N|null}}\n\
If ALL_DATA/FACTS already answers the question directly, do NOT call tools — answer immediately."
    )
}

/// ตรวจว่าคำถามน่าจะได้ประโยชน์จากเครื่องมือคิดเลขไหม (หลีกเลี่ยงเพิ่ม prompt token กับแชตทั่วไป)
pub fn needs_tools(question: &str) -> bool {
    let q = question.to_lowercase();
    const CUES: &[&str] = &[
        "เทียบ", "เปรียบ", "ต่างกัน", "เพิ่มขึ้น", "ลดลง", "เดือนก่อน", "เดือนที่แล้ว", "ปีนี้", "สัปดาห์ก่อน",
        "ถ้าซื้อ", "ไหวไหม", "พอไหม", "ซื้อได้ไหม", "จำลอง", "สมมติ", "วางแผน", "แผน",
        "แบ่งเงิน", "เงินเดือนออก", "เงินเข้า", "เสี่ยง", "ขาดมือ", "บิลที่จะถึง", "ใกล้ครบกำหนด", "ซ้ำ",
        "เฉลี่ย", "กี่ครั้ง", "รวมเท่าไหร่", "ทั้งหมดเท่าไหร่", "มากสุด", "บ่อยสุด",
        "compare", "vs", "what if", "afford", "simulate", "plan", "payday", "split", "risk", "cliff", "bill", "average", "how much", "how many", "total",
    ];
    CUES.iter().any(|k| q.contains(k))
}

fn find_tag(hay: &str, needle: &str) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].iter().zip(n).all(|(a, b)| a.eq_ignore_ascii_case(b)))
}

/// ดึง `<tools>[...]</tools>` ออกจากคำตอบ (ทนต่อ Unicode case-folding และ markdown code fence)
pub fn extract_calls(raw: &str) -> Vec<ToolCall> {
    let Some(start) = find_tag(raw, "<tools>") else { return Vec::new() };
    let body_start = start + "<tools>".len();
    let end = find_tag(&raw[body_start..], "</tools>").map(|i| body_start + i);
    let body = &raw[body_start..end.unwrap_or(raw.len())];
    let json = body
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let items: Vec<Value> = match serde_json::from_str::<Value>(json) {
        Ok(Value::Array(v)) => v,
        Ok(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<ToolCall>(v).ok())
        .take(MAX_CALLS_PER_ROUND)
        .collect()
}

/// ลบแท็ก `<tools>...</tools>` ที่อาจหลงเหลือออกจากข้อความก่อนส่งให้ผู้ใช้
pub fn strip_tool_tags(raw: &str) -> String {
    let mut out = raw.to_string();
    for _ in 0..4 {
        let Some(start) = find_tag(&out, "<tools>") else { break };
        let after = start + "<tools>".len();
        let end = find_tag(&out[after..], "</tools>")
            .map(|i| after + i + "</tools>".len())
            .unwrap_or(out.len());
        out.replace_range(start..end, "");
    }
    out.trim().to_string()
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

fn parse_profile(v: &Value) -> Profile {
    serde_json::from_value::<Profile>(v.clone()).unwrap_or_default()
}

fn parse_loans(rows: &[Value]) -> Vec<Loan> {
    rows.iter().filter_map(|l| serde_json::from_value::<Loan>(l.clone()).ok()).collect()
}

fn sum_period<'a>(
    txs: &'a [Tx],
    from: NaiveDate,
    to: NaiveDate,
    kind: Option<Kind>,
    cat: Option<&str>,
    q: Option<&str>,
) -> (i64, usize, Vec<(String, i64)>, Vec<&'a Tx>) {
    let q_low = q.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let cat_low = cat.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let mut total_c = 0i64;
    let mut by_cat: BTreeMap<String, i64> = BTreeMap::new();
    let mut hits: Vec<&Tx> = Vec::new();
    for t in txs {
        if t.date < from || t.date > to {
            continue;
        }
        if let Some(k) = kind {
            if t.kind != k {
                continue;
            }
        }
        if let Some(ref c) = cat_low {
            if t.category.to_lowercase() != *c {
                continue;
            }
        }
        if let Some(ref needle) = q_low {
            let note_hit = t.note.as_deref().is_some_and(|n| n.to_lowercase().contains(needle));
            let cat_hit = t.category.to_lowercase().contains(needle);
            if !note_hit && !cat_hit {
                continue;
            }
        }
        let c = cash::satang(t.amount);
        total_c = total_c.saturating_add(c);
        *by_cat.entry(t.category.clone()).or_default() += c;
        hits.push(t);
    }
    let mut cats: Vec<(String, i64)> = by_cat.into_iter().collect();
    cats.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    (total_c, hits.len(), cats, hits)
}

/// รันเครื่องมือแบบ read-only จากข้อมูลจริงของผู้ใช้ คืนข้อความสรุปที่มีตัวเลขแม่นยำระดับสตางค์
pub fn execute(call: &ToolCall, data: &Data, today: NaiveDate) -> String {
    let txs = context::core_txs(&data.txs);
    let profile = parse_profile(&data.profile);
    let recs = context::core_recs(&data.recurring, today);
    let loans = parse_loans(&data.loans);

    match call {
        ToolCall::QueryLedger { from, to, kind, category: cat, query } => {
            let to_d = to.unwrap_or(today).min(today + Duration::days(3650));
            let from_d = from.unwrap_or_else(|| NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today));
            let (from_d, to_d) = if from_d <= to_d { (from_d, to_d) } else { (to_d, from_d) };
            let k = match kind.as_deref().map(str::trim) {
                Some("income") => Some(Kind::Income),
                Some("expense") => Some(Kind::Expense),
                _ => None,
            };
            let (total_c, count, cats, mut hits) = sum_period(&txs, from_d, to_d, k, cat.as_deref(), query.as_deref());
            let total = cash::baht(total_c);
            let days = ((to_d.min(today) - from_d).num_days() + 1).max(1);
            let avg_entry = if count > 0 { total / count as f64 } else { 0.0 };
            let per_day = total / days as f64;
            hits.sort_by(|a, b| b.amount.total_cmp(&a.amount).then(b.date.cmp(&a.date)));
            let top_cats: Vec<String> = cats.iter().take(4).map(|(c, amt)| format!("{c}={}", baht(cash::baht(*amt)))).collect();
            let top_items: Vec<String> = hits
                .iter()
                .take(5)
                .map(|t| {
                    let lbl = t.note.as_deref().filter(|s| !s.is_empty()).unwrap_or(&t.category);
                    format!("{} {} ({})", t.date, baht(t.amount), lbl)
                })
                .collect();
            format!(
                "TOOL query_ledger({from_d}..{to_d} kind={} cat={} q={}): count={count}, total={}, avg_per_entry={}, avg_per_day={}{}{}",
                kind.as_deref().unwrap_or("all"),
                cat.as_deref().unwrap_or("all"),
                query.as_deref().unwrap_or("-"),
                baht(total),
                baht(avg_entry),
                baht(per_day),
                if top_cats.is_empty() { String::new() } else { format!("; by_category=[{}]", top_cats.join(", ")) },
                if top_items.is_empty() { String::new() } else { format!("; top_entries=[{}]", top_items.join(" | ")) },
            )
        }
        ToolCall::ComparePeriods { from_a, to_a, from_b, to_b, category: cat } => {
            let (fa, ta) = if from_a <= to_a { (*from_a, *to_a) } else { (*to_a, *from_a) };
            let (fb, tb) = if from_b <= to_b { (*from_b, *to_b) } else { (*to_b, *from_b) };
            let (sum_a_c, cnt_a, cats_a, _) = sum_period(&txs, fa, ta, Some(Kind::Expense), cat.as_deref(), None);
            let (sum_b_c, cnt_b, cats_b, _) = sum_period(&txs, fb, tb, Some(Kind::Expense), cat.as_deref(), None);
            let sum_a = cash::baht(sum_a_c);
            let sum_b = cash::baht(sum_b_c);
            let days_a = ((ta.min(today) - fa).num_days() + 1).max(1);
            let days_b = ((tb.min(today) - fb).num_days() + 1).max(1);
            let rate_a = sum_a / days_a as f64;
            let rate_b = sum_b / days_b as f64;
            let diff = cash::baht(sum_b_c - sum_a_c);
            let pct = if sum_a_c > 0 { format!("{:+.1}%", (sum_b - sum_a) / sum_a * 100.0) } else { "n/a".into() };
            let pace_pct = if rate_a > 0.01 { format!("{:+.1}%", (rate_b - rate_a) / rate_a * 100.0) } else { "n/a".into() };
            // หาหมวดที่เปลี่ยนแปลงมากที่สุดระหว่าง A กับ B
            let mut map_a: BTreeMap<&str, i64> = BTreeMap::new();
            for (c, v) in &cats_a { map_a.insert(c.as_str(), *v); }
            let mut map_b: BTreeMap<&str, i64> = BTreeMap::new();
            for (c, v) in &cats_b { map_b.insert(c.as_str(), *v); }
            let mut all_keys: Vec<&str> = map_a.keys().chain(map_b.keys()).copied().collect();
            all_keys.sort_unstable();
            all_keys.dedup();
            let mut deltas: Vec<(&str, i64)> = all_keys
                .into_iter()
                .map(|k| (k, map_b.get(k).copied().unwrap_or(0) - map_a.get(k).copied().unwrap_or(0)))
                .filter(|(_, d)| *d != 0)
                .collect();
            deltas.sort_by_key(|x| std::cmp::Reverse(x.1.abs()));
            let movers: Vec<String> = deltas
                .into_iter()
                .take(3)
                .map(|(k, d)| format!("{k}={}{}", if d >= 0 { "+" } else { "" }, baht(cash::baht(d))))
                .collect();
            format!(
                "TOOL compare_periods(A={fa}..{ta} vs B={fb}..{tb} cat={}): A={} ({cnt_a} entries, {}/day), B={} ({cnt_b} entries, {}/day), diff={} ({pct}, daily_pace={pace_pct}){}",
                cat.as_deref().unwrap_or("all"),
                baht(sum_a),
                baht(rate_a),
                baht(sum_b),
                baht(rate_b),
                baht(diff),
                if movers.is_empty() { String::new() } else { format!("; biggest_category_shifts=[{}]", movers.join(", ")) }
            )
        }
        ToolCall::SimulateWhatIf { extra_expense, extra_income, daily_budget, goal_date } => {
            let savings = discipline::savings_total(&profile.discipline);
            let bal_now = cash::balance_as_of(&profile, &txs, &loans, savings, today);
            let reserved = utilities::reserved_kinds(&txs, &recs, &profile.discipline, today);
            let spent_today = budget::spent_on_excluding_utilities(&txs, today, &reserved);
            let avg = budget::daily_average_excluding_utilities(&txs, today, budget::FORECAST_WINDOW_DAYS, &reserved)
                .map(|a| a.per_day);
            let target_before = plan::target_date(profile.goal_date, &recs, today);
            let planned_before = utilities::effective_planned(&txs, &recs, &profile.discipline, today, target_before);
            let sched_before = cash::Schedule::new(bal_now, today, target_before, &txs, &recs, &loans, &planned_before);
            let allow_before = sched_before.allowance(spent_today);
            let scope = discipline::effective_daily_scope(&profile);
            let pace_before = if scope.is_all() {
                profile.daily_budget.or(avg).unwrap_or(0.0)
            } else {
                avg.or(profile.daily_budget).unwrap_or(0.0)
            };
            let assess_before = sched_before.assess(pace_before, spent_today);

            let exp = extra_expense.filter(|v| v.is_finite() && *v > 0.0 && *v <= 10_000_000.0).unwrap_or(0.0);
            let inc = extra_income.filter(|v| v.is_finite() && *v > 0.0 && *v <= 10_000_000.0).unwrap_or(0.0);
            let delta_c = cash::satang(inc) - cash::satang(exp);
            let bal_after = cash::baht(cash::satang(bal_now) + delta_c);
            let target_after = plan::target_date(goal_date.or(profile.goal_date), &recs, today);
            let planned_after = utilities::effective_planned(&txs, &recs, &profile.discipline, today, target_after);
            let sched_after = cash::Schedule::new(bal_after, today, target_after, &txs, &recs, &loans, &planned_after);
            let allow_after = sched_after.allowance(spent_today);
            let pace_after = if scope.is_all() {
                daily_budget
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or(profile.daily_budget)
                    .or(avg)
                    .unwrap_or(0.0)
            } else {
                daily_budget
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or(avg)
                    .or(profile.daily_budget)
                    .unwrap_or(0.0)
            };
            let assess_after = sched_after.assess(pace_after, spent_today);
            let horizon_end = today + Duration::days(365);
            let planned_horizon = utilities::effective_planned(&txs, &recs, &profile.discipline, today, horizon_end);
            let forecast_after = cash::Schedule::new(bal_after, today, horizon_end, &txs, &recs, &loans, &planned_horizon);
            let proj_str = match forecast_after.project((pace_after > 0.0).then_some(pace_after), spent_today) {
                plan::Projection::Until { until, days } => format!("lasts_until={until} ({days}d)"),
                plan::Projection::Beyond { horizon } => format!("lasts_beyond={horizon}"),
                plan::Projection::Broke => "broke_immediately".into(),
                plan::Projection::NeedData => "need_more_spending_data".into(),
            };
            format!(
                "TOOL simulate_what_if(extra_expense={}, extra_income={}, target={target_after}): balance {} -> {}, safe_daily_allowance {} -> {}, shortfall_at_pace({}) {} -> {}, first_gap={}, {proj_str}",
                baht(exp),
                baht(inc),
                baht(bal_now),
                baht(bal_after),
                baht(allow_before.per_day.floor()),
                baht(allow_after.per_day.floor()),
                baht(pace_after),
                baht(assess_before.shortfall),
                baht(assess_after.shortfall),
                assess_after.first_gap.map(|d| d.to_string()).unwrap_or_else(|| "none".into()),
            )
        }
        ToolCall::CheckCashRisks { horizon_days } => {
            let days = horizon_days.unwrap_or(14).clamp(1, 90);
            let horizon = today + Duration::days(days);
            let savings = discipline::savings_total(&profile.discipline);
            let bal_now = cash::balance_as_of(&profile, &txs, &loans, savings, today);
            let reserved = utilities::reserved_kinds(&txs, &recs, &profile.discipline, today);
            let spent_today = budget::spent_on_excluding_utilities(&txs, today, &reserved);
            let avg = budget::daily_average_excluding_utilities(&txs, today, budget::FORECAST_WINDOW_DAYS, &reserved)
                .map(|a| a.per_day);
            let scope = discipline::effective_daily_scope(&profile);
            let pace = if scope.is_all() {
                profile.daily_budget.or(avg).unwrap_or(0.0)
            } else {
                avg.or(profile.daily_budget).unwrap_or(0.0)
            };
            let planned = utilities::effective_planned(&txs, &recs, &profile.discipline, today, horizon);
            let sched = cash::Schedule::new(bal_now, today, horizon, &txs, &recs, &loans, &planned);
            let assess = sched.assess(pace, spent_today);
            let allow = sched.allowance(spent_today);
            let upcoming_out: Vec<String> = sched
                .events()
                .filter(|(_, amt)| *amt < 0.0)
                .take(5)
                .map(|(d, amt)| format!("{d}: {}", baht(-amt)))
                .collect();
            let over_cats: Vec<String> = discipline::category_status(&profile.discipline.category_limits, &txs, today)
                .into_iter()
                .filter(|c| c.level != discipline::Level::Ok)
                .map(|c| {
                    let name = category::find_or_other(Kind::Expense, &c.category).th;
                    format!("{}({}/{})", name, baht(c.spent), baht(c.limit))
                })
                .collect();
            let rec_names: Vec<String> = recs.iter().filter(|r| r.active).map(|r| r.name.clone()).collect();
            let alert_cnt = alerts::scan(&txs, &rec_names, today).len();
            format!(
                "TOOL check_cash_risks(next {days}d until {horizon}): cash_now={}, pace={}/day, safe_daily={}, shortfall={}, first_gap={}, upcoming_outflows=[{}], category_warnings=[{}], anomaly_count={alert_cnt}",
                baht(bal_now),
                baht(pace),
                baht(allow.per_day.floor()),
                baht(assess.shortfall),
                assess.first_gap.map(|d| d.to_string()).unwrap_or_else(|| "none".into()),
                if upcoming_out.is_empty() { "none".into() } else { upcoming_out.join(", ") },
                if over_cats.is_empty() { "none".into() } else { over_cats.join(", ") },
            )
        }
        ToolCall::PaydaySplit { amount } => {
            let savings = discipline::savings_total(&profile.discipline);
            let bal_now = cash::balance_as_of(&profile, &txs, &loans, savings, today);
            let reserved = utilities::reserved_kinds(&txs, &recs, &profile.discipline, today);
            let spent_today = budget::spent_on_excluding_utilities(&txs, today, &reserved);
            let inc_amt = amount
                .filter(|a| a.is_finite() && *a > 0.0 && *a <= 10_000_000.0)
                .or_else(|| {
                    txs.iter()
                        .filter(|t| t.kind == Kind::Income && t.date <= today)
                        .max_by_key(|t| t.date)
                        .map(|t| t.amount)
                })
                .unwrap_or(0.0);
            if inc_amt <= 0.0 {
                return "TOOL payday_split: no recent income found; ask the user for the income amount.".into();
            }
            let bal_for_split = if amount.is_some() {
                cash::baht(cash::satang(bal_now) + cash::satang(inc_amt))
            } else {
                bal_now
            };
            let target = plan::target_date(profile.goal_date, &recs, today);
            let planned_target = utilities::effective_planned(&txs, &recs, &profile.discipline, today, target);
            let sched = cash::Schedule::new(bal_for_split, today, target, &txs, &recs, &loans, &planned_target);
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
            let avg = budget::daily_average_excluding_utilities(&txs, today, budget::FORECAST_WINDOW_DAYS, &reserved)
                .map(|a| a.per_day);
            let scope = discipline::effective_daily_scope(&profile);
            let pace = if scope.is_all() {
                profile.daily_budget.or(avg)
            } else {
                avg.or(profile.daily_budget)
            };
            let borrowed: f64 = loans
                .iter()
                .filter(|l| !l.settled && l.direction == LoanDir::Borrow)
                .map(|l| l.outstanding())
                .sum();
            let split = payday::plan(inc_amt, &sched, bills, &profile.discipline.goals, pace, spent_today);
            let bills_total: f64 = cash::baht(split.bills.iter().map(|b| cash::satang(b.amount)).sum());
            let save_str = match &split.save {
                Some((_, name, amt)) => format!("{} ({name})", baht(*amt)),
                None => baht(0.0),
            };
            format!(
                "TOOL payday_split(income={}, balance_after={}): horizon={}d until {}, reserved_bills={}, suggested_save={save_str}, safe_daily_budget={}, open_borrowed_debt={}",
                baht(inc_amt),
                baht(bal_for_split),
                split.days,
                split.until,
                baht(bills_total),
                baht(split.per_day),
                baht(borrowed),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::Tx as CTx;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn sample_data() -> Data {
        let mut txs = Vec::new();
        for day in 1..=10 {
            txs.push(CTx {
                id: format!("oct-{day}"),
                kind: "expense".into(),
                amount: 100.0,
                category: "food".into(),
                note: "ข้าวเที่ยง".into(),
                date: d(2026, 10, day),
                time: String::new(),
                source_key: String::new(),
            });
        }
        for day in 1..=5 {
            txs.push(CTx {
                id: format!("nov-{day}"),
                kind: "expense".into(),
                amount: 60.0,
                category: "drink".into(),
                note: "กาแฟ".into(),
                date: d(2026, 11, day),
                time: String::new(),
                source_key: String::new(),
            });
        }
        Data {
            txs,
            profile: serde_json::json!({
                "start_balance": 5000.0,
                "goal_date": "2026-11-30",
                "daily_budget": 150.0,
                "discipline": {
                    "category_limits": { "drink": 300.0 },
                    "goals": [{ "id": "g1111111", "name": "ฉุกเฉิน", "target": 10000.0, "saved": 500.0 }]
                }
            }),
            recurring: vec![serde_json::json!({
                "id": "r1111111",
                "kind": "expense",
                "name": "ค่าหอ",
                "amount": 3500.0,
                "day": 15,
                "category": "housing",
                "start_date": "2026-01-01",
                "active": true
            })],
            loans: vec![],
            brain: vec![],
        }
    }

    #[test]
    fn extracts_and_strips_tool_tags_safely_with_unicode() {
        let raw = "İ<TOOLS>[{\"tool\":\"check_cash_risks\",\"horizon_days\":14},{\"tool\":\"bad_tool\"}]</TOOLS> tail";
        let calls = extract_calls(raw);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0], ToolCall::CheckCashRisks { horizon_days: Some(14) });
        assert_eq!(strip_tool_tags(raw), "İ tail");
    }

    #[test]
    fn executes_all_five_readonly_tools_accurately() {
        let data = sample_data();
        let today = d(2026, 11, 10);

        let q = execute(
            &ToolCall::QueryLedger {
                from: Some(d(2026, 11, 1)),
                to: Some(d(2026, 11, 10)),
                kind: Some("expense".into()),
                category: Some("drink".into()),
                query: Some("กาแฟ".into()),
            },
            &data,
            today,
        );
        assert!(q.contains("count=5") && q.contains("total=฿300"), "{q}");

        let cmp = execute(
            &ToolCall::ComparePeriods {
                from_a: d(2026, 10, 1),
                to_a: d(2026, 10, 31),
                from_b: d(2026, 11, 1),
                to_b: d(2026, 11, 10),
                category: None,
            },
            &data,
            today,
        );
        assert!(cmp.contains("A=฿1,000") && cmp.contains("B=฿300"), "{cmp}");

        // Cash now = 5000 - 1000 - 300 - 500(savings) = 3200; rent 3500 due Nov 15 -> shortfall exists!
        let risks = execute(&ToolCall::CheckCashRisks { horizon_days: Some(10) }, &data, today);
        assert!(risks.contains("cash_now=฿3,200") && risks.contains("first_gap=2026-11-15"), "{risks}");

        let sim = execute(
            &ToolCall::SimulateWhatIf {
                extra_expense: Some(1000.0),
                extra_income: None,
                daily_budget: Some(100.0),
                goal_date: None,
            },
            &data,
            today,
        );
        assert!(sim.contains("balance ฿3,200 -> ฿2,200"), "{sim}");

        let split = execute(&ToolCall::PaydaySplit { amount: Some(15000.0) }, &data, today);
        assert!(split.contains("income=฿15,000") && split.contains("safe_daily_budget="), "{split}");
    }
}
