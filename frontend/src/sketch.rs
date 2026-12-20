//! วาดกราฟ/แถบความคืบหน้าแบบลายเส้นมือ เป็น SVG
//!
//! หลักการ: เส้นตรงทุกเส้นถูกแปลงเป็นเส้นโค้งที่ปลายและกลางเส้นขยับแบบสุ่มนิดหน่อย
//! และวาดซ้ำ 2 รอบ เหมือนคนลากดินสอทับเส้นเดิม
//! สุ่มแบบมี "seed" (ใส่เลขเดิม ได้ผลเดิม) เส้นจึงไม่สั่นไปมาทุกครั้งที่หน้าจอวาดใหม่

use crate::i18n::{self, Lang};
use chrono::{Datelike, NaiveDate};

/// ตัวสุ่มเล็กๆ แบบ mulberry32 — เร็วและพอสำหรับงานวาด
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.max(1))
    }
    /// คืนเลข 0.0..1.0
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(1 | t);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
    /// สุ่มในช่วง -amp..amp
    fn j(&mut self, amp: f64) -> f64 {
        (self.next() - 0.5) * 2.0 * amp
    }
}

/// แปลงข้อความเป็นเลข seed (FNV-1a)
pub fn hash(s: &str) -> u32 {
    s.bytes().fold(2_166_136_261u32, |h, b| (h ^ b as u32).wrapping_mul(16_777_619))
}

/// เส้นตรงที่ดูเหมือนลากมือ
fn line(r: &mut Rng, x1: f64, y1: f64, x2: f64, y2: f64, amp: f64) -> String {
    let mx = (x1 + x2) / 2.0 + r.j(amp * 1.4);
    let my = (y1 + y2) / 2.0 + r.j(amp * 1.4);
    format!(
        "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1} ",
        x1 + r.j(amp), y1 + r.j(amp), mx, my, x2 + r.j(amp), y2 + r.j(amp)
    )
}

/// สี่เหลี่ยมลายเส้น (วาดสองรอบ)
fn rect(r: &mut Rng, x: f64, y: f64, w: f64, h: f64, amp: f64) -> String {
    let mut s = String::new();
    for _ in 0..2 {
        s += &line(r, x, y, x + w, y, amp);
        s += &line(r, x + w, y, x + w, y + h, amp);
        s += &line(r, x + w, y + h, x, y + h, amp);
        s += &line(r, x, y + h, x, y, amp);
    }
    s
}

/// พื้นที่ระบายสีที่เบี้ยวนิดๆ (ขอบล่างตรงเพื่อให้แท่งกราฟตั้งบนเส้นฐาน)
fn blob(r: &mut Rng, x: f64, y: f64, w: f64, h: f64, amp: f64) -> String {
    format!(
        "M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Z",
        x + r.j(amp), y + r.j(amp), x + w + r.j(amp), y + r.j(amp), x + w + r.j(amp), y + h, x + r.j(amp), y + h
    )
}

/// แถบความคืบหน้า เช่น "วันนี้ใช้ไปแล้ว 60% ของงบ"
/// เกิน 100% จะเป็นสีแดงและเต็มหลอด
pub fn progress(pct: f64, color: &str, seed: &str) -> String {
    let mut r = Rng::new(hash(seed));
    let (w, h) = (300.0, 22.0);
    let p = pct.clamp(0.0, 1.0);
    let fill_color = if pct > 1.0 { "#f2788f" } else { color };
    let inner = if p > 0.005 {
        let iw = (w - 8.0) * p;
        let b = blob(&mut r, 4.0, 4.0, iw, h - 8.0, 1.2);
        // <g class="prog-fill"> ให้ CSS เล่นแอนิเมชัน "เติมหลอดจากซ้าย"
        format!(r#"<g class="prog-fill"><path d="{b}" fill="{fill_color}"/><path d="{b}" fill="url(#hatch)"/></g>"#)
    } else {
        String::new()
    };
    let outline = rect(&mut r, 1.5, 1.5, w - 3.0, h - 3.0, 1.0);
    format!(
        r#"<svg class="prog" viewBox="0 0 {w} {h}" preserveAspectRatio="none" aria-hidden="true">{inner}<path d="{outline}" class="sk" vector-effect="non-scaling-stroke"/></svg>"#
    )
}

/// ประเภทหลอดพลังสำหรับธีม Pokémon (HP = งบ/เพดานใช้จ่าย, EXP = เป้าออม/ความคืบหน้า)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Hp,
    Exp,
}

/// แถบความคืบหน้าตามแพ็กธีม: Classic = เส้นวาดมือ SVG, Pokémon = หลอด HP/EXP คมชัดแบบเกม
pub fn progress_themed(is_pokemon: bool, pct: f64, color: &str, seed: &str, kind: BarKind) -> String {
    if !is_pokemon {
        return progress(pct, color, seed);
    }
    let w = pct.clamp(0.0, 1.0) * 100.0;
    let (kind_cls, lbl, tone) = match kind {
        BarKind::Hp => {
            let t = if pct > 1.0 {
                "danger"
            } else if pct >= 0.72 {
                "warn"
            } else {
                "ok"
            };
            ("hp", "HP", t)
        }
        BarKind::Exp => {
            let t = if pct >= 1.0 { "done" } else { "exp" };
            ("exp", "EXP", t)
        }
    };
    format!(
        r#"<div class="poke-bar poke-bar-{kind_cls} {tone}" aria-hidden="true"><span class="poke-bar-lbl">{lbl}</span><span class="poke-bar-track"><span class="poke-bar-fill" style="width:{w:.1}%"></span></span></div>"#
    )
}

/// กราฟแท่งรายวันตามแพ็กธีม: Classic = เส้นวาดมือ SVG, Pokémon = Pokédex Stat Bars คมชัด
pub fn day_chart_themed(is_pokemon: bool, lang: Lang, days: &[(NaiveDate, f64)], today: NaiveDate, budget: Option<f64>) -> String {
    if !is_pokemon {
        return day_chart(lang, days, today, budget);
    }
    let (w, h) = (340.0, 180.0);
    let (pl, pr, pt, pb) = (8.0, 8.0, 26.0, 26.0);
    let n = days.len().max(1) as f64;
    let max = days
        .iter()
        .map(|d| d.1)
        .fold(budget.unwrap_or(0.0), f64::max)
        .max(1.0);
    let ch = h - pt - pb;
    let bw = (w - pl - pr) / n;
    let mut out = String::new();

    // เส้นตารางแนวนอนสไตล์ Pokédex Base Stats
    for frac in [0.25, 0.5, 0.75] {
        let gy = h - pb - ch * frac;
        out += &format!(r#"<line x1="{pl:.1}" y1="{gy:.1}" x2="{:.1}" y2="{gy:.1}" class="poke-grid"/>"#, w - pr);
    }

    for (i, (d, v)) in days.iter().enumerate() {
        let bh = (ch * v / max).max(if *v > 0.0 { 3.0 } else { 0.0 });
        let bwid = (bw * 0.64).clamp(4.0, 34.0);
        let x = pl + i as f64 * bw + (bw - bwid) / 2.0;
        let y = h - pb - bh;
        let fill = if *d == today { "#ef5350" } else { "#3b82f6" };
        if *v > 0.0 {
            let rx = (bwid / 2.0).min(5.0);
            out += &format!(
                r#"<g class="bar poke-bar-col" style="--i:{i}"><rect x="{x:.1}" y="{y:.1}" width="{bwid:.1}" height="{bh:.1}" rx="{rx:.1}" fill="{fill}"/></g>"#
            );
            if n <= 10.0 {
                out += &format!(
                    r#"<text x="{:.1}" y="{:.1}" class="cv">{}</text>"#,
                    x + bwid / 2.0,
                    y - 6.0,
                    i18n::short_num(*v)
                );
            }
        }
        let label = if n <= 10.0 {
            Some(i18n::weekday_short(lang, d.weekday().num_days_from_monday() as usize).to_string())
        } else if i % 5 == 0 || *d == today {
            Some(d.day().to_string())
        } else {
            None
        };
        if let Some(l) = label {
            let cls = if *d == today { "cl today" } else { "cl" };
            out += &format!(r#"<text x="{:.1}" y="{:.1}" class="{cls}">{l}</text>"#, x + bwid / 2.0, h - 8.0);
        }
    }

    out += &format!(r#"<line x1="{pl:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" class="poke-axis"/>"#, h - pb, w - pr, h - pb);
    if let Some(b) = budget.filter(|b| *b > 0.0) {
        let y = h - pb - ch * b / max;
        out += &format!(
            r#"<line x1="{pl:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" class="poke-budget-line"/><text x="{:.1}" y="{:.1}" class="cb">{}</text>"#,
            w - pr,
            w - pr,
            y - 5.0,
            i18n::tr(lang, "งบ/วัน", "budget/day")
        );
    }
    format!(r#"<svg class="chart poke-chart" viewBox="0 0 {w} {h}" role="img">{out}</svg>"#)
}

/// กราฟแท่งรายวัน
/// - `days`: (วันที่, ยอด) เรียงจากเก่าไปใหม่
/// - `budget`: ถ้ามีงบต่อวัน จะวาดเส้นประเป็นเส้นงบ
pub fn day_chart(lang: Lang, days: &[(NaiveDate, f64)], today: NaiveDate, budget: Option<f64>) -> String {
    let (w, h) = (340.0, 180.0);
    let (pl, pr, pt, pb) = (6.0, 6.0, 24.0, 26.0);
    let n = days.len().max(1) as f64;
    let max = days
        .iter()
        .map(|d| d.1)
        .fold(budget.unwrap_or(0.0), f64::max)
        .max(1.0);
    let ch = h - pt - pb; // ความสูงพื้นที่กราฟ
    let bw = (w - pl - pr) / n; // ความกว้างต่อแท่ง
    let mut out = String::new();

    for (i, (d, v)) in days.iter().enumerate() {
        let mut r = Rng::new(hash(&d.to_string()));
        let bh = ch * v / max;
        let x = pl + i as f64 * bw + bw * 0.16;
        let bwid = bw * 0.68;
        let y = h - pb - bh;
        let amp = (bwid / 8.0).min(1.4);
        let color = if *d == today { "#ffc2d1" } else { "#b5dcf7" };
        if *v > 0.0 {
            let b = blob(&mut r, x, y, bwid, bh, amp);
            // <g class="bar"> ให้ CSS เล่นแอนิเมชัน "แท่งงอกจากพื้น" ทีละแท่ง (--i = ลำดับ)
            out += &format!(
                r#"<g class="bar" style="--i:{i}"><path d="{b}" fill="{color}"/><path d="{b}" fill="url(#hatch)"/><path d="{}" class="sk"/></g>"#,
                rect(&mut r, x, y, bwid, bh, amp)
            );
            if n <= 10.0 {
                out += &format!(
                    r#"<text x="{:.1}" y="{:.1}" class="cv">{}</text>"#,
                    x + bwid / 2.0, y - 6.0, i18n::short_num(*v)
                );
            }
        }
        // ป้ายใต้แท่ง: 7 วัน = ชื่อวัน, 30 วัน = เลขวันที่ทุก 5 วัน
        let label = if n <= 10.0 {
            Some(i18n::weekday_short(lang, d.weekday().num_days_from_monday() as usize).to_string())
        } else if i % 5 == 0 || *d == today {
            Some(d.day().to_string())
        } else {
            None
        };
        if let Some(l) = label {
            let cls = if *d == today { "cl today" } else { "cl" };
            out += &format!(r#"<text x="{:.1}" y="{:.1}" class="{cls}">{l}</text>"#, x + bwid / 2.0, h - 8.0);
        }
    }

    let mut r = Rng::new(7);
    // เส้นฐาน
    out += &format!(r#"<path d="{}" class="sk"/>"#, line(&mut r, 2.0, h - pb, w - 2.0, h - pb, 1.2));
    // เส้นงบต่อวัน (เส้นประสีแดง)
    if let Some(b) = budget.filter(|b| *b > 0.0) {
        let y = h - pb - ch * b / max;
        out += &format!(
            r#"<path d="{}" class="sk budget"/><text x="{:.1}" y="{:.1}" class="cb">{}</text>"#,
            line(&mut r, 2.0, y, w - 2.0, y, 1.0),
            w - 4.0,
            y - 4.0,
            i18n::tr(lang, "งบ/วัน", "budget/day")
        );
    }
    format!(r#"<svg class="chart" viewBox="0 0 {w} {h}" role="img">{out}</svg>"#)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rng_is_deterministic() {
        let a: Vec<f64> = { let mut r = Rng::new(42); (0..5).map(|_| r.next()).collect() };
        let b: Vec<f64> = { let mut r = Rng::new(42); (0..5).map(|_| r.next()).collect() };
        assert_eq!(a, b);
        assert!(a.iter().all(|v| (0.0..1.0).contains(v)));
    }

    #[test]
    fn pokemon_bars_and_chart_are_crisp_without_hatch() {
        let ok = progress_themed(true, 0.4, "#fff", "s", BarKind::Hp);
        assert!(ok.contains("poke-bar-hp") && ok.contains("ok") && ok.contains("HP") && !ok.contains("hatch"));
        let warn = progress_themed(true, 0.8, "#fff", "s", BarKind::Hp);
        assert!(warn.contains("warn"));
        let danger = progress_themed(true, 1.2, "#fff", "s", BarKind::Hp);
        assert!(danger.contains("danger"));
        let exp = progress_themed(true, 0.5, "#fff", "s", BarKind::Exp);
        assert!(exp.contains("poke-bar-exp") && exp.contains("EXP") && !exp.contains("hatch"));

        let d0 = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let chart = day_chart_themed(true, Lang::Th, &[(d0, 120.0), (d1, 200.0)], d1, Some(150.0));
        assert!(chart.contains("poke-chart") && chart.contains("<rect") && !chart.contains("hatch"));
    }
}
