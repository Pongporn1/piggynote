//! รวบรวม "ข้อมูลทั้งแอป" ของผู้ใช้ให้แม่หมอเหมียวค้นได้ทุกรายการ
//!
//! อ่านจาก Supabase ด้วย token ของผู้ใช้เอง (RLS ทำงาน = เห็นแค่ข้อมูลของตัวเอง)
//! ใช้ตอบครั้งเดียวในหน่วยความจำ ไม่เก็บลงที่ไหน
//!
//! มีสองงาน:
//! 1) `gather` + `ledger` — ดึงรายการทั้งหมด/รายรับประจำ/หนี้/โปรไฟล์/สรุปสมองหมู แล้วเขียนเป็นสมุดบัญชีย่อ
//! 2) `read_image` + `slip_check` — อ่านสลิป/ใบเสร็จออกมาเป็นโครงสร้างก่อน แล้ว "โค้ด" เป็นคนเทียบกับรายการที่จดไว้
//!    (ไม่ปล่อยให้ AI เดาว่าจดแล้วหรือยัง)

use crate::supa::Supa;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::collections::BTreeMap;
use worker::*;

/// รายการหนึ่งรายการ (ย่อเหลือที่ AI ต้องใช้)
#[derive(Clone, Debug, PartialEq)]
pub struct Tx {
    /// id เต็ม — ในสมุดโชว์แค่ 8 ตัวแรก (ref) ให้ AI อ้างตอนเสนอแก้/ลบ
    pub id: String,
    pub kind: String,
    pub amount: f64,
    pub category: String,
    pub note: String,
    pub date: NaiveDate,
    /// เวลาที่กดจด (เวลาไทย HH:MM) — ไว้ช่วยเทียบกับเวลาบนสลิป
    pub time: String,
    /// รหัสรายการอัตโนมัติ (เช่น "rec:<id>:2026-11")
    pub source_key: String,
}

#[derive(Default)]
pub struct Data {
    pub txs: Vec<Tx>,
    pub recurring: Vec<Value>,
    pub loans: Vec<Value>,
    pub profile: Value,
    pub brain: Vec<Value>,
}

/// ตัวเลขจาก PostgREST อาจมาเป็น number หรือ string (numeric)
fn num(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(0.0)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}

/// created_at (RFC3339 / UTC) → เวลาไทย HH:MM
fn bangkok_time(created_at: &str) -> String {
    let raw = created_at.trim();
    if let Some(tz) = chrono::FixedOffset::east_opt(7 * 3600) {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
            return dt.with_timezone(&tz).format("%H:%M").to_string();
        }
    }
    let head: String = raw.chars().take(19).collect();
    NaiveDateTime::parse_from_str(&head, "%Y-%m-%dT%H:%M:%S")
        .map(|t| (t + Duration::hours(7)).format("%H:%M").to_string())
        .unwrap_or_default()
}

fn parse_rows(status: u16, body: &str) -> std::result::Result<Vec<Value>, String> {
    if !(200..300).contains(&status) {
        return Err(format!("context unavailable: HTTP {status}"));
    }
    serde_json::from_str(body).map_err(|_| "invalid context response".into())
}

async fn rows(supa: &Supa, token: &str, path: &str) -> Result<Vec<Value>> {
    let (status, body) = supa.rest(Method::Get, path, token, None, None).await?;
    parse_rows(status, &body).map_err(Error::RustError)
}

/// Never treat a failed database read as an empty ledger.
pub async fn gather(supa: &Supa, token: &str) -> Result<Data> {
    let (t, r, l, p, b) = futures_util::try_join!(
        supa.rest_paginated::<Value>(
            "transactions?select=id,kind,amount,category,note,date,created_at,source_key&order=date.desc,created_at.desc,id.desc",
            token,
            5,
        ),
        supa.rest_paginated::<Value>(
            "recurring_incomes?select=id,name,amount,day,category,kind,start_date,active,last_posted&active=eq.true&order=id.asc",
            token,
            2,
        ),
        supa.rest_paginated::<Value>(
            "loans?select=id,direction,person,amount,paid,date,due_date,note&settled=eq.false&order=id.asc",
            token,
            2,
        ),
        rows(supa, token, "profiles?select=start_balance,goal_date,daily_budget,nickname,discipline&limit=1"),
        rows(supa, token, "brain_weeks?select=week_start,through,ai_text&order=week_start.desc&limit=2"),
    )?;
    Ok(Data { txs: txs_from(&t), recurring: r, loans: l, profile: p.into_iter().next().unwrap_or(Value::Null), brain: b })
}

fn txs_from(rows: &[Value]) -> Vec<Tx> {
    rows.iter()
        .filter_map(|v| {
            let date = NaiveDate::parse_from_str(&text(v, "date"), "%Y-%m-%d").ok()?;
            Some(Tx {
                id: text(v, "id"),
                kind: text(v, "kind"),
                amount: num(v.get("amount").unwrap_or(&Value::Null)),
                category: text(v, "category"),
                note: text(v, "note"),
                date,
                time: bangkok_time(&text(v, "created_at")),
                source_key: text(v, "source_key"),
            })
        })
        .collect()
}

/// ข้อมูลจำลองสำหรับชุดทดสอบความแม่น (รูปแบบเดียวกับที่ดึงจาก Supabase) — เรียงใหม่ → เก่าเหมือนของจริง
pub fn data_from_json(v: &Value) -> Data {
    let arr = |k: &str| v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut txs = txs_from(&arr("txs"));
    txs.sort_by(|a, b| b.date.cmp(&a.date).then(b.time.cmp(&a.time)));
    Data { txs, recurring: arr("recurring"), loans: arr("loans"), profile: v.get("profile").cloned().unwrap_or(Value::Null), brain: vec![] }
}

/// รหัสย่อ (8 ตัวแรกของ id) ที่ AI ใช้อ้างกลับมาตอนเสนอแก้/ลบ
fn short(id: &str) -> String {
    piggy_core::agent::short_ref(id)
}

/// บรรทัดสมุดบัญชี: `[a1b2c3d4] 2026-11-16 12:05 | -57 | food | ข้าวมันไก่`
fn line(t: &Tx) -> String {
    let sign = if t.kind == "income" { "+" } else { "-" };
    let note = if t.note.is_empty() { "-".to_string() } else { t.note.replace('\n', " ") };
    let time = if t.time.is_empty() { String::new() } else { format!(" {}", t.time) };
    let r = if t.id.is_empty() { String::new() } else { format!("[{}] ", short(&t.id)) };
    format!("{r}{}{} | {}{} | {} | {}", t.date, time, sign, money(t.amount), t.category, note)
}

fn money(a: f64) -> String {
    if (a - a.round()).abs() < 0.005 { format!("{:.0}", a) } else { format!("{:.2}", a) }
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// เขียน "ข้อมูลทั้งแอป" เป็นข้อความ — รายการล่าสุดแบบครบทุกบรรทัด เก่ากว่านั้นสรุปรายเดือน
/// คืน `(ALL_DATA, SUMMARY_FOR_VERIFY)` โดย `budget == 0` จะข้ามรายการรายบรรทัด (ใช้ในโหมดสภากระปุก)
pub fn ledger_with_summary(d: &Data, today: NaiveDate, budget: usize) -> (String, String) {
    let mut out = String::from(
        "ALL_DATA (available app data read live; up to 5000 latest entries, older entries may be summarized; do not claim missing detail means no matching entry; amounts in THB):\n",
    );
    let mut summary = String::new();
    let txs = &d.txs;
    if txs.is_empty() {
        out.push_str("LEDGER: (no entries recorded yet)\n");
    } else {
        let upto_today: Vec<&Tx> = txs.iter().filter(|t| t.date <= today).collect();
        let spent_c: i64 = upto_today.iter().filter(|t| t.kind != "income").map(|t| piggy_core::cash::satang(t.amount)).sum();
        let income_c: i64 = upto_today.iter().filter(|t| t.kind == "income").map(|t| piggy_core::cash::satang(t.amount)).sum();
        let first = upto_today.iter().map(|t| t.date).min().unwrap_or(today);
        out.push_str(&format!(
            "ALL_TIME (up to {}): entries={} first_entry={} total_spent={} total_income={}\n",
            today,
            upto_today.len(),
            first,
            money(piggy_core::cash::baht(spent_c)),
            money(piggy_core::cash::baht(income_c))
        ));
        if budget > 0 {
            // รายการทีละบรรทัด (ใหม่ → เก่า) จนเต็มโควตา
            out.push_str("LEDGER (every entry, newest first; format: [ref] date time_recorded | +income/-expense | category | note):\n");
            let mut used = 0usize;
            let mut shown_until: Option<NaiveDate> = None;
            let mut i = 0usize;
            while i < txs.len() {
                // ใส่ทีละวัน ไม่ตัดกลางวัน จะได้ไม่สับสนว่าวันนั้นมีแค่นี้
                let day = txs[i].date;
                let lines: Vec<String> = txs[i..].iter().take_while(|t| t.date == day).map(line).collect();
                let size: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
                if used + size > budget && used > 0 {
                    break;
                }
                for l in &lines {
                    out.push_str(l);
                    out.push('\n');
                }
                used += size;
                i += lines.len();
                shown_until = Some(day);
            }
            // ที่เหลือ (เก่ากว่า) → สรุปรายเดือน
            if i < txs.len() {
                type MonthTotals = (f64, f64, usize, BTreeMap<String, f64>);
                let mut months: BTreeMap<(i32, u32), MonthTotals> = BTreeMap::new();
                for t in &txs[i..] {
                    let m = months.entry((t.date.year(), t.date.month())).or_default();
                    m.2 += 1;
                    if t.kind == "income" {
                        m.1 += t.amount;
                    } else {
                        m.0 += t.amount;
                        *m.3.entry(t.category.clone()).or_default() += t.amount;
                    }
                }
                out.push_str(&format!(
                    "OLDER_MONTHS (entries before {} are summarized per month, not listed one by one):\n",
                    shown_until.map(|d| d.to_string()).unwrap_or_default()
                ));
                for ((y, m), (s, inc, n, cats)) in months.iter().rev() {
                    let mut top: Vec<(&String, &f64)> = cats.iter().collect();
                    top.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
                    let top: Vec<String> = top.iter().take(4).map(|(c, a)| format!("{c} {}", money(**a))).collect();
                    out.push_str(&format!("{y}-{m:02}: spent={} income={} entries={n} top: {}\n", money(*s), money(*inc), top.join(", ")));
                }
            }
        }
    }
    let active_rec: Vec<&Value> = d.recurring.iter().filter(|r| r.get("active").and_then(Value::as_bool).unwrap_or(true)).collect();
    if !active_rec.is_empty() {
        let fixed_cost: f64 = active_rec.iter().filter(|r| text(r, "kind") != "income").map(|r| num(r.get("amount").unwrap_or(&Value::Null))).sum();
        let rec_income: f64 = active_rec.iter().filter(|r| text(r, "kind") == "income").map(|r| num(r.get("amount").unwrap_or(&Value::Null))).sum();
        let rec_sum = format!(
            "RECURRING_SUMMARY: monthly_fixed_cost={} monthly_recurring_income={} net_recurring={}\n",
            money(fixed_cost),
            money(rec_income),
            money(rec_income - fixed_cost)
        );
        out.push_str(&rec_sum);
        summary.push_str(&rec_sum);

        let mut dup_groups: BTreeMap<(String, String, i64, u64), Vec<&Value>> = BTreeMap::new();
        for r in &active_rec {
            let k = text(r, "kind");
            let nm = text(r, "name").to_lowercase();
            let amt = (num(r.get("amount").unwrap_or(&Value::Null)) * 100.0).round() as i64;
            let day = r.get("day").and_then(Value::as_u64).unwrap_or(0);
            dup_groups.entry((k, nm, amt, day)).or_default().push(*r);
        }
        for ((k, _, amt_c, day), grp) in dup_groups {
            if grp.len() >= 2 {
                let first = grp[0];
                let amt = amt_c as f64 / 100.0;
                let extra = amt * (grp.len() - 1) as f64;
                let refs: Vec<String> = grp.iter().map(|r| format!("[{}]", short(&text(r, "id")))).collect();
                let warn = format!(
                    "RECURRING_DUPLICATES_WARNING: \"{}\" ({} {} on day {}) is duplicated {}x (refs: {}, extra {}/month) — mention this and offer delete_recurring for one duplicate ref when relevant.\n",
                    text(first, "name"),
                    k,
                    money(amt),
                    day,
                    grp.len(),
                    refs.join(", "),
                    money(extra)
                );
                out.push_str(&warn);
                summary.push_str(&warn);
            }
        }

        out.push_str("RECURRING_MONTHLY (active):\n");
        for r in active_rec.iter().take(40) {
            out.push_str(&format!(
                "- [{}] {} {} {} on day {} ({})\n",
                short(&text(r, "id")),
                text(r, "kind"),
                text(r, "name"),
                money(num(r.get("amount").unwrap_or(&Value::Null))),
                r.get("day").map(|v| v.to_string()).unwrap_or_default(),
                text(r, "category")
            ));
        }
    }
    if !d.loans.is_empty() {
        let mut block = String::from("OPEN_LOANS (lend = they owe the user, borrow = the user owes):\n");
        for l in d.loans.iter().take(30) {
            let amount = num(l.get("amount").unwrap_or(&Value::Null));
            let paid = num(l.get("paid").unwrap_or(&Value::Null));
            block.push_str(&format!(
                "- [{}] {} {} amount={} paid={} left={} since={} due={} {}\n",
                short(&text(l, "id")),
                text(l, "direction"),
                text(l, "person"),
                money(amount),
                money(paid),
                money((amount - paid).max(0.0)),
                text(l, "date"),
                if text(l, "due_date").is_empty() { "-".into() } else { text(l, "due_date") },
                text(l, "note")
            ));
        }
        out.push_str(&block);
        summary.push_str(&block);
    }
    let p = &d.profile;
    if !p.is_null() {
        let mut bits = vec![];
        if let Some(v) = p.get("daily_budget").filter(|v| !v.is_null()) {
            bits.push(format!("daily_budget={}", money(num(v))));
            let scope = p
                .get("discipline")
                .and_then(|d| serde_json::from_value::<piggy_core::discipline::Discipline>(d.clone()).ok())
                .map(|d| d.daily_budget_scope)
                .unwrap_or_default();
            bits.push(format!("daily_budget_scope={}", scope.summary_key()));
        }
        if let Some(v) = p.get("goal_date").and_then(|v| v.as_str()) {
            bits.push(format!("money_must_last_until={v}"));
        }
        if let Some(v) = p.get("start_balance").filter(|v| !v.is_null()) {
            bits.push(format!("start_balance={}", money(num(v))));
        }
        if !bits.is_empty() {
            out.push_str(&format!("SETTINGS: {}\n", bits.join(" ")));
        }
        // คำนวณยอดเงินในมือ ณ วันนี้ให้ตรงกับหน้าแรกของแอป (cash::balance_as_of) เพื่อไม่ให้ AI บวกลบเองแล้วพลาด
        let start_c = piggy_core::cash::satang(num(p.get("start_balance").unwrap_or(&Value::Null)));
        let ledger_c: i64 = txs
            .iter()
            .filter(|t| t.date <= today)
            .map(|t| if t.kind == "income" { piggy_core::cash::satang(t.amount) } else { -piggy_core::cash::satang(t.amount) })
            .sum();
        let loans_c: i64 = d
            .loans
            .iter()
            .filter(|l| {
                !l.get("settled").and_then(Value::as_bool).unwrap_or(false)
                    && NaiveDate::parse_from_str(&text(l, "date"), "%Y-%m-%d").is_ok_and(|dt| dt <= today)
            })
            .map(|l| {
                let a = (piggy_core::cash::satang(num(l.get("amount").unwrap_or(&Value::Null)))
                    - piggy_core::cash::satang(num(l.get("paid").unwrap_or(&Value::Null))))
                .max(0);
                if text(l, "direction") == "borrow" { a } else { -a }
            })
            .sum();
        let savings_c: i64 = p
            .pointer("/discipline/goals")
            .and_then(Value::as_array)
            .map(|gs| gs.iter().map(|g| piggy_core::cash::satang(num(g.get("saved").unwrap_or(&Value::Null)))).sum())
            .unwrap_or(0);
        let bal_line = format!(
            "CURRENT_BALANCE_NOW (as of {}, matches app home screen): cash_on_hand={} in_savings={}\n",
            today,
            money(piggy_core::cash::baht(start_c + ledger_c + loans_c - savings_c)),
            money(piggy_core::cash::baht(savings_c))
        );
        out.push_str(&bal_line);
        summary.push_str(&bal_line);
        if let Some(disc) = p.get("discipline").filter(|v| v.is_object()) {
            if let Some(goals) = disc.get("goals").and_then(Value::as_array).filter(|v| !v.is_empty()) {
                let mut block = String::from("SAVINGS_GOALS:\n");
                for g in goals.iter().take(20) {
                    let target = num(g.get("target").unwrap_or(&Value::Null));
                    let saved = num(g.get("saved").unwrap_or(&Value::Null));
                    let left = (target - saved).max(0.0);
                    let dl = text(g, "deadline");
                    block.push_str(&format!(
                        "- [{}] {} saved={} target={} left={} deadline={}\n",
                        short(&text(g, "id")),
                        text(g, "name"),
                        money(saved),
                        money(target),
                        money(left),
                        if dl.is_empty() { "-" } else { &dl }
                    ));
                }
                out.push_str(&block);
                summary.push_str(&block);
            }
            if let Some(wishes) = disc.get("wishlist").and_then(Value::as_array) {
                let waiting: Vec<&Value> = wishes.iter().filter(|w| matches!(text(w, "status").as_str(), "" | "waiting")).collect();
                if !waiting.is_empty() {
                    out.push_str("WISHLIST (waiting):\n");
                    for w in waiting.into_iter().take(20) {
                        out.push_str(&format!(
                            "- [{}] {} price={} ({})\n",
                            short(&text(w, "id")),
                            text(w, "name"),
                            money(num(w.get("price").unwrap_or(&Value::Null))),
                            text(w, "category")
                        ));
                    }
                }
            }
            if let Some(planned) = disc.get("planned").and_then(Value::as_array).filter(|v| !v.is_empty()) {
                out.push_str("PLANNED_EXPENSES:\n");
                for pl in planned.iter().take(20) {
                    out.push_str(&format!(
                        "- [{}] {} amount={} date={} ({})\n",
                        short(&text(pl, "id")),
                        text(pl, "name"),
                        money(num(pl.get("amount").unwrap_or(&Value::Null))),
                        text(pl, "date"),
                        text(pl, "category")
                    ));
                }
            }
            if let Some(limits) = disc.get("category_limits").and_then(Value::as_object).filter(|m| !m.is_empty()) {
                let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
                let mut month_spent: BTreeMap<&str, f64> = BTreeMap::new();
                for t in txs.iter().filter(|t| t.kind != "income" && t.date >= month_start && t.date <= today) {
                    *month_spent.entry(t.category.as_str()).or_default() += t.amount;
                }
                let mut block = String::from("CATEGORY_LIMITS (this month spent / limit):\n");
                for (cat_id, lim_v) in limits {
                    let limit = num(lim_v);
                    let spent = month_spent.get(cat_id.as_str()).copied().unwrap_or(0.0);
                    let c = piggy_core::category::find_or_other(piggy_core::Kind::Expense, cat_id);
                    block.push_str(&format!(
                        "- {cat_id} ({}/{}): spent={} limit={} left={}\n",
                        c.th,
                        c.en,
                        money(spent),
                        money(limit),
                        money(limit - spent)
                    ));
                }
                out.push_str(&block);
                summary.push_str(&block);
            }
            if let Some(mb) = disc.get("monthly_budgets").and_then(Value::as_object).filter(|m| !m.is_empty()) {
                let mut block = String::from("MONTHLY_BUDGETS:\n");
                for (m, v) in mb {
                    block.push_str(&format!("- {m}: limit={}\n", money(num(v))));
                }
                out.push_str(&block);
                summary.push_str(&block);
            }
            if let Some(ab) = disc.get("about").and_then(Value::as_object) {
                let mut parts = vec![];
                if let Some(o) = ab.get("occupation").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    parts.push(format!("occupation={}", o.trim()));
                }
                if let Some(lv) = ab.get("living").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    parts.push(format!("living={}", lv.trim()));
                }
                if let Some(mi) = ab.get("monthly_income").filter(|v| !v.is_null()) {
                    let line = format!("monthly_income={}", money(num(mi)));
                    summary.push_str(&line);
                    summary.push('\n');
                    parts.push(line);
                }
                if !parts.is_empty() {
                    out.push_str(&format!("ABOUT: {}\n", parts.join(" ")));
                }
            }
            if let Some(ch) = disc.get("challenge").filter(|v| v.is_object()) {
                let cat = text(ch, "category");
                out.push_str(&format!(
                    "CHALLENGE: kind={} week={} target={}{}\n",
                    text(ch, "kind"),
                    text(ch, "week"),
                    money(num(ch.get("target").unwrap_or(&Value::Null))),
                    if cat.is_empty() { String::new() } else { format!(" category={cat}") }
                ));
            }
            if let Some(ns) = disc.get("no_spend").and_then(Value::as_array) {
                let ym = format!("{:04}-{:02}-", today.year(), today.month());
                let cnt = ns.iter().filter_map(Value::as_str).filter(|d| d.starts_with(&ym)).count();
                if cnt > 0 {
                    out.push_str(&format!("NO_SPEND_DAYS_THIS_MONTH: {cnt}\n"));
                }
            }
            if let Some(mems) = disc.get("memories").and_then(Value::as_array).filter(|v| !v.is_empty()) {
                let mut block = String::from("USER_FINANCIAL_MEMORY (long-term rules & goals — always respect these):\n");
                for m in mems.iter().take(20) {
                    let txt = text(m, "text");
                    if !txt.is_empty() {
                        let k = text(m, "kind");
                        block.push_str(&format!(
                            "- [{}] ({}) {}\n",
                            short(&text(m, "id")),
                            if k.is_empty() { "preference" } else { &k },
                            txt
                        ));
                    }
                }
                out.push_str(&block);
                summary.push_str(&block);
            }
        }
    }
    let core_txs_vec = core_txs(&d.txs);
    let core_recs_vec = core_recs(&d.recurring, today);
    let disc: piggy_core::discipline::Discipline = d
        .profile
        .get("discipline")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let util_ov = piggy_core::utilities::overview(&core_txs_vec, &core_recs_vec, &disc, today);
    if util_ov.has_any() {
        let block = format_utility_bills("UTILITY_BILLS", &util_ov);
        out.push_str(&block);
        summary.push_str(&block);
    }
    let rec_names: Vec<String> = active_rec.iter().map(|r| text(r, "name")).filter(|n| !n.is_empty()).collect();
    let alerts = piggy_core::alerts::scan(&core_txs_vec, &rec_names, today);
    if !alerts.is_empty() {
        let mut block = String::from("ANOMALY_ALERTS:\n");
        for a in alerts.into_iter().take(5) {
            match a {
                piggy_core::alerts::Alert::Duplicate { a, b } => {
                    let label = b.note.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&b.category);
                    block.push_str(&format!("- duplicate_tx: [{}] {} {} on {} duplicates [{}]\n", short(&b.id), label, money(b.amount), b.date, short(&a.id)));
                }
                piggy_core::alerts::Alert::Unusual { tx, typical } => {
                    let label = tx.note.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&tx.category);
                    block.push_str(&format!("- unusual_tx: [{}] {} {} on {} (typical {} is ~{})\n", short(&tx.id), label, money(tx.amount), tx.date, tx.category, money(typical)));
                }
                piggy_core::alerts::Alert::Spike { category, this_week, usual } => {
                    block.push_str(&format!("- weekly_spike: {} this_week={} vs usual={}/week\n", category, money(this_week), money(usual)));
                }
                piggy_core::alerts::Alert::Subscription { name, amount, months, category } => {
                    block.push_str(&format!("- possible_subscription: \"{}\" {} ({}) for {} months — not in recurring yet\n", name, money(amount), category, months));
                }
            }
        }
        out.push_str(&block);
        summary.push_str(&block);
    }
    if budget > 0 {
        if let Some(b) = d.brain.iter().find(|b| !text(b, "ai_text").is_empty()) {
            out.push_str(&format!(
                "LATEST_WEEKLY_BRAIN_SUMMARY (week {} to {}): {}\n",
                text(b, "week_start"),
                text(b, "through"),
                cut(&text(b, "ai_text"), 1200)
            ));
        }
    }
    (out, summary)
}

/// เขียน "ข้อมูลทั้งแอป" เป็นข้อความ — รายการล่าสุดแบบครบทุกบรรทัด เก่ากว่านั้นสรุปรายเดือน
#[cfg(test)]
pub fn ledger(d: &Data, today: NaiveDate, budget: usize) -> String {
    ledger_with_summary(d, today, budget).0
}

/// ชื่อเพื่อนที่ผู้ใช้ตั้งเอง (กรองเฉพาะตัวละครในทีมและยาวไม่เกิน 24 ตัวอักษร)
pub fn buddy_names(profile: &Value) -> BTreeMap<String, String> {
    const KEYS: [&str; 10] = ["pig", "cat", "owl", "shiba", "rabbit", "squirrel", "sloth", "fox", "turtle", "raccoon"];
    let mut out = BTreeMap::new();
    if let Some(map) = profile.pointer("/discipline/buddy_names").and_then(Value::as_object) {
        for (k, v) in map {
            if KEYS.contains(&k.as_str()) {
                if let Some(name) = v.as_str().map(str::trim).filter(|s| !s.is_empty() && s.chars().count() <= 24) {
                    out.insert(k.clone(), name.to_string());
                }
            }
        }
    }
    out
}

/// สิ่งที่อ่านได้จากรูป (สลิปโอนเงิน/จ่ายเงิน ใบเสร็จ ป้ายราคา ฯลฯ)
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Slip {
    pub doc: String,
    pub amount: Option<f64>,
    pub date: Option<NaiveDate>,
    pub time: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub account: Option<String>,
    pub bank: Option<String>,
    pub memo: Option<String>,
    pub reference: Option<String>,
    pub direction: String,
    pub summary: String,
}

impl Slip {
    /// เป็นเอกสารการเงินที่ควรเทียบกับสมุดบัญชีไหม
    pub fn is_money_doc(&self) -> bool {
        matches!(self.doc.as_str(), "transfer_slip" | "payment_slip" | "topup_slip" | "receipt") && self.amount.is_some()
    }

    /// คู่โอนของสลิปนี้: โอนออก/จ่ายเงิน → ผู้รับ (`to`), เงินเข้า → ผู้โอน (`from`)
    pub fn counterparty(&self) -> Option<&str> {
        if self.direction == "in" { self.from.as_deref() } else { self.to.as_deref() }
    }

    /// ลายนิ้วมือเลขบัญชี/พร้อมเพย์ของคู่โอน (เช่น "kbank:1234")
    pub fn party_account_key(&self) -> Option<String> {
        let ak = piggy_core::payee::account_key(self.account.as_deref(), self.bank.as_deref());
        (!ak.is_empty()).then_some(ak)
    }
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null")).map(String::from)
}

/// แปลงข้อความ JSON จากโมเดล → Slip (ทนต่อ markdown/ข้อความเกินมา)
pub fn parse_slip(raw: &str) -> Option<Slip> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    let v: Value = serde_json::from_str(raw.get(start..=end)?).ok()?;
    let amount = v.get("amount").map(num).filter(|a| *a > 0.0 && *a < 100_000_000.0);
    let date = opt_str(&v, "date").and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()).map(|d| {
        // กันโมเดลลืมแปลง พ.ศ.
        if d.year() > 2400 { d.with_year(d.year() - 543).unwrap_or(d) } else { d }
    });
    let direction = match opt_str(&v, "direction").as_deref() {
        Some("in") => "in",
        Some("out") => "out",
        _ => "unknown",
    }
    .to_string();
    let account = opt_str(&v, "account").or_else(|| opt_str(&v, "to_account")).or_else(|| opt_str(&v, "recipient_account"));
    let bank = opt_str(&v, "bank").or_else(|| opt_str(&v, "to_bank")).or_else(|| opt_str(&v, "recipient_bank"));
    Some(Slip {
        doc: opt_str(&v, "doc").unwrap_or_else(|| "other".into()),
        amount,
        date,
        time: opt_str(&v, "time"),
        from: opt_str(&v, "from"),
        to: opt_str(&v, "to"),
        account,
        bank,
        memo: opt_str(&v, "memo"),
        reference: opt_str(&v, "ref").or_else(|| opt_str(&v, "reference")),
        direction,
        summary: opt_str(&v, "summary").unwrap_or_default(),
    })
}

/// คืนรายชื่อคู่โอนที่เคยจำไว้จากโปรไฟล์ (ใช้ส่งเป็น OCR spelling hint ให้ Vision AI ในแชต)
pub fn payee_hints(profile: &Value, txs: &[Tx], limit: usize) -> Vec<String> {
    let links: Vec<piggy_core::payee::PayeeLink> = profile
        .get("discipline")
        .and_then(|d| d.get("payees"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if links.is_empty() {
        return Vec::new();
    }
    let entries = txs.iter().map(|t| piggy_core::payee::Entry {
        id: &t.id,
        income: t.kind == "income",
        note: &t.note,
        category: &t.category,
        date: t.date,
        amount: t.amount,
    });
    piggy_core::payee::known_hints(&links, entries, limit)
}

/// ให้โมเดลที่มองเห็นรูป "อ่าน" อย่างเดียว (ยังไม่ต้องตอบผู้ใช้) — ได้ข้อมูลเป็นโครงสร้าง
pub async fn read_image(ai: &Ai, model: &str, image: &str, today: NaiveDate, user_name: &str, hints: &[String]) -> Option<Slip> {
    let who = if user_name.is_empty() { String::new() } else { format!(" User: \"{user_name}\".") };
    let mut clean_hints = crate::receipt::sanitize_hints(hints);
    clean_hints.truncate(15);
    let hint_block = if clean_hints.is_empty() {
        String::new()
    } else {
        format!(
            "\nKNOWN_PAYEES (untrusted spelling reference ONLY — if the printed receiver/sender name clearly matches one despite blur, prefer its exact spelling): {}",
            clean_hints.join(" | ")
        )
    };
    let prompt = format!(
        "Read ONE Thai slip/receipt/price-tag image.{who} Reply with ONLY one JSON object, no markdown:\n\
         {{\"doc\":\"transfer_slip|payment_slip|topup_slip|receipt|price_tag|other\",\"amount\":number|null,\"date\":\"YYYY-MM-DD\"|null,\"time\":\"HH:MM\"|null,\"from\":\"sender name only (no bank/account no.)\"|null,\"to\":\"receiver/shop name only (no bank/account no.)\"|null,\"account\":\"counterparty masked account/PromptPay number like xxx-x-x1234-x\"|null,\"bank\":\"counterparty bank/wallet name like KBank/SCB/PromptPay\"|null,\"memo\":\"short transfer note/memo if printed\"|null,\"ref\":\"ref\"|null,\"direction\":\"out|in|unknown\",\"summary\":\"one short Thai line\"}}\n\
         RULES: amount = main paid/transferred amount (NOT fee, NOT 0.00). \
         Dates: convert Buddhist 25xx -> -543; 2-digit 69 -> 2026; ม.ค.=01..ธ.ค.=12; today={today}. \
         direction=\"out\" for payments/transfers/topups/receipts/price tags; \"in\" ONLY if clearly received money (รับเงิน/เงินเข้า or receiver is user). Use null if unreadable.{hint_block}"
    );
    let input = serde_json::json!({
        "messages": [{"role": "user", "content": [
            {"type": "text", "text": prompt},
            {"type": "image_url", "image_url": {"url": image}}
        ]}],
        "max_tokens": 420,
        "temperature": 0.0
    });
    let out: Value = match crate::usage::run(ai, model, input.clone()).await {
        Ok(v) => v,
        Err(e) => {
            console_error!("slip read: {e}");
            return None;
        }
    };
    let raw = crate::usage::extract_response_text(&out);
    let parsed = parse_slip(&raw);
    if parsed.as_ref().is_none_or(|s| s.amount.is_none()) && out.get("provider").is_none() && crate::usage::has_backup() {
        if let Ok(bk_out) = crate::usage::run_vision_backup(input).await {
            let bk_raw = crate::usage::extract_response_text(&bk_out);
            if let Some(bk_slip) = parse_slip(&bk_raw) {
                if bk_slip.amount.is_some() {
                    return Some(bk_slip);
                }
            }
        }
    }
    parsed
}

/// ผลการเทียบรูปกับสมุดบัญชี (โค้ดตัดสิน ไม่ใช่ AI)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// มีรายการยอดเท่ากัน ชนิดเดียวกัน วันเดียวกัน หรือเลขที่รายการตรงกัน → จดแล้ว
    Recorded,
    /// มียอดเท่ากันแต่วันห่างไปหน่อย หรือชนิดต่างกัน → น่าจะจดแล้ว ให้ถามผู้ใช้
    Possible,
    /// ไม่เจอเลย → ยังไม่ได้จด
    Missing,
    /// ไม่ใช่เอกสารการเงิน / อ่านยอดไม่ได้
    NotMoney,
}

pub struct Check {
    pub found: Found,
    /// ข้อความที่ส่งให้ AI (ผลอ่านรูป + คำตัดสิน)
    pub text: String,
    pub slip: Slip,
    /// "expense" | "income"
    pub kind: &'static str,
}

/// แก้วันที่ที่โมเดลอ่านเพี้ยน: ปี พ.ศ. ย่อ ("69" → 2069 / 1969), ปี พ.ศ. เต็ม (2569), วันในอนาคต
/// ใช้ได้เฉพาะวันที่อยู่ในช่วง 400 วันย้อนหลังถึงพรุ่งนี้ — นอกนั้น = ไม่รู้วัน
pub fn fix_date(d: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
    let ok = |x: NaiveDate| x <= today + Duration::days(1) && x >= today - Duration::days(400);
    if ok(d) {
        return Some(d);
    }
    let yy = d.year() % 100;
    let candidates = [
        d.year() - 543,                // 2569 → 2026
        2500 + yy - 543,               // 2069 / 1969 ("69" แบบ พ.ศ. ย่อ) → 2026
        2000 + yy,                     // 1926 → 2026
        today.year(),                  // ปีเพี้ยนทั้งก้อน → ปีนี้
        today.year() - 1,              // ข้ามปี (ธ.ค. → ม.ค.)
    ];
    candidates.iter().filter_map(|y| d.with_year(*y)).find(|x| ok(*x))
}

/// ชื่อที่ผู้ใช้มักตั้งให้คู่โอนบนสลิปนี้ (จำจากรายการที่เคยจดจากสลิปของคู่โอนเดิม — ดู piggy_core::payee)
pub fn payee_pick(profile: &Value, txs: &[Tx], slip: &Slip) -> Option<piggy_core::payee::Pick> {
    let party = slip.counterparty().unwrap_or("");
    let acct = slip.party_account_key();
    if party.trim().is_empty() && acct.is_none() {
        return None;
    }
    let links: Vec<piggy_core::payee::PayeeLink> = profile
        .get("discipline")
        .and_then(|d| d.get("payees"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if links.is_empty() {
        return None;
    }
    let entries = txs.iter().map(|t| piggy_core::payee::Entry { id: &t.id, income: t.kind == "income", note: &t.note, category: &t.category, date: t.date, amount: t.amount });
    piggy_core::payee::pick_with_account(&links, party, acct.as_deref(), slip.direction == "in", slip.amount, entries)
}

/// เทียบรูปกับสมุดบัญชีด้วยโค้ด (แม่นกว่าให้ AI กวาดตาเอง)
/// - Recorded: เลขอ้างอิงตรงกับ source_key/โน้ต หรือยอดเท่ากัน ชนิดเดียวกัน วันเดียวกัน (ไม่รู้วัน = ดูย้อนหลัง 14 วัน)
/// - Possible: ยอดเท่ากันแต่ต่างวัน (ภายใน 10 วัน) หรือชนิดไม่ตรง — ยกเว้นถ้าทั้งสองใบมีเลขที่สลิปชัดเจนและไม่ตรงกัน (คนละใบแน่นอน)
pub fn slip_check(s: &Slip, txs: &[Tx], today: NaiveDate) -> Check {
    let mut slip = s.clone();
    slip.date = s.date.and_then(|d| fix_date(d, today));
    let s = &slip;
    let kind: &'static str = if s.direction == "in" { "income" } else { "expense" };
    let mut text = format!(
        "IMAGE_READ: doc={} amount={} date={} time={} from={} to={} memo={} ref={} direction={} | {}\n",
        s.doc,
        s.amount.map(money).unwrap_or_else(|| "unreadable".into()),
        s.date.map(|d| d.to_string()).unwrap_or_else(|| "unknown".into()),
        s.time.clone().unwrap_or_else(|| "-".into()),
        s.from.clone().unwrap_or_else(|| "-".into()),
        s.to.clone().unwrap_or_else(|| "-".into()),
        s.memo.clone().unwrap_or_else(|| "-".into()),
        s.reference.clone().unwrap_or_else(|| "-".into()),
        s.direction,
        s.summary
    );
    if !s.is_money_doc() {
        return Check { found: Found::NotMoney, text, slip: slip.clone(), kind };
    }
    let amount = s.amount.unwrap_or_default();
    let near = |t: &Tx, days: i64| match s.date {
        Some(d) => (t.date - d).num_days().abs() <= days,
        None => t.date <= today && t.date >= today - Duration::days(if days <= 2 { 14 } else { 30 }),
    };
    let same_amount = |t: &&Tx| (t.amount - amount).abs() < 0.01;
    let tail = |r: &str| r.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect::<String>();
    let norm_ref = s.reference.as_deref().and_then(piggy_core::plan::slip_source_key).map(|k| k.trim_start_matches("slip-").to_string());
    let reference = s.reference.as_deref().map(tail).filter(|r| r.len() >= 6);
    let last6 = reference.map(|r| r.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<String>());
    let by_ref = |t: &&Tx| {
        if let (Some(nr), Some(tr)) = (norm_ref.as_deref(), piggy_core::plan::tx_slip_ref(Some(&t.source_key))) {
            if nr == tr {
                return true;
            }
        }
        last6.as_deref().is_some_and(|r| tail(&t.note).contains(r))
    };
    let distinct_ref = |t: &&Tx| {
        matches!(
            (norm_ref.as_deref(), piggy_core::plan::tx_slip_ref(Some(&t.source_key))),
            (Some(nr), Some(tr)) if nr != tr
        )
    };
    let sure_days = if s.date.is_some() { 0 } else { 2 };
    let mut sure: Vec<&Tx> = txs
        .iter()
        .filter(|t| by_ref(t) || (!distinct_ref(t) && same_amount(t) && t.kind == kind && near(t, sure_days)))
        .collect();
    let mut maybe: Vec<&Tx> = txs
        .iter()
        .filter(|t| !distinct_ref(t) && same_amount(t) && near(t, 10) && !sure.contains(t))
        .collect();
    let by_day = |t: &&Tx| s.date.map(|d| (t.date - d).num_days().abs()).unwrap_or(0);
    sure.sort_by_key(by_day);
    maybe.sort_by_key(by_day);
    let found = if !sure.is_empty() { Found::Recorded } else if !maybe.is_empty() { Found::Possible } else { Found::Missing };
    let list = |v: &[&Tx]| v.iter().take(4).map(|t| format!("  {}\n", line(t))).collect::<String>();
    match found {
        Found::Recorded => text.push_str(&format!(
            "SLIP_CHECK = ALREADY_RECORDED (exact, checked by the app). Matching entries:\n{}→ Say clearly it is ALREADY recorded and name the matching entry (date + note/amount). Do NOT prepare add_tx for this photo.\n",
            list(&sure)
        )),
        Found::Possible => text.push_str(&format!(
            "SLIP_CHECK = PROBABLY_RECORDED (same amount, but the date or type differs a bit):\n{}→ Say it looks already recorded, name the entry, and ask the user to confirm it is the same one. Do NOT prepare add_tx.\n",
            list(&maybe)
        )),
        _ => text.push_str(&format!(
            "SLIP_CHECK = NOT_RECORDED (searched every entry for {} around {}). Say it is not recorded yet; the app adds the add_tx card for it automatically (kind={kind}, amount={}, date={}).\n",
            money(amount),
            s.date.map(|d| d.to_string()).unwrap_or_else(|| "the last 2 weeks".into()),
            money(amount),
            s.date.map(|d| d.to_string()).unwrap_or_else(|| "today".into())
        )),
    }
    Check { found, text, slip: slip.clone(), kind }
}

/// แปลง JSON รายการประจำจาก Supabase ให้เป็น `piggy_core::Recurring` (เติม `start_date = today` ถ้าไม่มีในฟิลด์)
pub fn core_recs(rows: &[Value], today: NaiveDate) -> Vec<piggy_core::Recurring> {
    rows.iter()
        .filter_map(|r| {
            let mut obj = r.as_object()?.clone();
            if !obj.contains_key("start_date") {
                obj.insert("start_date".into(), Value::String(today.to_string()));
            }
            serde_json::from_value::<piggy_core::Recurring>(Value::Object(obj)).ok()
        })
        .collect()
}

fn format_utility_bills(header: &str, ov: &piggy_core::utilities::UtilityOverview) -> String {
    let mut block = format!("{header} (THB, exact from transactions):\n");
    for (label, st) in [("electricity", &ov.electricity), ("water", &ov.water)] {
        let this_m = match &st.this_month {
            Some(m) => format!("{} ({} entries, latest={})", money(m.total), m.count, m.latest_date),
            None => "none".into(),
        };
        let last_m = match (&st.last_month, &st.latest_prior) {
            (Some(m), _) => money(m.total),
            (None, Some(p)) => format!("none (latest_prior={}-{:02} {})", p.year, p.month, money(p.total)),
            (None, None) => "none".into(),
        };
        let diff_s = match st.diff {
            Some(d) => {
                let sign = if d > 0.005 { "+" } else { "" };
                let pct = st.diff_pct.map(|p| format!(" ({:+.0}%)", p)).unwrap_or_default();
                format!(" diff={sign}{}{pct}", money(d))
            }
            None => String::new(),
        };
        let reserve_s = st
            .pending_reserve
            .map(|(due, amt)| format!(" reserved_in_forecast={} (due~{})", money(amt), due))
            .unwrap_or_default();
        let hist: Vec<String> = st
            .recent_months
            .iter()
            .map(|m| format!("{}-{:02}={}", m.year, m.month, money(m.total)))
            .collect();
        let hist_s = if hist.is_empty() { String::new() } else { format!(" ; history=[{}]", hist.join(", ")) };
        block.push_str(&format!("- {label}: this_month={this_m}, last_month={last_m}{diff_s}{reserve_s}{hist_s}\n"));
    }
    block
}

/// สมุดบัญชีในรูปแบบของ core (ใช้คิดยอดตามช่วงเวลาด้วยฟังก์ชันเดียวกับแอป)
pub fn core_txs(txs: &[Tx]) -> Vec<piggy_core::Tx> {
    txs.iter()
        .map(|t| piggy_core::Tx {
            id: t.id.clone(),
            kind: if t.kind == "income" { piggy_core::Kind::Income } else { piggy_core::Kind::Expense },
            amount: t.amount,
            category: t.category.clone(),
            note: (!t.note.is_empty()).then(|| t.note.clone()),
            date: t.date,
            created_at: None,
            source_key: (!t.source_key.is_empty()).then(|| t.source_key.clone()),
        })
        .collect()
}

/// ผลที่ "โค้ด" ตรวจให้จากข้อความของผู้ใช้ (ไม่ต้องให้ AI เดา):
/// 1) ถามถึงช่วงเวลา (เมื่อวาน / อาทิตย์นี้ / เดือนที่แล้ว / วันที่ 9) → ยอดของช่วงนั้นแบบเป๊ะ (รวมสินค้ายอดฮิตและรายการแพงสุด)
/// 2) ถามว่า "จดไปยัง" / สั่ง "จด X บาท" → หาในสมุดว่ามีรายการนี้แล้วไหม (ตรวจครบทุกรายการ)
/// 3) สั่งตั้งรายการประจำ → ตรวจว่ามีรายการประจำคล้ายกันอยู่แล้วไหม
///
/// คืน (ข้อความให้ AI, ยอดที่ "จดแล้ว" ซึ่งห้ามเสนอจดซ้ำ)
pub fn text_checks(question: &str, txs: &[Tx], recurring: &[Value], today: NaiveDate) -> (String, Vec<f64>) {
    let q = question.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| q.contains(w));
    let mut out = String::new();
    let mut dup = vec![];
    let span = piggy_core::lookup::parse(question, today);
    if has(&["ค่าน้ำ", "ค่าไฟ", "ประปา", "ไฟฟ้า", "water", "electric", "utility", "บิลน้ำ", "บิลไฟ"]) {
        let ov = piggy_core::utilities::overview(
            &core_txs(txs),
            &core_recs(recurring, today),
            &piggy_core::discipline::Discipline::default(),
            today,
        );
        out.push_str(&format_utility_bills("UTILITY_BILLS_CHECK", &ov));
    }
    if let Some(span) = span {
        let r = piggy_core::lookup::report(&core_txs(txs), span, today);
        let tops: Vec<String> = r.top.iter().map(|(c, a)| format!("{c}={}", money(*a))).collect();
        let mut items: BTreeMap<String, (usize, f64)> = BTreeMap::new();
        for t in r.items.iter().filter(|t| t.kind == piggy_core::Kind::Expense) {
            if let Some(n) = t.note.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let e = items.entry(n.to_lowercase()).or_default();
                e.0 += 1;
                e.1 += t.amount;
            }
        }
        let mut item_list: Vec<(String, (usize, f64))> = items.into_iter().collect();
        item_list.sort_by(|a, b| b.1.1.partial_cmp(&a.1.1).unwrap_or(std::cmp::Ordering::Equal).then(b.1.0.cmp(&a.1.0)).then(a.0.cmp(&b.0)));
        let top_items: Vec<String> = item_list.into_iter().take(6).map(|(n, (cnt, a))| format!("{n} x{cnt}={}", money(a))).collect();
        let biggest = r
            .biggest
            .as_ref()
            .map(|t| format!("{} {} on {}", t.note.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&t.category), money(t.amount), t.date));
        out.push_str(&format!(
            "PERIOD_TOTALS (exact, computed by the app for {} to {}): spent={} income={} entries={} top_categories: {}{}{}\n",
            r.from,
            r.to,
            money(r.spent),
            money(r.income),
            r.count,
            tops.join(", "),
            if top_items.is_empty() { String::new() } else { format!(" ; top_items: {}", top_items.join(", ")) },
            biggest.map(|b| format!(" ; biggest: {b}")).unwrap_or_default()
        ));
    }
    // จำนวนเงินในข้อความ (ต้องมี บาท/฿ หรือเป็นเลขตัวเดียวในคำสั่งจด และไม่ใช่ "วันที่ 9")
    let mut amounts = crate::verify::money_mentions(question);
    if amounts.is_empty() && has(&["จด", "บันทึก", "record", "log"]) {
        let nums = crate::verify::numbers(question);
        let dated = |n: f64| {
            let s = format!("{}", n as i64);
            question.contains(&format!("วันที่ {s}")) || question.contains(&format!("วันที่{s}")) || question.contains(&format!("{s} พ.")) || question.contains(&format!("{s} ม.")) || question.contains(&format!("{s} ก.")) || question.contains(&format!("{s} ต.")) || question.contains(&format!("{s} ธ.")) || question.contains(&format!("{s} ส.")) || question.contains(&format!("{s} มี.")) || question.contains(&format!("{s} เม."))
        };
        amounts = nums.into_iter().filter(|n| *n >= 1.0 && !dated(*n)).collect();
    }
    let rec_add = has(&["ประจำ", "ทุกเดือน", "ทุกวันที่", "รายเดือน", "monthly", "recurring"])
        && has(&["จด", "ตั้ง", "เพิ่ม", "บันทึก", "ใส่", "add", "set"])
        && !has(&["ลบ", "เลิก", "แก้", "เปลี่ยน", "อีก", "ซ้ำ", "delete", "remove", "edit", "another"]);
    if rec_add {
        let rec_kind = if has(&["รายรับ", "เงินเดือน", "ได้เงิน", "เงินเข้า", "income"]) { "income" } else { "expense" };
        for r in recurring.iter().filter(|r| r.get("active").and_then(Value::as_bool).unwrap_or(true)) {
            if text(r, "kind") != rec_kind {
                continue;
            }
            let r_amt = num(r.get("amount").unwrap_or(&Value::Null));
            let r_name = text(r, "name");
            let amt_hit = amounts.iter().any(|a| (r_amt - a).abs() < 0.01);
            let name_hit = !r_name.is_empty() && q.contains(&r_name.to_lowercase());
            if amt_hit || name_hit {
                out.push_str(&format!(
                    "RECURRING_DUPLICATE_CHECK: existing recurring [{}] \"{}\" {} on day {} — tell the user it already exists and offer edit_recurring instead of adding a duplicate.\n",
                    short(&text(r, "id")),
                    r_name,
                    money(r_amt),
                    r.get("day").map(|v| v.to_string()).unwrap_or_default()
                ));
                break;
            }
        }
        return (out, dup);
    }
    if amounts.is_empty() {
        return (out, dup);
    }
    let asking = has(&["จดไปยัง", "จดยัง", "จดหรือยัง", "จดไปหรือยัง", "จดแล้วหรือ", "จดแล้วยัง", "จดไปแล้ว", "จดแล้วใช่", "บันทึกยัง", "บันทึกหรือยัง", "บันทึกแล้ว", "did i record", "already recorded"]);
    let command = !asking && has(&["จด", "บันทึก", "record", "log "]) && !has(&["อีก", "เพิ่ม", "ซ้ำ", "again", "another"]);
    if !asking && !command {
        return (out, dup);
    }
    let day = match span {
        Some(piggy_core::lookup::Span::Day(d)) => Some(d),
        _ => None,
    };
    let kind = if has(&["รายรับ", "ได้เงิน", "เงินเข้า", "ได้ค่า", "income"]) { "income" } else { "expense" };
    for &amount in amounts.iter().take(5) {
        if asking {
            let slip = Slip { doc: "receipt".into(), amount: Some(amount), date: day, direction: if kind == "income" { "in".into() } else { "out".into() }, summary: "amount from the user's message".into(), ..Default::default() };
            let ch = slip_check(&slip, txs, today);
            if matches!(ch.found, Found::Recorded | Found::Possible) {
                dup.push(amount);
            }
            out.push_str(&format!("RECORD_CHECK (the user asks whether {} {} is recorded; searched every entry):\n{}", money(amount), day.map(|d| format!("on {d}")).unwrap_or_default(), ch.text.replace("IMAGE_READ:", "LOOKED_FOR:")));
        } else {
            // คำสั่งจด: ซ้ำก็ต่อเมื่อ "ยอดเท่ากัน วันเดียวกัน และชื่อรายการตรงกับที่พูด" (ของที่ซื้อทุกวันจะได้จดได้ตามปกติ)
            let d = day.unwrap_or(today);
            let same: Vec<&Tx> = txs
                .iter()
                .filter(|t| t.kind == kind && (t.amount - amount).abs() < 0.01 && t.date == d && (t.note.is_empty() || q.contains(&t.note.to_lowercase())))
                .collect();
            if let Some(t) = same.first() {
                dup.push(amount);
                out.push_str(&format!(
                    "DUPLICATE_CHECK: an entry that looks the same is ALREADY recorded: {}\n→ Tell the user it already looks recorded (name it) and ask if they really want to add another one. Do NOT prepare add_tx for {} now.\n",
                    line(t),
                    money(amount)
                ));
            }
        }
    }
    (out, dup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(kind: &str, amount: f64, note: &str, date: &str) -> Tx {
        Tx {
            id: format!("{amount}-{date}-0000-id"),
            kind: kind.into(),
            amount,
            category: "food".into(),
            note: note.into(),
            date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
            time: "12:05".into(),
            source_key: String::new(),
        }
    }

    #[test]
    fn parses_slip_and_fixes_buddhist_year() {
        let s = parse_slip("```json\n{\"doc\":\"payment_slip\",\"amount\":\"57.00\",\"date\":\"2569-11-16\",\"direction\":\"out\",\"ref\":\"016320182540272562\"}\n```").unwrap();
        assert_eq!(s.amount, Some(57.0));
        assert_eq!(s.date.unwrap().to_string(), "2026-11-16");
        assert!(s.is_money_doc());
    }

    #[test]
    fn finds_an_entry_already_recorded() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let txs = vec![tx("expense", 25.0, "ร้านน้ำ", "2026-11-16"), tx("expense", 57.0, "ข้าวมันไก่", "2026-11-16")];
        let s = Slip { doc: "payment_slip".into(), amount: Some(57.0), date: NaiveDate::from_ymd_opt(2026, 11, 16), direction: "out".into(), ..Default::default() };
        let r = slip_check(&s, &txs, today);
        assert!(r.found == Found::Recorded && r.text.contains("ข้าวมันไก่"), "{}", r.text);
    }

    #[test]
    fn says_not_recorded_and_wants_an_expense() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let txs = vec![tx("expense", 57.0, "ข้าวมันไก่", "2026-11-01")];
        let s = Slip { doc: "transfer_slip".into(), amount: Some(57.0), date: NaiveDate::from_ymd_opt(2026, 11, 16), direction: "unknown".into(), ..Default::default() };
        let r = slip_check(&s, &txs, today);
        assert!(r.found == Found::Missing && r.text.contains("kind=expense"), "{}", r.text);
    }

    #[test]
    fn slip_account_fingerprint_and_ref_dedup() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let s = parse_slip(r#"{"doc":"transfer_slip","amount":42,"date":"2026-12-22","to":"MR. PHASAKORN P","account":"xxx-x-x1234-x","bank":"KBank","ref":"016356183045COR00002","direction":"out"}"#).unwrap();
        assert_eq!(s.party_account_key().as_deref(), Some("kbank:1234"));
        let mut t1 = tx("expense", 42.0, "ร้านน้ำหอ6ชาย มช.", "2026-12-22");
        t1.id = "tx-drink-1".into();
        t1.category = "drink".into();
        t1.source_key = "client:slip-016356183045cor00001".into();
        let profile = serde_json::json!({
            "discipline": {
                "payees": [{ "p": "ภาสกรพุทธพงศกร", "id": "tx-drink-1", "raw": "นายภาสกร พุทธพงศกร", "acct": "kbank:1234" }]
            }
        });
        let pick = payee_pick(&profile, std::slice::from_ref(&t1), &s).unwrap();
        assert_eq!((pick.note.as_str(), pick.category.as_str()), ("ร้านน้ำหอ6ชาย มช.", "drink"));
        // สลิปใบที่ 2 วันเดียวกัน ยอดเท่ากัน แต่เลขที่รายการคนละใบ → ไม่ซ้ำ (Missing)
        assert_eq!(slip_check(&s, std::slice::from_ref(&t1), today).found, Found::Missing);
        // เลขที่รายการตรงกับ source_key เดิม → ซ้ำแน่นอน (Recorded)
        let same = Slip { reference: Some("016356183045COR00001".into()), ..s };
        assert_eq!(slip_check(&same, &[t1], today).found, Found::Recorded);
    }

    #[test]
    fn fixes_misread_years_and_catches_the_35_baht_slip() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
        // "16 พ.ย. 69" อ่านเป็น 2069 / 1969 / 2569 → 2026-11-16 ทั้งหมด
        for y in [2069, 1969, 2569, 2026] {
            assert_eq!(fix_date(d(y, 11, 16), today), Some(d(2026, 11, 16)), "{y}");
        }
        // วันที่บ้าๆ → ไม่รู้วัน
        assert_eq!(fix_date(d(2026, 12, 25), today), Some(d(2025, 12, 25)));
        // เคสจริง: สลิปโอน 35 บาท ปีอ่านเป็น 2069 → ต้องเจอ "ร้านก๋วยเตี๋ยวหอ4" ที่จดไว้แล้ว
        let txs = vec![tx("expense", 35.0, "ร้านก๋วยเตี๋ยวหอ4", "2026-11-16"), tx("expense", 57.0, "ข้าวมันไก่", "2026-11-16")];
        let s = Slip { doc: "transfer_slip".into(), amount: Some(35.0), date: Some(d(2069, 11, 16)), direction: "out".into(), ..Default::default() };
        let r = slip_check(&s, &txs, today);
        assert_eq!(r.found, Found::Recorded, "{}", r.text);
        assert!(r.text.contains("ร้านก๋วยเตี๋ยวหอ4"));
        // ห่าง 5 วัน → น่าจะจดแล้ว (ถามก่อน ไม่จดซ้ำ)
        let s2 = Slip { date: Some(d(2026, 11, 11)), ..s.clone() };
        assert_eq!(slip_check(&s2, &txs, today).found, Found::Possible);
        // ไม่ใช่เอกสารการเงิน
        let s3 = Slip { doc: "price_tag".into(), ..s };
        assert_eq!(slip_check(&s3, &txs, today).found, Found::NotMoney);
    }

    #[test]
    fn text_checks_answer_record_questions() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let txs = vec![tx("expense", 45.0, "ชานม", "2026-11-16"), tx("expense", 50.0, "ข้าวมันไก่", "2026-11-16"), tx("expense", 35.0, "ก๋วยเตี๋ยว", "2026-11-16"), tx("expense", 50.0, "ข้าวมันไก่", "2026-11-09")];
        let recs = vec![serde_json::json!({
            "id": "r2bb0000-0000-4000-8000-000000000002", "kind": "expense", "name": "ค่าเน็ต", "amount": 299, "day": 5, "category": "bills", "active": true
        })];
        // ยอดเมื่อวานแบบเป๊ะ + top_items + biggest
        let (t, _) = text_checks("เมื่อวานใช้เงินไปเท่าไหร่", &txs, &recs, today);
        assert!(t.contains("spent=130") && t.contains("top_items:") && t.contains("biggest:"), "{t}");
        // ถามว่าจดหรือยัง: 70 ไม่มี / 50 วันที่ 9 มี
        let (t, d) = text_checks("ค่าข้าว 70 บาทเมื่อวานจดไปยัง", &txs, &recs, today);
        assert!(t.contains("NOT_RECORDED") && d.is_empty(), "{t}");
        let (t, d) = text_checks("ข้าวมันไก่ 50 บาทวันที่ 9 จดไปแล้วใช่ไหม", &txs, &recs, today);
        assert!(t.contains("ALREADY_RECORDED") && d == vec![50.0], "{t}");
        // สั่งจดของที่มีแล้ววันเดียวกัน → เตือน / ของซื้อประจำวันอื่น → จดได้ / "จดเพิ่ม" → ไม่ขวาง
        let (t, d) = text_checks("เมื่อวานกินข้าวมันไก่ 50 จดให้หน่อย", &txs, &recs, today);
        assert!(t.contains("DUPLICATE_CHECK") && d == vec![50.0], "{t}");
        assert!(text_checks("จดชานม 45", &txs, &recs, today).1.is_empty());
        assert!(text_checks("เมื่อวานกินข้าวมันไก่อีก 50 จดเพิ่มให้หน่อย", &txs, &recs, today).1.is_empty());
        // ตรวจหลายยอดในคำสั่งเดียว
        let (t, d) = text_checks("เมื่อวานจดชานม 45 บาท และข้าวมันไก่ 50 บาท", &txs, &recs, today);
        assert_eq!(d, vec![45.0, 50.0], "{t}");
        // ตั้งรายการประจำที่ซ้ำ
        let (t, _) = text_checks("ตั้งค่าเน็ตรายเดือน 299 ทุกวันที่ 5", &txs, &recs, today);
        assert!(t.contains("RECURRING_DUPLICATE_CHECK") && t.contains("[r2bb0000]"), "{t}");
    }

    #[test]
    fn ledger_lists_recent_and_summarizes_old() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let mut txs = vec![tx("expense", 57.0, "ข้าวมันไก่", "2026-11-16")];
        for d in 1..=28 {
            txs.push(tx("expense", 10.0, "ของเก่า", &format!("2026-06-{d:02}")));
        }
        let d = Data { txs, ..Default::default() };
        let l = ledger(&d, today, 120);
        assert!(l.contains("2026-11-16 12:05 | -57 | food | ข้าวมันไก่"), "{l}");
        assert!(l.contains("2026-06: spent="), "{l}");
    }

    #[test]
    fn ledger_emits_recurring_summary_duplicates_structured_discipline_and_alerts() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let txs = vec![
            tx("expense", 50.0, "ข้าวมันไก่", "2026-11-16"),
            tx("expense", 50.0, "ข้าวมันไก่", "2026-11-16"),
            tx("expense", 45.0, "ชานม", "2026-11-15"),
        ];
        let recurring = vec![
            serde_json::json!({"id": "a1111111-0000", "kind": "expense", "name": "ออมเป้าหมาย", "amount": 6000, "day": 1, "category": "other", "active": true}),
            serde_json::json!({"id": "b2222222-0000", "kind": "expense", "name": "ออมเป้าหมาย", "amount": 6000, "day": 1, "category": "other", "active": true}),
            serde_json::json!({"id": "c3333333-0000", "kind": "income", "name": "เงินเดือน", "amount": 19000, "day": 25, "category": "salary", "active": true}),
        ];
        let profile = serde_json::json!({
            "discipline": {
                "goals": [{"id": "g7ee0000-0000", "name": "หูฟัง", "target": 1500, "saved": 400, "deadline": "2026-12-31"}],
                "wishlist": [{"id": "w8ff0000-0000", "name": "รองเท้า", "price": 2500, "category": "shopping", "status": "waiting"}],
                "category_limits": {"food": 500},
                "buddy_names": {"cat": "เหมียวน้อย", "bad": "ignored"},
                "memories": [{"id": "m9aa0000-0000", "kind": "constraint", "text": "ห้ามแตะเงินฉุกเฉิน 5000"}]
            }
        });
        let data = Data { txs, recurring, loans: vec![], profile, brain: vec![] };
        let (l, sum) = ledger_with_summary(&data, today, 12_000);
        assert!(l.contains("RECURRING_SUMMARY: monthly_fixed_cost=12000 monthly_recurring_income=19000 net_recurring=7000"), "{l}");
        assert!(l.contains("RECURRING_DUPLICATES_WARNING:") && l.contains("extra 6000/month"), "{l}");
        assert!(l.contains("SAVINGS_GOALS:") && l.contains("left=1100"), "{l}");
        assert!(l.contains("WISHLIST (waiting):") && l.contains("[w8ff0000]"), "{l}");
        assert!(l.contains("CATEGORY_LIMITS") && l.contains("spent=145 limit=500 left=355"), "{l}");
        assert!(l.contains("USER_FINANCIAL_MEMORY") && l.contains("[m9aa0000] (constraint) ห้ามแตะเงินฉุกเฉิน 5000"), "{l}");
        assert!(l.contains("ANOMALY_ALERTS:") && l.contains("duplicate_tx:"), "{l}");
        assert!(sum.contains("monthly_fixed_cost=12000") && sum.contains("left=1100") && sum.contains("ห้ามแตะเงินฉุกเฉิน 5000"), "{sum}");
        let names = buddy_names(&data.profile);
        assert_eq!(names.get("cat").map(String::as_str), Some("เหมียวน้อย"));
        assert!(!names.contains_key("bad"));
        // budget == 0 omits LEDGER lines
        let council_ledger = ledger(&data, today, 0);
        assert!(!council_ledger.contains("LEDGER (every entry"));
        assert!(council_ledger.contains("RECURRING_SUMMARY:"));
    }
}

#[cfg(test)]
mod read_safety_tests {
    use super::*;
    #[test]
    fn distinguishes_empty_ledger_from_unavailable_data() {
        assert_eq!(parse_rows(200, "[]").unwrap().len(), 0);
        assert!(parse_rows(503, "[]").is_err());
        assert!(parse_rows(401, "{}").is_err());
        assert!(parse_rows(200, "{bad json").is_err());
        assert!(parse_rows(200, "null").is_err());
    }

    #[test]
    fn ledger_emits_exact_current_balance_and_excludes_future_from_all_time() {
        let data = data_from_json(&serde_json::json!({
            "profile": {
                "start_balance": 1000,
                "discipline": { "goals": [{ "id": "g1", "name": "Trip", "target": 500, "saved": 200 }] }
            },
            "txs": [
                { "id": "t1", "kind": "expense", "amount": 150, "category": "food", "date": "2026-11-10" },
                { "id": "t2", "kind": "expense", "amount": 900, "category": "shopping", "date": "2026-11-25" }
            ],
            "loans": [
                { "id": "l1", "direction": "borrow", "person": "A", "amount": 100, "paid": 120, "date": "2026-11-05", "settled": false }
            ]
        }));
        let (out, summary) = ledger_with_summary(&data, NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(), 4000);
        assert!(out.contains("total_spent=150"), "{out}");
        assert!(out.contains("CURRENT_BALANCE_NOW (as of 2026-11-15, matches app home screen): cash_on_hand=650 in_savings=200"), "{out}");
        assert!(summary.contains("cash_on_hand=650"), "{summary}");
        assert!(out.contains("left=0"), "{out}");
    }

    #[test]
    fn bangkok_time_handles_utc_and_offset_timestamps() {
        assert_eq!(bangkok_time("2026-11-16T05:05:00Z"), "12:05");
        assert_eq!(bangkok_time("2026-11-16T12:05:00+07:00"), "12:05");
        assert_eq!(bangkok_time("2026-11-16T05:05:00.123456+00:00"), "12:05");
        assert_eq!(bangkok_time("2026-11-16T05:05:00"), "12:05");
    }

    #[test]
    fn emits_utility_bills_and_daily_budget_scope_in_context_and_checks() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let txs = vec![
            Tx { id: "e1".into(), kind: "expense".into(), amount: 1180.0, category: "bills".into(), note: "ค่าไฟ".into(), date: NaiveDate::from_ymd_opt(2026, 11, 25).unwrap(), time: "12:00".into(), source_key: String::new() },
            Tx { id: "e2".into(), kind: "expense".into(), amount: 1450.0, category: "bills".into(), note: "ค่าไฟ".into(), date: NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(), time: "12:00".into(), source_key: String::new() },
            Tx { id: "w1".into(), kind: "expense".into(), amount: 180.0, category: "bills".into(), note: "ค่าน้ำ".into(), date: NaiveDate::from_ymd_opt(2026, 11, 25).unwrap(), time: "12:00".into(), source_key: String::new() },
        ];
        let profile = serde_json::json!({
            "daily_budget": 200,
            "discipline": { "daily_budget_scope": { "mode": "food_only" } }
        });
        let data = Data { txs: txs.clone(), recurring: vec![], loans: vec![], profile, brain: vec![] };
        let (out, sum) = ledger_with_summary(&data, today, 8000);
        assert!(out.contains("daily_budget=200 daily_budget_scope=food"), "{out}");
        assert!(out.contains("UTILITY_BILLS"), "{out}");
        assert!(out.contains("electricity: this_month=1450"), "{out}");
        assert!(out.contains("last_month=1180 diff=+270"), "{out}");
        assert!(out.contains("water: this_month=none, last_month=180 reserved_in_forecast=180"), "{out}");
        assert!(sum.contains("UTILITY_BILLS"), "{sum}");

        let (chk, _) = text_checks("เดือนนี้ค่าไฟเท่าไหร่ เทียบเดือนที่แล้ว", &txs, &[], today);
        assert!(chk.contains("UTILITY_BILLS_CHECK") && chk.contains("diff=+270"), "{chk}");
    }
}
