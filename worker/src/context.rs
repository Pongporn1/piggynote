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

/// created_at (UTC) → เวลาไทย HH:MM
fn bangkok_time(created_at: &str) -> String {
    let head: String = created_at.chars().take(19).collect();
    NaiveDateTime::parse_from_str(&head, "%Y-%m-%dT%H:%M:%S")
        .map(|t| (t + Duration::hours(7)).format("%H:%M").to_string())
        .unwrap_or_default()
}

async fn rows(supa: &Supa, token: &str, path: &str) -> Vec<Value> {
    match supa.rest(Method::Get, path, token, None, None).await {
        Ok((s, body)) if (200..300).contains(&s) => serde_json::from_str(&body).unwrap_or_default(),
        Ok((s, body)) => {
            console_error!("context {path}: {s} {body}");
            vec![]
        }
        Err(e) => {
            console_error!("context {path}: {e}");
            vec![]
        }
    }
}

/// ดึงทุกอย่างพร้อมกัน (ตารางไหนพังก็ข้าม ไม่ทำให้แชทพัง)
pub async fn gather(supa: &Supa, token: &str) -> Data {
    let (t, r, l, p, b) = futures_util::join!(
        rows(supa, token, "transactions?select=id,kind,amount,category,note,date,created_at&order=date.desc,created_at.desc&limit=5000"),
        rows(supa, token, "recurring_incomes?select=id,name,amount,day,category,kind,active&active=eq.true"),
        rows(supa, token, "loans?select=id,direction,person,amount,paid,date,due_date,note&settled=eq.false"),
        rows(supa, token, "profiles?select=start_balance,goal_date,daily_budget,nickname,discipline&limit=1"),
        rows(supa, token, "brain_weeks?select=week_start,through,ai_text&order=week_start.desc&limit=2"),
    );
    Data { txs: txs_from(&t), recurring: r, loans: l, profile: p.into_iter().next().unwrap_or(Value::Null), brain: b }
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
/// `budget` = จำนวนตัวอักษรสูงสุดของส่วนรายการทีละบรรทัด
pub fn ledger(d: &Data, today: NaiveDate, budget: usize) -> String {
    let mut out = String::from(
        "ALL_DATA (the user's complete app data, read live from the database just now; exact; amounts in THB):\n",
    );
    let txs = &d.txs;
    if txs.is_empty() {
        out.push_str("LEDGER: (no entries recorded yet)\n");
    } else {
        let spent: f64 = txs.iter().filter(|t| t.kind != "income").map(|t| t.amount).sum();
        let income: f64 = txs.iter().filter(|t| t.kind == "income").map(|t| t.amount).sum();
        let first = txs.iter().map(|t| t.date).min().unwrap_or(today);
        out.push_str(&format!(
            "ALL_TIME: entries={} first_entry={} total_spent={} total_income={}\n",
            txs.len(),
            first,
            money(spent),
            money(income)
        ));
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
            let mut months: BTreeMap<(i32, u32), (f64, f64, usize, BTreeMap<String, f64>)> = BTreeMap::new();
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
    if !d.recurring.is_empty() {
        out.push_str("RECURRING_MONTHLY (active):\n");
        for r in d.recurring.iter().take(30) {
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
        out.push_str("OPEN_LOANS (lend = they owe the user, borrow = the user owes):\n");
        for l in d.loans.iter().take(30) {
            let amount = num(l.get("amount").unwrap_or(&Value::Null));
            let paid = num(l.get("paid").unwrap_or(&Value::Null));
            out.push_str(&format!(
                "- [{}] {} {} amount={} paid={} left={} since={} due={} {}\n",
                short(&text(l, "id")),
                text(l, "direction"),
                text(l, "person"),
                money(amount),
                money(paid),
                money(amount - paid),
                text(l, "date"),
                if text(l, "due_date").is_empty() { "-".into() } else { text(l, "due_date") },
                text(l, "note")
            ));
        }
    }
    let p = &d.profile;
    if !p.is_null() {
        let mut bits = vec![];
        if let Some(v) = p.get("daily_budget").filter(|v| !v.is_null()) {
            bits.push(format!("daily_budget={}", money(num(v))));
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
        // ส่วนวินัยการเงิน: เป้าออม งบหมวด wishlist ชาเลนจ์ ข้อมูล "เกี่ยวกับฉัน" ฯลฯ
        if let Some(disc) = p.get("discipline").filter(|v| v.is_object() && !v.as_object().map(|o| o.is_empty()).unwrap_or(true)) {
            // payees = รายการ id ภายในแอป (จำชื่อผู้รับสลิป) — ไม่มีประโยชน์กับ AI และกินที่
            let mut disc = disc.clone();
            if let Some(o) = disc.as_object_mut() {
                o.remove("payees");
            }
            out.push_str(&format!("HABITS_GOALS_WISHLIST (raw app settings JSON): {}\n", cut(&disc.to_string(), 3500)));
        }
    }
    if let Some(b) = d.brain.iter().find(|b| !text(b, "ai_text").is_empty()) {
        out.push_str(&format!(
            "LATEST_WEEKLY_BRAIN_SUMMARY (week {} to {}): {}\n",
            text(b, "week_start"),
            text(b, "through"),
            cut(&text(b, "ai_text"), 1200)
        ));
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
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty() && *s != "null").map(String::from)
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
    Some(Slip {
        doc: opt_str(&v, "doc").unwrap_or_else(|| "other".into()),
        amount,
        date,
        time: opt_str(&v, "time"),
        from: opt_str(&v, "from"),
        to: opt_str(&v, "to"),
        reference: opt_str(&v, "ref"),
        direction,
        summary: opt_str(&v, "summary").unwrap_or_default(),
    })
}

/// ให้โมเดลที่มองเห็นรูป "อ่าน" อย่างเดียว (ยังไม่ต้องตอบผู้ใช้) — ได้ข้อมูลเป็นโครงสร้าง
pub async fn read_image(ai: &Ai, model: &str, image: &str, today: NaiveDate, user_name: &str) -> Option<Slip> {
    let who = if user_name.is_empty() { String::new() } else { format!(" The app user's name is \"{user_name}\".") };
    let prompt = format!(
        "You read ONE image a user sent inside a personal income/expense app in Thailand (bank/e-wallet transfer slips, QR payment slips, wallet top-up slips, shop receipts, price tags, screenshots).{who} \
Reply with ONLY one JSON object, no markdown:\n\
{{\"doc\":\"transfer_slip|payment_slip|topup_slip|receipt|price_tag|other\",\"amount\":number|null,\"date\":\"YYYY-MM-DD\"|null,\"time\":\"HH:MM\"|null,\"from\":\"sender name/account\"|null,\"to\":\"receiver/shop name\"|null,\"ref\":\"transaction/reference number\"|null,\"direction\":\"out|in|unknown\",\"summary\":\"one short Thai line describing the image\"}}\n\
RULES: amount = the money actually paid or transferred (the main amount, NOT the fee, NOT 0.00). \
Dates: convert Buddhist years (25xx) to Gregorian by subtracting 543; a 2-digit year like 69 means 2569 = 2026; Thai months ม.ค.=01 ก.พ.=02 มี.ค.=03 เม.ย.=04 พ.ค.=05 มิ.ย.=06 ก.ค.=07 ส.ค.=08 ก.ย.=09 ต.ค.=10 พ.ย.=11 ธ.ค.=12. Today is {today}. \
direction: a slip the user saved is almost always money the user PAID OUT => \"out\" (paying a shop, QR payment, transferring to another person, topping up a wallet). \
Use \"in\" ONLY if the image clearly shows money RECEIVED into the user's account (e.g. รับเงิน/ได้รับเงิน/เงินเข้า, or the receiver is the user). Receipts and price tags are \"out\". \
Never guess digits you cannot read: use null."
    );
    let input = serde_json::json!({
        "messages": [{"role": "user", "content": [
            {"type": "text", "text": prompt},
            {"type": "image_url", "image_url": {"url": image}}
        ]}],
        "max_tokens": 300,
        "temperature": 0.0
    });
    let out: Value = match crate::usage::run(&ai, model, input).await {
        Ok(v) => v,
        Err(e) => {
            console_error!("slip read: {e}");
            return None;
        }
    };
    let raw = match out.get("response") {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => out.to_string(),
    };
    parse_slip(&raw)
}

/// ชื่อที่ผู้ใช้มักตั้งให้คู่โอนบนสลิปนี้ (จำจากรายการที่เคยจดจากสลิปของคู่โอนเดิม — ดู piggy_core::payee)
pub fn payee_pick(profile: &Value, txs: &[Tx], slip: &Slip) -> Option<piggy_core::payee::Pick> {
    let party = slip.counterparty()?;
    let links: Vec<piggy_core::payee::PayeeLink> = profile
        .get("discipline")
        .and_then(|d| d.get("payees"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if links.is_empty() {
        return None;
    }
    let entries = txs.iter().map(|t| piggy_core::payee::Entry { id: &t.id, income: t.kind == "income", note: &t.note, category: &t.category, date: t.date });
    piggy_core::payee::pick(&links, party, slip.direction == "in", entries)
}

/// ผลการเทียบรูปกับสมุดบัญชี (โค้ดตัดสิน ไม่ใช่ AI)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// มีรายการยอดเท่ากัน ชนิดเดียวกัน วันใกล้กัน → จดแล้ว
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

/// เทียบรูปกับสมุดบัญชีด้วยโค้ด (แม่นกว่าให้ AI กวาดตาเอง)
/// - Recorded: ยอดเท่ากัน ชนิดเดียวกัน วันห่างไม่เกิน 2 วัน (ไม่รู้วัน = ดูย้อนหลัง 14 วัน) หรือเลขอ้างอิงตรงกับโน้ต
/// - Possible: ยอดเท่ากันแต่ห่าง 3–10 วัน หรือชนิดไม่ตรง
pub fn slip_check(s: &Slip, txs: &[Tx], today: NaiveDate) -> Check {
    let mut slip = s.clone();
    slip.date = s.date.and_then(|d| fix_date(d, today));
    let s = &slip;
    let kind: &'static str = if s.direction == "in" { "income" } else { "expense" };
    let mut text = format!(
        "IMAGE_READ: doc={} amount={} date={} time={} from={} to={} ref={} direction={} | {}\n",
        s.doc,
        s.amount.map(money).unwrap_or_else(|| "unreadable".into()),
        s.date.map(|d| d.to_string()).unwrap_or_else(|| "unknown".into()),
        s.time.clone().unwrap_or_else(|| "-".into()),
        s.from.clone().unwrap_or_else(|| "-".into()),
        s.to.clone().unwrap_or_else(|| "-".into()),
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
    let tail = |r: &str| r.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let reference = s.reference.as_deref().map(tail).filter(|r| r.len() >= 6);
    let last6 = reference.map(|r| r.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<String>());
    let by_ref = |t: &&Tx| last6.as_deref().is_some_and(|r| tail(&t.note).contains(r));
    let mut sure: Vec<&Tx> = txs.iter().filter(|t| (same_amount(t) && t.kind == kind && near(t, 2)) || by_ref(t)).collect();
    let mut maybe: Vec<&Tx> = txs.iter().filter(|t| same_amount(t) && near(t, 10) && !sure.contains(t)).collect();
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
            source_key: None,
        })
        .collect()
}

/// ผลที่ "โค้ด" ตรวจให้จากข้อความของผู้ใช้ (ไม่ต้องให้ AI เดา):
/// 1) ถามถึงช่วงเวลา (เมื่อวาน / อาทิตย์นี้ / เดือนที่แล้ว / วันที่ 9) → ยอดของช่วงนั้นแบบเป๊ะ
/// 2) ถามว่า "จดไปยัง" / สั่ง "จด X บาท" → หาในสมุดว่ามีรายการนี้แล้วไหม
/// คืน (ข้อความให้ AI, ยอดที่ "จดแล้ว" ซึ่งห้ามเสนอจดซ้ำ)
pub fn text_checks(question: &str, txs: &[Tx], today: NaiveDate) -> (String, Vec<f64>) {
    let q = question.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| q.contains(w));
    let mut out = String::new();
    let mut dup = vec![];
    let span = piggy_core::lookup::parse(question, today);
    if let Some(span) = span {
        let r = piggy_core::lookup::report(&core_txs(txs), span, today);
        let tops: Vec<String> = r.top.iter().map(|(c, a)| format!("{c}={}", money(*a))).collect();
        out.push_str(&format!(
            "PERIOD_TOTALS (exact, computed by the app for {} to {}): spent={} income={} entries={} top_categories: {}\n",
            r.from, r.to, money(r.spent), money(r.income), r.count, tops.join(", ")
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
    let Some(&amount) = amounts.first() else { return (out, dup) };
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
        // ยอดเมื่อวานแบบเป๊ะ
        let (t, _) = text_checks("เมื่อวานใช้เงินไปเท่าไหร่", &txs, today);
        assert!(t.contains("spent=130"), "{t}");
        // ถามว่าจดหรือยัง: 70 ไม่มี / 50 วันที่ 9 มี
        let (t, d) = text_checks("ค่าข้าว 70 บาทเมื่อวานจดไปยัง", &txs, today);
        assert!(t.contains("NOT_RECORDED") && d.is_empty(), "{t}");
        let (t, d) = text_checks("ข้าวมันไก่ 50 บาทวันที่ 9 จดไปแล้วใช่ไหม", &txs, today);
        assert!(t.contains("ALREADY_RECORDED") && d == vec![50.0], "{t}");
        // สั่งจดของที่มีแล้ววันเดียวกัน → เตือน / ของซื้อประจำวันอื่น → จดได้ / "จดเพิ่ม" → ไม่ขวาง
        let (t, d) = text_checks("เมื่อวานกินข้าวมันไก่ 50 จดให้หน่อย", &txs, today);
        assert!(t.contains("DUPLICATE_CHECK") && d == vec![50.0], "{t}");
        assert!(text_checks("จดชานม 45", &txs, today).1.is_empty());
        assert!(text_checks("เมื่อวานกินข้าวมันไก่อีก 50 จดเพิ่มให้หน่อย", &txs, today).1.is_empty());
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
        assert!(l.contains("2026-06: spent=") , "{l}");
    }
}
