//! แม่หมอเหมียวจัดการแอปให้ได้ — "สั่งเป็นภาษาพูด แล้วแมวเตรียมให้ ผู้ใช้กดยืนยัน"
//!
//! ขั้นตอน:
//! 1. AI ตอบเป็นข้อความ + แนบ `<actions>[...]</actions>` (JSON) ถ้าผู้ใช้ขอให้ทำอะไรในแอป
//! 2. `extract` ดึงรายการออกมา แล้ว `check` ตรวจทุกช่องอย่างเข้ม (ยอดเงิน หมวด วันที่ ความยาวชื่อ)
//!    อะไรที่ไม่ผ่าน → ทิ้ง ไม่มีทางหลุดไปแก้ข้อมูลจริง
//! 3. หน้าแอปโชว์การ์ด "แม่หมอเหมียวจะทำ: …" ให้กดยืนยันก่อน **ทุกครั้ง** แล้วค่อยลงมือ
//!
//! AI จึงทำได้แค่ "เสนอ" — คนที่กดเปลี่ยนข้อมูลจริงคือผู้ใช้เสมอ

use crate::category;
use crate::model::{Kind, LoanDir};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};

/// หน้าที่แมวเปิดให้ได้
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    Home,
    Add,
    Stats,
    History,
    Settings,
    Recurring,
    Loans,
    Scan,
    Habits,
    Savings,
    Wishlist,
}

/// สิ่งที่แมวทำในแอปได้ (ทุกอย่างต้องให้ผู้ใช้กดยืนยันก่อน)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// จดรายรับ/รายจ่าย
    AddTx { kind: Kind, amount: f64, category: String, #[serde(default)] note: Option<String>, #[serde(default)] date: Option<NaiveDate> },
    /// แก้รายการล่าสุดที่จดเอง (ยอด/หมวด/โน้ต)
    EditLastTx { #[serde(default)] amount: Option<f64>, #[serde(default)] category: Option<String>, #[serde(default)] note: Option<String> },
    /// ลบรายการล่าสุดที่จดเอง
    DeleteLastTx,
    /// ตั้งงบต่อวัน (null = ยกเลิก ให้แอปคิดเอง)
    SetDailyBudget { amount: Option<f64> },
    /// Total spending ceiling for a particular calendar month.
    SetMonthlyBudget { #[serde(default)] month: Option<NaiveDate>, amount: Option<f64> },
    /// ตั้งวันที่อยากให้เงินพอใช้ถึง (null = ยกเลิก)
    SetGoalDate { date: Option<NaiveDate> },
    /// ตั้งงบรายเดือนของหมวด (null = ยกเลิก)
    SetCategoryLimit { category: String, amount: Option<f64> },
    /// ชื่อเล่นที่ให้แมวเรียก
    SetNickname { name: String },
    /// ยืนยันว่าวันนั้นไม่ได้ใช้เงิน
    NoSpend { date: NaiveDate },
    /// รายรับ/รายจ่ายประจำทุกเดือน
    AddRecurring { kind: Kind, name: String, amount: f64, day: u32, category: String },
    /// รายจ่ายก้อนที่รู้ล่วงหน้า
    AddPlanned { name: String, amount: f64, date: NaiveDate, #[serde(default)] category: Option<String> },
    /// ใส่ "พักก่อนซื้อ"
    AddWish { name: String, price: f64 },
    /// เป้าออมเงิน
    AddSavingsGoal { name: String, target: f64, #[serde(default)] deadline: Option<NaiveDate> },
    /// ยืม/ให้ยืม
    /// `paid_for` = เขาจ่ายค่าของให้เราแทน (ไม่ได้ให้เงินสด) เช่น "ตัดผม" → จดเป็นรายจ่ายด้วย ยอดเงินจะไม่เพิ่มเอง
    AddLoan { direction: LoanDir, person: String, amount: f64, #[serde(default)] due: Option<NaiveDate>, #[serde(default)] paid_for: Option<String> },
    /// รายได้ต่อเดือนโดยประมาณ (ช่วยทำนายช่วงแรก)
    SetMonthlyIncome { amount: f64 },
    /// ธีมมืด/สว่าง/ตามเครื่อง
    SetTheme { theme: String },
    /// ภาษา th/en
    SetLang { lang: String },
    /// เปิดหน้าในแอป (ไม่เปลี่ยนข้อมูล → ไม่ต้องยืนยัน)
    Open { screen: Screen },
    // ── จัดการของที่มีอยู่แล้ว: อ้างด้วย ref (รหัสย่อ 8 ตัวแรกของ id ที่อยู่ในข้อมูลที่ส่งให้ AI) ──
    /// แก้รายการไหนก็ได้ (ใส่เฉพาะช่องที่จะเปลี่ยน)
    EditTx {
        #[serde(rename = "ref")]
        target: String,
        #[serde(default)] kind: Option<Kind>,
        #[serde(default)] amount: Option<f64>,
        #[serde(default)] category: Option<String>,
        #[serde(default)] note: Option<String>,
        #[serde(default)] date: Option<NaiveDate>,
    },
    /// ลบรายการไหนก็ได้
    DeleteTx {
        #[serde(rename = "ref")]
        target: String,
    },
    /// บันทึกการคืนเงินยืม/ให้ยืม (amount null = คืนครบทั้งหมด)
    RepayLoan {
        #[serde(rename = "ref")]
        target: String,
        #[serde(default)] amount: Option<f64>,
    },
    DeleteLoan {
        #[serde(rename = "ref")]
        target: String,
    },
    /// เลิกรายการประจำ (รายการที่ลงไปแล้วยังอยู่)
    DeleteRecurring {
        #[serde(rename = "ref")]
        target: String,
    },
    /// หยอด (+) / ถอน (−) เป้าออม
    SavingsMove {
        #[serde(rename = "ref")]
        target: String,
        amount: f64,
    },
    /// ลบเป้าออม (เงินที่ออมไว้กลับเข้ามือ)
    DeleteSavingsGoal {
        #[serde(rename = "ref")]
        target: String,
    },
    /// ตัดสินใจของใน "พักก่อนซื้อ": buy = ซื้อ (จดเป็นรายจ่าย) / false = ไม่ซื้อ
    DecideWish {
        #[serde(rename = "ref")]
        target: String,
        buy: bool,
    },
    /// ลบรายจ่ายล่วงหน้า
    DeletePlanned {
        #[serde(rename = "ref")]
        target: String,
    },
    /// ปรับ "เงินในมือตอนนี้" ให้ตรงกับเงินจริง
    SetBalance { amount: f64 },
    /// แก้รายการประจำ (ใส่เฉพาะช่องที่จะเปลี่ยน)
    EditRecurring {
        #[serde(rename = "ref")]
        target: String,
        #[serde(default)] kind: Option<Kind>,
        #[serde(default)] name: Option<String>,
        #[serde(default)] amount: Option<f64>,
        #[serde(default)] day: Option<u32>,
        #[serde(default)] category: Option<String>,
    },
    /// แก้เป้าออมเงิน (ใส่เฉพาะช่องที่จะเปลี่ยน)
    EditSavingsGoal {
        #[serde(rename = "ref")]
        goal_ref: String,
        #[serde(default)] name: Option<String>,
        #[serde(default)] target: Option<f64>,
        #[serde(default)] deadline: Option<NaiveDate>,
    },
    /// แก้รายการยืม/ให้ยืม (ใส่เฉพาะช่องที่จะเปลี่ยน)
    EditLoan {
        #[serde(rename = "ref")]
        target: String,
        #[serde(default)] person: Option<String>,
        #[serde(default)] amount: Option<f64>,
        #[serde(default)] due: Option<NaiveDate>,
        #[serde(default)] note: Option<String>,
    },
    /// ปิดเป้าออมที่ออมครบแล้ว (log_expense = true จะจดเป็นรายจ่ายตามยอดที่ออมไว้ด้วย, false/null = ปิดเป้าแล้วคืนเงินเข้ามือ)
    CompleteSavingsGoal {
        #[serde(rename = "ref")]
        target: String,
        #[serde(default)]
        log_expense: Option<bool>,
    },
    /// จำกฎ/เป้าหมาย/ความชอบด้านการเงินระยะยาวของเจ้าของบัญชีไว้ในความจำ (AI จะเห็นใน USER_FINANCIAL_MEMORY ทุกครั้ง)
    SaveMemory {
        rule: String,
        #[serde(default)]
        kind: Option<crate::discipline::MemoryKind>,
    },
    /// ลืมกฎ/ความจำการเงินข้อที่อ้างอิง
    ForgetMemory {
        #[serde(rename = "ref")]
        target: String,
    },
    /// แผนรวมหลายขั้นตอน (1–5 ขั้นที่ไม่ทำลายข้อมูล) ให้ผู้ใช้กดยืนยันครั้งเดียวพร้อมกัน
    ApplyPlan {
        title: String,
        steps: Vec<Action>,
    },
}

/// คำอธิบายให้ AI รู้ว่าสั่งอะไรได้บ้าง (ใส่ใน system prompt)
pub fn catalog(today: NaiveDate) -> String {
    let exp: Vec<&str> = category::list(Kind::Expense).iter().map(|c| c.id).collect();
    let inc: Vec<&str> = category::list(Kind::Income).iter().map(|c| c.id).collect();
    format!(
        "APP ACTIONS: when the user asks you to DO something in the app (record, change, set, add, delete, open a screen), \
reply briefly AND append ONE block at the very end: <actions>[...]</actions> containing a JSON array (max 8) of objects. \
The app shows each action as a card the user must confirm — so never claim it is already done; say you prepared it for them to confirm. \
Do not add actions for plain questions. Never invent amounts, dates or names the user did not give (ask instead). Today is {today}. Dates are YYYY-MM-DD (Gregorian). \
Allowed objects:\n\
{{\"do\":\"add_tx\",\"kind\":\"expense|income\",\"amount\":N,\"category\":ID,\"note\":\"text|null\",\"date\":\"YYYY-MM-DD|null\"}} — record spending/income (date null = today)\n\
{{\"do\":\"edit_last_tx\",\"amount\":N|null,\"category\":ID|null,\"note\":\"text|null\"}} — fix the most recent entry\n\
{{\"do\":\"delete_last_tx\"}}\n\
{{\"do\":\"set_daily_budget\",\"amount\":N|null}}\n\
{{\"do\":\"set_monthly_budget\",\"month\":\"YYYY-MM-01|null\",\"amount\":N|null}} — total spending budget for one calendar month, null month means this month; use amount null only when explicitly asked to remove it\n\
{{\"do\":\"set_goal_date\",\"date\":\"YYYY-MM-DD|null\"}} — the day money must last until\n\
{{\"do\":\"set_category_limit\",\"category\":ID,\"amount\":N|null}} — monthly limit for a category\n\
{{\"do\":\"set_nickname\",\"name\":\"text\"}}\n\
{{\"do\":\"no_spend\",\"date\":\"YYYY-MM-DD\"}} — mark a day with no spending\n\
{{\"do\":\"add_recurring\",\"kind\":\"expense|income\",\"name\":\"text\",\"amount\":N,\"day\":1-31,\"category\":ID}} — every month\n\
{{\"do\":\"add_planned\",\"name\":\"text\",\"amount\":N,\"date\":\"YYYY-MM-DD\",\"category\":ID|null}} — a known future expense\n\
{{\"do\":\"add_wish\",\"name\":\"text\",\"price\":N}} — wait-before-buying list\n\
{{\"do\":\"add_savings_goal\",\"name\":\"text\",\"target\":N,\"deadline\":\"YYYY-MM-DD|null\"}}\n\
{{\"do\":\"add_loan\",\"direction\":\"lend|borrow\",\"person\":\"text\",\"amount\":N,\"due\":\"YYYY-MM-DD|null\",\"paid_for\":\"text|null\"}} — lend = they owe me. borrow + paid_for = someone paid FOR something of mine instead of giving me cash (e.g. a friend paid my haircut → paid_for \"ตัดผม\"); the app then also logs it as spending. person = WHO, never the thing bought\n\
{{\"do\":\"set_monthly_income\",\"amount\":N}}\n\
{{\"do\":\"set_theme\",\"theme\":\"dark|light|auto\"}}\n\
{{\"do\":\"set_lang\",\"lang\":\"th|en\"}}\n\
{{\"do\":\"open\",\"screen\":\"home|add|stats|history|settings|recurring|loans|scan|habits|savings|wishlist\"}}\n\
{{\"do\":\"save_memory\",\"rule\":\"short financial rule/goal/preference (<=120 chars)\",\"kind\":\"constraint|goal|preference\"}} — remember a long-term rule when the user explicitly asks you to remember it\n\
{{\"do\":\"apply_plan\",\"title\":\"short plan title\",\"steps\":[...1-5 non-destructive actions...]}} — bundle a multi-step saving/payday/budget plan into ONE confirmation card (never include delete/edit/set_balance inside steps)\n\
To change EXISTING things use its ref from ALL_DATA (the [ref] at the start of LEDGER / RECURRING_MONTHLY / OPEN_LOANS / SAVINGS_GOALS / WISHLIST / PLANNED_EXPENSES / USER_FINANCIAL_MEMORY lines):\n\
{{\"do\":\"edit_tx\",\"ref\":\"REF\",\"kind\":\"expense|income|null\",\"amount\":N|null,\"category\":ID|null,\"note\":\"text|null\",\"date\":\"YYYY-MM-DD|null\"}} — only the fields to change, others null\n\
{{\"do\":\"delete_tx\",\"ref\":\"REF\"}}\n\
{{\"do\":\"edit_recurring\",\"ref\":\"REF\",\"kind\":\"expense|income|null\",\"name\":\"text|null\",\"amount\":N|null,\"day\":1-31|null,\"category\":ID|null}} — only the fields to change, others null\n\
{{\"do\":\"delete_recurring\",\"ref\":\"REF\"}} — stop a monthly item (past entries stay)\n\
{{\"do\":\"edit_loan\",\"ref\":\"REF\",\"person\":\"text|null\",\"amount\":N|null,\"due\":\"YYYY-MM-DD|null\",\"note\":\"text|null\"}} — only the fields to change, others null\n\
{{\"do\":\"repay_loan\",\"ref\":\"REF\",\"amount\":N|null}} — record money paid back (null = fully repaid)\n\
{{\"do\":\"delete_loan\",\"ref\":\"REF\"}}\n\
{{\"do\":\"edit_savings_goal\",\"ref\":\"REF\",\"name\":\"text|null\",\"target\":N|null,\"deadline\":\"YYYY-MM-DD|null\"}} — only the fields to change, others null\n\
{{\"do\":\"savings_move\",\"ref\":\"REF\",\"amount\":N}} — positive = put money into the goal, negative = take it back out\n\
{{\"do\":\"complete_savings_goal\",\"ref\":\"REF\",\"log_expense\":true|false}} — finish a goal (log_expense true = spend the saved money on the goal item; false = close & return saved cash to balance)\n\
{{\"do\":\"delete_savings_goal\",\"ref\":\"REF\"}} — saved money returns to the balance\n\
{{\"do\":\"decide_wish\",\"ref\":\"REF\",\"buy\":true|false}} — true = bought it (records the expense), false = decided not to buy\n\
{{\"do\":\"delete_planned\",\"ref\":\"REF\"}}\n\
{{\"do\":\"forget_memory\",\"ref\":\"REF\"}} — remove a saved financial memory rule\n\
{{\"do\":\"set_balance\",\"amount\":N}} — the user says how much money they really have right now; corrects the balance\n\
Never invent a ref that is not in ALL_DATA. Expense category IDs: {}. Income category IDs: {}.",
        exp.join(", "),
        inc.join(", ")
    )
}

/// หา tag แบบไม่สนตัวพิมพ์ (tag เป็น ASCII เสมอ) — คืนตำแหน่ง byte ที่ slice บน haystack ตัวเดิมได้เลย
/// ห้ามหาบน to_lowercase() แล้ว slice ของต้นฉบับ: บางตัวอักษร lowercase แล้วยาวขึ้นในหน่วย byte (เช่น İ)
/// ตำแหน่งเลื่อนจน slice ตกขอบ panic หรือตัดผิดตำแหน่ง (worker มี fix_action_tags กันจุดเดียวกันนี้)
fn find_tag(hay: &str, needle: &str) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || n.len() > h.len() { return None; }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].iter().zip(n).all(|(a, b)| a.eq_ignore_ascii_case(b)))
}

/// ดึง `<actions>[...]</actions>` ออกจากคำตอบ → (ข้อความที่เหลือ, รายการที่อ่านได้)
/// อ่านทีละชิ้น ชิ้นไหนผิดรูปแบบก็ข้ามไป ไม่ทำให้ทั้งก้อนพัง
pub fn extract(text: &str) -> (String, Vec<Action>) {
    let Some(start) = find_tag(text, "<actions>") else { return (text.trim().to_string(), vec![]) };
    let body_start = start + "<actions>".len();
    let end = find_tag(&text[body_start..], "</actions>").map(|i| body_start + i);
    let body = &text[body_start..end.unwrap_or(text.len())];
    let rest = format!("{}{}", &text[..start], end.map(|e| &text[e + "</actions>".len()..]).unwrap_or(""));
    let json = body.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    let items: Vec<serde_json::Value> = match serde_json::from_str::<serde_json::Value>(json) {
        Ok(serde_json::Value::Array(v)) => v,
        Ok(v @ serde_json::Value::Object(_)) => vec![v],
        _ => vec![],
    };
    let actions = items.into_iter().filter_map(|v| serde_json::from_value::<Action>(v).ok()).take(8).collect();
    (rest.trim().to_string(), actions)
}

fn money(v: f64) -> Result<f64, &'static str> {
    if !v.is_finite() || v <= 0.0 || v > 10_000_000.0 {
        return Err("amount");
    }
    // ปัดเป็นสตางค์แล้วต้องยังมีค่า ≥ 1 สตางค์ — กันยอดใต้สตางค์ (0.004) ที่มองไม่เห็นในสมุด
    let rounded = (v * 100.0).round() / 100.0;
    if rounded >= 0.01 { Ok(rounded) } else { Err("amount") }
}
fn name(s: &str) -> Result<String, &'static str> {
    let t: String = s.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    if t.is_empty() { Err("name") } else { Ok(t) }
}
fn opt_name(s: Option<String>, max: usize) -> Option<String> {
    s.map(|n| n.trim().chars().filter(|c| !c.is_control()).take(max).collect::<String>())
        .filter(|n| !n.is_empty() && n != "null")
}
fn note(s: Option<String>) -> Option<String> {
    s.map(|n| n.trim().chars().filter(|c| !c.is_control()).take(80).collect::<String>()).filter(|n| !n.is_empty() && n != "null")
}
fn cat(kind: Kind, id: &str) -> String {
    category::find_or_other(kind, id.trim()).id.to_string()
}
fn edit_cat(kind: Option<Kind>, raw: Option<String>) -> Result<Option<String>, &'static str> {
    let Some(raw) = raw else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed == "null" {
        return Ok(None);
    }
    if trimmed.is_empty() {
        return Err("category");
    }
    let found = match kind {
        Some(k) => category::find(k, trimmed),
        None => category::find(Kind::Expense, trimmed).or_else(|| category::find(Kind::Income, trimmed)),
    };
    found.map(|c| Some(c.id.to_string())).ok_or("category")
}
fn day_in(d: NaiveDate, today: NaiveDate, past: i64, future: i64) -> Result<NaiveDate, &'static str> {
    if d >= today - Duration::days(past) && d <= today + Duration::days(future) { Ok(d) } else { Err("date") }
}

/// ตรวจและจัดรูปให้ปลอดภัย: ยอดต้องเป็นบวกไม่เกิน 10 ล้าน หมวดต้องมีจริง (ไม่งั้น = อื่นๆ)
/// วันที่ต้องไม่ไกลเกินเหตุ ชื่อสั้นไม่เกิน 60 ตัวอักษร — ไม่ผ่าน = Err (ทิ้งรายการนั้น)
pub fn check(a: Action, today: NaiveDate) -> Result<Action, &'static str> {
    Ok(match a {
        Action::AddTx { kind, amount, category, note: n, date } => Action::AddTx {
            kind,
            amount: money(amount)?,
            category: cat(kind, &category),
            note: note(n),
            date: Some(day_in(date.unwrap_or(today), today, 366, 0)?),
        },
        Action::EditLastTx { amount, category, note: n } => {
            let amount = amount.map(money).transpose()?;
            let category = edit_cat(None, category)?;
            let n = note(n);
            if amount.is_none() && category.is_none() && n.is_none() {
                return Err("nothing to change");
            }
            Action::EditLastTx { amount, category, note: n }
        }
        Action::DeleteLastTx => Action::DeleteLastTx,
        Action::SetDailyBudget { amount } => Action::SetDailyBudget { amount: amount.map(money).transpose()? },
        Action::SetMonthlyBudget { month, amount } => Action::SetMonthlyBudget {
            month: Some(crate::discipline::month_start(day_in(month.unwrap_or(today), today, 366, 730)?)),
            amount: amount.map(|value| {
                if crate::discipline::valid_monthly_budget(value) { Ok((value * 100.0).round() / 100.0) } else { Err("amount") }
            }).transpose()?,
        },
        Action::SetGoalDate { date } => Action::SetGoalDate { date: date.map(|d| day_in(d, today, 0, 730)).transpose()? },
        Action::SetCategoryLimit { category, amount } => {
            let c = category::find(Kind::Expense, category.trim()).ok_or("category")?.id.to_string();
            Action::SetCategoryLimit { category: c, amount: amount.map(money).transpose()? }
        }
        Action::SetNickname { name: n } => Action::SetNickname { name: name(&n)?.chars().take(30).collect() },
        Action::NoSpend { date } => Action::NoSpend { date: day_in(date, today, 120, 0)? },
        Action::AddRecurring { kind, name: n, amount, day, category } => {
            if !(1..=31).contains(&day) {
                return Err("day");
            }
            Action::AddRecurring { kind, name: name(&n)?.chars().take(40).collect(), amount: money(amount)?, day, category: cat(kind, &category) }
        }
        Action::AddPlanned { name: n, amount, date, category } => Action::AddPlanned {
            name: name(&n)?.chars().take(40).collect(),
            amount: money(amount)?,
            date: day_in(date, today, 0, 730)?,
            category: Some(cat(Kind::Expense, category.as_deref().unwrap_or("other"))),
        },
        Action::AddWish { name: n, price } => Action::AddWish { name: name(&n)?.chars().take(40).collect(), price: money(price)? },
        Action::AddSavingsGoal { name: n, target, deadline } => Action::AddSavingsGoal {
            name: name(&n)?.chars().take(40).collect(),
            target: money(target)?,
            deadline: deadline.map(|d| day_in(d, today, 0, 3650)).transpose()?,
        },
        Action::AddLoan { direction, person, amount, due, paid_for } => Action::AddLoan {
            direction,
            person: name(&person)?.chars().take(40).collect(),
            amount: money(amount)?,
            due: due.map(|d| day_in(d, today, 0, 3650)).transpose()?,
            // จ่ายแทนกันมีความหมายแค่ตอน "เรายืม" (ให้ยืม = เงินออกจากเราอยู่แล้วไม่ว่าจะให้เงินหรือจ่ายแทน)
            paid_for: if direction == LoanDir::Borrow { note(paid_for) } else { None },
        },
        Action::SetMonthlyIncome { amount } => Action::SetMonthlyIncome { amount: money(amount)? },
        Action::SetTheme { theme } => {
            let t = theme.trim().to_lowercase();
            if !["dark", "light", "auto"].contains(&t.as_str()) {
                return Err("theme");
            }
            Action::SetTheme { theme: t }
        }
        Action::SetLang { lang } => {
            let l = lang.trim().to_lowercase();
            if l != "th" && l != "en" {
                return Err("lang");
            }
            Action::SetLang { lang: l }
        }
        Action::Open { screen } => Action::Open { screen },
        Action::EditTx { target, kind, amount, category, note: n, date } => {
            let target = reference(&target)?;
            let amount = amount.map(money).transpose()?;
            let date = date.map(|d| day_in(d, today, 3660, 0)).transpose()?;
            let category = edit_cat(kind, category)?;
            let n = note(n);
            if kind.is_none() && amount.is_none() && category.is_none() && n.is_none() && date.is_none() {
                return Err("nothing to change");
            }
            Action::EditTx { target, kind, amount, category, note: n, date }
        }
        Action::DeleteTx { target } => Action::DeleteTx { target: reference(&target)? },
        Action::RepayLoan { target, amount } => Action::RepayLoan { target: reference(&target)?, amount: amount.map(money).transpose()? },
        Action::DeleteLoan { target } => Action::DeleteLoan { target: reference(&target)? },
        Action::DeleteRecurring { target } => Action::DeleteRecurring { target: reference(&target)? },
        Action::SavingsMove { target, amount } => {
            let a = if amount < 0.0 { -money(-amount)? } else { money(amount)? };
            Action::SavingsMove { target: reference(&target)?, amount: a }
        }
        Action::DeleteSavingsGoal { target } => Action::DeleteSavingsGoal { target: reference(&target)? },
        Action::DecideWish { target, buy } => Action::DecideWish { target: reference(&target)?, buy },
        Action::DeletePlanned { target } => Action::DeletePlanned { target: reference(&target)? },
        Action::SetBalance { amount } => {
            if !amount.is_finite() || amount.abs() > 10_000_000.0 {
                return Err("amount");
            }
            Action::SetBalance { amount: (amount * 100.0).round() / 100.0 }
        }
        Action::EditRecurring { target, kind, name: n, amount, day, category } => {
            let target = reference(&target)?;
            let n = opt_name(n, 40);
            let amount = amount.map(money).transpose()?;
            if let Some(d) = day {
                if !(1..=31).contains(&d) {
                    return Err("day");
                }
            }
            let category = edit_cat(kind, category)?;
            if kind.is_none() && n.is_none() && amount.is_none() && day.is_none() && category.is_none() {
                return Err("nothing to change");
            }
            Action::EditRecurring { target, kind, name: n, amount, day, category }
        }
        Action::EditSavingsGoal { goal_ref, name: n, target, deadline } => {
            let goal_ref = reference(&goal_ref)?;
            let n = opt_name(n, 40);
            let target = target.map(money).transpose()?;
            let deadline = deadline.map(|d| day_in(d, today, 0, 3650)).transpose()?;
            if n.is_none() && target.is_none() && deadline.is_none() {
                return Err("nothing to change");
            }
            Action::EditSavingsGoal { goal_ref, name: n, target, deadline }
        }
        Action::EditLoan { target, person, amount, due, note: n } => {
            let target = reference(&target)?;
            let person = opt_name(person, 40);
            let amount = amount.map(money).transpose()?;
            let due = due.map(|d| day_in(d, today, 0, 3650)).transpose()?;
            let n = note(n);
            if person.is_none() && amount.is_none() && due.is_none() && n.is_none() {
                return Err("nothing to change");
            }
            Action::EditLoan { target, person, amount, due, note: n }
        }
        Action::CompleteSavingsGoal { target, log_expense } => Action::CompleteSavingsGoal {
            target: reference(&target)?,
            log_expense: Some(log_expense.unwrap_or(false)),
        },
        Action::SaveMemory { rule, kind } => {
            let cleaned: String = rule
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(crate::discipline::MAX_MEMORY_LEN)
                .collect();
            if cleaned.is_empty() {
                return Err("memory");
            }
            Action::SaveMemory { rule: cleaned, kind: Some(kind.unwrap_or_default()) }
        }
        Action::ForgetMemory { target } => Action::ForgetMemory { target: reference(&target)? },
        Action::ApplyPlan { title, steps } => {
            let title = name(&title)?;
            if steps.is_empty() || steps.len() > 5 {
                return Err("plan steps");
            }
            let mut checked = Vec::with_capacity(steps.len());
            for step in steps {
                if matches!(step, Action::ApplyPlan { .. }) {
                    return Err("nested plan");
                }
                let s = check(step, today)?;
                if s.destructive() || !s.changes_data() {
                    return Err("unsafe plan step");
                }
                checked.push(s);
            }
            Action::ApplyPlan { title, steps: checked }
        }
    })
}

/// รหัสอ้างอิงที่ AI ส่งมา: ตัวอักษร/ตัวเลข/ขีด 4–40 ตัว (ไม่งั้นทิ้ง)
fn reference(r: &str) -> Result<String, &'static str> {
    let r = r.trim().trim_start_matches('#');
    if (4..=40).contains(&r.chars().count()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(r.to_string())
    } else {
        Err("ref")
    }
}

/// รหัสย่อของสิ่งของในแอป (8 ตัวแรกของ id) — ใช้ใน APP DATA และให้ AI อ้างกลับมา
pub fn short_ref(id: &str) -> String {
    id.chars().take(8).collect()
}

/// หาของจากรหัสย่อ: ต้องเจอ "ตัวเดียว" เท่านั้น (เจอหลายตัว = ไม่แน่ใจ ไม่ทำ)
pub fn resolve<'a, T>(items: &'a [T], target: &str, id: impl Fn(&T) -> &str) -> Option<&'a T> {
    let mut found = items.iter().filter(|x| id(x).starts_with(target) || short_ref(id(x)) == target);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// ตรวจว่างานนี้ปลอดภัยพอที่จะรันอัตโนมัติภายใต้โหมด `AutoSafe` (opt-in) หรือไม่
/// กฎเหล็ก: อนุญาตเฉพาะ `AddTx` รายจ่ายที่มั่นใจสูง (เช่น สลิปผู้รับเดิม) และยอดไม่เกินเพดานที่ผู้ใช้ตั้งไว้
pub fn can_auto_apply(prefs: &crate::discipline::AgentPrefs, action: &Action, confidence_high: bool) -> bool {
    if prefs.tier != crate::discipline::AutonomyTier::AutoSafe || !confidence_high {
        return false;
    }
    match action {
        Action::AddTx { kind: Kind::Expense, amount, .. } => {
            amount.is_finite() && *amount >= 0.01 && *amount <= prefs.auto_max_baht + 0.005
        }
        _ => false,
    }
}

impl Action {
    /// เปลี่ยนข้อมูลไหม (เปิดหน้าเฉยๆ ไม่ต้องยืนยัน)
    pub fn changes_data(&self) -> bool {
        !matches!(self, Action::Open { .. })
    }
    /// ลบ/แก้ของเดิม → การ์ดสีเตือน
    pub fn destructive(&self) -> bool {
        matches!(
            self,
            Action::DeleteLastTx
                | Action::EditLastTx { .. }
                | Action::EditTx { .. }
                | Action::DeleteTx { .. }
                | Action::DeleteLoan { .. }
                | Action::DeleteRecurring { .. }
                | Action::DeleteSavingsGoal { .. }
                | Action::DeletePlanned { .. }
                | Action::ForgetMemory { .. }
                | Action::SetBalance { .. }
                | Action::EditRecurring { .. }
                | Action::EditSavingsGoal { .. }
                | Action::EditLoan { .. }
        )
    }
}

fn baht(v: f64) -> String {
    if !v.is_finite() {
        return "฿0".into();
    }
    let total_satang = (v.abs() * 100.0).round() as i64;
    let whole = total_satang / 100;
    let frac = total_satang % 100;
    let s = whole.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    let sign = if v < 0.0 && total_satang > 0 { "-" } else { "" };
    format!("฿{sign}{out}{}", if frac > 0 { format!(".{frac:02}") } else { String::new() })
}

fn date_th(d: NaiveDate) -> String {
    const M: [&str; 12] = ["ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค."];
    format!("{} {}", chrono::Datelike::day(&d), M[chrono::Datelike::month0(&d) as usize])
}

/// ข้อความบนการ์ดยืนยัน
pub fn describe(a: &Action, th: bool) -> String {
    let d = |x: NaiveDate| if th { date_th(x) } else { x.format("%-d %b").to_string() };
    let c = |k: Kind, id: &str| {
        let c = category::find_or_other(k, id);
        if th { c.th.to_string() } else { c.en.to_string() }
    };
    let c_any = |id: &str| {
        let found = category::find(Kind::Expense, id)
            .or_else(|| category::find(Kind::Income, id))
            .unwrap_or_else(|| category::find_or_other(Kind::Expense, id));
        if th { found.th.to_string() } else { found.en.to_string() }
    };
    match (a, th) {
        (Action::AddTx { kind, amount, category, note, date }, true) => format!(
            "จด{} {} หมวด{}{}{}",
            if *kind == Kind::Income { "รายรับ" } else { "รายจ่าย" },
            baht(*amount),
            c(*kind, category),
            note.as_ref().map(|n| format!(" \"{n}\"")).unwrap_or_default(),
            date.map(|x| format!(" วันที่ {}", d(x))).unwrap_or_default()
        ),
        (Action::AddTx { kind, amount, category, note, date }, false) => format!(
            "Record {} {} in {}{}{}",
            if *kind == Kind::Income { "income" } else { "expense" },
            baht(*amount),
            c(*kind, category),
            note.as_ref().map(|n| format!(" \"{n}\"")).unwrap_or_default(),
            date.map(|x| format!(" on {}", d(x))).unwrap_or_default()
        ),
        (Action::EditLastTx { amount, category, note }, th) => {
            let mut parts = vec![];
            if let Some(a) = amount { parts.push(if th { format!("ยอดเป็น {}", baht(*a)) } else { format!("amount {}", baht(*a)) }); }
            if let Some(k) = category { parts.push(if th { format!("หมวดเป็น {}", c_any(k)) } else { format!("category {}", c_any(k)) }); }
            if let Some(n) = note { parts.push(if th { format!("โน้ตเป็น \"{n}\"") } else { format!("note \"{n}\"") }); }
            if th { format!("แก้รายการล่าสุด: {}", parts.join(", ")) } else { format!("Edit latest entry: {}", parts.join(", ")) }
        }
        (Action::DeleteLastTx, true) => "ลบรายการล่าสุดที่จดไว้".into(),
        (Action::DeleteLastTx, false) => "Delete the latest entry".into(),
        (Action::SetDailyBudget { amount: Some(a) }, true) => format!("ตั้งงบวันละ {}", baht(*a)),
        (Action::SetDailyBudget { amount: None }, true) => "ยกเลิกงบต่อวัน (ให้แอปคิดเอง)".into(),
        (Action::SetDailyBudget { amount: Some(a) }, false) => format!("Set daily budget to {}", baht(*a)),
        (Action::SetDailyBudget { amount: None }, false) => "Remove the daily budget".into(),
        (Action::SetMonthlyBudget { month, amount }, th) => {
            let month = month.map(|d| d.format("%Y-%m").to_string()).unwrap_or_else(|| if th { "เดือนนี้" } else { "this month" }.into());
            match (amount, th) {
                (Some(a), true) => format!("ตั้งงบรวม {month} เป็น {}", baht(*a)),
                (Some(a), false) => format!("Set total budget for {month} to {}", baht(*a)),
                (None, true) => format!("ล้างงบรวม {month}"),
                (None, false) => format!("Remove the total budget for {month}"),
            }
        }
        (Action::SetGoalDate { date: Some(x) }, true) => format!("ตั้งเป้าให้เงินพอใช้ถึง {}", d(*x)),
        (Action::SetGoalDate { date: None }, true) => "ยกเลิกวันเป้าหมาย".into(),
        (Action::SetGoalDate { date: Some(x) }, false) => format!("Make the money last until {}", d(*x)),
        (Action::SetGoalDate { date: None }, false) => "Remove the goal date".into(),
        (Action::SetCategoryLimit { category, amount: Some(a) }, true) => format!("ตั้งงบหมวด{} เดือนละ {}", c(Kind::Expense, category), baht(*a)),
        (Action::SetCategoryLimit { category, amount: None }, true) => format!("ยกเลิกงบหมวด{}", c(Kind::Expense, category)),
        (Action::SetCategoryLimit { category, amount: Some(a) }, false) => format!("Limit {} to {}/month", c(Kind::Expense, category), baht(*a)),
        (Action::SetCategoryLimit { category, amount: None }, false) => format!("Remove the {} limit", c(Kind::Expense, category)),
        (Action::SetNickname { name }, true) => format!("เปลี่ยนชื่อเล่นเป็น \"{name}\""),
        (Action::SetNickname { name }, false) => format!("Change nickname to \"{name}\""),
        (Action::NoSpend { date }, true) => format!("บันทึกว่า {} ไม่ได้ใช้เงิน", d(*date)),
        (Action::NoSpend { date }, false) => format!("Mark {} as a no-spend day", d(*date)),
        (Action::AddRecurring { kind, name, amount, day, .. }, true) => format!("ตั้ง{}ประจำ \"{name}\" {} ทุกวันที่ {day}", if *kind == Kind::Income { "รายรับ" } else { "รายจ่าย" }, baht(*amount)),
        (Action::AddRecurring { kind, name, amount, day, .. }, false) => format!("Add monthly {} \"{name}\" {} on day {day}", if *kind == Kind::Income { "income" } else { "expense" }, baht(*amount)),
        (Action::AddPlanned { name, amount, date, .. }, true) => format!("เพิ่มรายจ่ายล่วงหน้า \"{name}\" {} วันที่ {}", baht(*amount), d(*date)),
        (Action::AddPlanned { name, amount, date, .. }, false) => format!("Plan \"{name}\" {} on {}", baht(*amount), d(*date)),
        (Action::AddWish { name, price }, true) => format!("ใส่ \"{name}\" {} ไว้ในพักก่อนซื้อ", baht(*price)),
        (Action::AddWish { name, price }, false) => format!("Park \"{name}\" ({}) in the wishlist", baht(*price)),
        (Action::AddSavingsGoal { name, target, deadline }, true) => format!("ตั้งเป้าออม \"{name}\" {}{}", baht(*target), deadline.map(|x| format!(" ภายใน {}", d(x))).unwrap_or_default()),
        (Action::AddSavingsGoal { name, target, deadline }, false) => format!("Savings goal \"{name}\" {}{}", baht(*target), deadline.map(|x| format!(" by {}", d(x))).unwrap_or_default()),
        (Action::AddLoan { direction, person, amount, due, paid_for }, true) => format!("จด{} {} {}{}{}", if *direction == LoanDir::Lend { "ให้ยืม:" } else { "ยืมจาก" }, person, baht(*amount), due.map(|x| format!(" นัดคืน {}", d(x))).unwrap_or_default(), paid_for.as_ref().map(|w| format!(" (เขาจ่ายค่า{w}ให้ → จดเป็นรายจ่ายด้วย)")).unwrap_or_default()),
        (Action::AddLoan { direction, person, amount, due, paid_for }, false) => format!("{} {} {}{}{}", if *direction == LoanDir::Lend { "Lent to" } else { "Borrowed from" }, person, baht(*amount), due.map(|x| format!(", due {}", d(x))).unwrap_or_default(), paid_for.as_ref().map(|w| format!(" (they paid for {w} → also logged as spending)")).unwrap_or_default()),
        (Action::SetMonthlyIncome { amount }, true) => format!("ตั้งรายได้ต่อเดือนประมาณ {}", baht(*amount)),
        (Action::SetMonthlyIncome { amount }, false) => format!("Set monthly income to about {}", baht(*amount)),
        (Action::SetTheme { theme }, true) => format!("เปลี่ยนธีมเป็น{}", match theme.as_str() { "dark" => "โหมดมืด", "light" => "โหมดสว่าง", _ => "ตามเครื่อง" }),
        (Action::SetTheme { theme }, false) => format!("Switch to {} theme", theme),
        (Action::SetLang { lang }, true) => format!("เปลี่ยนภาษาเป็น{}", if lang == "en" { "อังกฤษ" } else { "ไทย" }),
        (Action::SetLang { lang }, false) => format!("Switch language to {}", if lang == "en" { "English" } else { "Thai" }),
        (Action::EditTx { kind, amount, category, note, date, .. }, th) => {
            let mut parts = vec![];
            if let Some(k) = kind { parts.push(match (k, th) { (Kind::Income, true) => "เป็นรายรับ".to_string(), (Kind::Expense, true) => "เป็นรายจ่าย".into(), (Kind::Income, false) => "make it income".into(), (Kind::Expense, false) => "make it an expense".into() }); }
            if let Some(a) = amount { parts.push(if th { format!("ยอดเป็น {}", baht(*a)) } else { format!("amount {}", baht(*a)) }); }
            if let Some(k) = category {
                let label = kind.map_or_else(|| c_any(k), |kk| c(kk, k));
                parts.push(if th { format!("หมวดเป็น {label}") } else { format!("category {label}") });
            }
            if let Some(n) = note { parts.push(if th { format!("โน้ตเป็น \"{n}\"") } else { format!("note \"{n}\"") }); }
            if let Some(x) = date { parts.push(if th { format!("วันที่เป็น {}", d(*x)) } else { format!("date {}", d(*x)) }); }
            if th { format!("แก้รายการ: {}", parts.join(", ")) } else { format!("Edit entry: {}", parts.join(", ")) }
        }
        (Action::DeleteTx { .. }, true) => "ลบรายการ".into(),
        (Action::DeleteTx { .. }, false) => "Delete entry".into(),
        (Action::RepayLoan { amount: Some(a), .. }, true) => format!("บันทึกการคืนเงิน {}", baht(*a)),
        (Action::RepayLoan { amount: None, .. }, true) => "บันทึกว่าคืนครบแล้ว".into(),
        (Action::RepayLoan { amount: Some(a), .. }, false) => format!("Record a {} repayment", baht(*a)),
        (Action::RepayLoan { amount: None, .. }, false) => "Mark as fully repaid".into(),
        (Action::DeleteLoan { .. }, true) => "ลบรายการยืม/ให้ยืม".into(),
        (Action::DeleteLoan { .. }, false) => "Delete loan".into(),
        (Action::DeleteRecurring { .. }, true) => "เลิกรายการประจำ (ที่ลงไปแล้วยังอยู่)".into(),
        (Action::DeleteRecurring { .. }, false) => "Stop recurring item (past entries stay)".into(),
        (Action::SavingsMove { amount, .. }, true) if *amount >= 0.0 => format!("หยอดเป้าออม {}", baht(*amount)),
        (Action::SavingsMove { amount, .. }, true) => format!("ถอนจากเป้าออม {}", baht(-*amount)),
        (Action::SavingsMove { amount, .. }, false) if *amount >= 0.0 => format!("Add {} to savings goal", baht(*amount)),
        (Action::SavingsMove { amount, .. }, false) => format!("Take {} out of savings goal", baht(-*amount)),
        (Action::DeleteSavingsGoal { .. }, true) => "ลบเป้าออม (เงินที่ออมกลับเข้ามือ)".into(),
        (Action::DeleteSavingsGoal { .. }, false) => "Delete savings goal (money returns to balance)".into(),
        (Action::DecideWish { buy: true, .. }, true) => "ตัดสินใจซื้อ (จดเป็นรายจ่าย)".into(),
        (Action::DecideWish { buy: false, .. }, true) => "ตัดสินใจไม่ซื้อ".into(),
        (Action::DecideWish { buy: true, .. }, false) => "Buy it (records the expense)".into(),
        (Action::DecideWish { buy: false, .. }, false) => "Decide not to buy".into(),
        (Action::DeletePlanned { .. }, true) => "ลบรายจ่ายล่วงหน้า".into(),
        (Action::DeletePlanned { .. }, false) => "Delete planned expense".into(),
        (Action::SetBalance { amount }, true) => format!("ปรับเงินในมือตอนนี้เป็น {}", baht(*amount)),
        (Action::SetBalance { amount }, false) => format!("Set money on hand to {}", baht(*amount)),
        (Action::EditRecurring { kind, name, amount, day, category, .. }, th) => {
            let mut parts = vec![];
            if let Some(k) = kind { parts.push(match (k, th) { (Kind::Income, true) => "เป็นรายรับ".to_string(), (Kind::Expense, true) => "เป็นรายจ่าย".into(), (Kind::Income, false) => "make it income".into(), (Kind::Expense, false) => "make it an expense".into() }); }
            if let Some(n) = name { parts.push(if th { format!("ชื่อเป็น \"{n}\"") } else { format!("name \"{n}\"") }); }
            if let Some(a) = amount { parts.push(if th { format!("ยอดเป็น {}", baht(*a)) } else { format!("amount {}", baht(*a)) }); }
            if let Some(x) = day { parts.push(if th { format!("ทุกวันที่ {x}") } else { format!("day {x}") }); }
            if let Some(k) = category { let kk = kind.unwrap_or(Kind::Expense); parts.push(if th { format!("หมวดเป็น {}", c(kk, k)) } else { format!("category {}", c(kk, k)) }); }
            if th { format!("แก้รายการประจำ: {}", parts.join(", ")) } else { format!("Edit recurring: {}", parts.join(", ")) }
        }
        (Action::EditSavingsGoal { name, target, deadline, .. }, th) => {
            let mut parts = vec![];
            if let Some(n) = name { parts.push(if th { format!("ชื่อเป็น \"{n}\"") } else { format!("name \"{n}\"") }); }
            if let Some(t) = target { parts.push(if th { format!("เป้าเป็น {}", baht(*t)) } else { format!("target {}", baht(*t)) }); }
            if let Some(x) = deadline { parts.push(if th { format!("ภายใน {}", d(*x)) } else { format!("by {}", d(*x)) }); }
            if th { format!("แก้เป้าออม: {}", parts.join(", ")) } else { format!("Edit savings goal: {}", parts.join(", ")) }
        }
        (Action::EditLoan { person, amount, due, note, .. }, th) => {
            let mut parts = vec![];
            if let Some(p) = person { parts.push(if th { format!("ชื่อเป็น {p}") } else { format!("person {p}") }); }
            if let Some(a) = amount { parts.push(if th { format!("ยอดเป็น {}", baht(*a)) } else { format!("amount {}", baht(*a)) }); }
            if let Some(x) = due { parts.push(if th { format!("นัดคืน {}", d(*x)) } else { format!("due {}", d(*x)) }); }
            if let Some(n) = note { parts.push(if th { format!("โน้ตเป็น \"{n}\"") } else { format!("note \"{n}\"") }); }
            if th { format!("แก้รายการยืม/ให้ยืม: {}", parts.join(", ")) } else { format!("Edit loan: {}", parts.join(", ")) }
        }
        (Action::CompleteSavingsGoal { log_expense: Some(true), .. }, true) => "ปิดเป้าออมและจดเป็นรายจ่ายตามยอดที่ออมไว้".into(),
        (Action::CompleteSavingsGoal { log_expense: Some(true), .. }, false) => "Complete savings goal and log saved amount as expense".into(),
        (Action::CompleteSavingsGoal { .. }, true) => "ปิดเป้าออม (เงินที่ออมกลับเข้ามือ)".into(),
        (Action::CompleteSavingsGoal { .. }, false) => "Complete savings goal (return saved cash to balance)".into(),
        (Action::SaveMemory { rule, .. }, true) => format!("จำกฎการเงิน: \"{rule}\""),
        (Action::SaveMemory { rule, .. }, false) => format!("Remember rule: \"{rule}\""),
        (Action::ForgetMemory { .. }, true) => "ลืมกฎการเงินที่บันทึกไว้".into(),
        (Action::ForgetMemory { .. }, false) => "Forget saved financial rule".into(),
        (Action::ApplyPlan { title, steps }, true) => {
            let list: Vec<String> = steps.iter().map(|s| describe(s, true)).collect();
            format!("ใช้แผน \"{title}\" ({} ขั้น): {}", steps.len(), list.join(" + "))
        }
        (Action::ApplyPlan { title, steps }, false) => {
            let list: Vec<String> = steps.iter().map(|s| describe(s, false)).collect();
            format!("Apply plan \"{title}\" ({} steps): {}", steps.len(), list.join(" + "))
        }
        (Action::Open { screen }, th) => {
            let (t, e) = match screen {
                Screen::Home => ("หน้าแรก", "Home"),
                Screen::Add => ("หน้าจด", "Add"),
                Screen::Stats => ("สถิติ", "Stats"),
                Screen::History => ("ประวัติ", "History"),
                Screen::Settings => ("ตั้งค่า", "Settings"),
                Screen::Recurring => ("รายการประจำ", "Recurring"),
                Screen::Loans => ("ยืม/ให้ยืม", "Loans"),
                Screen::Scan => ("สแกนใบเสร็จ", "Scan"),
                Screen::Habits => ("วินัยการเงิน", "Habits"),
                Screen::Savings => ("เป้าออม", "Savings"),
                Screen::Wishlist => ("พักก่อนซื้อ", "Wishlist"),
            };
            if th { format!("เปิดหน้า{t}") } else { format!("Open {e}") }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn pulls_actions_out_of_a_reply() {
        let r = "เตรียมให้แล้วค่ะ กดยืนยันได้เลย\n<actions>[{\"do\":\"set_daily_budget\",\"amount\":150},{\"do\":\"add_tx\",\"kind\":\"expense\",\"amount\":45,\"category\":\"drink\",\"note\":\"ชานม\",\"date\":null},{\"do\":\"hack_the_planet\"}]</actions>";
        let (text, acts) = extract(r);
        assert_eq!(text, "เตรียมให้แล้วค่ะ กดยืนยันได้เลย");
        assert_eq!(acts.len(), 2, "{acts:?}"); // ชิ้นที่ไม่รู้จักถูกทิ้ง
        assert_eq!(acts[0], Action::SetDailyBudget { amount: Some(150.0) });
        // ไม่มีบล็อก → ข้อความเดิม ไม่มีงาน
        assert_eq!(extract("สวัสดีค่ะ"), ("สวัสดีค่ะ".into(), vec![]));
        // ปิดแท็กไม่ครบก็ยังอ่านได้ และไม่โชว์ JSON ให้ผู้ใช้เห็น
        let (t, a) = extract("ok <actions>[{\"do\":\"open\",\"screen\":\"wishlist\"}]");
        assert_eq!((t.as_str(), a.len()), ("ok", 1));
    }

    #[test]
    fn extracts_actions_even_when_lowercase_shifts_bytes() {
        // to_lowercase() ทำให้ตำแหน่ง byte เลื่อน (İ → 3 byte) แล้ว slice ต้นฉบับตกขอบ panic
        // เคยทำคำขอแชตทั้งคำขอ 500 — ต้องหา tag บนสตริงจริงเสมอ
        let (text, acts) = extract("İ<actions>[{\"do\":\"open\",\"screen\":\"home\"}]</actions>");
        assert_eq!(text, "İ");
        assert_eq!(acts.len(), 1);
        // ตัวพิมพ์ใหญ่ปนก็ยังจับได้ + ข้อความหน้า/หลังบล็อกครบ
        let (t, a) = extract("จัดให้ค่ะ <ACTIONS>[{\"do\":\"open\",\"screen\":\"home\"}]</ACTIONS>ขอบคุณค่ะ");
        assert_eq!(t, "จัดให้ค่ะ ขอบคุณค่ะ");
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn checks_every_field_strictly() {
        let today = d("2026-11-17");
        // ยอดติดลบ / มหาศาล / วันที่อนาคต → ไม่ผ่าน
        assert!(check(Action::AddTx { kind: Kind::Expense, amount: -5.0, category: "food".into(), note: None, date: None }, today).is_err());
        assert!(check(Action::AddTx { kind: Kind::Expense, amount: 1e9, category: "food".into(), note: None, date: None }, today).is_err());
        assert!(check(Action::AddTx { kind: Kind::Expense, amount: 50.0, category: "food".into(), note: None, date: Some(d("2026-11-20")) }, today).is_err());
        // หมวดมั่ว → อื่นๆ, วันที่ว่าง → วันนี้, โน้ตยาวถูกตัด
        let ok = check(Action::AddTx { kind: Kind::Expense, amount: 45.456, category: "boba".into(), note: Some("ช".repeat(200)), date: None }, today).unwrap();
        match ok {
            Action::AddTx { amount, category, note, date, .. } => {
                assert_eq!((amount, category.as_str(), date), (45.46, "other", Some(today)));
                assert_eq!(note.unwrap().chars().count(), 80);
            }
            _ => unreachable!(),
        }
        assert!(check(Action::AddRecurring { kind: Kind::Income, name: "แม่ให้".into(), amount: 2000.0, day: 40, category: "salary".into() }, today).is_err());
        assert!(check(Action::SetCategoryLimit { category: "nope".into(), amount: Some(500.0) }, today).is_err());
        assert!(check(Action::SetTheme { theme: "neon".into() }, today).is_err());
        assert!(check(Action::EditLastTx { amount: None, category: None, note: None }, today).is_err());
        assert!(check(Action::SetGoalDate { date: Some(d("2026-11-30")) }, today).is_ok());
    }

    #[test]
    fn monthly_action_pins_calendar_month_and_rejects_invalid_limits() {
        let today = d("2026-11-23");
        let action = Action::SetMonthlyBudget { month: None, amount: Some(3500.255) };
        assert_eq!(check(action, today).unwrap(), Action::SetMonthlyBudget { month: Some(d("2026-11-01")), amount: Some(3500.26) });
        assert!(check(Action::SetMonthlyBudget { month: None, amount: Some(0.0) }, today).is_err());
    }

    #[test]
    fn references_existing_items_safely() {
        let today = d("2026-11-17");
        let a: Action = serde_json::from_str(r#"{"do":"delete_tx","ref":"a1b2c3d4"}"#).unwrap();
        assert_eq!(check(a, today).unwrap(), Action::DeleteTx { target: "a1b2c3d4".into() });
        // ref แปลกๆ (โค้ด/ช่องว่าง) → ทิ้ง
        assert!(check(Action::DeleteTx { target: "a1; drop".into() }, today).is_err());
        assert!(check(Action::EditTx { target: "a1b2c3d4".into(), kind: None, amount: None, category: None, note: None, date: None }, today).is_err());
        assert!(check(Action::SavingsMove { target: "g1234567".into(), amount: -200.0 }, today).is_ok());
        assert!(check(Action::SetBalance { amount: 0.0 }, today).is_ok());
        // หาของจากรหัสย่อ ต้องเจอตัวเดียว
        let ids = vec!["a1b2c3d4-0000".to_string(), "a1b2ffff-0000".to_string()];
        assert_eq!(resolve(&ids, "a1b2c3d4", |s| s.as_str()).map(|s| s.as_str()), Some("a1b2c3d4-0000"));
        assert!(resolve(&ids, "a1b2", |s| s.as_str()).is_none());
        assert!(Action::DeleteTx { target: "x".into() }.destructive());
    }

    #[test]
    fn describes_actions_for_the_confirm_card() {
        assert_eq!(describe(&Action::SetDailyBudget { amount: Some(150.0) }, true), "ตั้งงบวันละ ฿150");
        assert_eq!(
            describe(&Action::AddTx { kind: Kind::Expense, amount: 1250.5, category: "food".into(), note: Some("ชาบู".into()), date: None }, true),
            "จดรายจ่าย ฿1,250.50 หมวดอาหาร \"ชาบู\""
        );
        assert!(!Action::Open { screen: Screen::Stats }.changes_data());
        assert!(Action::DeleteLastTx.destructive());
        assert!(catalog(d("2026-11-17")).contains("drink"));
    }

    #[test]
    fn edits_recurring_goals_and_loans_and_extracts_up_to_8_actions() {
        let today = d("2026-11-17");
        let r: Action = serde_json::from_str(r#"{"do":"edit_recurring","ref":"r2bb0000","amount":399,"day":10}"#).unwrap();
        let r_checked = check(r, today).unwrap();
        assert!(r_checked.destructive());
        assert_eq!(describe(&r_checked, true), "แก้รายการประจำ: ยอดเป็น ฿399, ทุกวันที่ 10");

        let g: Action = serde_json::from_str(r#"{"do":"edit_savings_goal","ref":"g7ee0000","target":2000}"#).unwrap();
        let g_checked = check(g, today).unwrap();
        assert!(g_checked.destructive());
        assert_eq!(describe(&g_checked, false), "Edit savings goal: target ฿2,000");

        let l: Action = serde_json::from_str(r#"{"do":"edit_loan","ref":"q1cc0000","amount":350,"due":"2026-11-30"}"#).unwrap();
        let l_checked = check(l, today).unwrap();
        assert!(l_checked.destructive());
        assert!(describe(&l_checked, true).contains("฿350"));

        assert!(check(Action::EditRecurring { target: "r2bb0000".into(), kind: None, name: Some("null".into()), amount: None, day: None, category: None }, today).is_err());
        assert!(check(Action::EditSavingsGoal { goal_ref: "g7ee0000".into(), name: None, target: None, deadline: None }, today).is_err());
        assert!(check(Action::EditLoan { target: "q1cc0000".into(), person: None, amount: None, due: None, note: None }, today).is_err());

        let eight = (1..=10).map(|i| format!(r#"{{"do":"add_tx","kind":"expense","amount":{i},"category":"food"}}"#)).collect::<Vec<_>>().join(",");
        let (_, acts) = extract(&format!("<actions>[{eight}]</actions>"));
        assert_eq!(acts.len(), 8);
    }

    #[test]
    fn validates_apply_plan_memory_complete_goal_and_autonomy_gate() {
        use crate::discipline::{AgentPrefs, AutonomyTier, MemoryKind};
        let today = d("2026-11-17");
        // ApplyPlan valid bundle
        let ok_plan = Action::ApplyPlan {
            title: "แผนวันเงินเดือนออก".into(),
            steps: vec![
                Action::SavingsMove { target: "g1234567".into(), amount: 1000.0 },
                Action::SetDailyBudget { amount: Some(200.0) },
            ],
        };
        let checked = check(ok_plan, today).unwrap();
        assert!(describe(&checked, true).contains("แผนวันเงินเดือนออก"));
        // Reject destructive or nested step inside ApplyPlan
        let bad_destructive = Action::ApplyPlan {
            title: "bad".into(),
            steps: vec![Action::DeleteLastTx],
        };
        assert!(check(bad_destructive, today).is_err());
        let bad_nested = Action::ApplyPlan {
            title: "nested".into(),
            steps: vec![Action::ApplyPlan { title: "inner".into(), steps: vec![Action::SetDailyBudget { amount: Some(100.0) }] }],
        };
        assert!(check(bad_nested, today).is_err());

        // Memory + CompleteSavingsGoal
        let mem = check(Action::SaveMemory { rule: "ห้ามแตะเงินฉุกเฉิน 5,000".into(), kind: Some(MemoryKind::Constraint) }, today).unwrap();
        assert!(describe(&mem, true).contains("ห้ามแตะเงินฉุกเฉิน"));
        assert!(check(Action::ForgetMemory { target: "m1234567".into() }, today).unwrap().destructive());
        assert!(check(Action::CompleteSavingsGoal { target: "g1234567".into(), log_expense: Some(true) }, today).is_ok());

        // Autonomy gate: default ConfirmAll never auto-applies; AutoSafe allows only high-confidence expense <= cap
        let small = Action::AddTx { kind: Kind::Expense, amount: 65.0, category: "drink".into(), note: Some("กาแฟ".into()), date: Some(today) };
        let big = Action::AddTx { kind: Kind::Expense, amount: 500.0, category: "shopping".into(), note: None, date: Some(today) };
        assert!(!can_auto_apply(&AgentPrefs::default(), &small, true));
        let auto = AgentPrefs { tier: AutonomyTier::AutoSafe, auto_max_baht: 100.0, proactive: true, ..Default::default() };
        assert!(can_auto_apply(&auto, &small, true));
        assert!(!can_auto_apply(&auto, &small, false));
        assert!(!can_auto_apply(&auto, &big, true));
        assert!(!can_auto_apply(&auto, &Action::DeleteLastTx, true));
    }
}
