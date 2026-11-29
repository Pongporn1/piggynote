//! จำชื่อที่ผู้ใช้ชอบตั้งให้ "ผู้รับเงิน" บนสลิป/ใบเสร็จ
//!
//! ทุกครั้งที่จดจากสลิป แอปจะผูก "ชื่อผู้รับบนสลิป" กับ id ของรายการที่จด (`PayeeLink`)
//! ชื่อที่ผู้ใช้ตั้งจริงจึงอ่านจากโน้ตของรายการนั้นตอนนี้เสมอ — แก้ชื่อทีหลังในประวัติ แอปก็จำชื่อใหม่ให้เอง
//! ครั้งหน้าที่โอนให้ที่เดิม จะเติมชื่อที่ใช้บ่อยที่สุด (เสมอกัน = ล่าสุด) และหมวดของชื่อนั้นให้อัตโนมัติ
//!
//! เก็บในโปรไฟล์ (`discipline.payees`) จึงใช้ได้ทุกเครื่อง และ Worker ใช้เติมการ์ด "จด" จากรูปได้ด้วย

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// เก็บการผูกล่าสุดไม่เกินเท่านี้ (เก่าสุดถูกตัดทิ้งก่อน)
pub const MAX_LINKS: usize = 300;
/// ความยาวสูงสุดของกุญแจชื่อผู้รับ (ตัวอักษร)
pub const MAX_KEY: usize = 60;
/// ความยาวสูงสุดของ id รายการ
pub const MAX_ID: usize = 64;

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
}

const TITLES: [&str; 15] = ["นางสาว", "น.ส.", "นส.", "นาย", "นาง", "ด.ช.", "ด.ญ.", "คุณ", "mrs.", "mrs ", "mr.", "mr ", "ms.", "ms ", "miss "];

/// ทำชื่อผู้รับให้เป็นรูปแบบเดียวกัน: ตัวเล็ก ตัดคำนำหน้า (นาย/นางสาว/Mr. …) ตัดช่องว่าง เครื่องหมาย และ *** ที่ธนาคารปิดไว้
pub fn key(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    for t in TITLES {
        if let Some(rest) = s.strip_prefix(t) {
            if rest.trim().chars().count() >= 2 {
                s = rest.to_string();
            }
            break;
        }
    }
    s.chars()
        .filter(|c| c.is_alphanumeric() || ('\u{0e01}'..='\u{0e4e}').contains(c))
        .take(MAX_KEY)
        .collect()
}

/// ผู้รับคนเดียวกันไหม — เท่ากันเป๊ะ หรือฝั่งหนึ่งถูกตัดท้าย (เช่น "สมชาย ใ" กับ "สมชาย ใจดี") โดยส่วนที่ตรงยาวพอ
fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (short, long) = if a.chars().count() <= b.chars().count() { (a, b) } else { (b, a) };
    short.chars().count() >= 4 && long.starts_with(short)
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
    let p = key(payee);
    let id = id.trim();
    if p.chars().count() < 2 || id.is_empty() || id.len() > MAX_ID || id.starts_with("local-") || id.chars().any(char::is_control) {
        return false;
    }
    insert(links, PayeeLink { p, id: id.to_string(), raw: clean_raw(payee) })
}

/// ใส่ลิงก์ที่รับการตรวจจาก `remember` แล้ว เช่นรายการที่รอซิงก์ในเครื่อง
pub fn insert(links: &mut Vec<PayeeLink>, link: PayeeLink) -> bool {
    if links.iter().any(|l| l.id == link.id) {
        return false;
    }
    links.push(link);
    let extra = links.len().saturating_sub(MAX_LINKS);
    links.drain(..extra);
    true
}

/// ชื่อที่ผู้ใช้มักตั้งให้ผู้รับนี้ (ไม่นับโน้ตที่ยังเป็นชื่อเดิมบนสลิป) — None = ยังไม่เคยตั้งชื่อเอง
pub fn pick<'a>(links: &[PayeeLink], payee: &str, income: bool, entries: impl IntoIterator<Item = Entry<'a>>) -> Option<Pick> {
    let k = key(payee);
    if k.chars().count() < 2 {
        return None;
    }
    let matched: HashMap<&str, &str> = links.iter().filter(|l| same(&l.p, &k)).map(|l| (l.id.as_str(), l.p.as_str())).collect();
    if matched.is_empty() {
        return None;
    }
    // ชื่อ (ตัวเล็ก) → (ชื่อที่แสดงล่าสุด, จำนวนครั้ง, วันล่าสุด, หมวด → จำนวน)
    let mut groups: HashMap<String, (String, usize, NaiveDate, HashMap<String, usize>)> = HashMap::new();
    for e in entries {
        let Some(&link_key) = matched.get(e.id) else {
            continue;
        };
        let note = e.note.trim();
        if e.income != income || note.is_empty() {
            continue;
        }
        let nk = key(note);
        // ข้ามรายการที่ผู้ใช้ไม่ได้แก้ชื่อ (ยังเป็นชื่อเดียวกับบนสลิปเดิมหรือสลิปนี้)
        if nk == k || nk == link_key {
            continue;
        }
        let g = groups.entry(note.to_lowercase()).or_insert_with(|| (note.to_string(), 0, e.date, HashMap::new()));
        g.1 += 1;
        if e.date >= g.2 {
            g.0 = note.to_string();
            g.2 = e.date;
        }
        *g.3.entry(e.category.to_string()).or_default() += 1;
    }
    let (_, (note, times, _, cats)) = groups.into_iter().max_by(|a, b| (a.1 .1, a.1 .2, &b.0).cmp(&(b.1 .1, b.1 .2, &a.0)))?;
    let category = cats.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?.0;
    Some(Pick { note, category, times })
}

/// รายการผู้รับที่แอปจำชื่อไว้แล้ว (ไว้แสดงในหน้าตั้งค่า)
pub fn summary<'a>(links: &[PayeeLink], entries: impl IntoIterator<Item = Entry<'a>>) -> Vec<Remembered> {
    let all: Vec<Entry<'a>> = entries.into_iter().collect();
    // รวมกุญแจที่เป็นผู้รับคนเดียวกัน (เลือกตัวแทนที่ยาวกว่า/ล่าสุดไว้แสดง)
    let mut reps: Vec<(String, String)> = Vec::new();
    for l in links {
        let disp = if l.raw.is_empty() { l.p.clone() } else { l.raw.clone() };
        if let Some(slot) = reps.iter_mut().find(|(k, _)| same(k, &l.p)) {
            if l.p.chars().count() >= slot.0.chars().count() {
                slot.0 = l.p.clone();
            }
            if !l.raw.is_empty() && l.raw.chars().count() >= slot.1.chars().count() {
                slot.1 = disp;
            }
        } else {
            reps.push((l.p.clone(), disp));
        }
    }
    let mut out = Vec::new();
    for (k, raw) in reps {
        let p = pick(links, &k, false, all.iter().copied()).or_else(|| pick(links, &k, true, all.iter().copied()));
        if let Some(p) = p {
            out.push(Remembered { key: k, raw, note: p.note, category: p.category, times: p.times });
        }
    }
    out.sort_by(|a, b| b.times.cmp(&a.times).then(a.raw.cmp(&b.raw)));
    out
}

/// ลืมความจำของผู้รับนี้ทั้งหมด
pub fn forget(links: &mut Vec<PayeeLink>, payee_key: &str) {
    links.retain(|l| !same(&l.p, payee_key));
}

/// ตรวจก่อนบันทึกโปรไฟล์
pub fn validate(links: &[PayeeLink]) -> Result<(), &'static str> {
    if links.len() > MAX_LINKS {
        return Err("too many items");
    }
    let bad = |s: &str| s.chars().any(char::is_control);
    if links.iter().any(|l| {
        l.p.is_empty()
            || l.p.chars().count() > MAX_KEY
            || bad(&l.p)
            || l.id.is_empty()
            || l.id.len() > MAX_ID
            || bad(&l.id)
            || l.raw.chars().count() > MAX_KEY
            || bad(&l.raw)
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

    fn e<'a>(id: &'a str, note: &'a str, category: &'a str, day: u32) -> Entry<'a> {
        Entry { id, income: false, note, category, date: d(day) }
    }

    #[test]
    fn keys_ignore_titles_spaces_and_masks() {
        assert_eq!(key("นาย สมชาย ใจดี"), key("สมชาย  ใจดี"));
        assert_eq!(key("น.ส. วรรณา ส***"), "วรรณาส");
        assert_eq!(key("MR. Somchai J"), "somchaij");
        assert_eq!(key("Ms Somying"), "somying");
        assert!(same(&key("นาย สมชาย ใ"), &key("สมชาย ใจดี")));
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
    fn remembers_shortened_or_extended_names_but_skips_unedited_masks() {
        let mut links = vec![];
        remember(&mut links, "7-ELEVEN 12345", "t1");
        remember(&mut links, "นาย สมชาย ใจดี", "t2");
        remember(&mut links, "น.ส. วรรณา ส", "t3");
        let txs = [
            e("t1", "7-Eleven", "snack", 1),
            e("t2", "สมชาย ค่าหอ", "bill", 2),
            e("t3", "น.ส. วรรณา ส", "other", 3),
        ];
        // ย่อชื่อร้านหรือต่อท้ายชื่อคน → จำได้
        let p1 = pick(&links, "7-ELEVEN 12345", false, txs).unwrap();
        assert_eq!((p1.note.as_str(), p1.category.as_str()), ("7-Eleven", "snack"));
        let p2 = pick(&links, "นาย สมชาย ใจดี", false, txs).unwrap();
        assert_eq!((p2.note.as_str(), p2.category.as_str()), ("สมชาย ค่าหอ", "bill"));
        // ชื่อเดิมที่ไม่ได้แก้จากสลิป KBank ("น.ส. วรรณา ส") ต้องไม่โผล่ไปทับสลิป SCB ("นางสาว วรรณา สุดสวย")
        assert!(pick(&links, "นางสาว วรรณา สุดสวย", false, txs).is_none());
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
    fn keeps_the_newest_links_and_validates() {
        let mut links = vec![];
        for i in 0..(MAX_LINKS + 5) {
            remember(&mut links, "ร้านป้าแดง", &format!("id{i}"));
        }
        assert_eq!(links.len(), MAX_LINKS);
        assert_eq!(links[0].id, "id5");
        assert!(validate(&links).is_ok());
        assert!(validate(&[PayeeLink { p: String::new(), id: "x".into(), raw: String::new() }]).is_err());
        assert!(validate(&[PayeeLink { p: "abc".into(), id: "x".into(), raw: "bad\nraw".into() }]).is_err());
    }
}
