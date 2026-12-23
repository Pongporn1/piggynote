//! การวางแผนล่วงหน้า: รายรับประจำ, ยืม/ให้ยืม, จำลองเงินในอนาคต (คำแนะนำว่าควรลดอะไรย้ายไปอยู่ coach.rs)
//!
//! ต่อยอดจาก budget.rs — budget.rs ดู "อดีต" (ใช้ไปเท่าไหร่) ส่วนไฟล์นี้ดู "อนาคต"

use crate::discipline::Planned;
use crate::model::{Kind, Loan, LoanDir, Recurring, Tx};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::HashMap;

// ───────────────────────── วันที่ของรายรับประจำ ─────────────────────────

/// จำนวนวันในเดือน (กุมภา 28/29, เมษา 30 ...)
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let m = month.clamp(1, 12);
    let (ny, nm) = if m == 12 { (year.saturating_add(1), 1) } else { (year, m + 1) };
    match NaiveDate::from_ymd_opt(ny, nm, 1) {
        Some(first_next) => (first_next - Duration::days(1)).day(),
        None => match m {
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        },
    }
}

/// วันที่เงินเข้าในเดือนนั้น เช่น day=31 ในเดือน พ.ย. → 30 พ.ย.
pub fn pay_date(year: i32, month: u32, day: u32) -> NaiveDate {
    let m = month.clamp(1, 12);
    let d = day.clamp(1, days_in_month(year, m));
    NaiveDate::from_ymd_opt(year, m, d).unwrap_or(NaiveDate::MAX)
}

fn next_month(y: i32, m: u32) -> (i32, u32) {
    if m >= 12 { (y.saturating_add(1), 1) } else { (y, m + 1) }
}

/// รหัสกันลงซ้ำ: รายการประจำหนึ่งรายการ ลงได้เดือนละครั้งเท่านั้น
pub fn source_key(rec_id: &str, date: NaiveDate) -> String {
    format!("rec:{rec_id}:{}", date.format("%Y-%m"))
}

/// วันที่ที่ "ถึงกำหนดแล้ว" ตั้งแต่ start_date ถึง today (ย้อนไม่เกิน 12 เดือน)
/// ใช้ตอนเปิดแอปเพื่อลงรายรับที่ค้างอยู่ให้อัตโนมัติ
pub fn due_dates(r: &Recurring, today: NaiveDate) -> Vec<NaiveDate> {
    if !r.active || r.start_date > today {
        return Vec::new();
    }
    let after_posted = r.last_posted.map(|d| d + Duration::days(1)).unwrap_or(r.start_date);
    let earliest = r.start_date.max(after_posted).max(today - Duration::days(366));
    let (mut y, mut m) = (earliest.year(), earliest.month());
    let mut out = Vec::new();
    loop {
        let d = pay_date(y, m, r.day);
        if d > today {
            break;
        }
        if d >= earliest {
            out.push(d);
        }
        (y, m) = next_month(y, m);
    }
    out
}

/// วันที่เงินจะเข้าครั้งถัดไป (หลังวันนี้)
pub fn next_pay_date(r: &Recurring, today: NaiveDate) -> NaiveDate {
    let from = r.start_date.max(today + Duration::days(1));
    let (y, m) = (from.year(), from.month());
    let d = pay_date(y, m, r.day);
    if d >= from {
        d
    } else {
        let (y, m) = next_month(y, m);
        pay_date(y, m, r.day)
    }
}

/// รายการประจำที่จะเกิดระหว่าง (today, until] เป็นยอด "มีเครื่องหมาย":
/// รายรับเป็นบวก รายจ่ายเป็นลบ — ใช้ในการพยากรณ์
pub fn upcoming(recs: &[Recurring], today: NaiveDate, until: NaiveDate) -> Vec<(NaiveDate, f64)> {
    let mut out = Vec::new();
    for r in recs.iter().filter(|r| r.active) {
        let signed = if r.kind == Kind::Income { r.amount } else { -r.amount };
        let mut d = next_pay_date(r, today);
        while d <= until {
            out.push((d, signed));
            let (y, m) = next_month(d.year(), d.month());
            d = pay_date(y, m, r.day);
        }
    }
    out.sort_by_key(|x| x.0);
    out
}

/// เฉพาะรายรับประจำที่จะเข้า (ยอดเป็นบวก)
pub fn upcoming_income(recs: &[Recurring], today: NaiveDate, until: NaiveDate) -> Vec<(NaiveDate, f64)> {
    upcoming(recs, today, until).into_iter().filter(|x| x.1 > 0.0).collect()
}

/// รวมรายจ่ายประจำต่อเดือน (ไว้โชว์ว่า "ค่าใช้จ่ายคงที่เดือนละเท่าไหร่")
pub fn monthly_fixed_cost(recs: &[Recurring]) -> f64 {
    recs.iter().filter(|r| r.active && r.kind == Kind::Expense).map(|r| r.amount).sum()
}

// ───────────────────────── ยืม / ให้ยืม ─────────────────────────

/// ผลของการยืม/ให้ยืมต่อเงินสดในมือ
/// ยืมมา 500 คืนไป 200 → ในมือ +300 | ให้ยืม 500 ได้คืน 200 → ในมือ −300
pub fn loans_cash_effect(loans: &[Loan]) -> f64 {
    loans
        .iter()
        .map(|l| match l.direction {
            LoanDir::Borrow => l.amount - l.paid,
            LoanDir::Lend => -(l.amount - l.paid),
        })
        .sum()
}

/// สรุปหนี้: (เราติดเขาอยู่เท่าไหร่, เขาติดเราอยู่เท่าไหร่)
pub fn loan_totals(loans: &[Loan]) -> (f64, f64) {
    let mut owe = 0.0;
    let mut owed = 0.0;
    for l in loans.iter().filter(|l| !l.settled) {
        match l.direction {
            LoanDir::Borrow => owe += l.outstanding(),
            LoanDir::Lend => owed += l.outstanding(),
        }
    }
    (owe, owed)
}

/// รายการที่ใกล้ถึงวันนัดคืน (ภายใน `within` วัน หรือเลยกำหนดแล้ว)
pub fn loans_due_soon(loans: &[Loan], today: NaiveDate, within: i64) -> Vec<&Loan> {
    let mut v: Vec<&Loan> = loans
        .iter()
        .filter(|l| !l.settled && l.outstanding() > 0.0)
        .filter(|l| l.due_date.is_some_and(|d| d <= today + Duration::days(within)))
        .collect();
    v.sort_by_key(|l| l.due_date);
    v
}

// ───────────────────────── จำลองเงินในอนาคต ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Projection {
    Broke,
    NeedData,
    /// พอใช้ไปอีกนานกว่าระยะที่จำลอง (เช่น 1 ปี)
    Beyond { horizon: NaiveDate },
    /// เงินจะหมดวันที่ `until` (วันสุดท้ายที่ยังพอ)
    Until { until: NaiveDate, days: i64 },
}

/// เงินก้อนที่รู้ล่วงหน้าว่าจะเข้า/ออกในแต่ละวันระหว่าง (today, horizon]:
/// รายรับประจำ (+), รายจ่ายประจำ (−), หนี้ที่ต้องคืน (−), รายจ่ายก้อนที่วางแผนไว้ (−)
pub fn cash_events(recs: &[Recurring], loans: &[Loan], planned: &[Planned], today: NaiveDate, horizon: NaiveDate) -> HashMap<NaiveDate, f64> {
    crate::cash::Schedule::new(0.0, today, horizon, &[], recs, loans, planned).events().collect()
}

/// จำลองทีละวัน: หักค่าใช้จ่ายเฉลี่ย, บวกรายรับ/หักรายจ่ายประจำตามวัน, หักหนี้ที่ต้องคืนตามวันนัด
/// (ไม่นับเงินที่คนอื่นยืมไปว่าจะได้คืน เพราะไม่แน่นอน — คิดแบบระวังไว้ก่อน)
pub fn project(
    balance: f64,
    per_day: Option<f64>,
    today: NaiveDate,
    recs: &[Recurring],
    loans: &[Loan],
    planned: &[Planned],
    horizon_days: i64,
) -> Projection {
    // Compatibility API: its balance is after today's full discretionary spend.
    let horizon = today + Duration::days(horizon_days.clamp(1, 3650));
    crate::cash::Schedule::new(balance, today, horizon, &[], recs, loans, planned).project(per_day, per_day.unwrap_or(0.0))
}

// ───────────────────────── คำแนะนำเมื่อใช้เกิน ─────────────────────────

/// หมวดจำเป็น: ไม่แนะนำให้ลด (กิน เดินทาง บิล ที่พัก สุขภาพ เรียน โทรศัพท์)
pub const ESSENTIAL: &[&str] = &["food", "travel", "bills", "housing", "health", "education", "phone"];

/// ค่าใช้จ่ายเฉลี่ยต่อวันแยกหมวด ในช่วง `window` วันล่าสุด
pub fn per_category_daily(txs: &[Tx], today: NaiveDate, window: i64) -> (HashMap<String, f64>, i64) {
    let first = txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto()).map(|t| t.date).min();
    let Some(first) = first else { return (HashMap::new(), 0) };
    let start = first.max(today - Duration::days(window - 1));
    let days = ((today - start).num_days() + 1).max(1);
    let mut m: HashMap<String, f64> = HashMap::new();
    for t in txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date >= start && t.date <= today) {
        *m.entry(t.category.clone()).or_default() += t.amount;
    }
    for v in m.values_mut() {
        *v /= days as f64;
    }
    (m, days)
}

/// วันเป้าหมายที่เหมาะสม: ที่ผู้ใช้ตั้ง > วันเงินเข้าครั้งถัดไป > สิ้นเดือน
pub fn target_date(goal: Option<NaiveDate>, recs: &[Recurring], today: NaiveDate) -> NaiveDate {
    if let Some(g) = goal.filter(|g| *g >= today) {
        return g;
    }
    // วันก่อนเงินเข้า (เงินเข้าวันนั้นแล้วไม่ต้องห่วง)
    if let Some(d) = recs.iter().filter(|r| r.active && r.kind == Kind::Income).map(|r| next_pay_date(r, today)).min() {
        return (d - Duration::days(1)).max(today);
    }
    pay_date(today.year(), today.month(), 31)
}

/// Accounting total only; for a spendable daily budget use cash::Schedule::allowance.
/// เงินที่ใช้ได้จนถึงวันเป้าหมาย = เงินตอนนี้ + รายรับประจำ − รายจ่ายประจำ − หนี้ที่ต้องคืน − รายจ่ายก้อนที่วางแผนไว้ (ก่อนถึงวันนั้น)
pub fn money_until(balance: f64, today: NaiveDate, target: NaiveDate, recs: &[Recurring], loans: &[Loan], planned: &[Planned]) -> f64 {
    let schedule = crate::cash::Schedule::new(balance, today, target, &[], recs, loans, planned);
    crate::cash::baht(crate::cash::satang(balance) + schedule.events().map(|(_, a)| crate::cash::satang(a)).sum::<i64>())
}

// ───────────────────────── อ่านผล AI ─────────────────────────

/// แปลงสตริงจำนวนเงินจากผล OCR (รองรับเลขไทย "๓๒.๐๐", "32.00 บาท", "THB 1,250.50", "฿45")
fn parse_receipt_amount_str(s: &str) -> Option<f64> {
    let cleaned: String = s
        .chars()
        .filter_map(|c| match c {
            '\u{0E50}'..='\u{0E59}' => char::from_u32('0' as u32 + (c as u32 - '\u{0E50}' as u32)),
            '0'..='9' | '.' => Some(c),
            _ => None,
        })
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

/// ดึง JSON object ที่ parse ได้ตัวแรกออกจากข้อความ (รองรับ markdown fence หรือข้อความที่มี `{}` เกินข้างนอก)
fn extract_json_value(text: &str) -> Option<serde_json::Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end > start {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text[start..=end]) {
            return Some(v);
        }
    }
    // fallback: ไล่หา `{ ... }` ที่สมดุลกันทีละก้อน (กันกรณีโมเดลพิมพ์ข้อความหรือหลายก้อนต่อท้าย)
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'{' {
            continue;
        }
        let (mut depth, mut in_str, mut esc) = (0usize, false, false);
        for (j, &c) in bytes[i..].iter().enumerate() {
            if in_str {
                if esc {
                    esc = false;
                } else if c == b'\\' {
                    esc = true;
                } else if c == b'"' {
                    in_str = false;
                }
            } else {
                match c {
                    b'"' => in_str = true,
                    b'{' => depth += 1,
                    b'}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text[i..=i + j]) {
                                return Some(v);
                            }
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

/// AI มักตอบเป็นข้อความที่มี JSON ปนอยู่ — ดึง {...} ก้อนแรกออกมาแปลง
pub fn parse_receipt_json(text: &str) -> Option<crate::model::ReceiptGuess> {
    let v = extract_json_value(text)?;
    let total = match v.get("total").or_else(|| v.get("amount")) {
        Some(serde_json::Value::Number(n)) => n.as_f64(),
        Some(serde_json::Value::String(s)) => parse_receipt_amount_str(s),
        _ => None,
    }
    .filter(|t: &f64| t.is_finite() && *t > 0.0 && *t < 10_000_000.0);
    let date = v.get("date").and_then(|d| d.as_str()).and_then(|s| {
        let mut parts = s.trim().split('-');
        let (y, m, d) = (parts.next()?.parse::<i32>().ok()?, parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?);
        if parts.next().is_some() {
            return None;
        }
        // ใบเสร็จไทยบางใบเป็นปี พ.ศ. → แปลงเป็น ค.ศ. ก่อนตรวจปฏิทิน (ไม่งั้น 29 ก.พ. ปีอธิกสุรทินจะเพี้ยน)
        let y = if y > 2400 { y - 543 } else { y };
        NaiveDate::from_ymd_opt(y, m, d).filter(|dt| crate::model::valid_date(*dt))
    });
    let category = v
        .get("category")
        .and_then(|c| c.as_str())
        .map(|c| c.trim().to_lowercase())
        .filter(|c| crate::category::find(Kind::Expense, c).is_some());
    let merchant = v
        .get("merchant")
        .or_else(|| v.get("to"))
        .and_then(|m| m.as_str())
        .map(|m| m.trim().chars().take(60).collect::<String>())
        .filter(|m| !m.is_empty() && !m.eq_ignore_ascii_case("null"));
    let slip_kind = v
        .get("slip_kind")
        .and_then(|k| k.as_str())
        .map(|k| k.trim().to_lowercase())
        .filter(|k| matches!(k.as_str(), "expense" | "transfer_person" | "self_transfer"));
    let memo = v
        .get("memo")
        .and_then(|m| m.as_str())
        .map(|m| m.trim().chars().take(60).collect::<String>())
        .filter(|m| !m.is_empty() && !m.eq_ignore_ascii_case("null"));
    let opt_clean = |keys: &[&str], max_len: usize| -> Option<String> {
        keys.iter().find_map(|k| {
            v.get(*k)
                .and_then(|x| x.as_str())
                .map(|s| s.trim().chars().filter(|c| !c.is_control()).take(max_len).collect::<String>())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null"))
        })
    };
    let account = opt_clean(&["account", "recipient_account", "acct"], 40);
    let bank = opt_clean(&["bank", "recipient_bank"], 32);
    let reference = opt_clean(&["ref", "reference", "trans_ref"], 64);
    Some(crate::model::ReceiptGuess { merchant, total, date, category, slip_kind, memo, account, bank, reference })
}

/// ข้อมูลที่ถอดได้จาก MiniQR มาตรฐานสลิปโอนเงินธนาคารไทย (ITMX / BOT EMVCo TLV)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MiniQr {
    /// รหัสธนาคารผู้โอน 3 หลัก เช่น "004" (กสิกร), "014" (ไทยพาณิชย์)
    pub bank_code: String,
    /// เลขที่อ้างอิงเฉพาะรายการ (transRef) แม่น 100% ระดับบิต
    pub trans_ref: String,
}

fn parse_tlv(s: &str) -> Vec<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i + 4 <= bytes.len() {
        let tag = &s[i..i + 2];
        let len_str = &s[i + 2..i + 4];
        let Ok(len) = len_str.parse::<usize>() else { break };
        let start = i + 4;
        let end = start + len;
        if end > bytes.len() || !s.is_char_boundary(start) || !s.is_char_boundary(end) {
            break;
        }
        out.push((tag, &s[start..end]));
        i = end;
    }
    out
}

/// ถอดรหัสข้อความจาก MiniQR บนสลิปโอนเงินไทย (คืน None ถ้าไม่ใช่ MiniQR สลิป เช่น เป็น PromptPay QR จ่ายเงิน)
pub fn parse_thai_slip_qr(raw: &str) -> Option<MiniQr> {
    let trimmed = raw.trim();
    if trimmed.len() < 24 || trimmed.len() > 256 || !trimmed.is_ascii() {
        return None;
    }
    let top = parse_tlv(trimmed);
    let inner_val = top.iter().find(|(t, _)| *t == "00")?.1;
    // Thai Slip Verify MiniQR มี tag 00 เป็น sub-TLV ที่มี sub-tag 00 = "000001", 01 = รหัสธนาคาร 3 หลัก, 02 = transRef
    let sub = parse_tlv(inner_val);
    let aid = sub.iter().find(|(t, _)| *t == "00")?.1;
    if aid != "000001" {
        return None;
    }
    let bank_code = sub.iter().find(|(t, _)| *t == "01")?.1.trim();
    let trans_ref = sub.iter().find(|(t, _)| *t == "02")?.1.trim();
    if bank_code.len() != 3 || !bank_code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if trans_ref.len() < 6 || trans_ref.len() > 60 || !trans_ref.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    Some(MiniQr { bank_code: bank_code.to_string(), trans_ref: trans_ref.to_string() })
}

/// แปลงเลขที่รายการสลิปเป็น Idempotency-Key มาตรฐาน ("slip-<alnum>") — ใช้เก็บใน source_key เพื่อกันจดซ้ำ 100%
pub fn slip_source_key(reference: &str) -> Option<String> {
    let norm: String = reference
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(48)
        .collect();
    (norm.len() >= 8).then(|| format!("slip-{norm}"))
}

/// ดึงเลขที่รายการสลิป (ตัวเล็ก, alnum ล้วน) ออกจาก Tx.source_key (เช่น "client:slip-016356..." → Some("016356..."))
pub fn tx_slip_ref(source_key: Option<&str>) -> Option<&str> {
    let sk = source_key?.trim();
    let rest = sk.strip_prefix("client:slip-").or_else(|| sk.strip_prefix("slip-"))?;
    (rest.len() >= 8).then_some(rest)
}

/// ตัดคำนำหน้าชื่อ (นาย/นางสาว/น.ส./คุณ/Mr./Ms.) ออกจากชื่อผู้รับโอนบนสลิป
pub fn clean_person_name(raw: &str) -> String {
    let mut s = raw.trim();
    const PREFIXES: [&str; 11] = ["นางสาว", "น.ส.", "ด.ช.", "ด.ญ.", "นาย", "นาง", "คุณ", "mrs.", "mr.", "ms.", "miss"];
    let lower = s.to_lowercase();
    for pre in PREFIXES {
        if lower.starts_with(pre) {
            let byte_end = s
                .char_indices()
                .zip(lower.char_indices())
                .nth(pre.chars().count())
                .map(|((b, _), _)| b)
                .unwrap_or(s.len());
            s = s[byte_end..].trim_start_matches(|c: char| c.is_whitespace() || c == '.');
            break;
        }
    }
    s.chars().take(40).collect()
}

/// ตรวจว่าสลิปน่าจะซ้ำกับรายจ่ายที่เคยจดไว้แล้ว — คืน `(รายการที่ซ้ำ, ตรงจากเลขที่อ้างอิงเป๊ะไหม)`
///
/// 1. ถ้าเลขที่รายการ (`reference`) ตรงกับ `source_key` ("client:slip-...") หรือโน้ตของรายการเดิม → ซ้ำ 100% แม้คนละวัน
/// 2. ถ้ารู้วันที่บนสลิปชัดเจน (`date = Some(d)`) → เช็กเฉพาะ **วันเดียวกัน** (ไม่ตีธงซ้ำข้ามวันเวลาซื้อร้านประจำราคาเดิมทุกวัน)
/// 3. ถ้าทั้งสลิปใหม่และรายการเดิมต่างก็มี `slip-` ref และไม่ตรงกัน → พิสูจน์ได้ว่าเป็นคนละใบ (ไม่ซ้ำแม้ซื้อวันเดียวกันยอดเดียวกัน)
/// 4. ถ้าอ่านวันที่บนสลิปไม่ได้ (`date = None`) → ผ่อนปรนเช็ก `±1 วัน` รอบ `fallback_today`
pub fn find_receipt_duplicate_smart<'a>(
    txs: &'a [Tx],
    amount: f64,
    date: Option<NaiveDate>,
    fallback_today: NaiveDate,
    merchant: Option<&str>,
    reference: Option<&str>,
) -> Option<(&'a Tx, bool)> {
    let norm_ref = reference.and_then(slip_source_key).map(|k| k.trim_start_matches("slip-").to_string());
    if let Some(ref nr) = norm_ref {
        let last8 = if nr.len() >= 8 { Some(&nr[nr.len() - 8..]) } else { None };
        if let Some(hit) = txs.iter().find(|x| {
            if tx_slip_ref(x.source_key.as_deref()).is_some_and(|r| r == nr) {
                return true;
            }
            if let Some(tail) = last8 {
                let note_alnum: String = x
                    .note
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .map(|c| c.to_ascii_lowercase())
                    .collect();
                if note_alnum.contains(tail) {
                    return true;
                }
            }
            false
        }) {
            return Some((hit, true));
        }
    }
    if !(amount.is_finite() && amount > 0.0) {
        return None;
    }
    let m_norm = merchant.map(|m| m.trim().to_lowercase()).filter(|m| m.chars().count() >= 2);
    let target_day = date.unwrap_or(fallback_today);
    let max_day_diff = if date.is_some() { 0 } else { 1 };
    txs.iter()
        .filter(|x| {
            if x.kind != Kind::Expense || (x.amount - amount).abs() >= 0.5 {
                return false;
            }
            if (x.date - target_day).num_days().abs() > max_day_diff {
                return false;
            }
            // ทั้งสองใบมีเลขที่สลิปชัดเจนแต่ไม่ตรงกัน → คนละใบแน่นอน (เช่น ซื้อน้ำ ฿42 สองแก้ววันเดียวกัน)
            if let (Some(nr), Some(existing_ref)) = (&norm_ref, tx_slip_ref(x.source_key.as_deref())) {
                if nr != existing_ref {
                    return false;
                }
            }
            true
        })
        .min_by_key(|x| {
            let day_diff = (x.date - target_day).num_days().abs();
            let note_norm = x.note.as_deref().map(|n| n.trim().to_lowercase()).filter(|n| n.chars().count() >= 2);
            let overlap = matches!((&m_norm, &note_norm), (Some(m), Some(n)) if m.contains(n.as_str()) || n.contains(m.as_str()));
            (day_diff, !overlap)
        })
        .map(|tx| (tx, false))
}

/// ตรวจว่าสลิปน่าจะซ้ำกับรายจ่ายที่เคยจดไว้แล้ว (วันเดียวกัน, ยอดต่าง < 0.50 บาท, ให้คะแนนชื่อร้านคล้ายกันก่อน)
pub fn find_receipt_duplicate<'a>(txs: &'a [Tx], amount: f64, date: NaiveDate, merchant: Option<&str>) -> Option<&'a Tx> {
    find_receipt_duplicate_smart(txs, amount, Some(date), date, merchant, None).map(|(tx, _)| tx)
}

/// ตรวจว่าสลิปดูเหมือน "โอนเข้าบัญชีตัวเอง / ย้ายเงิน / เก็บออม"
pub fn looks_like_self_transfer(merchant: Option<&str>, memo: Option<&str>, slip_kind: Option<&str>, nickname: Option<&str>) -> bool {
    if slip_kind == Some("self_transfer") {
        return true;
    }
    if let Some(memo) = memo {
        let low = memo.to_lowercase();
        const SELF_WORDS: [&str; 9] = ["โอนเอง", "บัญชีตัวเอง", "ย้ายเงิน", "ออมเงิน", "กระปุก", "own account", "self transfer", "my account", "savings"];
        if SELF_WORDS.iter().any(|w| low.contains(w)) {
            return true;
        }
    }
    if let (Some(m), Some(nick)) = (merchant, nickname) {
        let nick_low = nick.trim().to_lowercase();
        let cleaned = clean_person_name(m).to_lowercase();
        if nick_low.chars().count() >= 3 && !cleaned.is_empty() && (cleaned == nick_low || cleaned.contains(&nick_low) || nick_low.contains(&cleaned)) {
            return true;
        }
    }
    false
}

/// ตรวจว่าสลิปดูเหมือน "โอนให้บุคคลอื่น" (เช่น เพื่อนยืม / ออกให้ก่อน / หารค่าข้าว)
pub fn looks_like_person_transfer(merchant: Option<&str>, memo: Option<&str>, slip_kind: Option<&str>) -> bool {
    if slip_kind == Some("transfer_person") {
        return true;
    }
    if let Some(m) = merchant {
        let low = m.trim().to_lowercase();
        const PERSON_PREFIXES: [&str; 12] = ["นาย ", "นางสาว ", "น.ส. ", "น.ส.", "นาง ", "ด.ช. ", "ด.ญ. ", "mr. ", "mr ", "mrs. ", "ms. ", "miss "];
        if PERSON_PREFIXES.iter().any(|p| low.starts_with(p)) {
            return true;
        }
    }
    if let Some(memo) = memo {
        let low = memo.to_lowercase();
        const LOAN_WORDS: [&str; 7] = ["ยืม", "หาร", "ออกก่อน", "คืน", "split", "loan", "owe"];
        if LOAN_WORDS.iter().any(|w| low.contains(w)) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn rec(day: u32, amount: f64, start: &str) -> Recurring {
        Recurring { id: "r1".into(), kind: Kind::Income, name: "เงินเดือน".into(), amount, day, category: "salary".into(), start_date: d(start), active: true, last_posted: None }
    }
    fn bill(day: u32, amount: f64) -> Recurring {
        Recurring { id: "b1".into(), kind: Kind::Expense, name: "ค่าหอ".into(), category: "housing".into(), ..rec(day, amount, "2026-01-01") }
    }
    fn exp(date: &str, amount: f64, cat: &str) -> Tx {
        Tx { id: format!("{date}{cat}{amount}"), kind: Kind::Expense, amount, category: cat.into(), note: None, date: d(date), created_at: None, source_key: None }
    }
    fn loan(dir: LoanDir, amount: f64, paid: f64, due: Option<&str>) -> Loan {
        Loan { id: "l".into(), direction: dir, person: "เอ".into(), amount, paid, date: d("2026-11-01"), due_date: due.map(d), note: None, settled: false }
    }

    #[test]
    fn month_end_clamp() {
        assert_eq!(pay_date(2026, 11, 31), d("2026-11-30"));
        assert_eq!(pay_date(2028, 2, 30), d("2028-02-29"));
        assert_eq!(pay_date(2026, 2, 31), d("2026-02-28"));
    }

    #[test]
    fn recurring_due_and_next() {
        let r = rec(25, 15000.0, "2026-09-10");
        assert_eq!(due_dates(&r, d("2026-11-13")), vec![d("2026-09-25"), d("2026-10-25")]);
        assert_eq!(next_pay_date(&r, d("2026-11-13")), d("2026-11-25"));
        // ลงไปแล้วถึง 25 ต.ค. → ไม่ลงซ้ำ แม้ผู้ใช้จะลบรายการนั้นทิ้ง
        let posted = Recurring { last_posted: Some(d("2026-10-25")), ..r.clone() };
        assert!(due_dates(&posted, d("2026-11-13")).is_empty());
        assert_eq!(due_dates(&posted, d("2026-11-25")), vec![d("2026-11-25")]);
        assert_eq!(next_pay_date(&r, d("2026-11-25")), d("2026-12-25"));
        assert_eq!(source_key("r1", d("2026-10-25")), "rec:r1:2026-10");
        // เริ่มหลังวันนี้ → ยังไม่มีอะไรถึงกำหนด
        assert!(due_dates(&rec(1, 1.0, "2026-12-01"), d("2026-11-13")).is_empty());
        let up = upcoming_income(&[r], d("2026-11-13"), d("2027-01-31"));
        assert_eq!(up, vec![(d("2026-11-25"), 15000.0), (d("2026-12-25"), 15000.0), (d("2027-01-25"), 15000.0)]);
    }

    #[test]
    fn loans_affect_cash() {
        let ls = vec![loan(LoanDir::Borrow, 500.0, 200.0, None), loan(LoanDir::Lend, 1000.0, 0.0, None)];
        assert_eq!(loans_cash_effect(&ls), 300.0 - 1000.0);
        assert_eq!(loan_totals(&ls), (300.0, 1000.0));
    }

    #[test]
    fn projection_counts_salary_and_debt() {
        let t = d("2026-11-13");
        // ไม่มีรายรับ: 1000 / 100 = อยู่ได้ 10 วัน
        assert_eq!(project(1000.0, Some(100.0), t, &[], &[], &[], 365), Projection::Until { until: d("2026-11-23"), days: 10 });
        // เงินเดือน 3000 เข้าวันที่ 20 → อยู่ได้นานขึ้นอีก 30 วัน
        let r = rec(20, 3000.0, "2026-01-01");
        assert_eq!(project(1000.0, Some(100.0), t, std::slice::from_ref(&r), &[], &[], 40), Projection::Beyond { horizon: d("2026-12-23") });
        // ใช้วันละ 300: วันที่ 14-19 หมด 1800 > 1000 → หมดก่อนเงินเดือนเข้า (16 พ.ย. ยังเหลือ 100)
        assert_eq!(project(1000.0, Some(300.0), t, &[r], &[], &[], 40), Projection::Until { until: d("2026-11-16"), days: 3 });
        // ต้องคืนหนี้ 500 วันที่ 15 → หมดเร็วขึ้น
        let debt = loan(LoanDir::Borrow, 500.0, 0.0, Some("2026-11-15"));
        assert_eq!(project(1000.0, Some(100.0), t, &[], &[debt], &[], 365), Projection::Until { until: d("2026-11-18"), days: 5 });
        assert_eq!(project(0.0, Some(1.0), t, &[], &[], &[], 10), Projection::Broke);
        assert_eq!(project(10.0, None, t, &[], &[], &[], 10), Projection::NeedData);
    }

    #[test]
    fn recurring_bills_are_deducted_once() {
        let t = d("2026-11-13");
        // ค่าหอ 500 วันที่ 15 → หมดเร็วขึ้น (เหมือนหนี้)
        assert_eq!(project(1000.0, Some(100.0), t, &[bill(15, 500.0)], &[], &[], 365), Projection::Until { until: d("2026-11-18"), days: 5 });
        assert_eq!(upcoming(&[bill(15, 500.0)], t, d("2026-11-30")), vec![(d("2026-11-15"), -500.0)]);
        assert!(upcoming_income(&[bill(15, 500.0)], t, d("2026-11-30")).is_empty());
        assert_eq!(money_until(1000.0, t, d("2026-11-30"), &[bill(15, 500.0)], &[], &[]), 500.0);
        // วันจ่ายค่าหอไม่ใช่ "วันเงินเข้า"
        assert_eq!(target_date(None, &[bill(15, 1.0)], t), d("2026-11-30"));
        assert_eq!(monthly_fixed_cost(&[bill(15, 500.0), rec(1, 9.0, "2026-01-01")]), 500.0);
        // ค่าหอที่ลงอัตโนมัติไม่ถูกนับในค่าเฉลี่ยรายวัน (ไม่งั้นจะหักซ้ำ)
        let mut rent = exp("2026-11-13", 3000.0, "housing");
        rent.source_key = Some("rec:b1:2026-11".into());
        let txs = vec![exp("2026-11-12", 100.0, "food"), exp("2026-11-13", 100.0, "food"), rent];
        let avg = crate::budget::daily_average(&txs, t, 14).unwrap();
        assert_eq!(avg.per_day, 100.0);
        assert_eq!(crate::budget::spent_on(&txs, t), 100.0);
    }

    #[test]
    fn planned_expense_is_deducted_on_its_date() {
        let t = d("2026-11-13");
        let trip = Planned { id: "p".into(), name: "ทริป".into(), amount: 500.0, date: d("2026-11-15"), category: "fun".into() };
        // เหมือนมีค่าหอ 500 วันที่ 15: หมดเร็วขึ้น 5 วัน
        assert_eq!(project(1000.0, Some(100.0), t, &[], &[], std::slice::from_ref(&trip), 365), Projection::Until { until: d("2026-11-18"), days: 5 });
        assert_eq!(money_until(1000.0, t, d("2026-11-30"), &[], &[], std::slice::from_ref(&trip)), 500.0);
        // Pending today stays reserved; entries after the target are excluded.
        let past = Planned { date: d("2026-11-13"), ..trip.clone() };
        assert_eq!(money_until(1000.0, t, d("2026-11-14"), &[], &[], &[trip, past]), 500.0);
    }

    #[test]
    fn target_date_priority() {
        let t = d("2026-11-13");
        assert_eq!(target_date(Some(d("2026-11-20")), &[], t), d("2026-11-20"));
        assert_eq!(target_date(None, &[rec(25, 1.0, "2026-01-01")], t), d("2026-11-24"));
        assert_eq!(target_date(None, &[], t), d("2026-11-30"));
    }

    #[test]
    fn receipt_json_parsing() {
        let g = parse_receipt_json("Here you go:\n```json\n{\"merchant\":\"7-Eleven\",\"total\":\"1,234.50\",\"date\":\"2569-11-12\",\"category\":\"Snack\",\"slip_kind\":\"EXPENSE\",\"memo\":\"ขนม\"}\n```").unwrap();
        assert_eq!(g.merchant.as_deref(), Some("7-Eleven"));
        assert_eq!(g.total, Some(1234.5));
        assert_eq!(g.date, Some(d("2026-11-12")));
        assert_eq!(g.category.as_deref(), Some("snack"));
        assert_eq!(g.slip_kind.as_deref(), Some("expense"));
        assert_eq!(g.memo.as_deref(), Some("ขนม"));
        let g = parse_receipt_json("{\"total\": 59, \"category\": \"rockets\", \"slip_kind\": \"unknown\", \"memo\": \"   \"}").unwrap();
        assert_eq!(g.total, Some(59.0));
        assert!(g.category.is_none());
        assert!(g.slip_kind.is_none());
        assert!(g.memo.is_none());
        assert!(parse_receipt_json("no json here").is_none());
    }

    #[test]
    fn receipt_duplicate_and_transfer_helpers() {
        let mut t1 = exp("2026-11-24", 120.0, "food");
        t1.note = Some("ข้าวมันไก่".into());
        let mut t2 = exp("2026-11-25", 120.0, "food");
        t2.id = "match".into();
        t2.note = Some("Cafe Amazon".into());
        let list = [t1.clone(), t2];
        let dup = find_receipt_duplicate(&list, 120.0, d("2026-11-25"), Some("Cafe Amazon สาขา 2")).unwrap();
        assert_eq!(dup.id, "match");
        // ห่างเกิน 2 วัน ไม่ถือว่าซ้ำ
        let older = [t1];
        assert!(find_receipt_duplicate(&older, 120.0, d("2026-11-20"), Some("ข้าวมันไก่")).is_none());

        assert_eq!(clean_person_name("นาย สมชาย ใจดี"), "สมชาย ใจดี");
        assert_eq!(clean_person_name("น.ส.แพรววา"), "แพรววา");
        assert_eq!(clean_person_name("Mr. John Doe"), "John Doe");

        assert!(looks_like_person_transfer(Some("นาย ธนากร"), None, None));
        assert!(looks_like_person_transfer(Some("ร้านน้ำ"), Some("หารค่าข้าว"), None));
        assert!(looks_like_person_transfer(Some("KBank"), None, Some("transfer_person")));
        assert!(!looks_like_person_transfer(Some("7-Eleven"), Some("กาแฟ"), Some("expense")));

        assert!(looks_like_self_transfer(Some("บัญชีตัวเอง"), None, Some("self_transfer"), None));
        assert!(looks_like_self_transfer(Some("นาย สมชาย"), Some("ย้ายเงินออมเงิน"), None, None));
        assert!(looks_like_self_transfer(Some("คุณสมชาย ใจดี"), None, None, Some("สมชาย")));
        assert!(!looks_like_self_transfer(Some("นาย ธนากร"), Some("หารหมูกระทะ"), Some("transfer_person"), Some("บอล")));
    }

    #[test]
    fn miniqr_and_smart_duplicate_detection() {
        // KBank MiniQR TLV (tag 00 len 45 -> subtag 00=000001 (10), 01=004 (7), 02=24-char transRef (28))
        let qr = "00450006000001010300402240141234567890ABCDE1234565102TH9104ABCD";
        let parsed = parse_thai_slip_qr(qr).unwrap();
        assert_eq!(parsed.bank_code, "004");
        assert_eq!(parsed.trans_ref, "0141234567890ABCDE123456");
        assert_eq!(slip_source_key(&parsed.trans_ref).as_deref(), Some("slip-0141234567890abcde123456"));
        // PromptPay payment QR (not a slip) must return None
        assert!(parse_thai_slip_qr("00020101021129370016A000000677010111011300668123456785802TH53037646304ABCD").is_none());

        // Extended JSON fields: account, bank, ref
        let g = parse_receipt_json(r#"{"merchant":"นายภาสกร พุทธพงศกร","total":42,"date":"2026-12-22","account":"xxx-x-x1234-x","bank":"KBank","ref":"016356183045COR01234"}"#).unwrap();
        assert_eq!(g.account.as_deref(), Some("xxx-x-x1234-x"));
        assert_eq!(g.bank.as_deref(), Some("KBank"));
        assert_eq!(g.reference.as_deref(), Some("016356183045COR01234"));

        // 1) คนละวัน (เมื่อวาน 21 ธ.ค. vs วันนี้ 22 ธ.ค.) ยอด ฿42 เท่ากัน → ต้องไม่ตีธงซ้ำ!
        let mut yesterday = exp("2026-12-21", 42.0, "drink");
        yesterday.id = "yday".into();
        yesterday.note = Some("ร้านน้ำหอ6ชาย มช.".into());
        assert!(find_receipt_duplicate_smart(&[yesterday.clone()], 42.0, Some(d("2026-12-22")), d("2026-12-22"), Some("ร้านน้ำหอ6ชาย มช."), None).is_none());

        // 2) วันเดียวกัน แต่ทั้งสองใบมีเลขที่รายการต่างกัน (ซื้อน้ำ 2 แก้ววันเดียวกัน) → ไม่ซ้ำ!
        let mut today_cup1 = exp("2026-12-22", 42.0, "drink");
        today_cup1.id = "cup1".into();
        today_cup1.source_key = Some("client:slip-016356183045cor00001".into());
        assert!(find_receipt_duplicate_smart(&[today_cup1.clone()], 42.0, Some(d("2026-12-22")), d("2026-12-22"), Some("ร้านน้ำ"), Some("016356183045COR00002")).is_none());

        // 3) เลขที่รายการตรงกันเป๊ะ → ซ้ำ 100% แม้สลิปอ่านวันที่ผิด!
        let cup1_list = [today_cup1];
        let (hit, exact) = find_receipt_duplicate_smart(&cup1_list, 42.0, Some(d("2026-12-23")), d("2026-12-23"), None, Some("016356183045COR00001")).unwrap();
        assert_eq!(hit.id, "cup1");
        assert!(exact);

        // 4) ถ้าอ่านวันที่บนสลิปไม่ได้ (None) → เช็ก ±1 วันรอบ fallback_today
        let yday_list = [yesterday];
        let (hit2, exact2) = find_receipt_duplicate_smart(&yday_list, 42.0, None, d("2026-12-22"), Some("ร้านน้ำหอ6ชาย มช."), None).unwrap();
        assert_eq!(hit2.id, "yday");
        assert!(!exact2);
    }

    #[test]
    fn receipt_json_handles_thai_digits_currency_and_aliases() {
        let g1 = parse_receipt_json("```json\n{\"merchant\":\"ร้านข้าว\",\"total\":\"32.00 บาท\",\"date\":\"2569-12-23\"}\n```").unwrap();
        assert_eq!(g1.total, Some(32.0));
        assert_eq!(g1.merchant.as_deref(), Some("ร้านข้าว"));
        assert_eq!(g1.date, Some(d("2026-12-23")));

        let g2 = parse_receipt_json(r#"ผลอ่าน: {"to":"นายสมชาย","amount":"THB ๑,๒๕๐.๕๐","bank":"KBank"} หมายเหตุ {ไม่เกี่ยว}"#).unwrap();
        assert_eq!(g2.total, Some(1250.5));
        assert_eq!(g2.merchant.as_deref(), Some("นายสมชาย"));
        assert_eq!(g2.bank.as_deref(), Some("KBank"));
    }
}
