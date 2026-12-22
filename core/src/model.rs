//! โครงสร้างข้อมูลหลัก ใช้ร่วมกันทั้งหน้าเว็บและ Worker
//! (หน้าตาตรงกับตารางใน supabase/schema.sql)

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

/// ช่วงวันที่ที่ยอมรับได้ (กัน DoS ลูปหลายล้านวันหรือปีสุดขั้วจากข้อมูลผิดปกติ)
pub fn valid_date(d: NaiveDate) -> bool {
    (2000..=2100).contains(&d.year())
}

/// ประเภทรายการ: รายจ่าย หรือ รายรับ
/// `rename_all = "lowercase"` ทำให้ใน JSON เป็น "expense" / "income"
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Expense,
    Income,
}

/// หนึ่งรายการที่บันทึกไว้แล้ว (อ่านกลับมาจากฐานข้อมูล)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tx {
    pub id: String,
    pub kind: Kind,
    pub amount: f64,
    pub category: String,
    /// โน้ตสั้นๆ เช่น "ข้าวมันไก่" — ไม่ใส่ก็ได้
    #[serde(default)]
    pub note: Option<String>,
    /// วันที่ของรายการ (ไม่มีเวลา) รูปแบบ "2026-11-12"
    pub date: NaiveDate,
    #[serde(default)]
    pub created_at: Option<String>,
    /// มีค่าถ้าแอปลงให้อัตโนมัติจากรายการประจำ เช่น "rec:<id>:2026-11"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_key: Option<String>,
}

impl Tx {
    /// รายการที่ลงอัตโนมัติจากรายรับ/รายจ่ายประจำ
    /// (ไม่นับในค่าเฉลี่ยรายวัน เพราะแอปหักล่วงหน้าตามวันจ่ายอยู่แล้ว ไม่งั้นจะนับซ้ำ)
    pub fn is_auto(&self) -> bool {
        self.source_key.as_deref().is_some_and(|k| k.starts_with("rec:"))
    }
}

/// ข้อมูลที่หน้าเว็บส่งมาตอน "เพิ่มรายการใหม่" (ยังไม่มี id)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewTx {
    pub kind: Kind,
    pub amount: f64,
    pub category: String,
    #[serde(default)]
    pub note: Option<String>,
    pub date: NaiveDate,
}

/// การตั้งค่าของผู้ใช้หนึ่งคน (หนึ่งแถวต่อคน)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Profile {
    /// ยอดตั้งต้น: เงินคงเหลือ = start_balance + รายรับทั้งหมด − รายจ่ายทั้งหมด
    #[serde(default)]
    pub start_balance: f64,
    /// อยากให้เงินพอใช้ถึงวันไหน (เช่นวันเงินเดือนออก)
    #[serde(default)]
    pub goal_date: Option<NaiveDate>,
    /// งบต่อวันที่ตั้งเอง (ไม่ใส่ = ให้แอปคิดจากเป้าหมาย/การใช้จริง)
    #[serde(default)]
    pub daily_budget: Option<f64>,
    #[serde(default)]
    pub nickname: Option<String>,
    /// "th" หรือ "en"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// ส่งอีเมลเตือนนัดคืนเงินไหม (ไม่ระบุ = ส่ง)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_reminders: Option<bool>,
    /// สตรีค งบรายหมวด ชาเลนจ์ เป้าออม รายการอยากได้ (ดู discipline.rs)
    #[serde(default)]
    pub discipline: crate::discipline::Discipline,
    /// เวลาแก้ไขล่าสุดจากเซิร์ฟเวอร์ (ใช้ตรวจ Optimistic Lock กัน 2 เครื่องเขียนทับกัน)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// ตรวจข้อมูลก่อนบันทึก — Worker เรียกใช้เพื่อไม่ให้ข้อมูลเพี้ยนเข้าฐานข้อมูล
pub fn validate_new_tx(tx: &NewTx) -> Result<(), &'static str> {
    if !tx.amount.is_finite() || tx.amount <= 0.0 {
        return Err("amount must be greater than 0");
    }
    if tx.amount > 10_000_000.0 {
        return Err("amount is too large");
    }
    if !valid_date(tx.date) {
        return Err("invalid date");
    }
    if crate::category::find(tx.kind, &tx.category).is_none() {
        return Err("unknown category");
    }
    if let Some(n) = &tx.note {
        if n.chars().count() > 80 {
            return Err("note is too long (max 80)");
        }
    }
    Ok(())
}

/// ตรวจการตั้งค่า
pub fn validate_profile(p: &Profile) -> Result<(), &'static str> {
    if !p.start_balance.is_finite() || p.start_balance.abs() > 1_000_000_000.0 {
        return Err("invalid balance");
    }
    if p.goal_date.is_some_and(|d| !valid_date(d)) {
        return Err("invalid goal date");
    }
    if let Some(b) = p.daily_budget {
        if !b.is_finite() || b <= 0.0 || b > 10_000_000.0 {
            return Err("invalid daily budget");
        }
    }
    if let Some(n) = &p.nickname {
        if n.chars().count() > 30 {
            return Err("nickname is too long");
        }
    }
    if let Some(l) = &p.lang {
        if l != "th" && l != "en" {
            return Err("lang must be th or en");
        }
    }
    if let Some(ts) = &p.updated_at {
        if ts.len() > 64 {
            return Err("invalid updated_at");
        }
    }
    crate::discipline::validate(&p.discipline)
}
// ───────────────────────── รายการประจำ (รับ/จ่าย) ─────────────────────────

/// รายการที่เกิดทุกเดือน เช่น เงินเดือนวันที่ 25 (รับ), ค่าหอวันที่ 5 (จ่าย)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recurring {
    pub id: String,
    /// รายรับ หรือ รายจ่าย — ข้อมูลเก่าที่ไม่มีช่องนี้ถือเป็นรายรับ
    #[serde(default = "income")]
    pub kind: Kind,
    pub name: String,
    pub amount: f64,
    /// วันที่ในเดือน 1–31 (ถ้าเดือนนั้นไม่มีวันที่ 31 จะใช้วันสุดท้ายของเดือนแทน)
    pub day: u32,
    pub category: String,
    /// เริ่มนับตั้งแต่วันไหน (กันไม่ให้ย้อนลงรายการของเดือนก่อนๆ)
    pub start_date: NaiveDate,
    #[serde(default = "yes")]
    pub active: bool,
    /// ลงรายรับให้ถึงวันไหนแล้ว — ถ้าผู้ใช้ลบรายการที่ลงอัตโนมัติ จะไม่ลงซ้ำ
    #[serde(default)]
    pub last_posted: Option<NaiveDate>,
}

fn yes() -> bool {
    true
}
fn income() -> Kind {
    Kind::Income
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewRecurring {
    #[serde(default = "income")]
    pub kind: Kind,
    pub name: String,
    pub amount: f64,
    pub day: u32,
    pub category: String,
    pub start_date: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecurringUpdate {
    pub kind: Kind,
    pub name: String,
    pub amount: f64,
    pub day: u32,
    pub category: String,
}

fn validate_recurring_fields(kind: Kind, name: &str, amount: f64, day: u32, category: &str) -> Result<(), &'static str> {
    if !amount.is_finite() || amount <= 0.0 || amount > 100_000_000.0 {
        return Err("invalid amount");
    }
    if !(1..=31).contains(&day) {
        return Err("day must be 1-31");
    }
    let n = name.trim().chars().count();
    if n == 0 || n > 40 {
        return Err("name must be 1-40 characters");
    }
    if crate::category::find(kind, category).is_none() {
        return Err("unknown category");
    }
    Ok(())
}

pub fn validate_recurring(r: &NewRecurring) -> Result<(), &'static str> {
    if !valid_date(r.start_date) {
        return Err("invalid start date");
    }
    validate_recurring_fields(r.kind, &r.name, r.amount, r.day, &r.category)
}

pub fn validate_recurring_update(u: &RecurringUpdate) -> Result<(), &'static str> {
    validate_recurring_fields(u.kind, &u.name, u.amount, u.day, &u.category)
}

// ───────────────────────── ยืม / ให้ยืม ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoanDir {
    /// เรายืมเขามา → ได้เงินสดเพิ่ม แต่ต้องคืน
    Borrow,
    /// เราให้เขายืม → เงินสดลด แต่จะได้คืน
    Lend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loan {
    pub id: String,
    pub direction: LoanDir,
    pub person: String,
    pub amount: f64,
    /// คืนแล้วเท่าไหร่ (คืนทีละส่วนได้)
    #[serde(default)]
    pub paid: f64,
    pub date: NaiveDate,
    #[serde(default)]
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub settled: bool,
}

impl Loan {
    /// ยอดที่ยังค้างอยู่
    pub fn outstanding(&self) -> f64 {
        (self.amount - self.paid).max(0.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewLoan {
    pub direction: LoanDir,
    pub person: String,
    pub amount: f64,
    pub date: NaiveDate,
    #[serde(default)]
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub note: Option<String>,
}

pub fn validate_loan(l: &NewLoan) -> Result<(), &'static str> {
    if !l.amount.is_finite() || l.amount <= 0.0 || l.amount > 100_000_000.0 {
        return Err("invalid amount");
    }
    if !valid_date(l.date) || l.due_date.is_some_and(|d| !valid_date(d)) {
        return Err("invalid date");
    }
    let n = l.person.trim().chars().count();
    if n == 0 || n > 40 {
        return Err("name must be 1-40 characters");
    }
    if l.note.as_deref().is_some_and(|s| s.chars().count() > 80) {
        return Err("note is too long (max 80)");
    }
    if l.due_date.is_some_and(|d| d < l.date) {
        return Err("due date is before loan date");
    }
    Ok(())
}

/// ยืมแบบ "เขาจ่ายค่าของให้แทน" (ไม่ได้เงินสดมา) → ต้องจดรายจ่ายคู่กัน
/// เพราะการยืมนับเป็นเงินเข้า (+) ถ้าไม่จดรายจ่าย (−) ยอดเงินจะเพิ่มขึ้นเองทั้งที่ไม่มีเงินเข้ามาจริง
/// พอคืนเงินภายหลัง ยอดค่อยลดตอนนั้น (ถูกต้อง: เงินออกจริงวันที่คืน)
pub fn paid_for_expense(loan: &NewLoan, what: &str, category: String) -> Option<NewTx> {
    let what = what.trim();
    (loan.direction == LoanDir::Borrow && !what.is_empty()).then(|| NewTx {
        kind: Kind::Expense,
        amount: loan.amount,
        category,
        note: Some(format!("{what} ({} จ่ายให้ก่อน)", loan.person).chars().take(80).collect()),
        date: loan.date,
    })
}

/// บันทึกการคืนเงิน: ยอดที่คืนรวมทั้งหมด (ไม่ใช่ส่วนต่าง) เพื่อให้ส่งซ้ำได้ไม่เพี้ยน
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoanUpdate {
    pub paid: f64,
    pub settled: bool,
}

/// แก้ไขข้อมูลรายการยืม/ให้ยืม (ชื่อคน ยอด นัดคืน โน้ต)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoanEdit {
    pub person: String,
    pub amount: f64,
    #[serde(default)]
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub note: Option<String>,
}

pub fn validate_loan_edit(e: &LoanEdit) -> Result<(), &'static str> {
    if !e.amount.is_finite() || e.amount <= 0.0 || e.amount > 100_000_000.0 {
        return Err("invalid amount");
    }
    let n = e.person.trim().chars().count();
    if n == 0 || n > 40 {
        return Err("name must be 1-40 characters");
    }
    if e.note.as_deref().is_some_and(|s| s.chars().count() > 80) {
        return Err("note is too long (max 80)");
    }
    Ok(())
}

// ───────────────────────── สแกนใบเสร็จ ─────────────────────────

/// ผลที่ AI อ่านได้จากใบเสร็จหนึ่งใบ (ผู้ใช้แก้ได้ก่อนบันทึก)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReceiptGuess {
    #[serde(default)]
    pub merchant: Option<String>,
    #[serde(default)]
    pub total: Option<f64>,
    #[serde(default)]
    pub date: Option<NaiveDate>,
    #[serde(default)]
    pub category: Option<String>,
    /// ชนิดสลิป: "expense" (ซื้อของ/จ่ายร้าน), "transfer_person" (โอนให้บุคคล), "self_transfer" (โอนเข้าบัญชีตัวเอง/ออม)
    #[serde(default)]
    pub slip_kind: Option<String>,
    /// บันทึกช่วยจำบนสลิป (ถ้ามี)
    #[serde(default)]
    pub memo: Option<String>,
    /// เลขบัญชี/พร้อมเพย์ผู้รับที่ถูกปิดบางส่วน (เช่น "xxx-x-x1234-x") — ใช้เป็นลายนิ้วมือร้านค้า
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// ชื่อหรือรหัสธนาคารผู้รับ (เช่น "KBank", "SCB", "PromptPay")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
    /// เลขที่อ้างอิงสลิป (transRef จาก MiniQR หรือ OCR) — ใช้กันจดซ้ำแบบแม่นยำ 100%
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}
