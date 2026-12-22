//! จำชื่อที่ผู้ใช้ชอบตั้งให้ "ผู้รับเงิน" บนสลิป/ใบเสร็จ
//!
//! ทุกครั้งที่จดจากสลิป แอปจะผูก "ชื่อผู้รับบนสลิป" กับ id ของรายการที่จด (`PayeeLink`)
//! ชื่อที่ผู้ใช้ตั้งจริงจึงอ่านจากโน้ตของรายการนั้นตอนนี้เสมอ — แก้ชื่อทีหลังในประวัติ แอปก็จำชื่อใหม่ให้เอง
//! ครั้งหน้าที่โอนให้ที่เดิม จะเติมชื่อและหมวดที่เหมาะสมที่สุดให้อัตโนมัติ (ถ่วงน้ำหนักความแม่นของชื่อ ความล่าสุด และยอดเงิน)
//!
//! เก็บในโปรไฟล์ (`discipline.payees`) จึงใช้ได้ทุกเครื่อง และ Worker ใช้เติมการ์ด "จด" จากรูปได้ด้วย

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// เก็บการผูกล่าสุดไม่เกินเท่านี้
pub const MAX_LINKS: usize = 300;
/// เก็บต่อผู้รับหนึ่งรายไม่เกินเท่านี้ — กันร้านที่ใช้บ่อย (เช่น 7-Eleven) ดันชื่อผู้รับอื่นหลุดจากหน่วยความจำ
pub const MAX_PER_PAYEE: usize = 12;
/// ความยาวสูงสุดของกุญแจชื่อผู้รับ (ตัวอักษร)
pub const MAX_KEY: usize = 60;
/// ความยาวสูงสุดของ id รายการ
pub const MAX_ID: usize = 64;
/// ความยาวสูงสุดของลายนิ้วมือเลขบัญชี/พร้อมเพย์ (เช่น "kbank:1234")
pub const MAX_ACCT: usize = 32;

/// ผู้รับเงินบนสลิป (กุญแจที่ทำให้เป็นรูปแบบเดียวกันแล้ว) ↔ รายการที่จดจากสลิปนั้น
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayeeLink {
    /// กุญแจชื่อผู้รับ (ดู [`key`])
    pub p: String,
    /// id ของรายการในสมุด
    pub id: String,
    /// ชื่อผู้รับต้นฉบับบนสลิป (ไว้โชว์ในหน้าตั้งค่า — ว่างได้สำหรับข้อมูลเก่า)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub raw: String,
    /// ลายนิ้วมือเลขบัญชี/พร้อมเพย์ที่ถูกปิดบางส่วน เช่น "kbank:1234" หรือ "1234" (ว่างได้สำหรับข้อมูลเก่า)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub acct: String,
}

/// ชื่อที่ควรเติมให้
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub note: String,
    pub category: String,
    /// เคยใช้ชื่อนี้กับผู้รับนี้กี่ครั้ง
    pub times: usize,
}

/// สรุปผู้รับที่แอปจำชื่อไว้แล้ว (ไว้แสดงในหน้าตั้งค่า ให้ผู้ใช้ดูหรือกดลืมได้)
#[derive(Debug, Clone, PartialEq)]
pub struct Remembered {
    pub key: String,
    pub raw: String,
    pub note: String,
    pub category: String,
    pub times: usize,
}

/// รายการในสมุดแบบย่อ — ใช้ได้ทั้งฝั่งหน้าเว็บและ Worker
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub id: &'a str,
    pub income: bool,
    pub note: &'a str,
    pub category: &'a str,
    pub date: NaiveDate,
    /// ยอดเงินของรายการ (0.0 = ไม่ระบุ) — ใช้ช่วยแยกกรณีผู้รับคนเดียวกันแต่จ่ายหลายอย่าง เช่น ค่าหอ ฿4,500 vs ค่าข้าว ฿60
    pub amount: f64,
}

/// คำนำหน้าป้ายสลิป / ธนาคาร / คำนำหน้าชื่อบุคคล / นิติบุคคล (เรียงจากยาวไปสั้นเพื่อไม่ให้ตัดผิด)
const NOISE_PREFIXES: &[&str] = &[
    // ป้ายบนสลิป / พร้อมเพย์
    "โอนเงินให้",
    "โอนให้",
    "ชำระเงินให้",
    "ชำระให้",
    "จ่ายให้",
    "รับเงินจาก",
    "ผู้รับเงิน",
    "ผู้รับ",
    "ไปยัง",
    "พร้อมเพย์",
    "promptpay",
    "recipient:",
    "payee:",
    "from:",
    "to:",
    // ชื่อธนาคารที่ OCR มักติดมาหน้าชื่อผู้รับ
    "ธนาคารทหารไทยธนชาต",
    "ธนาคารกรุงศรีอยุธยา",
    "ธนาคารไทยพาณิชย์",
    "ธนาคารกสิกรไทย",
    "ธนาคารกรุงไทย",
    "ธนาคารกรุงเทพ",
    "ธนาคารกรุงศรี",
    "ธนาคารออมสิน",
    "ไทยพาณิชย์",
    "กสิกรไทย",
    "ทรูมันนี่",
    "truemoney",
    "k plus",
    "kplus",
    "kbank",
    "scb ",
    "bbl ",
    "ktb ",
    "ttb ",
    "bay ",
    "gsb ",
    // คำนำหน้านิติบุคคล
    "ห้างหุ้นส่วนจำกัด",
    "บริษัท",
    "บมจ.",
    "บมจ ",
    "บจก.",
    "บจก ",
    "หจก.",
    "หจก ",
    // คำนำหน้าบุคคล
    "นางสาว",
    "น.ส.",
    "นส.",
    "นาย",
    "นาง",
    "ด.ช.",
    "ด.ญ.",
    "คุณ",
    "mrs.",
    "mrs ",
    "mr.",
    "mr ",
    "ms.",
    "ms ",
    "miss ",
    "khun ",
    "k.",
    "k ",
];

/// คำลงท้ายนิติบุคคล
const NOISE_SUFFIXES: &[&str] = &[
    "จำกัด (มหาชน)",
    "จำกัด(มหาชน)",
    "(มหาชน)",
    "จำกัด",
    "มหาชน",
    "(ประเทศไทย)",
    "(thailand)",
    "co., ltd.",
    "co.,ltd.",
    "co. ltd.",
    "co., ltd",
    "co. ltd",
    "co ltd",
    "ltd.",
    "ltd",
    "inc.",
    "inc",
    "plc.",
    "plc",
];

fn is_mask_token(tok: &str) -> bool {
    if tok.is_empty() {
        return true;
    }
    let clean: String = tok.chars().filter(|c| !matches!(c, '-' | '.' | '_' | '/' | '(' | ')')).collect();
    if clean.is_empty() {
        return true;
    }
    // โทเค็นที่เป็นตัวปิดบังล้วน เช่น xxx, xxxxx, ***, ••• หรือ "x."
    if clean.chars().all(|c| matches!(c, 'x' | '*' | '•' | '●' | '×')) {
        return clean.chars().count() >= 2 || tok.ends_with('.') || tok == "x";
    }
    // เลขบัญชีหรือเบอร์ที่ถูกปิดบางส่วน เช่น xxx-x-x1234-x, 081-xxx-1234, x1234
    let has_mask = clean.chars().any(|c| matches!(c, 'x' | '*' | '•' | '●' | '×'));
    let all_mask_or_digit = clean.chars().all(|c| c.is_ascii_digit() || matches!(c, 'x' | '*' | '•' | '●' | '×'));
    has_mask && all_mask_or_digit && clean.chars().any(|c| c.is_ascii_digit())
}

fn is_thai_phone_or_acct(tok: &str) -> bool {
    let digits: String = tok.chars().filter(char::is_ascii_digit).collect();
    let non_sep = tok.chars().filter(|c| !matches!(c, '-' | ' ' | '.')).count();
    digits.len() >= 9 && digits.len() == non_sep
}

/// ตัดตัวปิดบัง `xxx` / `***` ที่ติดท้ายคำ (เช่น "สมชายxxxxx" หรือ "ส***") แต่ไม่แตะคำอังกฤษปกติที่มี x เดียวเช่น "max"
fn strip_attached_mask(tok: &str) -> &str {
    let mut s = tok.trim_end_matches(['*', '•', '●', '×', '_']);
    let x_tail = s.chars().rev().take_while(|&c| c == 'x').count();
    if x_tail >= 3 {
        let keep = s.len().saturating_sub(x_tail);
        if s[..keep].chars().count() >= 2 {
            s = &s[..keep];
        }
    }
    s
}

/// ทำชื่อผู้รับให้เป็นรูปแบบเดียวกัน: ตัวเล็ก ตัดคำนำหน้า (นาย/นางสาว/บจก./พร้อมเพย์/ชื่อธนาคาร…) ตัดคำลงท้ายนิติบุคคล ตัดตัวปิดบัง xxx/*** และเลขบัญชี
pub fn key(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    // วนตัดคำนำหน้าหลายชั้น เช่น "พร้อมเพย์ นาย ..." หรือ "ธนาคารกสิกรไทย บจก. ..."
    loop {
        let trimmed = s.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '·' | '•' | '/' | '|'));
        if trimmed.len() != s.len() {
            s = trimmed.to_string();
        }
        let mut stripped = false;
        for pre in NOISE_PREFIXES {
            if let Some(rest) = s.strip_prefix(pre) {
                let rest_trim = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '.'));
                if rest_trim.chars().count() >= 2 {
                    s = rest_trim.to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    // วนตัดคำลงท้ายนิติบุคคล เช่น "จำกัด (มหาชน)", "Co., Ltd."
    loop {
        let trimmed = s.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
        if trimmed.len() != s.len() {
            s = trimmed.to_string();
        }
        let mut stripped = false;
        for suf in NOISE_SUFFIXES {
            if let Some(rest) = s.strip_suffix(suf) {
                let rest_trim = rest.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '-'));
                if rest_trim.chars().count() >= 2 {
                    s = rest_trim.to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    // แยกโทเค็นเพื่อคัดทิ้งตัวปิดบัง (xxx, xxxxx, xxx-x-x1234-x) และเลขพร้อมเพย์ที่ติดท้ายชื่อ
    let raw_tokens: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | '|' | ',' | ';' | ':' | '(' | ')' | '[' | ']'))
        .filter(|t| !t.is_empty())
        .collect();
    let has_non_numeric = raw_tokens.iter().any(|t| !is_mask_token(t) && !is_thai_phone_or_acct(t));
    let mut out = String::new();
    for tok in raw_tokens {
        if is_mask_token(tok) {
            continue;
        }
        if has_non_numeric && is_thai_phone_or_acct(tok) {
            continue;
        }
        let clean_tok = strip_attached_mask(tok);
        for c in clean_tok.chars() {
            if c.is_alphanumeric() || ('\u{0e01}'..='\u{0e4e}').contains(&c) {
                out.push(c);
                if out.chars().count() >= MAX_KEY {
                    return out;
                }
            }
        }
    }
    out
}

/// กุญแจที่ใช้งานจริงของลิงก์ — รี-นอร์มัลไลซ์จาก `raw` ด้วยเสมอ เพื่อให้ข้อมูลเก่าในโปรไฟล์ได้ประโยชน์จากกฎใหม่ทันที
fn effective_key(link: &PayeeLink) -> String {
    if !link.raw.is_empty() {
        let k = key(&link.raw);
        if k.chars().count() >= 2 {
            return k;
        }
    }
    let k = key(&link.p);
    if k.chars().count() >= 2 { k } else { link.p.clone() }
}

/// ตัดชื่อสาขา / รหัสสาขา 3+ หลักท้ายชื่อ และคำว่า "ร้าน" ด้านหน้า (เฉพาะเมื่อส่วนที่เหลือยาวพอ) สำหรับเทียบข้ามสาขา
fn branch_base(k: &str) -> &str {
    let mut s = k;
    if let Some(rest) = s.strip_prefix("ร้าน") {
        if rest.chars().count() >= 4 {
            s = rest;
        }
    }
    if let Some(idx) = s.find("สาขา") {
        let head = &s[..idx];
        if head.chars().count() >= 4 {
            s = head;
        }
    }
    // ตัดรหัสสาขาตัวเลขท้ายชื่อ 3 หลักขึ้นไป เช่น 7eleven12345 -> 7eleven, cafeamazon0412 -> cafeamazon
    let trailing_digits = s.chars().rev().take_while(char::is_ascii_digit).count();
    if trailing_digits >= 3 {
        let keep_bytes = s.len().saturating_sub(trailing_digits);
        let head = &s[..keep_bytes];
        if head.chars().count() >= 4 && head.chars().any(|c| !c.is_ascii_digit()) {
            s = head;
        }
    }
    s
}

/// โครงพยัญชนะภาษาไทย (ตัดสระลอย/วรรณยุกต์ที่ Vision OCR มักอ่านตกหรือสลับ เช่น ่ ้ ๊ ๋ ์ ั ิ ี ึ ื ุ ู)
fn thai_skeleton(k: &str) -> String {
    k.chars()
        .filter(|&c| !matches!(c, '\u{0e31}' | '\u{0e34}'..='\u{0e3a}' | '\u{0e47}'..='\u{0e4e}'))
        .collect()
}

/// พับพยัญชนะไทยที่ Vision OCR มักอ่านสลับกันบนพื้นหลังสลิปที่มีลวดลาย (เช่น ภ/ก/ถ, ศ/ส/ษ, พ/ผ/ฝ, ด/ต)
fn thai_visual_fold(k: &str) -> String {
    thai_skeleton(k)
        .chars()
        .map(|c| match c {
            'ภ' | 'ถ' => 'ก',
            'ศ' | 'ษ' => 'ส',
            'ผ' | 'ฝ' => 'พ',
            'ฎ' | 'ฏ' | 'ต' => 'ด',
            'ซ' => 'ช',
            'ฑ' | 'ฒ' | 'ธ' | 'ฐ' => 'ท',
            'ณ' => 'น',
            'ญ' => 'ย',
            'ฬ' => 'ล',
            other => other,
        })
        .collect()
}

/// แปลงชื่อหรือรหัสธนาคารไทยให้เป็นรหัสสั้นมาตรฐาน (ไว้ประกอบลายนิ้วมือบัญชี เช่น "kbank:1234")
pub fn normalize_bank(raw: &str) -> Option<&'static str> {
    let low = raw.trim().to_lowercase();
    if low.is_empty() {
        return None;
    }
    const MAP: &[(&str, &[&str])] = &[
        ("kbank", &["กสิกร", "kbank", "k-bank", "k plus", "kplus", "kasikorn", "004"]),
        ("scb", &["ไทยพาณิชย์", "scb", "siam commercial", "014"]),
        ("ktb", &["กรุงไทย", "ktb", "krungthai", "006"]),
        ("bbl", &["กรุงเทพ", "bbl", "bangkok bank", "002"]),
        ("bay", &["กรุงศรี", "bay", "krungsri", "ayudhya", "025"]),
        ("ttb", &["ทหารไทย", "ธนชาต", "ttb", "tmb", "011"]),
        ("gsb", &["ออมสิน", "gsb", "government savings", "030"]),
        ("baac", &["ธ.ก.ส", "ธกส", "baac", "034"]),
        ("cimb", &["ซีไอเอ็มบี", "cimb", "022"]),
        ("uob", &["ยูโอบี", "uob", "024"]),
        ("kkp", &["เกียรตินาคิน", "kkp", "069"]),
        ("lh", &["แลนด์แอนด์เฮ้าส์", "lh bank", "lhb", "073"]),
        ("tisco", &["ทิสโก้", "tisco", "067"]),
        ("ghb", &["อาคารสงเคราะห์", "ธอส", "ghb", "033"]),
        ("tmn", &["ทรูมันนี่", "truemoney", "true wallet", "tmn"]),
        ("pp", &["พร้อมเพย์", "promptpay", "pp"]),
    ];
    for (code, aliases) in MAP {
        for a in *aliases {
            if a.bytes().all(|b| b.is_ascii_digit()) {
                if low == *a {
                    return Some(code);
                }
            } else if low.contains(a) {
                return Some(code);
            }
        }
    }
    None
}

/// สร้างลายนิ้วมือบัญชี/พร้อมเพย์ที่ถูกปิดบังบางส่วน (เช่น "xxx-x-x1234-x" + "KBank" → "kbank:1234")
/// ต้องมีตัวเลขอย่างน้อย 4 หลัก เพื่อไม่ให้เลขสั้นๆ ไปชนมั่ว — คืนสตริงว่างถ้าไม่มีเลขบัญชีที่ชัดเจน
pub fn account_key(account: Option<&str>, bank: Option<&str>) -> String {
    let raw_acct = account.map(str::trim).unwrap_or("");
    if raw_acct.is_empty() {
        return String::new();
    }
    // ถ้าส่งมาเป็นรูปแบบมาตรฐานแล้ว เช่น "kbank:1234"
    if let Some((b_part, d_part)) = raw_acct.split_once(':') {
        let digits: String = d_part.chars().filter(char::is_ascii_digit).collect();
        if digits.len() >= 4 {
            let last4 = &digits[digits.len() - 4..];
            let bank_code = bank.and_then(normalize_bank).or_else(|| normalize_bank(b_part));
            return match bank_code {
                Some(b) => format!("{b}:{last4}"),
                None => last4.to_string(),
            };
        }
    }
    let digits: String = raw_acct.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 4 {
        return String::new();
    }
    let last4 = &digits[digits.len() - 4..];
    let bank_code = bank.and_then(normalize_bank).or_else(|| normalize_bank(raw_acct));
    match bank_code {
        Some(b) => format!("{b}:{last4}"),
        None => last4.to_string(),
    }
}

fn split_acct(acct: &str) -> (Option<&str>, &str) {
    match acct.split_once(':') {
        Some((b, d)) if !b.is_empty() && d.len() >= 4 => (Some(b), d),
        _ => (None, acct),
    }
}

fn has_thai(s: &str) -> bool {
    s.chars().any(|c| ('\u{0e01}'..='\u{0e4e}').contains(&c))
}

fn has_latin(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphabetic())
}

/// ตรวจว่าชื่อสองชื่อพอเข้ากันได้ (ป้องกันเลขท้าย 4 หลักชนคนละคนโดยบังเอิญ แต่ยอมรับทั้ง OCR เพี้ยนหนักและชื่อไทย/อังกฤษข้ามธนาคาร)
fn names_compatible_for_acct(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return true;
    }
    if match_score(a, b) >= 60 {
        return true;
    }
    // ข้ามภาษา (สลิปไทย ↔ สลิปอังกฤษ เช่น "ภาสกร" vs "PHASAKORN") → เชื่อลายนิ้วมือบัญชีได้
    if (has_thai(a) && !has_latin(a) && has_latin(b) && !has_thai(b))
        || (has_latin(a) && !has_thai(a) && has_thai(b) && !has_latin(b))
    {
        return true;
    }
    // ภาษาเดียวกัน: เทียบคู่ตัวอักษรติดกัน (bigram) บนโครงพยัญชนะ — กันคนละชื่อที่มีตัวอักษรสามัญซ้ำ (า/ร/ส) แต่ยังรับ OCR เพี้ยนหนักและชื่อย่อได้
    let fa: Vec<char> = thai_visual_fold(branch_base(a)).chars().collect();
    let fb: Vec<char> = thai_visual_fold(branch_base(b)).chars().collect();
    if fa.len() < 2 || fb.len() < 2 {
        return fa == fb;
    }
    let min_bg = (fa.len() - 1).min(fb.len() - 1);
    let mut b_counts: HashMap<(char, char), usize> = HashMap::new();
    for pair in fb.windows(2) {
        *b_counts.entry((pair[0], pair[1])).or_default() += 1;
    }
    let mut shared = 0usize;
    for pair in fa.windows(2) {
        if let Some(cnt) = b_counts.get_mut(&(pair[0], pair[1])) {
            if *cnt > 0 {
                *cnt -= 1;
                shared += 1;
            }
        }
    }
    shared >= 3 && shared * 10 >= min_bg * 4
}

fn acct_match_score(link_acct: &str, query_acct: &str, link_name: &str, query_name: &str) -> u32 {
    if link_acct.is_empty() || query_acct.is_empty() {
        return 0;
    }
    let (lb, ld) = split_acct(link_acct);
    let (qb, qd) = split_acct(query_acct);
    if ld.len() < 4 || ld != qd {
        return 0;
    }
    if let (Some(b1), Some(b2)) = (lb, qb) {
        if b1 != b2 {
            return 0;
        }
        return if names_compatible_for_acct(link_name, query_name) { 96 } else { 0 };
    }
    if names_compatible_for_acct(link_name, query_name) { 88 } else { 0 }
}

/// ระยะแก้ไข (Levenshtein) แบบจำกัดเพดาน `max_d` (เร็วและไม่เปลืองหน่วยความจำ)
fn bounded_edit_distance(a: &[char], b: &[char], max_d: usize) -> usize {
    let (m, n) = (a.len(), b.len());
    if m.abs_diff(n) > max_d {
        return max_d + 1;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        let mut row_min = curr[0];
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let v = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
            curr[j + 1] = v;
            if v < row_min {
                row_min = v;
            }
        }
        if row_min > max_d {
            return max_d + 1;
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

/// คะแนนความตรงกันของกุญแจผู้รับ 2 ตัว (0 = ไม่ตรง, 60–100 = ตรงตามระดับความมั่นใจ)
fn match_score(a: &str, b: &str) -> u32 {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    if a == b {
        return 100;
    }
    let (ba, bb) = (branch_base(a), branch_base(b));
    if ba == bb && ba.chars().count() >= 4 {
        return 92;
    }
    // ตรงแบบตัดท้าย (เช่น "สมชายใ" กับ "สมชายใจดี")
    let prefix_match = |x: &str, y: &str, min_short: usize| {
        let (short, long) = if x.chars().count() <= y.chars().count() { (x, y) } else { (y, x) };
        short.chars().count() >= min_short && long.starts_with(short)
    };
    if prefix_match(a, b, 4) {
        return 86;
    }
    if prefix_match(ba, bb, 4) {
        return 82;
    }
    // ตรงเมื่อตัดวรรณยุกต์/สระลอย (กัน OCR อ่านไม้เอก/ไม้โท/สระอิ-อีเพี้ยน)
    let (sa, sb) = (thai_skeleton(ba), thai_skeleton(bb));
    if sa == sb && sa.chars().count() >= 4 {
        return 80;
    }
    if prefix_match(&sa, &sb, 4) {
        return 75;
    }
    // พับพยัญชนะที่ OCR สลับกันบ่อยบนสลิปไทย (เช่น ภ/ก/ถ, ศ/ส/ษ, พ/ผ, ด/ต)
    let (fa, fb) = (thai_visual_fold(ba), thai_visual_fold(bb));
    if fa == fb && fa.chars().count() >= 5 {
        return 76;
    }
    if prefix_match(&fa, &fb, 5) {
        return 72;
    }
    // กัน OCR พิมพ์ผิด 1–2 ตัวอักษรบนโครงพยัญชนะ (ไม่นับสระลอย/วรรณยุกต์ เพื่อไม่ให้สระหล่นพาเกินโควตา)
    let sa_chars: Vec<char> = sa.chars().collect();
    let sb_chars: Vec<char> = sb.chars().collect();
    let min_skel = sa_chars.len().min(sb_chars.len());
    let skel_diff = sa_chars.len().abs_diff(sb_chars.len());
    if min_skel >= 5 && skel_diff <= 1 && bounded_edit_distance(&sa_chars, &sb_chars, 1) <= 1 {
        return 70;
    }
    if min_skel >= 8 && skel_diff <= 2 && bounded_edit_distance(&sa_chars, &sb_chars, 2) <= 2 {
        return 65;
    }
    // ชื่อไทยเต็มที่ยาว (10+ พยัญชนะ เช่น ชื่อ+นามสกุล) ยอมให้พยัญชนะที่พับแล้วคลาดเคลื่อนได้ถึง 3 ตัว
    let fa_chars: Vec<char> = fa.chars().collect();
    let fb_chars: Vec<char> = fb.chars().collect();
    let min_fold = fa_chars.len().min(fb_chars.len());
    let fold_diff = fa_chars.len().abs_diff(fb_chars.len());
    if min_fold >= 10 && fold_diff <= 3 && bounded_edit_distance(&fa_chars, &fb_chars, 3) <= 3 {
        return 61;
    }
    0
}

fn link_match_score(link: &PayeeLink, query_key: &str, query_acct: &str) -> u32 {
    let lk = effective_key(link);
    let name_s = match_score(&lk, query_key);
    let acct_s = acct_match_score(&link.acct, query_acct, &lk, query_key);
    name_s.max(acct_s)
}

/// ผู้รับคนเดียวกันไหม (ใช้กับกุญแจที่ผ่าน `key()` แล้ว)
fn same(a: &str, b: &str) -> bool {
    match_score(a, b) >= 60
}

fn clean_raw(payee: &str) -> String {
    payee
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_KEY)
        .collect()
}

/// ผูกชื่อผู้รับกับรายการที่เพิ่งจด — คืน false ถ้าไม่มีอะไรเปลี่ยน
pub fn remember(links: &mut Vec<PayeeLink>, payee: &str, id: &str) -> bool {
    remember_with_account(links, payee, None, id)
}

/// ผูกชื่อผู้รับ + ลายนิ้วมือเลขบัญชี (ถ้ามี) กับรายการที่เพิ่งจด — คืน false ถ้าไม่มีอะไรเปลี่ยน
pub fn remember_with_account(links: &mut Vec<PayeeLink>, payee: &str, account: Option<&str>, id: &str) -> bool {
    let acct = account_key(account, None);
    let mut p = key(payee);
    if p.chars().count() < 2 {
        if acct.is_empty() {
            return false;
        }
        p = acct.clone();
    }
    let id = id.trim();
    if id.is_empty() || id.len() > MAX_ID || id.starts_with("local-") || id.chars().any(char::is_control) {
        return false;
    }
    insert(links, PayeeLink { p, id: id.to_string(), raw: clean_raw(payee), acct })
}

/// ใส่ลิงก์ที่รับการตรวจจาก `remember` แล้ว เช่นรายการที่รอซิงก์ในเครื่อง
/// จำกัดไม่เกิน `MAX_PER_PAYEE` ต่อผู้รับ และเวลาเต็ม `MAX_LINKS` จะตัดลิงก์เก่าของผู้รับที่มีหลายรายการก่อน
pub fn insert(links: &mut Vec<PayeeLink>, mut link: PayeeLink) -> bool {
    if links.iter().any(|l| l.id == link.id) {
        return false;
    }
    // รี-นอร์มัลไลซ์กุญแจและลายนิ้วมือบัญชีถ้าเป็นลิงก์ค้างจากคิวเก่า
    let norm = effective_key(&link);
    if norm.chars().count() >= 2 {
        link.p = norm;
    }
    if !link.acct.is_empty() {
        link.acct = account_key(Some(&link.acct), None);
    }
    let new_group = branch_base(&link.p).to_string();
    let new_acct = link.acct.clone();
    links.push(link);

    // 1) จำกัดไม่เกิน MAX_PER_PAYEE ต่อผู้รับ 1 ราย (ลบลิงก์เก่าสุดของผู้รับนั้นออกก่อน)
    let group_positions: Vec<usize> = links
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            branch_base(&effective_key(l)) == new_group
                || (!new_acct.is_empty() && !l.acct.is_empty() && l.acct == new_acct)
        })
        .map(|(i, _)| i)
        .collect();
    if group_positions.len() > MAX_PER_PAYEE {
        let drop_cnt = group_positions.len() - MAX_PER_PAYEE;
        for &idx in group_positions[..drop_cnt].iter().rev() {
            links.remove(idx);
        }
    }

    // 2) ถ้าเกิน MAX_LINKS ให้ตัดลิงก์เก่าสุดของผู้รับที่มีมากกว่า 1 ลิงก์ก่อน เพื่อไม่ให้ผู้รับรายเดียวที่โอนนานๆ ทีหายไป
    while links.len() > MAX_LINKS {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for l in links.iter() {
            *counts.entry(branch_base(&effective_key(l)).to_string()).or_default() += 1;
        }
        let drop_idx = links
            .iter()
            .position(|l| counts.get(branch_base(&effective_key(l))).copied().unwrap_or(0) > 1)
            .unwrap_or(0);
        links.remove(drop_idx);
    }
    true
}

/// ชื่อที่ผู้ใช้มักตั้งให้ผู้รับนี้ (รวมกรณีคงชื่อร้านเดิมไว้แต่แก้หมวดหมู่) — None = ยังไม่เคยตั้งชื่อ/หมวดเอง
pub fn pick<'a>(links: &[PayeeLink], payee: &str, income: bool, entries: impl IntoIterator<Item = Entry<'a>>) -> Option<Pick> {
    pick_with_account(links, payee, None, income, None, entries)
}

struct RankedPick {
    pick: Pick,
    score: f64,
    latest: NaiveDate,
    /// มีประวัติที่ยอดใกล้เคียงกับสลิปใบนี้ไหม (หรือไม่มีข้อมูลยอดให้เทียบ)
    amount_compatible: bool,
}

fn is_default_other(cat: &str) -> bool {
    matches!(cat.trim(), "" | "other" | "other_in")
}

fn rank_groups<'a>(
    links: &[PayeeLink],
    payee: &str,
    account: Option<&str>,
    income: bool,
    slip_amount: Option<f64>,
    entries: impl IntoIterator<Item = Entry<'a>>,
) -> Vec<RankedPick> {
    let k = key(payee);
    let q_acct = account_key(account, None);
    if k.chars().count() < 2 && q_acct.is_empty() {
        return Vec::new();
    }
    // id รายการ → (กุญแจผู้รับที่นอร์มัลไลซ์แล้ว, คะแนนความตรงกัน)
    let mut matched: HashMap<&str, (String, u32)> = HashMap::new();
    for l in links {
        let score = link_match_score(l, &k, &q_acct);
        if score >= 60 {
            matched.insert(l.id.as_str(), (effective_key(l), score));
        }
    }
    if matched.is_empty() {
        return Vec::new();
    }
    // เก็บรายการที่ผ่านเงื่อนไขก่อน เพื่อหาวันล่าสุดสำหรับคำนวณน้ำหนักความสดใหม่ (recency)
    let mut valid: Vec<(Entry<'a>, u32, bool)> = Vec::new();
    for e in entries {
        let Some((link_key, score)) = matched.get(e.id) else {
            continue;
        };
        let note = e.note.trim();
        if e.income != income || note.is_empty() {
            continue;
        }
        let nk = key(note);
        let same_as_raw = (!k.is_empty() && nk == k) || nk == *link_key;
        // ข้ามเฉพาะรายการที่ผู้ใช้ไม่ได้แก้ทั้งชื่อและหมวด (ยังเป็นชื่อบนสลิป + หมวด "อื่นๆ")
        // ถ้าผู้ใช้คงชื่อร้านเดิมไว้แต่แก้หมวด/ไอคอน (เช่น "7-ELEVEN" -> snack) ให้จำหมวดไว้ได้!
        if same_as_raw && is_default_other(e.category) {
            continue;
        }
        valid.push((e, *score, !same_as_raw));
    }
    let Some(newest_date) = valid.iter().map(|(e, _, _)| e.date).max() else {
        return Vec::new();
    };

    // ชื่อ (ตัวเล็ก) → (ชื่อที่แสดงล่าสุด, จำนวนครั้ง, คะแนนรวม, วันล่าสุด, หมวด → (คะแนน, จำนวน), มีประวัติยอดเข้ากันไหม, มีประวัติยอด > 0 ไหม)
    type CatScores = HashMap<String, (f64, usize)>;
    type PayeeGroup = (String, usize, f64, NaiveDate, CatScores, bool, bool);
    let mut groups: HashMap<String, PayeeGroup> = HashMap::new();
    let slip_amt = slip_amount.filter(|a| a.is_finite() && *a > 0.0);
    for (e, score, renamed) in valid {
        let note = e.note.trim();
        let quality = f64::from(score) / 100.0;
        let age_days = (newest_date - e.date).num_days().max(0) as f64;
        // รายการล่าสุดน้ำหนัก 1.0 · เก่า 3 เดือน ~0.5 · เก่า 1 ปี ~0.2
        let recency = 1.0 / (1.0 + age_days / 90.0);
        let rename_boost = if renamed { 1.15 } else { 1.0 };
        let (amount_boost, has_pos_amt, amt_ok) = match (slip_amt, e.amount) {
            (Some(sa), ea) if ea.is_finite() && ea > 0.0 => {
                let diff = (sa - ea).abs();
                let hi = sa.max(ea);
                let lo = sa.min(ea).max(0.01);
                let rel = diff / hi;
                let ratio = hi / lo;
                let boost = if diff < 1.0 || rel <= 0.02 {
                    4.0
                } else if rel <= 0.15 {
                    2.0
                } else if ratio <= 2.5 {
                    1.0
                } else if ratio <= 4.0 {
                    0.35
                } else {
                    0.12
                };
                (boost, true, ratio <= 3.0)
            }
            _ => (1.0, false, true),
        };
        let weight = quality * recency * rename_boost * amount_boost;
        let g = groups
            .entry(note.to_lowercase())
            .or_insert_with(|| (note.to_string(), 0, 0.0, e.date, HashMap::new(), false, false));
        g.1 += 1;
        g.2 += weight;
        if e.date >= g.3 {
            g.0 = note.to_string();
            g.3 = e.date;
        }
        if has_pos_amt {
            g.6 = true;
            if amt_ok {
                g.5 = true;
            }
        }
        let c = g.4.entry(e.category.to_string()).or_insert((0.0, 0));
        c.0 += weight;
        c.1 += 1;
    }

    let mut ranked: Vec<RankedPick> = groups
        .into_values()
        .filter_map(|(note, times, score, latest, cats, any_amt_ok, any_pos_amt)| {
            let category = cats
                .into_iter()
                .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0).then(a.1 .1.cmp(&b.1 .1)).then(b.0.cmp(&a.0)))?
                .0;
            let amount_compatible = slip_amt.is_none() || !any_pos_amt || any_amt_ok;
            Some(RankedPick { pick: Pick { note, category, times }, score, latest, amount_compatible })
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(b.pick.times.cmp(&a.pick.times))
            .then(b.latest.cmp(&a.latest))
            .then(a.pick.note.cmp(&b.pick.note))
    });
    ranked
}

/// เหมือน [`pick`] แต่รับยอดเงินบนสลิปด้วย เพื่อแยกกรณีผู้รับคนเดียวกันแต่จ่ายหลายอย่าง (เช่น ค่าหอ ฿4,500 vs ค่าข้าว ฿60)
/// และไม่เดาอัตโนมัติถ้ายอดบนสลิปห่างจากประวัติทั้งหมดเกิน 3 เท่า (กันเดา "กาแฟ ฿45" ใส่สลิป ฿4,500)
pub fn pick_with_amount<'a>(
    links: &[PayeeLink],
    payee: &str,
    income: bool,
    slip_amount: Option<f64>,
    entries: impl IntoIterator<Item = Entry<'a>>,
) -> Option<Pick> {
    pick_with_account(links, payee, None, income, slip_amount, entries)
}

/// เหมือน [`pick_with_amount`] แต่รับลายนิ้วมือเลขบัญชี/พร้อมเพย์ด้วย (ช่วยจำร้านเดิมได้แม้ชื่อไทย OCR เพี้ยน)
pub fn pick_with_account<'a>(
    links: &[PayeeLink],
    payee: &str,
    account: Option<&str>,
    income: bool,
    slip_amount: Option<f64>,
    entries: impl IntoIterator<Item = Entry<'a>>,
) -> Option<Pick> {
    let ranked = rank_groups(links, payee, account, income, slip_amount, entries);
    ranked.into_iter().find(|r| r.amount_compatible).map(|r| r.pick)
}

/// คืนตัวเลือกประวัติชื่อ+หมวดของผู้รับนี้สูงสุด `limit` รายการ (ไว้แสดงเป็นปุ่มเลือกเร็วบนหน้าสแกน/แชท)
/// รวมรายการที่ยอดต่างกันด้วย เพื่อให้ผู้ใช้เลือกเองได้เมื่อโอนให้คนเดิมในวัตถุประสงค์อื่น
pub fn suggest_with_amount<'a>(
    links: &[PayeeLink],
    payee: &str,
    income: bool,
    slip_amount: Option<f64>,
    entries: impl IntoIterator<Item = Entry<'a>>,
    limit: usize,
) -> Vec<Pick> {
    suggest_with_account(links, payee, None, income, slip_amount, entries, limit)
}

/// เหมือน [`suggest_with_amount`] แต่รองรับลายนิ้วมือเลขบัญชี/พร้อมเพย์
pub fn suggest_with_account<'a>(
    links: &[PayeeLink],
    payee: &str,
    account: Option<&str>,
    income: bool,
    slip_amount: Option<f64>,
    entries: impl IntoIterator<Item = Entry<'a>>,
    limit: usize,
) -> Vec<Pick> {
    if limit == 0 {
        return Vec::new();
    }
    rank_groups(links, payee, account, income, slip_amount, entries)
        .into_iter()
        .take(limit)
        .map(|r| r.pick)
        .collect()
}

/// คืนรายชื่อผู้รับต้นฉบับที่เคยจำไว้สูงสุด `limit` ราย (เรียงจากใช้บ่อยสุด) เพื่อส่งเป็น OCR spelling hint ให้ Vision AI
pub fn known_hints<'a>(
    links: &[PayeeLink],
    entries: impl IntoIterator<Item = Entry<'a>>,
    limit: usize,
) -> Vec<String> {
    if limit == 0 || links.is_empty() {
        return Vec::new();
    }
    let items = summary(links, entries);
    let mut out = Vec::new();
    for m in items {
        let cleaned: String = m
            .raw
            .trim()
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '"' | '\'' | '{' | '}' | '[' | ']' | '<' | '>'))
            .take(44)
            .collect();
        let cleaned = cleaned.trim().to_string();
        if cleaned.chars().count() < 3 {
            continue;
        }
        if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&cleaned)) {
            out.push(cleaned);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

/// ชิปร้านเดิมที่แนะนำให้แตะผูกใน 1 คลิกเมื่อสลิปยังไม่อยู่ในความจำ (เช่น ร้านที่เคยจดเองด้วยยอดเท่ากัน/ใกล้เคียงใน 60 วันล่าสุด)
pub fn fallback_shop_suggestions<'a>(
    entries: impl IntoIterator<Item = Entry<'a>>,
    slip_amount: Option<f64>,
    today: NaiveDate,
    limit: usize,
) -> Vec<Pick> {
    if limit == 0 {
        return Vec::new();
    }
    let cutoff = today - chrono::Duration::days(60);
    let slip_amt = slip_amount.filter(|a| a.is_finite() && *a > 0.0);
    type CatScores = HashMap<String, (f64, usize)>;
    type ShopGroup = (String, usize, f64, NaiveDate, CatScores, bool);
    let mut groups: HashMap<String, ShopGroup> = HashMap::new();
    for e in entries {
        if e.income || e.date < cutoff || e.date > today {
            continue;
        }
        let note = e.note.trim();
        if note.chars().count() < 2 || crate::guess::is_bare_person_name(note) {
            continue;
        }
        let age_days = (today - e.date).num_days().max(0) as f64;
        let recency = 1.0 / (1.0 + age_days / 21.0);
        let (amt_boost, exact_amt) = match (slip_amt, e.amount) {
            (Some(sa), ea) if ea.is_finite() && ea > 0.0 => {
                let diff = (sa - ea).abs();
                let hi = sa.max(ea);
                let rel = diff / hi;
                if diff < 0.5 || rel <= 0.01 {
                    (12.0, true)
                } else if rel <= 0.15 {
                    (3.5, false)
                } else if hi / sa.min(ea).max(0.01) <= 2.0 {
                    (1.0, false)
                } else {
                    (0.25, false)
                }
            }
            _ => (1.0, false),
        };
        let weight = recency * amt_boost;
        let g = groups
            .entry(note.to_lowercase())
            .or_insert_with(|| (note.to_string(), 0, 0.0, e.date, HashMap::new(), false));
        g.1 += 1;
        g.2 += weight;
        if e.date >= g.3 {
            g.0 = note.to_string();
            g.3 = e.date;
        }
        if exact_amt {
            g.5 = true;
        }
        let c = g.4.entry(e.category.to_string()).or_insert((0.0, 0));
        c.0 += weight;
        c.1 += 1;
    }
    let mut out: Vec<(Pick, f64, bool, NaiveDate)> = groups
        .into_values()
        .filter_map(|(note, times, score, latest, cats, exact_amt)| {
            // เสนอเฉพาะร้านที่ยอดตรงกัน หรือร้านที่ผู้ใช้จดซ้ำอย่างน้อย 2 ครั้ง
            if !exact_amt && times < 2 {
                return None;
            }
            let category = cats
                .into_iter()
                .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0).then(a.1 .1.cmp(&b.1 .1)).then(b.0.cmp(&a.0)))?
                .0;
            Some((Pick { note, category, times }, score, exact_amt, latest))
        })
        .collect();
    out.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then(b.1.total_cmp(&a.1))
            .then(b.3.cmp(&a.3))
            .then(a.0.note.cmp(&b.0.note))
    });
    out.into_iter().take(limit).map(|(p, _, _, _)| p).collect()
}

/// รายการผู้รับที่แอปจำชื่อไว้แล้ว (ไว้แสดงในหน้าตั้งค่า)
pub fn summary<'a>(links: &[PayeeLink], entries: impl IntoIterator<Item = Entry<'a>>) -> Vec<Remembered> {
    let all: Vec<Entry<'a>> = entries.into_iter().collect();
    // รวมกุญแจที่เป็นผู้รับคนเดียวกัน (เลือกตัวแทนที่ยาวกว่า/ล่าสุดไว้แสดง)
    let mut reps: Vec<(String, String, String)> = Vec::new();
    for l in links {
        let lk = effective_key(l);
        let disp = if l.raw.is_empty() { lk.clone() } else { l.raw.clone() };
        let same_rep = reps.iter_mut().find(|(k, _, acct)| {
            same(k, &lk) || acct_match_score(acct, &l.acct, k, &lk) >= 60
        });
        if let Some(slot) = same_rep {
            if lk.chars().count() >= slot.0.chars().count() {
                slot.0 = lk;
            }
            if !l.raw.is_empty() && l.raw.chars().count() >= slot.1.chars().count() {
                slot.1 = disp;
            }
            if slot.2.is_empty() && !l.acct.is_empty() {
                slot.2 = l.acct.clone();
            }
        } else {
            reps.push((lk, disp, l.acct.clone()));
        }
    }
    let mut out = Vec::new();
    for (k, raw, acct) in reps {
        let acct_opt = (!acct.is_empty()).then_some(acct.as_str());
        let p = pick_with_account(links, &k, acct_opt, false, None, all.iter().copied())
            .or_else(|| pick_with_account(links, &k, acct_opt, true, None, all.iter().copied()));
        if let Some(p) = p {
            out.push(Remembered { key: k, raw, note: p.note, category: p.category, times: p.times });
        }
    }
    out.sort_by(|a, b| b.times.cmp(&a.times).then(a.raw.cmp(&b.raw)));
    out
}

/// ลืมความจำของผู้รับนี้ทั้งหมด
pub fn forget(links: &mut Vec<PayeeLink>, payee_key: &str) {
    let target = key(payee_key);
    let target = if target.chars().count() >= 2 { target } else { payee_key.to_string() };
    let target_accts: Vec<String> = links
        .iter()
        .filter(|l| same(&effective_key(l), &target) && !l.acct.is_empty())
        .map(|l| l.acct.clone())
        .collect();
    links.retain(|l| {
        let lk = effective_key(l);
        if same(&lk, &target) {
            return false;
        }
        !target_accts.iter().any(|a| acct_match_score(&l.acct, a, &lk, &target) >= 60)
    });
}

/// ตรวจก่อนบันทึกโปรไฟล์
pub fn validate(links: &[PayeeLink]) -> Result<(), &'static str> {
    if links.len() > MAX_LINKS {
        return Err("too many items");
    }
    let bad = |s: &str| s.chars().any(char::is_control);
    let bad_acct = |s: &str| {
        s.len() > MAX_ACCT || !s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'-'))
    };
    if links.iter().any(|l| {
        l.p.is_empty()
            || l.p.chars().count() > MAX_KEY
            || bad(&l.p)
            || l.id.is_empty()
            || l.id.len() > MAX_ID
            || bad(&l.id)
            || l.raw.chars().count() > MAX_KEY
            || bad(&l.raw)
            || bad_acct(&l.acct)
    }) {
        return Err("invalid payee memory");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, day).unwrap()
    }

    fn d_ymd(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn e<'a>(id: &'a str, note: &'a str, category: &'a str, day: u32) -> Entry<'a> {
        Entry { id, income: false, note, category, date: d(day), amount: 0.0 }
    }

    fn e_amt<'a>(id: &'a str, note: &'a str, category: &'a str, date: NaiveDate, amount: f64) -> Entry<'a> {
        Entry { id, income: false, note, category, date, amount }
    }

    #[test]
    fn keys_ignore_titles_spaces_and_masks() {
        assert_eq!(key("นาย สมชาย ใจดี"), key("สมชาย  ใจดี"));
        assert_eq!(key("น.ส. วรรณา ส***"), "วรรณาส");
        assert_eq!(key("MR. Somchai J"), "somchaij");
        assert_eq!(key("Ms Somying"), "somying");
        assert_eq!(key("นาย สมชาย xxxxx"), "สมชาย");
        assert_eq!(key("K. SOMCHAI X."), "somchai");
        assert_eq!(key("พร้อมเพย์ นาย สมชาย ใจดี 081-xxx-1234"), "สมชายใจดี");
        assert_eq!(key("ธนาคารกสิกรไทย น.ส. วรรณา ส xxx-x-x1234-x"), "วรรณาส");
        assert_eq!(key("บริษัท ซีพี ออลล์ จำกัด (มหาชน)"), key("บจก. ซีพี ออลล์ จำกัด"));
        assert_eq!(key("MAXVALU"), "maxvalu");
        assert!(same(&key("นาย สมชาย ใ"), &key("สมชาย ใจดี")));
        assert!(!same(&key("ร้านA"), &key("ร้านB")));
    }

    #[test]
    fn matches_cross_branch_ocr_typos_and_thai_diacritics() {
        // ข้ามสาขา 7-Eleven / Cafe Amazon
        assert!(same(&key("7-ELEVEN 12345"), &key("7-ELEVEN 67890")));
        assert!(same(&key("CAFE AMAZON 0412"), &key("CAFE AMAZON สาขา มช.")));
        assert!(same(&key("ร้านป้าแดง"), &key("ป้าแดง")));
        // OCR อ่านสระ/วรรณยุกต์เพี้ยน
        assert!(same(&key("นาย สมชาย ใจดี"), &key("นาย สมชาย ใจดื")));
        assert!(same(&key("ก๋วยเตี๋ยวหอ4"), &key("กวยเตียวหอ4")));
        // OCR พิมพ์ผิด 1 ตัวในชื่อยาว
        assert!(same(&key("นางสาว วรรณา สุดสวย"), &key("นางสาว วรรณนา สุดสวย")));
        // ชื่อคนละคนต้องไม่ชนกัน
        assert!(!same(&key("นาย สมชาย ใจดี"), &key("นาย สมศักดิ์ ใจดี")));
        assert!(!same(&key("ร้านA"), &key("ร้านB")));
    }

    #[test]
    fn fills_the_name_used_most_and_learns_edits() {
        let mut links = vec![];
        assert!(remember(&mut links, "นางสาว วรรณา ส", "t1"));
        assert!(remember(&mut links, "วรรณา ส", "t2"));
        assert!(remember(&mut links, "น.ส. วรรณา ส", "t3"));
        assert!(!remember(&mut links, "วรรณา ส", "t3"), "same tx twice");
        assert!(!remember(&mut links, "วรรณา ส", "local-1"), "offline id changes later");
        // t1 ยังเป็นชื่อบนสลิป (ไม่นับ) · ก๋วยเตี๋ยว 2 ครั้ง ชนะ ชานม 1 ครั้ง
        let txs = [e("t1", "นางสาว วรรณา ส", "other", 1), e("t2", "ก๋วยเตี๋ยวหอ4", "food", 2), e("t3", "ชานม", "drink", 3), e("t4", "ก๋วยเตี๋ยวหอ4", "food", 4)];
        assert_eq!(pick(&links, "วรรณา ส", false, txs).map(|p| p.note), Some("ชานม".into()), "t4 is not linked");
        remember(&mut links, "วรรณา ส", "t4");
        let p = pick(&links, "นางสาว วรรณา ส", false, txs).unwrap();
        assert_eq!((p.note.as_str(), p.category.as_str(), p.times), ("ก๋วยเตี๋ยวหอ4", "food", 2));
        // คนอื่น / รายรับ → ไม่เติม
        assert!(pick(&links, "สมชาย ใจดี", false, txs).is_none());
        assert!(pick(&links, "วรรณา ส", true, txs).is_none());
    }

    #[test]
    fn remembers_shortened_or_extended_names_and_cross_branch_chains() {
        let mut links = vec![];
        remember(&mut links, "7-ELEVEN 12345", "t1");
        remember(&mut links, "นาย สมชาย ใจดี", "t2");
        remember(&mut links, "น.ส. วรรณา ส", "t3");
        let txs = [
            e("t1", "7-Eleven", "snack", 1),
            e("t2", "สมชาย ค่าหอ", "bill", 2),
            e("t3", "น.ส. วรรณา ส", "other", 3),
        ];
        // ย่อชื่อร้านหรือต่อท้ายชื่อคน → จำได้ ทั้งสาขาเดิมและสาขาใหม่
        let p1 = pick(&links, "7-ELEVEN 12345", false, txs).unwrap();
        assert_eq!((p1.note.as_str(), p1.category.as_str()), ("7-Eleven", "snack"));
        let p1_other_branch = pick(&links, "7-ELEVEN 67890", false, txs).unwrap();
        assert_eq!((p1_other_branch.note.as_str(), p1_other_branch.category.as_str()), ("7-Eleven", "snack"));
        let p2 = pick(&links, "นาย สมชาย ใจดี", false, txs).unwrap();
        assert_eq!((p2.note.as_str(), p2.category.as_str()), ("สมชาย ค่าหอ", "bill"));
        // ชื่อเดิมที่ไม่ได้แก้จากสลิป KBank ("น.ส. วรรณา ส") ต้องไม่โผล่ไปทับสลิป SCB ("นางสาว วรรณา สุดสวย")
        assert!(pick(&links, "นางสาว วรรณา สุดสวย", false, txs).is_none());
    }

    #[test]
    fn legacy_saved_links_benefit_from_new_normalization() {
        // ลิงก์เก่าที่เคยบันทึกไว้ก่อนอัปเกรด (มี xxxxx และชื่อธนาคารติดอยู่ใน p)
        let links = vec![
            PayeeLink { p: "สมชายxxxxx".into(), id: "t1".into(), raw: "นาย สมชาย xxxxx".into(), acct: String::new() },
            PayeeLink { p: "ธนาคารกสิกรไทยวรรณาส".into(), id: "t2".into(), raw: "".into(), acct: String::new() },
        ];
        let txs = [
            e("t1", "ค่าหอพัก", "bill", 1),
            e("t2", "ก๋วยเตี๋ยวหอ4", "food", 2),
        ];
        let p1 = pick(&links, "นาย สมชาย ใจดี", false, txs).unwrap();
        assert_eq!((p1.note.as_str(), p1.category.as_str()), ("ค่าหอพัก", "bill"));
        let p2 = pick(&links, "น.ส. วรรณา ส", false, txs).unwrap();
        assert_eq!((p2.note.as_str(), p2.category.as_str()), ("ก๋วยเตี๋ยวหอ4", "food"));
    }

    #[test]
    fn prefers_recent_renames_and_matching_amounts() {
        let mut links = vec![];
        // เปลี่ยนชื่อเรียกเมื่อเร็วๆ นี้ ควรชนะชื่อเก่าเมื่อ 9 เดือนก่อน
        for (i, id) in ["o1", "o2", "o3"].iter().enumerate() {
            remember(&mut links, "นาย วิทยา ดี", id);
            let _ = i;
        }
        remember(&mut links, "นาย วิทยา ดี", "n1");
        let txs_recent = [
            e_amt("o1", "ข้าวแกง", "food", d_ymd(2026, 1, 10), 50.0),
            e_amt("o2", "ข้าวแกง", "food", d_ymd(2026, 1, 15), 50.0),
            e_amt("o3", "ข้าวแกง", "food", d_ymd(2026, 1, 20), 50.0),
            e_amt("n1", "ข้าวหมูแดง", "food", d_ymd(2026, 11, 20), 55.0),
        ];
        let pr = pick(&links, "นาย วิทยา ดี", false, txs_recent).unwrap();
        assert_eq!(pr.note, "ข้าวหมูแดง");

        // ผู้รับคนเดียวกันแต่จ่าย 2 แบบ: ค่าข้าว ฿60 (3 ครั้ง) vs ค่าหอ ฿4,500 (1 ครั้ง)
        let mut links2 = vec![];
        for id in ["a1", "a2", "a3", "b1"] {
            remember(&mut links2, "นาย สมชาย ใจดี", id);
        }
        let txs_amt = [
            e_amt("a1", "ข้าวเที่ยง", "food", d(10), 60.0),
            e_amt("a2", "ข้าวเที่ยง", "food", d(12), 60.0),
            e_amt("a3", "ข้าวเที่ยง", "food", d(14), 60.0),
            e_amt("b1", "ค่าหอ", "bill", d(1), 4500.0),
        ];
        let rent = pick_with_amount(&links2, "นาย สมชาย ใจดี", false, Some(4500.0), txs_amt).unwrap();
        assert_eq!((rent.note.as_str(), rent.category.as_str()), ("ค่าหอ", "bill"));
        let lunch = pick_with_amount(&links2, "นาย สมชาย ใจดี", false, Some(60.0), txs_amt).unwrap();
        assert_eq!((lunch.note.as_str(), lunch.category.as_str()), ("ข้าวเที่ยง", "food"));
    }

    #[test]
    fn summarizes_and_forgets_remembered_payees() {
        let mut links = vec![];
        remember(&mut links, "น.ส. วรรณา ส", "t1");
        remember(&mut links, "นางสาว วรรณา สุดสวย", "t2");
        remember(&mut links, "7-ELEVEN 12345", "t3");
        let txs = [
            e("t1", "ก๋วยเตี๋ยวหอ4", "food", 1),
            e("t2", "ก๋วยเตี๋ยวหอ4", "food", 2),
            e("t3", "เซเว่นหน้าปากซอย", "snack", 3),
        ];
        let list = summary(&links, txs);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].note, "ก๋วยเตี๋ยวหอ4");
        assert_eq!(list[0].times, 2);
        assert_eq!(list[0].raw, "นางสาว วรรณา สุดสวย");
        forget(&mut links, &list[0].key);
        let after = summary(&links, txs);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].note, "เซเว่นหน้าปากซอย");
    }

    #[test]
    fn caps_per_payee_without_evicting_other_payees_and_validates() {
        let mut links = vec![];
        // ผู้รับที่โอนนานๆ ที (เช่น ค่าหอ) ต้องไม่โดน 7-Eleven ดันหลุด
        remember(&mut links, "นาย สมชาย เจ้าของหอ", "rent1");
        for i in 0..50 {
            remember(&mut links, &format!("7-ELEVEN {:05}", 10000 + i), &format!("s{i}"));
        }
        assert!(links.iter().any(|l| l.id == "rent1"), "rare payee must survive frequent merchant");
        let seven_count = links.iter().filter(|l| branch_base(&l.p) == "7eleven").count();
        assert_eq!(seven_count, MAX_PER_PAYEE);

        // เติมผู้รับไม่ซ้ำเกิน MAX_LINKS → ต้องไม่เกิน MAX_LINKS และผ่าน validate
        let mut many = vec![];
        for i in 0..(MAX_LINKS + 5) {
            remember(&mut many, &format!("ร้านค้าหมายเลข {i} กขค"), &format!("id{i}"));
        }
        assert_eq!(many.len(), MAX_LINKS);
        assert_eq!(many[0].id, "id5");
        assert!(validate(&many).is_ok());
        assert!(validate(&[PayeeLink { p: String::new(), id: "x".into(), raw: String::new(), acct: String::new() }]).is_err());
        assert!(validate(&[PayeeLink { p: "abc".into(), id: "x".into(), raw: "bad\nraw".into(), acct: String::new() }]).is_err());
        assert!(validate(&[PayeeLink { p: "abc".into(), id: "x".into(), raw: "ABC".into(), acct: "bad acct!".into() }]).is_err());
    }

    #[test]
    fn remembers_category_only_edits_and_gates_extreme_amount_mismatch() {
        // คงชื่อร้านบนสลิปไว้เหมือนเดิม แต่แก้หมวดจาก other -> drink → ครั้งหน้าต้องจำหมวด drink ให้!
        let mut links = vec![];
        remember(&mut links, "CAFE AMAZON 0412", "c1");
        let txs = [e_amt("c1", "CAFE AMAZON 0412", "drink", d(5), 65.0)];
        let picked = pick_with_amount(&links, "CAFE AMAZON 0999", false, Some(70.0), txs).unwrap();
        assert_eq!(picked.category, "drink");

        // เคยโอนให้คนนี้แค่ ฿45 กาแฟ → ถ้าสลิปใหม่ ฿4,500 (ต่างกัน 100 เท่า) ห้ามเติมอัตโนมัติเป็น "กาแฟ"
        let mut links2 = vec![];
        remember(&mut links2, "นาย สมชาย ใจดี", "k1");
        let txs2 = [e_amt("k1", "กาแฟ", "drink", d(10), 45.0)];
        assert!(pick_with_amount(&links2, "นาย สมชาย ใจดี", false, Some(4500.0), txs2).is_none());
        // แต่ suggest_with_amount ยังคืนให้แสดงเป็นปุ่มเลือกเร็วได้
        let chips = suggest_with_amount(&links2, "นาย สมชาย ใจดี", false, Some(4500.0), txs2, 3);
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].note, "กาแฟ");

        // ถ้ามีหลายรายการ (7-Eleven ซื้อทั้งขนมและของใช้) suggest_with_amount คืนครบตามลำดับ
        let mut links3 = vec![];
        for id in ["s1", "s2", "s3"] {
            remember(&mut links3, "7-ELEVEN 12345", id);
        }
        let txs3 = [
            e_amt("s1", "ขนมเซเว่น", "snack", d(10), 40.0),
            e_amt("s2", "ขนมเซเว่น", "snack", d(12), 45.0),
            e_amt("s3", "ของใช้เซเว่น", "household", d(11), 220.0),
        ];
        let chips3 = suggest_with_amount(&links3, "7-ELEVEN 67890", false, Some(50.0), txs3, 3);
        assert_eq!(chips3.len(), 2);
        assert_eq!(chips3[0].note, "ขนมเซเว่น");
        assert_eq!(chips3[1].note, "ของใช้เซเว่น");
    }

    #[test]
    fn visual_fold_account_fingerprints_hints_and_fallback_suggestions() {
        // 1) พยัญชนะไทยหน้าตาคล้าย (ภ/ก, ศ/ส, สระหล่น) ต้องยังจับคู่ร้านเดิมได้แม้ไม่มีเลขบัญชี
        assert!(same(&key("นายภาสกร พุทธพงศกร"), &key("นายกาสกร พุทธพงสกร")));
        assert!(same(&key("นายภาสกร พุทธพงศกร"), &key("นายถาสกร พุทธพงสก")));
        assert!(!same(&key("นาย สมชาย ใจดี"), &key("นาย สมศักดิ์ ใจดี")));

        // 2) account_key แปลงเลขบัญชีปิดบัง + ธนาคาร เป็นลายนิ้วมือมาตรฐาน
        assert_eq!(account_key(Some("xxx-x-x1234-x"), Some("ธนาคารกสิกรไทย")), "kbank:1234");
        assert_eq!(account_key(Some("081-xxx-5678"), Some("PromptPay")), "pp:5678");
        assert_eq!(account_key(Some("xxx-x-x99-x"), Some("KBank")), ""); // น้อยกว่า 4 หลักไม่เก็บ

        // 3) ลายนิ้วมือเลขบัญชีช่วยจับคู่ได้ทั้งกรณีชื่อไทย OCR เพี้ยนหนัก และข้ามภาษาไทย/อังกฤษ
        let mut links = vec![];
        assert!(remember_with_account(&mut links, "นายภาสกร พุทธพงศกร", Some("kbank:1234"), "t1"));
        let txs = [e_amt("t1", "ร้านน้ำหอ6ชาย มช.", "drink", d_ymd(2026, 12, 21), 42.0)];
        let cross_lang = pick_with_account(&links, "MR. PHASAKORN P", Some("kbank:1234"), false, Some(42.0), txs).unwrap();
        assert_eq!((cross_lang.note.as_str(), cross_lang.category.as_str()), ("ร้านน้ำหอ6ชาย มช.", "drink"));
        // คนละชื่อโดยสิ้นเชิงในภาษาเดียวกันต้องไม่ชนกันแม้เลขท้ายบังเอิญเหมือนกัน
        assert!(pick_with_account(&links, "นางสาว วิภาดา ศรีสุข", Some("kbank:1234"), false, Some(42.0), txs).is_none());
        // คนละธนาคารต้องไม่ชนกัน
        assert!(pick_with_account(&links, "MR. PHASAKORN P", Some("scb:1234"), false, Some(42.0), txs).is_none());

        // 4) known_hints คืนชื่อต้นฉบับที่สะอาดสำหรับส่งเป็น hint ให้ Vision AI
        let hints = known_hints(&links, txs, 10);
        assert_eq!(hints, vec!["นายภาสกร พุทธพงศกร".to_string()]);

        // 5) fallback_shop_suggestions เสนอร้านที่ยอดตรงกัน (฿42) เป็นตัวแรก แม้ยังไม่มี PayeeLink
        let today = d_ymd(2026, 12, 22);
        let fallback_txs = [
            e_amt("f1", "ร้านน้ำหอ6ชาย มช.", "drink", d_ymd(2026, 12, 21), 42.0),
            e_amt("f2", "ข้าวมันไก่", "food", d_ymd(2026, 12, 20), 60.0),
            e_amt("f3", "ข้าวมันไก่", "food", d_ymd(2026, 12, 19), 60.0),
            e_amt("f4", "นาย สมชาย ใจดี", "other", d_ymd(2026, 12, 21), 42.0), // ชื่อบุคคลล้วนต้องไม่โผล่
        ];
        let fb = fallback_shop_suggestions(fallback_txs, Some(42.0), today, 3);
        assert_eq!(fb[0].note, "ร้านน้ำหอ6ชาย มช.");
        assert_eq!(fb[0].category, "drink");
        assert!(fb.iter().all(|p| p.note != "นาย สมชาย ใจดี"));
    }
}
