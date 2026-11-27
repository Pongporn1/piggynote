//! ไฮไลต์คำตอบของแม่หมอเหมียว
//!
//! มี 2 ระดับ:
//! - `Key`  — จุดสำคัญที่ AI เลือกเอง (ครอบด้วย `**…**`) → แถบปากกาเมจิกสีเข้ม
//! - `Fact` — ตัวเลขที่ "จับต้องได้" ที่แอปหาเจอเอง: ยอดเงิน (฿150, 150 บาท), เปอร์เซ็นต์,
//!            วันที่ (30 พ.ย.), จำนวนวัน/ครั้ง → แถบสีอ่อนกว่า
//!
//! ทำแบบนี้เพื่อให้ไฮไลต์ "พอดี" เสมอ แม้ AI จะใส่ `**` น้อยไปหรือลืมใส่ ตัวเลขสำคัญก็ยังเด่น

/// ชนิดของช่วงข้อความ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Plain,
    Key,
    Fact,
}

/// หน่วยที่ตามหลังตัวเลขแล้วนับว่าเป็น "ตัวเลขสำคัญ"
const UNITS: [&str; 12] = ["บาท", "baht", "%", "เปอร์เซ็นต์", "วัน", "ครั้ง", "รายการ", "เดือน", "สัปดาห์", "days", "times", "entries"];
const MONTHS_TH: [&str; 24] = [
    "ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค.",
    "มกราคม", "กุมภาพันธ์", "มีนาคม", "เมษายน", "พฤษภาคม", "มิถุนายน", "กรกฎาคม", "สิงหาคม", "กันยายน", "ตุลาคม", "พฤศจิกายน", "ธันวาคม",
];
const MONTHS_EN: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// แยกข้อความเป็นช่วงๆ พร้อมชนิดไฮไลต์ (ช่วงติดกันที่ชนิดเดียวกันถูกรวมแล้ว)
pub fn split(text: &str) -> Vec<(String, Mark)> {
    let mut out: Vec<(String, Mark)> = vec![];
    let parts: Vec<&str> = text.split("**").collect();
    // ** ไม่ครบคู่ → ช่วงสุดท้ายไม่นับเป็น Key
    let odd = parts.len() % 2 == 0;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        let key = i % 2 == 1 && !(odd && i == parts.len() - 1);
        if key {
            push(&mut out, part, Mark::Key);
        } else {
            for (s, m) in facts(part) {
                push(&mut out, &s, m);
            }
        }
    }
    out
}

fn push(out: &mut Vec<(String, Mark)>, s: &str, m: Mark) {
    match out.last_mut() {
        Some(last) if last.1 == m => last.0.push_str(s),
        _ => out.push((s.to_string(), m)),
    }
}

/// หาตัวเลขสำคัญในข้อความธรรมดา
fn facts(text: &str) -> Vec<(String, Mark)> {
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut plain = String::new();
    let mut i = 0;
    while i < c.len() {
        if let Some(end) = fact_at(&c, i) {
            if !plain.is_empty() {
                out.push((std::mem::take(&mut plain), Mark::Plain));
            }
            out.push((c[i..end].iter().collect(), Mark::Fact));
            i = end;
        } else {
            plain.push(c[i]);
            i += 1;
        }
    }
    if !plain.is_empty() {
        out.push((plain, Mark::Plain));
    }
    out
}

/// อ่านตัวเลข 1,234.50 เริ่มที่ i → ตำแหน่งหลังตัวเลข (ต้องลงท้ายด้วยหลัก)
fn number(c: &[char], i: usize) -> Option<usize> {
    if !c.get(i)?.is_ascii_digit() {
        return None;
    }
    let mut j = i;
    while j < c.len() && (c[j].is_ascii_digit() || ((c[j] == ',' || c[j] == '.') && c.get(j + 1).is_some_and(|d| d.is_ascii_digit()))) {
        j += 1;
    }
    Some(j)
}

fn starts_with(c: &[char], i: usize, word: &str, ignore_case: bool) -> Option<usize> {
    let w: Vec<char> = word.chars().collect();
    let got = c.get(i..i + w.len())?;
    let same = if ignore_case { got.iter().zip(&w).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase())) } else { got == w.as_slice() };
    same.then_some(i + w.len())
}

fn is_hspace(ch: char) -> bool {
    matches!(ch, ' ' | '\u{00a0}' | '\u{202f}' | '\u{2009}' | '\u{2007}' | '\u{200a}')
}

/// ตัวเลขสำคัญที่เริ่มตรงตำแหน่ง i → ตำแหน่งจบ
fn fact_at(c: &[char], i: usize) -> Option<usize> {
    // ต้องไม่ต่อท้ายตัวอักษรอังกฤษ/ตัวเลข (เช่น "A4", "12" กลางตัวเลข) — ตัวไทยติดกันได้ เพราะภาษาไทยไม่เว้นวรรค ("วันละ150บาท")
    if i > 0 && ((c[i - 1].is_alphanumeric() && !is_thai(c[i - 1])) || c[i - 1].is_ascii_digit()) {
        return None;
    }
    // ฿150 / -฿150 / −฿150 / ฿1,250.50
    let is_minus = matches!(c[i], '-' | '−' | '\u{2011}');
    let s = if is_minus && c.get(i + 1) == Some(&'฿') { i + 1 } else { i };
    if c.get(s) == Some(&'฿') {
        let mut n_start = s + 1;
        while c.get(n_start).is_some_and(|ch| is_hspace(*ch)) {
            n_start += 1;
        }
        let end = number(c, n_start)?;
        // "฿150/วัน" หรือ "฿150 ต่อวัน" → รวมหน่วยต่อวันด้วย
        return Some(per_unit(c, end));
    }
    if is_minus {
        return None;
    }
    let n_end = number(c, i)?;
    let mut j = n_end;
    while c.get(j).is_some_and(|ch| is_hspace(*ch)) {
        j += 1;
    }
    for u in UNITS {
        if let Some(e) = starts_with(c, j, u, true) {
            return Some(if u == "บาท" || u == "baht" { per_unit(c, e) } else { e });
        }
    }
    // วันที่: 30 พ.ย. / 30 พฤศจิกายน / 30 Nov (+ ปี)
    let month_end = MONTHS_TH.iter().find_map(|m| starts_with(c, j, m, false)).or_else(|| MONTHS_EN.iter().find_map(|m| starts_with(c, j, m, true)));
    if let Some(mut e) = month_end {
        // กินตัวอักษรที่เหลือของชื่อเดือนอังกฤษ (Nov → November)
        while e < c.len() && c[e].is_ascii_alphabetic() {
            e += 1;
        }
        // ปีต่อท้าย (2569 / 2026 / 69)
        if c.get(e).is_some_and(|ch| is_hspace(*ch)) {
            let mut y_start = e + 1;
            while c.get(y_start).is_some_and(|ch| is_hspace(*ch)) {
                y_start += 1;
            }
            if let Some(y) = number(c, y_start).filter(|y| (2..=4).contains(&(y - y_start))) {
                e = y;
            }
        }
        return Some(e);
    }
    None
}

/// ต่อท้าย "/วัน", "ต่อวัน", "/เดือน", "ต่อเดือน", "a day"
fn per_unit(c: &[char], e: usize) -> usize {
    let mut s = e;
    while c.get(s).is_some_and(|ch| is_hspace(*ch)) {
        s += 1;
    }
    for tail in ["/วัน", "ต่อวัน", "/เดือน", "ต่อเดือน", "/day", "a day", "per day", "/month"] {
        if let Some(x) = starts_with(c, s, tail, true) {
            return x;
        }
    }
    e
}

fn is_thai(ch: char) -> bool {
    ('\u{0E00}'..='\u{0E7F}').contains(&ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(t: &str) -> Vec<(&'static str, String)> {
        split(t)
            .into_iter()
            .filter(|(_, m)| *m != Mark::Plain)
            .map(|(s, m)| (if m == Mark::Key { "key" } else { "fact" }, s))
            .collect()
    }

    #[test]
    fn keeps_ai_highlights_and_adds_numbers() {
        let r = marked("ใช้หมวดเครื่องดื่มไป **150 บาท** ต่ำกว่าขีดจำกัด (300 บาท) ลองจำกัดให้เหลือ 100 บาทต่อเดือน");
        assert_eq!(r, vec![("key", "150 บาท".into()), ("fact", "300 บาท".into()), ("fact", "100 บาทต่อเดือน".into())]);
    }

    #[test]
    fn finds_money_dates_and_counts() {
        let r = marked("ถ้าใช้วันละ ฿150 เงินจะพอถึง พฤ. 19 พ.ย. (อีก 3 วัน) ลดไป 12% ได้ -฿1,569.93");
        assert_eq!(
            r,
            vec![("fact", "฿150".into()), ("fact", "19 พ.ย.".into()), ("fact", "3 วัน".into()), ("fact", "12%".into()), ("fact", "-฿1,569.93".into())]
        );
        assert_eq!(marked("At ฿150/day it lasts until 19 Nov 2026"), vec![("fact", "฿150/day".into()), ("fact", "19 Nov 2026".into())]);
    }

    #[test]
    fn ignores_numbers_inside_names_and_plain_numbers() {
        // ชื่อร้าน "ร้านน้ำอชาย4มช" / ปีเฉยๆ / เลขไม่มีหน่วย → ไม่ไฮไลต์
        assert!(marked("ร้านน้ำอชาย4มช อีกนิด ข้อ 2 ของปี 2026").is_empty());
        // ** ไม่ครบคู่ → ไม่เป็นไฮไลต์ แต่ตัวเลขยังถูกจับได้
        assert_eq!(marked("ok **฿50"), vec![("fact", "฿50".into())]);
    }

    #[test]
    fn detects_unicode_horizontal_whitespace_and_minus() {
        assert_eq!(
            marked("ลดชานมประหยัด ≈ 30\u{202f}บาท ต่อเดือน และ 1,234\u{00a0}บาท ฿\u{202f}500 −฿459"),
            vec![
                ("fact", "30\u{202f}บาท ต่อเดือน".into()),
                ("fact", "1,234\u{00a0}บาท".into()),
                ("fact", "฿\u{202f}500".into()),
                ("fact", "−฿459".into()),
            ]
        );
    }
}
