//! Read-only questions. Models may select an intent; only this module computes facts.
use crate::{cash, category, Kind, Tx};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Intent {
    CompareWeek,
    Total { period: Period, keyword: Option<String>, category: Option<String> },
    Repeats,
    Scenario { save_per_day: Option<f64> },
    Unsupported,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period { Today, Week, Month }

impl Intent {
    pub fn valid(&self) -> bool {
        match self {
            Self::Total { keyword, category: c, .. } => keyword.as_ref().is_none_or(|s| !s.trim().is_empty() && s.chars().count() <= 40)
                && c.as_ref().is_none_or(|c| category::find(Kind::Expense, c).is_some()),
            Self::Scenario { save_per_day } => save_per_day.is_none_or(|v| v.is_finite() && v > 0.0 && v <= 10000.0),
            _ => true,
        }
    }
}

/// Unit enum variants ignore extra keys in serde; enforce the wire allowlist explicitly.
pub fn parse(text: &str) -> Option<Intent> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    let intent: Intent = serde_json::from_value(value.clone()).ok()?;
    let keys: &[&str] = match &intent {
        Intent::Total { .. } => &["kind","period","keyword","category"],
        Intent::Scenario { .. } => &["kind","save_per_day"],
        _ => &["kind"],
    };
    (intent.valid() && object.keys().all(|k|keys.contains(&k.as_str()))).then_some(intent)
}

pub fn parse_response(response: &serde_json::Value) -> Option<Intent> {
    match response { serde_json::Value::String(s) => parse(s), v => parse(&v.to_string()) }
}

/// Only recognize unambiguous built-in prompts. Other phrasing goes to the interpreter.
pub fn quick(question: &str) -> Option<Intent> {
    match question.trim() {
        "ทำไมอาทิตย์นี้ใช้เยอะขึ้น?" | "ทำไมอาทิตย์นี้ใช้เยอะขึ้น" | "Why did spending change this week?" => Some(Intent::CompareWeek),
        "เดือนนี้ซื้อกาแฟไปเท่าไหร่?" | "เดือนนี้ซื้อกาแฟไปเท่าไหร่" | "How much did I spend on coffee this month?" => Some(Intent::Total { period: Period::Month, keyword: Some("กาแฟ".into()), category: None }),
        "มีรายจ่ายอะไรที่ซื้อซ้ำบ่อย?" | "มีรายจ่ายอะไรที่ซื้อซ้ำบ่อย" | "What do I buy repeatedly?" => Some(Intent::Repeats),
        "ถ้าลดรายจ่ายวันละ 20 บาท เงินจะพอถึงวันไหน?" | "What if I spend 20 baht less per day?" => Some(Intent::Scenario { save_per_day: Some(20.0) }),
        _ => None,
    }
}

/// "ถ้าซื้อ X บาท จะพอไหม" — อ่านยอดจากคำถามตรงๆ (ไม่ให้ AI เดาตัวเลข)
/// ต้องมีคำว่าซื้อ/จ่าย + คำถามว่าพอ/ไหวไหม และมีตัวเลขแค่ตัวเดียว (รับ 1,500 / 1.5k / 2พัน)
pub fn purchase_amount(question: &str) -> Option<f64> {
    let q = question.to_lowercase();
    let buy = ["ซื้อ", "จ่าย", "สอย", "buy", "purchase", "spend", "afford"].iter().any(|k| q.contains(k));
    // "อยากกินชาบู 699 บาท" / "อยากได้หูฟัง 1,200" — บอกว่าอยากได้ของราคาเท่านี้ ก็ถือเป็นคำถามว่าซื้อได้ไหม
    let want = ["อยากกิน", "อยากได้", "อยากซื้อ", "อยากไป", "จะกิน", "ไปกิน", "i want", "want to buy", "craving"].iter().any(|k| q.contains(k))
        && (q.contains("บาท") || q.contains('฿') || q.contains("baht"));
    let ask = ["พอไหม", "พอมั้ย", "พอป่ะ", "พอรึเปล่า", "พอหรือเปล่า", "ไหวไหม", "ไหวมั้ย", "ได้ไหม", "ได้มั้ย", "ดีไหม", "จะพอ", "afford", "can i", "should i", "enough", "?"].iter().any(|k| q.contains(k));
    if !(want || (buy && ask)) || q.contains("วันละ") || q.contains("per day") {
        return None;
    }
    let cleaned = q.replace(',', "");
    let mut nums = vec![];
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') { i += 1; }
            let mut v: f64 = chars[start..i].iter().collect::<String>().parse().ok()?;
            let rest: String = chars[i..].iter().take(7).collect::<String>().trim_start().to_string();
            if rest.starts_with('k') || rest.starts_with("พัน") { v *= 1000.0; }
            else if rest.starts_with("หมื่น") { v *= 10000.0; }
            nums.push(v);
        } else {
            i += 1;
        }
    }
    (nums.len() == 1 && nums[0] > 0.0 && nums[0] <= 10_000_000.0).then(|| nums[0])
}

/// "ถ้าใช้วันละ 150 จะอยู่ได้ถึงวันไหน" — อ่านอัตราใช้ต่อวันจากคำถามตรงๆ (คิดเลขในเครื่อง ไม่ให้ AI คิด)
/// ไม่นับ "ลด/ประหยัดวันละ X" (อันนั้นคือ scenario) และต้องถามว่าพอถึงเมื่อไหร่/กี่วัน
pub fn spend_rate(question: &str) -> Option<f64> {
    let q = question.to_lowercase().replace(',', "");
    if ["ลด", "ประหยัด", "เก็บ", "ออม", "save", "less"].iter().any(|k| q.contains(k)) {
        return None;
    }
    let asks = ["ถึงวันไหน", "ถึงไหน", "อยู่ได้", "พอถึง", "กี่วัน", "พอใช้", "พอไหม", "how long", "until when", "last"].iter().any(|k| q.contains(k));
    let at = ["วันละ", "per day", "a day", "/day", "ต่อวัน"].iter().filter_map(|k| q.find(k).map(|i| (i, k.len()))).min()?;
    if !asks {
        return None;
    }
    // ตัวเลขติดหลังคำว่า "วันละ" ("วันละ 150") หรือติดหน้า ("200 a day", "150 บาทต่อวัน")
    let num = |s: String| s.parse::<f64>().ok().filter(|v| *v > 0.0 && *v <= 1_000_000.0);
    let tail = q[at.0 + at.1..].trim_start().trim_start_matches('฿').trim_start();
    let after: String = tail.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let head = q[..at.0].trim_end().trim_end_matches("บาท").trim_end_matches("baht").trim_end();
    let before: String = head.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    num(after).or_else(|| num(before))
}

/// A hypothetical saving must be explicit and unambiguous; never accept a model-invented amount.
pub fn constrain(intent: Intent, question: &str) -> Intent {
    if !intent.valid() { return Intent::Unsupported; }
    if let Intent::Scenario { save_per_day: Some(value) } = intent {
        let q = question.to_lowercase();
        let numbers: Vec<f64> = q.split(|c: char| !c.is_ascii_digit() && c != '.')
            .filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
        let daily = q.contains("วันละ") || q.contains("ต่อวัน") || q.contains("per day") || q.contains("daily");
        let reduction = q.contains("ลด") || q.contains("less") || q.contains("reduce") || q.contains("save");
        if !daily || !reduction || numbers.len() != 1 || cash::satang(numbers[0]) != cash::satang(value) {
            return Intent::Scenario { save_per_day: None };
        }
    }
    intent
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub lines: Vec<String>,
    pub evidence: Vec<Tx>,
}
fn words(th: bool, a: &str, b: &str) -> String { if th { a.into() } else { b.into() } }
fn amount(cents: i64) -> String { format!("฿{:.2}", cash::baht(cents)) }
fn sum(txs: &[Tx]) -> i64 { txs.iter().map(|t| cash::satang(t.amount)).sum() }
fn coffee(s: &str) -> bool { ["กาแฟ", "coffee", "latte", "ลาเต้", "espresso", "อเมริกาโน่", "คาปู"].iter().any(|k| s.to_lowercase().contains(k)) }
fn matches(t: &Tx, keyword: &Option<String>, cat: &Option<String>) -> bool {
    cat.as_ref().is_none_or(|c| &t.category == c) && keyword.as_ref().is_none_or(|k| {
        let label = t.note.as_deref().unwrap_or("");
        if k == "กาแฟ" || k.to_lowercase() == "coffee" { coffee(label) } else { label.to_lowercase().contains(&k.to_lowercase()) }
    })
}

pub fn analyze(intent: &Intent, txs: &[Tx], today: NaiveDate, th: bool) -> Answer {
    let mut answer = Answer { lines: vec![], evidence: vec![] };
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let expenses: Vec<Tx> = txs.iter().filter(|t| t.kind == Kind::Expense && t.date <= today).cloned().collect();
    if !intent.valid() { answer.lines.push(words(th, "คำถามยังไม่ชัดเจน ลองเลือกคำถามตัวอย่าง", "Please choose an example question.")); return answer; }
    match intent {
        Intent::CompareWeek => {
            let previous_start = monday - Duration::days(7);
            let previous_end = today - Duration::days(7);
            let current: Vec<Tx> = expenses.iter().filter(|t| t.date >= monday).cloned().collect();
            let previous: Vec<Tx> = expenses.iter().filter(|t| t.date >= previous_start && t.date <= previous_end).cloned().collect();
            let (now, before) = (sum(&current), sum(&previous));
            answer.lines.push(if th { format!("{} ถึง {} ใช้ไป {} เทียบช่วงวันเดียวกัน {} ถึง {} ใช้ {} (รวมรายการประจำที่ลงแล้ว)", monday, today, amount(now), previous_start, previous_end, amount(before)) }
                else { format!("{}–{}: {}; same weekdays {}–{}: {} (including posted fixed bills).", monday, today, amount(now), previous_start, previous_end, amount(before)) });
            if txs.iter().filter(|t| t.date <= today).map(|t| t.date).min().is_none_or(|d| d > previous_start) {
                answer.lines.push(words(th, "ประวัติเริ่มหลังต้นช่วงเปรียบเทียบ จึงยังสรุปว่าใช้เพิ่มขึ้นหรือลดลงไม่ได้", "History starts after the comparison period began; an increase or decrease cannot be established."));
            } else {
                let delta = now - before;
                answer.lines.push(if th { format!("ต่างกัน {}{}{}", if delta >= 0 { "+" } else { "−" }, amount(delta.abs()), if before > 0 { format!(" ({:+.1}%)", delta as f64 / before as f64 * 100.0) } else { " — ยอดช่วงก่อนเป็นศูนย์ จึงไม่คิดเปอร์เซ็นต์".into() }) }
                    else { format!("Change: {}{}{}", if delta >= 0 { "+" } else { "−" }, amount(delta.abs()), if before > 0 { format!(" ({:+.1}%)", delta as f64 / before as f64 * 100.0) } else { "; no percentage against a zero baseline".into() }) });
                let mut changes = BTreeMap::<String, i64>::new();
                for t in &current { *changes.entry(t.category.clone()).or_default() += cash::satang(t.amount); }
                for t in &previous { *changes.entry(t.category.clone()).or_default() -= cash::satang(t.amount); }
                let mut changes: Vec<_> = changes.into_iter().filter(|(_, v)| *v != 0).collect();
                changes.sort_by(|a,b| b.1.abs().cmp(&a.1.abs()).then(a.0.cmp(&b.0)));
                for (c,v) in changes.into_iter().take(4) {
                    let c = category::find_or_other(Kind::Expense, &c);
                    answer.lines.push(format!("{}: {}{}", if th { c.th } else { c.en }, if v > 0 { "+" } else { "−" }, amount(v.abs())));
                }
            }
            answer.evidence.extend(current); answer.evidence.extend(previous);
        }
        Intent::Total { period, keyword, category } => {
            let start = match period { Period::Today => today, Period::Week => monday, Period::Month => today.with_day(1).unwrap() };
            answer.evidence = expenses.into_iter().filter(|t| t.date >= start && matches(t, keyword, category)).collect();
            answer.lines.push(if th { format!("{} ถึง {}: พบ {} รายการ รวม {}", start, today, answer.evidence.len(), amount(sum(&answer.evidence))) }
                else { format!("{}–{}: {} entries, total {}", start, today, answer.evidence.len(), amount(sum(&answer.evidence))) });
            answer.lines.push(format!("{} {} · {}", if th { "ตัวกรอง:" } else { "Filters:" }, keyword.as_deref().unwrap_or(if th { "ทุกชื่อรายการ" } else { "all notes" }), category.as_deref().map(|id| { let c = crate::category::find_or_other(Kind::Expense,id); if th { c.th } else { c.en } }).unwrap_or(if th { "ทุกหมวด" } else { "all categories" })));
            if keyword.is_some() { answer.lines.push(words(th, "ค้นจากข้อความในโน้ต รายการที่ไม่ได้ระบุชื่อสิ่งที่ซื้ออาจไม่ถูกนับ", "Matched against entry notes; unlabeled purchases may be missing.")); }
        }
        Intent::Repeats => {
            let start = today - Duration::days(29);
            let mut groups = BTreeMap::<(String,String),Vec<Tx>>::new();
            for t in expenses.into_iter().filter(|t| !t.is_auto() && t.date >= start) {
                if let Some(note) = t.note.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    groups.entry((note.to_lowercase(),t.category.clone())).or_default().push(t);
                }
            }
            let mut groups: Vec<_> = groups.into_iter().filter(|(_,v)| v.len() >= 2).collect();
            groups.sort_by(|a,b| b.1.len().cmp(&a.1.len()).then(sum(&b.1).cmp(&sum(&a.1))).then(a.0.cmp(&b.0)));
            answer.lines.push(words(th,"รายการชื่อเดียวกันและหมวดเดียวกันที่จดซ้ำใน 30 วันล่าสุด (ไม่นับรายการประจำอัตโนมัติ)","Repeated notes in the same category over the last 30 days, excluding automatic fixed bills."));
            for ((label,_), rows) in groups.into_iter().take(5) {
                answer.lines.push(format!("{} · {} {} · {}", label, rows.len(), if th { "ครั้ง" } else { "times" }, amount(sum(&rows))));
                answer.evidence.extend(rows);
            }
            if answer.evidence.is_empty() { answer.lines.push(words(th,"ยังไม่พบชื่อรายการที่จดซ้ำ ลองใส่ชื่อร้านหรือสิ่งที่ซื้อในโน้ต", "No repeated notes found; label purchases to identify recurring habits.")); }
        }
        Intent::Scenario { .. } => answer.lines.push(words(th,"ระบุจำนวนที่ต้องการลดต่อวัน เช่น ลดวันละ 20 บาท", "Specify a daily reduction, for example 20 baht per day.")),
        Intent::Unsupported => answer.lines.push(words(th,"ตอนนี้ถามได้เรื่องยอดใช้วันนี้/สัปดาห์นี้/เดือนนี้ เปรียบเทียบสัปดาห์ รายการซื้อซ้ำ และการลดรายจ่ายต่อวัน ลองเลือกคำถามตัวอย่าง", "Ask about spending totals, weekly changes, repeated purchases, or a daily spending reduction. Try an example.")),
    }
    answer.evidence.sort_by(|a,b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
    answer.lines.push(words(th,"อิงเฉพาะรายการที่จดถึงตอนนี้ วันนี้ยังไม่จบวัน และวันที่ไม่มีรายการอาจเป็นวันที่ไม่ได้จด ข้อมูลบอกส่วนต่างของยอด แต่ยืนยันเหตุผลส่วนตัวไม่ได้", "Based on entries recorded so far. Today is incomplete and missing entries may mean missing logs. These figures show differences, not personal causes."));
    answer
}


/// สรุปประวัติเป็น "ข้อเท็จจริง" สั้นๆ ให้ AI ใช้ตอบแบบคุยกัน
/// ส่งเฉพาะยอดรวม (ต่อช่วงเวลา / ต่อหมวด / ต่อชื่อรายการ) — ไม่ส่งรายการดิบทีละบรรทัด
/// ตัวเลขทั้งหมดคิดที่นี่ AI มีหน้าที่ "เล่า" อย่างเดียว ไม่ต้องคิดเลขเอง
pub fn facts(txs: &[Tx], today: NaiveDate) -> String {
    let b = |c: i64| format!("{:.0}", cash::baht(c));
    let exp: Vec<&Tx> = txs.iter().filter(|t| t.kind == Kind::Expense && t.date <= today).collect();
    let inc: Vec<&Tx> = txs.iter().filter(|t| t.kind == Kind::Income && t.date <= today).collect();
    let total = |v: &[&Tx], from: NaiveDate, to: NaiveDate| -> i64 { v.iter().filter(|t| t.date >= from && t.date <= to).map(|t| cash::satang(t.amount)).sum() };
    let month_start = today.with_day(1).unwrap();
    let prev_end = month_start - Duration::days(1);
    let prev_start = prev_end.with_day(1).unwrap();
    let d = |n: i64| today - Duration::days(n);
    let mut out = vec![
        format!("today={} ({})", today, today.weekday()),
        format!("spent_today={}", b(total(&exp, today, today))),
        format!("spent_last_7_days={} ; previous_7_days={}", b(total(&exp, d(6), today)), b(total(&exp, d(13), d(7)))),
        format!("this_month: spent={} income={}", b(total(&exp, month_start, today)), b(total(&inc, month_start, today))),
        format!("last_month: spent={} income={}", b(total(&exp, prev_start, prev_end)), b(total(&inc, prev_start, prev_end))),
    ];
    // ยอดต่อหมวด
    let by_cat = |from: NaiveDate, to: NaiveDate, take: usize| -> String {
        let mut m = BTreeMap::<&str, i64>::new();
        for t in exp.iter().filter(|t| t.date >= from && t.date <= to) { *m.entry(t.category.as_str()).or_default() += cash::satang(t.amount); }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.into_iter().take(take).map(|(c, a)| { let c = category::find_or_other(Kind::Expense, c); format!("{}/{}={}", c.th, c.en, b(a)) }).collect::<Vec<_>>().join(", ")
    };
    out.push(format!("this_month_by_category: {}", by_cat(month_start, today, 8)));
    out.push(format!("last_month_by_category: {}", by_cat(prev_start, prev_end, 6)));
    // ของที่ซื้อบ่อย / จ่ายเยอะ ใน 30 วัน (รวมตามชื่อในโน้ต)
    let mut notes = BTreeMap::<String, (i64, i64)>::new();
    let recent: Vec<&&Tx> = exp.iter().filter(|t| t.date >= d(29)).collect();
    for t in &recent {
        if let Some(n) = t.note.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let e = notes.entry(n.to_lowercase().chars().take(30).collect()).or_default();
            e.0 += 1; e.1 += cash::satang(t.amount);
        }
    }
    let mut notes: Vec<_> = notes.into_iter().collect();
    notes.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(a.0.cmp(&b.0)));
    out.push(format!("items_last_30_days (name x times = total): {}", notes.iter().take(14).map(|(n, (c, a))| format!("{} x{} = {}", n, c, b(*a))).collect::<Vec<_>>().join("; ")));
    if let Some(t) = recent.iter().max_by_key(|t| cash::satang(t.amount)) {
        out.push(format!("biggest_expense_last_30_days: {} {} on {}", t.note.as_deref().unwrap_or(category::find_or_other(Kind::Expense, &t.category).th), b(cash::satang(t.amount)), t.date));
    }
    let days: std::collections::BTreeSet<NaiveDate> = recent.iter().map(|t| t.date).collect();
    out.push(format!("days_with_records_last_30_days={} ; entries_total={}", days.len(), txs.len()));
    out.join("\n")
}
