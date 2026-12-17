//! สมองหมู — เรียนรู้นิสัยการใช้เงินจากข้อมูลจริง ยิ่งจดนานยิ่งแม่น
//!
//! ทำงาน 4 ขั้น:
//! 1. **เรียนรู้** — แปลงรายการเป็น "ใช้วันละเท่าไหร่" ย้อนหลังสูงสุด 180 วัน
//!    แล้วลองสูตรทำนายหลายแบบ (เฉลี่ยล่าสุด / เฉลี่ยยาว / ถ่วงน้ำหนักวันใหม่ / แยกตามวันในสัปดาห์)
//! 2. **สอบตัวเอง (backtest)** — ย้อนเวลาไปทีละวัน ให้แต่ละสูตรทายยอด 7 วันถัดไป แล้วเทียบกับที่ใช้จริง
//!    สูตรไหนพลาดน้อยสุดกับ "ข้อมูลของคนนี้" ก็ใช้สูตรนั้น — ไม่ได้เดาว่าสูตรไหนดี แต่วัดจริง
//! 3. **จำลองอนาคต (Monte Carlo)** — สุ่มวันแบบที่เคยเกิดจริง (วันใช้เยอะ วันไม่ใช้เลย) หลายร้อยรอบ
//!    ได้ทั้ง "วันที่น่าจะหมด" และ "ช่วงที่เป็นไปได้" + โอกาสที่เงินจะพอถึงวันเป้าหมาย
//! 4. **จับนิสัย** — วันไหนใช้เยอะ, หลังเงินเข้าใช้มือเติบไหม, หมวดไหนพุ่ง, ซื้ออะไรซ้ำบ่อย,
//!    รายจ่ายที่จ่ายทุกเดือนแต่ยังไม่ได้ตั้งเป็นรายการประจำ
//!
//! ทุกอย่างเป็นคณิตศาสตร์ล้วน ไม่เรียกเน็ต — รันได้ทั้งในมือถือ (สดทุกครั้งที่เปิด) และบนเซิร์ฟเวอร์ (สรุปรายสัปดาห์)

use crate::discipline::{About, Planned};
use crate::model::{Kind, Loan, Recurring, Tx};
use crate::plan::{self, Projection};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// ใช้ข้อมูลย้อนหลังสูงสุดกี่วัน (นิสัยเก่าเกินครึ่งปีไม่ค่อยบอกอนาคต)
pub const MAX_HISTORY: i64 = 180;
/// ต้องมีข้อมูลอย่างน้อยกี่วัน (ไม่นับวันนี้) สมองถึงจะเริ่มทำงาน
pub const MIN_DAYS: usize = 3;
/// มีข้อมูลกี่วันถึงจะเริ่ม "สอบตัวเอง" และเลือกสูตรได้
pub const BACKTEST_DAYS: usize = 28;
/// ทายล่วงหน้ากี่วันตอนสอบ
const HORIZON: usize = 7;
/// จำลองอนาคตกี่รอบ
const SIMS: usize = 300;

// ───────────────────────── 1) ข้อมูลรายวัน ─────────────────────────

/// ยอดใช้รายวัน เรียงจากวัน `start` ถึงวันสุดท้าย
///
/// วันที่ "ไม่ได้จด" ไม่ได้แปลว่าใช้ ฿0 เสมอไป (อาจลืมจด) — `known` บอกว่าวันไหนเรารู้ยอดจริง:
/// มีรายจ่ายที่จดเอง / ผู้ใช้กด "วันนี้ไม่ได้ใช้เงิน" / วันนั้นเปิดแอปจดอะไรสักอย่าง (เช่นรายรับ)
/// วันที่ไม่รู้ สูตรทำนายจะข้ามไป แทนที่จะนับเป็นศูนย์ (นับเป็นศูนย์ = ทายต่ำเกิน = บอกว่าเงินพอนานเกินจริง)
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub start: NaiveDate,
    /// ยอดที่จดไว้จริงของแต่ละวัน (วันที่ไม่รู้ = 0)
    pub days: Vec<f64>,
    /// วันนี้รู้ยอดจริงไหม
    pub known: Vec<bool>,
    /// รายการก้อนใหญ่นานๆ ที (ช้อปปิ้ง ค่าหมอ ของขวัญ) — (index วัน, ยอด) รวมอยู่ใน `days` ด้วย
    /// แยกไว้เพราะเกิด "บางวัน" ไม่ใช่ "ทุกวันนิดหน่อย" จำลองแยกจะได้ช่วงวันที่สมจริงกว่า
    pub lumps: Vec<(usize, f64)>,
    /// รอบเงินเข้า (ถ้าจับได้) — ใช้แทน "ต้น/กลาง/ปลายเดือน" ตามปฏิทิน
    pub cycle: Cycle,
}

impl Series {
    pub fn date(&self, i: usize) -> NaiveDate {
        self.start + Duration::days(i as i64)
    }
    pub fn end(&self) -> NaiveDate {
        self.date(self.days.len().saturating_sub(1))
    }
    fn head(&self, n: usize) -> Series {
        Series {
            start: self.start,
            days: self.days[..n].to_vec(),
            known: self.known[..n].to_vec(),
            lumps: self.lumps.iter().copied().filter(|(i, _)| *i < n).collect(),
            cycle: self.cycle.clone(),
        }
    }
    /// น้ำหนักของแต่ละวัน: รู้ยอด = 1, วันที่ว่าง = `1 − โอกาสที่ลืมจด` (นับเป็น ฿0 แค่บางส่วน)
    ///
    /// วันที่ว่างอาจเป็นได้ทั้ง "ไม่ได้ใช้จริง" และ "ลืมจด" — นับเป็นศูนย์ครึ่งหนึ่ง ทางคณิตศาสตร์เท่ากับ
    /// เติมวันนั้นด้วย "ครึ่งหนึ่งของที่คาดว่าใช้" ซึ่งพลาดน้อยสุดเมื่อไม่รู้ว่าแบบไหน
    /// ถ้าผู้ใช้กด "วันนี้ไม่ได้ใช้เงิน" เป็นประจำ วันที่ยังว่างอยู่ก็น่าจะเป็นการลืมจด → นับเป็นศูนย์น้อยลง
    fn weights(&self) -> Vec<f64> {
        let q = self.forgot_chance();
        self.known.iter().map(|k| if *k { 1.0 } else { 1.0 - q }).collect()
    }
    /// โอกาสที่วันว่าง = ลืมจด (0.5 ถ้าไม่เคยกด "ไม่ได้ใช้เงิน", สูงสุด 0.9)
    fn forgot_chance(&self) -> f64 {
        let n = self.days.len();
        let from = n.saturating_sub(60);
        let unknown = (from..n).filter(|i| !self.known[*i]).count() as f64;
        let marked = (from..n).filter(|i| self.known[*i] && self.days[*i] <= 0.0).count() as f64;
        if unknown + marked <= 0.0 { 0.5 } else { (0.5 + 0.4 * marked / (marked + unknown)).min(0.9) }
    }
    /// ยอดรายวันที่ไม่รวมก้อนใหญ่
    fn regular(&self) -> Vec<f64> {
        let mut x = self.days.clone();
        for (i, a) in &self.lumps {
            x[*i] = (x[*i] - a).max(0.0);
        }
        x
    }
    pub fn known_days(&self) -> usize {
        self.known.iter().filter(|k| **k).count()
    }
    /// ก้อนใหญ่เกิดบ่อยแค่ไหน (ต่อวันที่รู้ยอด) และเฉลี่ยก้อนละเท่าไหร่ — ดูเฉพาะ `upto` วันแรก
    fn lump_stats(&self, upto: usize) -> (f64, Vec<f64>) {
        let known = self.known[..upto.min(self.known.len())].iter().filter(|k| **k).count();
        let amounts: Vec<f64> = self.lumps.iter().filter(|(i, _)| *i < upto).map(|x| x.1).collect();
        if known == 0 || amounts.is_empty() { (0.0, vec![]) } else { (amounts.len() as f64 / known as f64, amounts) }
    }
}

/// วันหยุดราชการไทยที่วันที่ตายตัว (เดือน, วัน)
const HOLIDAYS: [(u32, u32); 15] = [
    (1, 1), (4, 6), (4, 13), (4, 14), (4, 15), (5, 1), (5, 4), (6, 3), (7, 28), (8, 12), (10, 13), (10, 23), (12, 5), (12, 10), (12, 31),
];
/// วันหยุดตามจันทรคติ (มาฆบูชา วิสาขบูชา อาสาฬหบูชา เข้าพรรษา) + วันหยุดชดเชยที่ประกาศแล้ว — เปลี่ยนทุกปี
const LUNAR_HOLIDAYS: [(i32, u32, u32); 18] = [
    (2025, 2, 12), (2025, 5, 11), (2025, 5, 12), (2025, 7, 10), (2025, 7, 11),
    (2026, 3, 3), (2026, 5, 31), (2026, 6, 1), (2026, 7, 29), (2026, 7, 30),
    (2027, 2, 21), (2027, 2, 22), (2027, 5, 20), (2027, 7, 18), (2027, 7, 19), (2027, 7, 20),
    (2028, 2, 10), (2028, 5, 8),
];

pub fn is_holiday(d: NaiveDate) -> bool {
    HOLIDAYS.contains(&(d.month(), d.day())) || LUNAR_HOLIDAYS.contains(&(d.year(), d.month(), d.day()))
}

/// "ชนิดของวัน" 0–6 (จันทร์=0 … อาทิตย์=6) — วันหยุดราชการนับเป็นวันเสาร์ เพราะคนใช้เงินแบบวันหยุด
fn dow(d: NaiveDate) -> usize {
    if is_holiday(d) { 5 } else { d.weekday().num_days_from_monday() as usize }
}

/// ช่วงของเดือนตามปฏิทิน: 0 = ต้นเดือน (1–10), 1 = กลางเดือน (11–20), 2 = ปลายเดือน (21–สิ้นเดือน)
/// ใช้เมื่อยังจับรอบเงินเข้าไม่ได้
fn phase(d: NaiveDate) -> usize {
    ((d.day() - 1) / 10).min(2) as usize
}

/// รอบเงินเข้า: วันที่เงินก้อน (เงินเดือน/ค่าขนม) เข้า ทั้งที่ผ่านมาและที่คาดว่าจะเข้า
/// คนเราใช้มือเติบ "หลังเงินเข้า" และรัดเข็มขัด "ก่อนเงินเข้า" — ไม่ใช่ตามวันที่ 1 ของเดือน
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cycle {
    paydays: Vec<NaiveDate>,
}

impl Cycle {
    /// จับรอบจากรายรับก้อนใหญ่ที่ผ่านมา + รายรับประจำที่ตั้งไว้ ต้องห่างกันราว 20–40 วันถึงจะนับเป็นรอบเดือน
    pub fn detect(txs: &[Tx], recs: &[Recurring], from: NaiveDate, through: NaiveDate, until: NaiveDate, avg: f64) -> Cycle {
        let floor = (avg * 7.0).max(300.0);
        let mut days: Vec<NaiveDate> = txs
            .iter()
            .filter(|t| t.kind == Kind::Income && t.amount >= floor && t.date >= from - Duration::days(45) && t.date <= through)
            .map(|t| t.date)
            .collect();
        for r in recs.iter().filter(|r| r.active && r.kind == Kind::Income && r.amount >= floor) {
            let mut d = plan::next_pay_date(r, through);
            while d <= until + Duration::days(40) {
                days.push(d);
                d = plan::next_pay_date(r, d);
            }
        }
        days.sort_unstable();
        // เงินเข้าหลายก้อนในไม่กี่วัน = รอบเดียวกัน
        let mut uniq: Vec<NaiveDate> = vec![];
        for d in days {
            if uniq.last().is_none_or(|l| (d - *l).num_days() > 7) {
                uniq.push(d);
            }
        }
        if uniq.len() < 2 {
            return Cycle::default();
        }
        let mut gaps: Vec<i64> = uniq.windows(2).map(|w| (w[1] - w[0]).num_days()).collect();
        gaps.sort_unstable();
        let gap = gaps[gaps.len() / 2];
        if !(20..=40).contains(&gap) {
            return Cycle::default();
        }
        // ต่อรอบออกไปทั้งก่อนหน้าและอนาคต (ตามระยะห่างปกติ) ให้ครอบคลุมช่วงที่ต้องใช้
        let step = Duration::days(gap);
        while uniq[0] > from - step {
            let d = uniq[0] - step;
            uniq.insert(0, d);
        }
        while *uniq.last().unwrap_or(&until) < until + step {
            let d = *uniq.last().unwrap_or(&until) + step;
            uniq.push(d);
        }
        Cycle { paydays: uniq }
    }

    pub fn is_known(&self) -> bool {
        !self.paydays.is_empty()
    }

    /// อยู่ส่วนไหนของรอบ: 0 = หลังเงินเข้าใหม่ๆ, 1 = กลางรอบ, 2 = ใกล้เงินเข้ารอบหน้า
    fn phase(&self, d: NaiveDate) -> usize {
        let last = self.paydays.iter().rev().find(|p| **p <= d);
        let next = self.paydays.iter().find(|p| **p > d);
        match (last, next) {
            (Some(a), Some(b)) if (20..=40).contains(&(*b - *a).num_days()) => {
                let pos = (d - *a).num_days() as f64 / (*b - *a).num_days() as f64;
                ((pos * 3.0).floor() as usize).min(2)
            }
            _ => phase(d),
        }
    }
}

/// รายจ่ายที่ "จดเอง" (ไม่นับรายจ่ายประจำที่แอปลงให้ — พวกนั้นรู้วันล่วงหน้าอยู่แล้ว ไม่ต้องทาย)
fn manual(t: &Tx) -> bool {
    t.kind == Kind::Expense && !t.is_auto()
}

/// สร้างชุดข้อมูลรายวัน ตั้งแต่วันแรกที่จด ถึง `through` (ไม่มีวันที่กด "ไม่ได้ใช้เงิน")
pub fn series(txs: &[Tx], through: NaiveDate) -> Option<Series> {
    series_with(txs, through, &[], &[])
}

/// สร้างชุดข้อมูลรายวัน พร้อมบอกว่าวันไหนรู้ยอดจริง
/// `no_spend` = วันที่ผู้ใช้ยืนยันว่าไม่ได้ใช้เงิน
pub fn series_with(txs: &[Tx], through: NaiveDate, no_spend: &[NaiveDate], recs: &[Recurring]) -> Option<Series> {
    let first = txs.iter().filter(|t| manual(t)).map(|t| t.date).min()?;
    if first > through {
        return None;
    }
    let start = first.max(through - Duration::days(MAX_HISTORY - 1));
    let n = ((through - start).num_days() + 1) as usize;
    let idx = |d: NaiveDate| (d >= start && d <= through).then(|| (d - start).num_days() as usize);
    let mut days = vec![0.0; n];
    let mut known = vec![false; n];
    let mut amounts = vec![];
    for t in txs.iter().filter(|t| manual(t)) {
        if let Some(i) = idx(t.date) {
            days[i] += t.amount;
            known[i] = true;
            amounts.push((i, t.amount));
        }
    }
    for d in no_spend {
        if let Some(i) = idx(*d) {
            known[i] = true;
        }
    }
    // วันที่จดรายรับของวันนั้นไว้ แต่ไม่มีรายจ่าย = เปิดแอปมาจดแล้ว น่าจะไม่ได้ใช้เงินจริง
    for t in txs.iter().filter(|t| !t.is_auto() && t.kind == Kind::Income) {
        if let Some(i) = idx(t.date) {
            known[i] = true;
        }
    }
    // ก้อนใหญ่: แพงกว่ารายการปกติ (ค่ากลาง) 5 เท่า, เกิน 2.5 เท่าของที่ใช้ต่อวัน และเกิน ฿300 — ต้องเกิดอย่างน้อย 2 ครั้ง
    let mut sorted: Vec<f64> = amounts.iter().map(|x| x.1).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median_tx = quantile(&sorted, 0.5);
    let k = known.iter().filter(|k| **k).count().max(1) as f64;
    let avg = days.iter().sum::<f64>() / k;
    let floor = (median_tx * 5.0).max(avg * 2.5).max(300.0);
    let mut lumps: Vec<(usize, f64)> = amounts.into_iter().filter(|x| x.1 >= floor).collect();
    if lumps.len() < 2 {
        lumps.clear();
    }
    let cycle = Cycle::detect(txs, recs, start, through, through + Duration::days(MAX_HISTORY * 2), avg);
    Some(Series { start, days, known, lumps, cycle })
}

// ───────────────────────── 2) สูตรทำนาย ─────────────────────────

/// สูตรที่สมองมีให้เลือก
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    /// เฉลี่ย 14 วันล่าสุด (สูตรเดิมของแอป — ใช้เป็นเส้นเทียบ)
    Recent,
    /// เฉลี่ยทั้งหมดที่มี (เหมาะกับคนใช้สม่ำเสมอ)
    Steady,
    /// ให้น้ำหนักวันใหม่มากกว่าวันเก่า (เหมาะกับคนที่นิสัยกำลังเปลี่ยน)
    Smooth,
    /// แยกตามวันในสัปดาห์ เช่น ศุกร์-เสาร์ใช้เยอะ (เหมาะกับคนมีจังหวะรายสัปดาห์)
    Weekly,
    /// เหมือน Weekly แต่ไม่ให้ "วันจ่ายก้อนใหญ่นานๆ ที" ดึงค่าเพี้ยน
    WeeklyCalm,
    /// Weekly + ช่วงของรอบเงินเข้า (หลังเงินเข้ามือเติบ ก่อนเงินเข้ารัดเข็มขัด) — ต้องมีข้อมูล 60 วันขึ้นไป
    Monthly,
    /// ผสมหลายสูตรตามความแม่นของแต่ละสูตร (ไม่ใช่สูตรเดี่ยว — มีไว้บอกผู้ใช้เท่านั้น)
    Blend,
}

const ALL_MODELS: [ModelKind; 6] =
    [ModelKind::Recent, ModelKind::Steady, ModelKind::Smooth, ModelKind::Weekly, ModelKind::WeeklyCalm, ModelKind::Monthly];

/// สูตรที่ "ฟิต" แล้ว: ระดับการใช้ต่อวัน × ตัวคูณของวันในสัปดาห์ × ตัวคูณของช่วงรอบเงิน
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub level: f64,
    /// จันทร์=0 … อาทิตย์=6
    pub dow: [f64; 7],
    /// หลังเงินเข้า / กลางรอบ / ก่อนเงินเข้า (หรือ ต้น/กลาง/ปลายเดือน ถ้าไม่รู้รอบ)
    pub phase: [f64; 3],
}

impl Fit {
    pub fn predict(&self, d: NaiveDate, c: &Cycle) -> f64 {
        self.level * self.dow[dow(d)] * self.phase[c.phase(d)]
    }
}

/// สูตรพร้อมใช้: ผสมหลายสูตร (น้ำหนักรวม = 1) + ค่าเฉลี่ยของก้อนใหญ่ต่อวัน
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub parts: Vec<(f64, Fit)>,
    pub cycle: Cycle,
    /// โอกาสเกิดก้อนใหญ่ต่อวัน
    pub lump_rate: f64,
    /// ยอดก้อนใหญ่ที่เคยเกิด (ไว้สุ่มตอนจำลอง)
    pub lump_amounts: Vec<f64>,
}

impl Model {
    /// ยอดใช้ทั่วไปที่คาดของวัน `d` (ไม่รวมก้อนใหญ่)
    pub fn regular(&self, d: NaiveDate) -> f64 {
        self.parts.iter().map(|(w, f)| w * f.predict(d, &self.cycle)).sum()
    }
    /// ยอดเฉลี่ยของก้อนใหญ่ต่อวัน
    pub fn lump_per_day(&self) -> f64 {
        self.lump_rate * mean(&self.lump_amounts)
    }
    /// ยอดใช้ที่คาดของวัน `d` (รวมค่าเฉลี่ยก้อนใหญ่)
    pub fn predict(&self, d: NaiveDate) -> f64 {
        self.regular(d) + self.lump_per_day()
    }
    pub fn level(&self) -> f64 {
        self.parts.iter().map(|(w, f)| w * f.level).sum::<f64>() + self.lump_per_day()
    }
    /// ปรับระดับการใช้ทั้งหมดเป็น `level` (ไว้ผสมกับค่าตั้งต้นจาก "เกี่ยวกับฉัน")
    fn rescale(&mut self, level: f64) {
        let now = self.level();
        if now > 0.0 {
            let k = level / now;
            self.parts.iter_mut().for_each(|(_, f)| f.level *= k);
            self.lump_amounts.iter_mut().for_each(|a| *a *= k);
        } else {
            self.parts = vec![(1.0, Fit { level, dow: [1.0; 7], phase: [1.0; 3] })];
        }
    }
}

fn mean(x: &[f64]) -> f64 {
    if x.is_empty() { 0.0 } else { x.iter().sum::<f64>() / x.len() as f64 }
}

/// ค่าเฉลี่ยเฉพาะวันที่รู้ยอด
fn wmean(x: &[f64], w: &[f64]) -> f64 {
    let sw: f64 = w.iter().sum();
    if sw <= 0.0 { 0.0 } else { x.iter().zip(w).map(|(v, w)| v * w).sum::<f64>() / sw }
}

/// ค่าเฉลี่ยถ่วงน้ำหนัก: วันล่าสุดหนักสุด และทุก `half_life` วันที่ย้อนไป น้ำหนักเหลือครึ่งหนึ่ง (ข้ามวันที่ไม่รู้ยอด)
fn ewma(x: &[f64], w: &[f64], half_life: f64) -> f64 {
    let decay = 0.5f64.powf(1.0 / half_life);
    let (mut sum, mut wsum, mut k) = (0.0, 0.0, 1.0);
    for (v, w) in x.iter().zip(w).rev() {
        sum += v * w * k;
        wsum += w * k;
        k *= decay;
    }
    if wsum > 0.0 { sum / wsum } else { 0.0 }
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

/// ตัดยอดวันที่โดดผิดปกติ (เกิน 2 เท่าของวันที่ใช้เยอะระดับ top 10%) ลงมาที่เพดาน
fn winsorize(x: &[f64], w: &[f64]) -> Vec<f64> {
    let mut sorted: Vec<f64> = x.iter().zip(w).filter(|p| *p.1 > 0.0).map(|p| *p.0).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p90 = quantile(&sorted, 0.9);
    if p90 <= 0.0 {
        return x.to_vec();
    }
    x.iter().map(|v| v.min(p90 * 2.0)).collect()
}

/// ตัวคูณของแต่ละวันในสัปดาห์ เทียบกับค่าเฉลี่ย (1.3 = วันนั้นใช้มากกว่าปกติ 30%)
/// ข้อมูลน้อย → ดึงเข้าหา 1.0 (เหมือนมี "วันธรรมดา" ปลอมๆ 3 วันผสมอยู่) กันสรุปเร็วเกินจากศุกร์เดียว
fn weekday_factors(x: &[f64], w: &[f64], start: NaiveDate) -> [f64; 7] {
    let m = wmean(x, w);
    if m <= 0.0 {
        return [1.0; 7];
    }
    const PRIOR: f64 = 3.0;
    let (mut sum, mut cnt) = ([0.0; 7], [0.0; 7]);
    for (i, (v, w)) in x.iter().zip(w).enumerate() {
        let d = dow(start + Duration::days(i as i64));
        sum[d] += v * w;
        cnt[d] += w;
    }
    let mut f = [1.0; 7];
    for d in 0..7 {
        f[d] = (sum[d] + PRIOR * m) / (cnt[d] + PRIOR) / m;
    }
    // ปรับให้เฉลี่ยทั้ง 7 วัน = 1 พอดี (ระดับการใช้อยู่ที่ level อย่างเดียว)
    let avg = f.iter().sum::<f64>() / 7.0;
    f.map(|v| v / avg)
}

/// ตัวคูณของช่วงรอบเงิน (หลังเอาผลของวันในสัปดาห์ออกแล้ว) — ดึงเข้าหา 1.0 แรงกว่า (เท่ากับวันธรรมดาปลอม 10 วัน)
/// เพราะใน 60 วันเห็นแต่ละช่วงแค่ 2 รอบ
fn phase_factors(flat_days: &[f64], w: &[f64], start: NaiveDate, c: &Cycle) -> [f64; 3] {
    let m = wmean(flat_days, w);
    if m <= 0.0 {
        return [1.0; 3];
    }
    const PRIOR: f64 = 10.0;
    let (mut sum, mut cnt) = ([0.0; 3], [0.0; 3]);
    for (i, (v, w)) in flat_days.iter().zip(w).enumerate() {
        let p = c.phase(start + Duration::days(i as i64));
        sum[p] += v * w;
        cnt[p] += w;
    }
    let mut f = [1.0; 3];
    for p in 0..3 {
        f[p] = (sum[p] + PRIOR * m) / (cnt[p] + PRIOR) / m;
    }
    let avg = f.iter().sum::<f64>() / 3.0;
    f.map(|v| v / avg)
}

/// ฟิตสูตรหนึ่งกับข้อมูล (ยอดทั่วไป ไม่รวมก้อนใหญ่)
pub fn fit(kind: ModelKind, s: &Series) -> Fit {
    let x = s.regular();
    let w = s.weights();
    let flat = |level: f64| Fit { level, dow: [1.0; 7], phase: [1.0; 3] };
    let weekly = |x: &[f64], monthly: bool| {
        let f = weekday_factors(x, &w, s.start);
        // เอาผลของวันในสัปดาห์ออกก่อน แล้วค่อยหาระดับ (ไม่งั้นถ้าข้อมูลจบวันเสาร์ ระดับจะสูงเกินจริง)
        let mut flat_days: Vec<f64> = x.iter().enumerate().map(|(i, v)| v / f[dow(s.date(i))]).collect();
        let ph = if monthly && x.len() >= 60 { phase_factors(&flat_days, &w, s.start, &s.cycle) } else { [1.0; 3] };
        flat_days.iter_mut().enumerate().for_each(|(i, v)| *v /= ph[s.cycle.phase(s.date(i))]);
        Fit { level: ewma(&flat_days, &w, 21.0), dow: f, phase: ph }
    };
    match kind {
        ModelKind::Recent => {
            let from = x.len().saturating_sub(14);
            let recent = wmean(&x[from..], &w[from..]);
            flat(if w[from..].iter().any(|v| *v > 0.0) { recent } else { wmean(&x, &w) })
        }
        ModelKind::Steady => flat(wmean(&x, &w)),
        ModelKind::Smooth => flat(ewma(&x, &w, 10.0)),
        ModelKind::Weekly | ModelKind::Blend => weekly(&x, false),
        ModelKind::WeeklyCalm => weekly(&winsorize(&x, &w), false),
        ModelKind::Monthly => weekly(&x, true),
    }
}

// ───────────────────────── 3) สอบตัวเอง ─────────────────────────

/// ความไม่แน่นอนที่วัดได้จริงจากการสอบ (หน่วย log — 0.2 ≈ แกว่ง ±20%)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    /// ทายยอดสัปดาห์หน้าพลาดได้แค่ไหน
    pub week: f64,
    /// ทายยอด 4 สัปดาห์ข้างหน้าพลาดได้แค่ไหน (ข้อมูลไม่ถึง 56 วัน = None)
    pub month: Option<f64>,
}

/// ผลการเรียนรู้: ใช้สูตรไหน แม่นแค่ไหน
#[derive(Debug, Clone, PartialEq)]
pub struct Learned {
    /// สูตรหลัก (ถ้าผสมหลายสูตร = Blend)
    pub kind: ModelKind,
    pub model: Model,
    /// เรียนจากกี่วัน
    pub days: usize,
    /// ทายยอดใช้สะสมในสัปดาห์ถัดไปพลาดเฉลี่ยกี่ % (None = ข้อมูลยังไม่พอสอบ)
    pub mape: Option<f64>,
    /// สูตรเดิม (เฉลี่ย 14 วัน) พลาดกี่ % — ไว้บอกว่าดีขึ้นเท่าไหร่
    pub baseline_mape: Option<f64>,
    pub spread: Option<Spread>,
}

/// ทายไกลสุดตอนสอบ (4 สัปดาห์) — เพราะแอปเอาไปทายว่าเงินจะพอถึงเมื่อไหร่ ซึ่งไกลกว่า 7 วันเสมอ
const LONG: usize = 28;

struct Window {
    weight: f64,
    /// ยอดที่แต่ละสูตรทาย (รวมก้อนใหญ่เฉลี่ยแล้ว) ของแต่ละวันถัดไป
    preds: Vec<[f64; 6]>,
    /// ยอดจริง (None = วันนั้นไม่รู้ยอด → ไม่นับคะแนน)
    actual: Vec<Option<f64>>,
}

/// คะแนนของวิธีทายหนึ่งวิธีบนทุกช่วงสอบ
#[derive(Clone, Copy)]
struct Score {
    /// พลาดเฉลี่ย (เทียบกับยอดสะสมจริงเฉลี่ย) ที่ 7 วัน และที่ 28 วัน
    rel7: f64,
    rel28: Option<f64>,
    /// ความพลาดของยอดรวม (log ratio แบบ RMS) ที่ 7 และ 28 วัน
    log7: f64,
    log28: Option<f64>,
}

impl Score {
    fn rank(&self) -> f64 {
        match self.rel28 { Some(l) => (self.rel7 + l) / 2.0, None => self.rel7 }
    }
}

fn score(rows: &[Window], comb: &dyn Fn(&[f64; 6]) -> f64) -> Score {
    let at = |hh: usize| -> Option<(f64, f64)> {
        let (mut e, mut a, mut w, mut l2) = (0.0, 0.0, 0.0, 0.0);
        for r in rows.iter().filter(|r| r.preds.len() >= hh) {
            let (mut cp, mut ca, mut err, mut acc) = (0.0, 0.0, 0.0, 0.0);
            for j in 0..hh {
                let p = comb(&r.preds[j]);
                cp += p;
                ca += r.actual[j].unwrap_or(p);
                err += (cp - ca).abs();
                acc += ca;
            }
            e += r.weight * err / hh as f64;
            a += r.weight * acc / hh as f64;
            if cp > 0.0 && ca > 0.0 {
                l2 += r.weight * (ca / cp).ln().powi(2);
            } else if cp > 0.0 || ca > 0.0 {
                l2 += r.weight; // ทายว่ามีแต่ไม่มี (หรือกลับกัน) = พลาดหนัก
            }
            w += r.weight;
        }
        (w > 0.0 && a > 0.0).then(|| (e / a, (l2 / w).sqrt()))
    };
    let (rel7, log7) = at(HORIZON).unwrap_or((9.99, 1.0));
    let long = at(LONG);
    Score { rel7, rel28: long.map(|x| x.0), log7, log28: long.map(|x| x.1) }
}

/// ย้อนเวลาไปที่แต่ละวัน t: ให้ทุกสูตรเห็นข้อมูลแค่ก่อนวัน t แล้วทาย 7 วัน (และ 28 วันถ้าข้อมูลพอ) ถัดไป
///
/// วัดความพลาดของ "ยอดสะสม" ทุกวัน (ผ่านไป 1 วันใช้ไปเท่าไหร่, 2 วัน, …) แล้วเฉลี่ย
/// — เพราะสิ่งที่เราอยากรู้จริงๆ คือ "เงินในกระเป๋าจะเหลือเท่าไหร่ในแต่ละวัน"
/// ให้น้ำหนักการสอบช่วงหลังๆ มากกว่า, วันที่ไม่รู้ยอดไม่นับคะแนน
fn backtest(s: &Series) -> Option<Vec<Window>> {
    let n = s.days.len();
    if n < BACKTEST_DAYS || s.known_days() < BACKTEST_DAYS / 2 {
        return None;
    }
    let h = if n >= LONG * 2 { LONG } else { HORIZON };
    let first = 14.max(n.saturating_sub(h + 90));
    let mut rows = vec![];
    // ช่วงท้ายๆ ทายได้ไม่ถึง 28 วัน (ข้อมูลยังไม่ถึง) ก็ใช้สอบแค่ 7 วัน
    for t in first..=(n - HORIZON) {
        let h = h.min(n - t);
        let actual: Vec<Option<f64>> = (0..h).map(|j| s.known[t + j].then(|| s.days[t + j])).collect();
        if actual[..HORIZON].iter().filter(|a| a.is_some()).count() < 4 {
            continue;
        }
        let past = s.head(t);
        let (rate, amounts) = s.lump_stats(t);
        let extra = rate * mean(&amounts);
        let fits = ALL_MODELS.map(|k| fit(k, &past));
        let preds = (0..h)
            .map(|j| {
                let d = s.date(t + j);
                std::array::from_fn(|k| fits[k].predict(d, &s.cycle) + extra)
            })
            .collect();
        rows.push(Window { weight: 0.98f64.powi((n - HORIZON - t) as i32), preds, actual });
    }
    (rows.len() >= 5).then_some(rows)
}

/// เรียนรู้จากข้อมูล: สอบทุกสูตร แล้วผสมสูตรที่แม่นใกล้เคียงกันตามความแม่น
/// (ต้องชนะสูตรเดิมอย่างน้อย 5% ไม่งั้นใช้สูตรเดิม กันฟลุก)
pub fn learn(s: &Series) -> Learned {
    let n = s.days.len();
    let (rate, amounts) = s.lump_stats(n);
    let model = |parts: Vec<(f64, Fit)>| Model { parts, cycle: s.cycle.clone(), lump_rate: rate, lump_amounts: amounts.clone() };
    let Some(rows) = backtest(s) else {
        // ข้อมูลยังน้อย: ใช้ค่าเฉลี่ยล่าสุดไปก่อน
        let m = model(vec![(1.0, fit(ModelKind::Recent, s))]);
        return Learned { kind: ModelKind::Recent, model: m, days: n, mape: None, baseline_mape: None, spread: None };
    };
    let scores: Vec<Score> = (0..ALL_MODELS.len()).map(|k| score(&rows, &move |p: &[f64; 6]| p[k])).collect();
    let base = &scores[0];
    let best = (0..scores.len()).min_by(|a, b| scores[*a].rank().total_cmp(&scores[*b].rank())).unwrap_or(0);
    let pct = |rel: f64| (rel * 100.0).min(999.0);
    if scores[best].rank() > base.rank() * 0.95 {
        let spread = Spread { week: base.log7, month: base.log28 };
        let m = model(vec![(1.0, fit(ModelKind::Recent, s))]);
        return Learned { kind: ModelKind::Recent, model: m, days: n, mape: Some(pct(base.rel7)), baseline_mape: Some(pct(base.rel7)), spread: Some(spread) };
    }
    // ผสม: สูตรที่พลาดไม่เกิน 1.25 เท่าของสูตรที่ดีสุด น้ำหนัก ∝ 1/ความพลาด²
    let cut = scores[best].rank() * 1.25;
    let mut weights = [0.0; 6];
    for (k, sc) in scores.iter().enumerate() {
        if sc.rank() <= cut && sc.rank() > 0.0 {
            weights[k] = 1.0 / sc.rank().powi(2);
        }
    }
    let total: f64 = weights.iter().sum();
    let blended = total > 0.0 && weights.iter().filter(|w| **w > 0.0).count() > 1;
    let blend = if blended {
        weights.iter_mut().for_each(|w| *w /= total);
        let ws = weights;
        Some((ws, score(&rows, &move |p: &[f64; 6]| p.iter().zip(ws).map(|(a, b)| a * b).sum())))
    } else {
        None
    };
    let (kind, parts, sc) = match blend {
        Some((ws, sc)) if sc.rank() <= scores[best].rank() => {
            let parts = ALL_MODELS.iter().zip(ws).filter(|x| x.1 > 0.0).map(|(k, w)| (w, fit(*k, s))).collect();
            (ModelKind::Blend, parts, sc)
        }
        _ => (ALL_MODELS[best], vec![(1.0, fit(ALL_MODELS[best], s))], scores[best]),
    };
    Learned {
        kind,
        model: model(parts),
        days: n,
        mape: Some(pct(sc.rel7)),
        baseline_mape: Some(pct(base.rel7)),
        spread: Some(Spread { week: sc.log7, month: sc.log28 }),
    }
}

// ───────────────────────── 4) จำลองอนาคต ─────────────────────────

/// ตัวสุ่มเลขแบบกำหนดค่าเริ่มได้ (xorshift) — ผลเหมือนเดิมทุกครั้งในวันเดียวกัน ตัวเลขบนจอจะไม่กระโดดไปมา
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// เลขสุ่ม 0–1
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    /// เลขสุ่มแบบระฆังคว่ำ (ค่าเฉลี่ย 0 ส่วนเบี่ยงเบน 1)
    fn normal(&mut self) -> f64 {
        let (a, b) = (self.unit(), self.unit());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// "ความแกว่ง" ของแต่ละวันจริงเทียบกับที่สูตรคาด (1.0 = ตรงเป๊ะ, 0 = วันไม่ใช้เงิน, 3.0 = วันหนัก)
/// เก็บจาก 60 วันล่าสุด (เฉพาะวันที่รู้ยอด ไม่รวมก้อนใหญ่) แล้วปรับให้เฉลี่ย = 1
fn residual_pool(s: &Series, m: &Model) -> Vec<f64> {
    let n = s.days.len();
    let x = s.regular();
    let mut pool: Vec<f64> = (n.saturating_sub(60)..n)
        .filter(|i| s.known[*i])
        .filter_map(|i| {
            let p = m.regular(s.date(i));
            (p > 0.0).then(|| x[i] / p)
        })
        .collect();
    let avg = mean(&pool);
    if pool.is_empty() || avg <= 0.0 {
        return vec![1.0];
    }
    pool.iter_mut().for_each(|r| *r /= avg);
    pool
}

/// ความไม่แน่นอนของ "ระดับการใช้เงิน" สำหรับการจำลอง (หน่วย log): (ตอนเริ่ม, ที่เปลี่ยนไปต่อสัปดาห์)
/// แยกความแกว่งรายวัน (สุ่มจาก pool อยู่แล้ว) ออกจากความพลาดรายสัปดาห์ที่สอบได้จริง ที่เหลือคือ "นิสัยเปลี่ยน"
fn level_noise(spread: Option<Spread>, pool: &[f64]) -> (f64, f64) {
    let pv = {
        let m = mean(pool);
        mean(&pool.iter().map(|r| (r - m).powi(2)).collect::<Vec<_>>())
    };
    match spread {
        None => (0.30, 0.06),
        Some(sp) => {
            let start = (sp.week.powi(2) - pv / 7.0).max(0.0025);
            let drift = sp.month.map(|m| ((m.powi(2) - start - pv / 28.0) / 1.5).max(0.0)).unwrap_or(0.0036);
            (start.sqrt().min(0.6), drift.sqrt().clamp(0.03, 0.25))
        }
    }
}

/// "ตอนนี้" ของผู้ใช้ — วันที่ เวลา และเขตเวลา (แกนกลางไม่อ่านนาฬิกาเอง ให้คนเรียกส่งมา จะได้ทดสอบได้)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub today: NaiveDate,
    /// นาทีที่ผ่านไปของวันนี้ (0–1439) ตามเวลาท้องถิ่น
    pub minute: u32,
    /// เขตเวลาห่างจาก UTC กี่นาที (ไทย = +420)
    pub tz_offset_min: i32,
}

impl Clock {
    /// สิ้นวัน (ใช้ในเทสต์/ฝั่งเซิร์ฟเวอร์ที่ไม่สนใจเวลาระหว่างวัน)
    pub fn end_of(today: NaiveDate) -> Self {
        Clock { today, minute: 1439, tz_offset_min: 420 }
    }
}

/// รายการนี้ "จดตอนกี่โมง" (นาทีของวัน ตามเวลาท้องถิ่น) — None ถ้าจดย้อนหลัง (เวลาจดไม่ใช่เวลาซื้อ)
fn logged_minute(t: &Tx, tz_offset_min: i32) -> Option<u32> {
    let at = chrono::DateTime::parse_from_rfc3339(t.created_at.as_deref()?).ok()?;
    let local = at.naive_utc() + Duration::minutes(tz_offset_min as i64);
    (local.date() == t.date).then(|| chrono::Timelike::hour(&local) * 60 + chrono::Timelike::minute(&local))
}

/// ปกติถึงเวลานี้ของวัน ใช้ไปแล้วกี่ส่วนของทั้งวัน (0–1) — เรียนจากเวลาที่จดจริง
/// ข้อมูลน้อยกว่า 15 รายการ: สมมติว่าใช้สม่ำเสมอช่วง 07:00–22:00
fn day_share(txs: &[Tx], s: &Series, clock: Clock) -> f64 {
    let stamps: Vec<(u32, f64)> = txs
        .iter()
        .filter(|t| manual(t) && t.date >= s.start && t.date <= s.end())
        .filter_map(|t| logged_minute(t, clock.tz_offset_min).map(|m| (m, t.amount)))
        .collect();
    let total: f64 = stamps.iter().map(|x| x.1).sum();
    if stamps.len() < 15 || total <= 0.0 {
        return ((clock.minute as f64 - 420.0) / 900.0).clamp(0.0, 1.0);
    }
    stamps.iter().filter(|x| x.0 <= clock.minute).map(|x| x.1).sum::<f64>() / total
}

/// ค่าใช้จ่ายต่อวันที่ "น่าจะเป็น" จากข้อมูลที่ผู้ใช้กรอกเอง: (รายได้ต่อเดือน − รายจ่ายประจำ) × 90% ÷ 30.4
/// ใช้เป็นจุดตั้งต้นช่วงที่ข้อมูลจริงยังน้อย
pub fn prior_per_day(about: &About, recs: &[Recurring]) -> Option<f64> {
    let income = about.monthly_income.filter(|m| *m > 0.0)?;
    let free = income - plan::monthly_fixed_cost(recs);
    (free > 0.0).then(|| free * 0.9 / 30.4)
}

/// ทุกอย่างที่สมองต้องรู้เพื่อคิด
#[derive(Debug, Clone, Copy)]
pub struct World<'a> {
    pub txs: &'a [Tx],
    pub clock: Clock,
    /// เงินคงเหลือตอนนี้
    pub balance: f64,
    pub recs: &'a [Recurring],
    pub loans: &'a [Loan],
    /// รายจ่ายก้อนที่รู้ล่วงหน้า
    pub planned: &'a [Planned],
    pub about: &'a About,
    /// วันที่ผู้ใช้ยืนยันว่า "ไม่ได้ใช้เงิน"
    pub no_spend: &'a [NaiveDate],
    /// จำลองไปข้างหน้ากี่วัน
    pub horizon_days: i64,
}

/// สิ่งที่สมองรู้ ณ ตอนนี้ (คำนวณสดในเครื่องทุกครั้งที่ข้อมูลเปลี่ยน)
#[derive(Debug, Clone, PartialEq)]
pub struct Mind {
    pub learned: Learned,
    /// คาดว่าจะใช้ต่อวันโดยเฉลี่ยใน 7 วันข้างหน้า
    pub per_day: f64,
    /// คาดการณ์รายวัน 7 วันข้างหน้า (เริ่มพรุ่งนี้)
    pub next7: Vec<(NaiveDate, f64)>,
    /// วันนี้น่าจะใช้อีกเท่าไหร่ก่อนหมดวัน (ดูจากเวลาตอนนี้ + เวลาที่ปกติใช้เงิน)
    pub today_more: f64,
    /// ใช้ข้อมูล "เกี่ยวกับฉัน" ช่วยตั้งต้นอยู่ไหม (ช่วงข้อมูลยังน้อย)
    pub used_prior: bool,
    /// เงินจะหมดวันไหน (เส้นกลาง)
    pub projection: Projection,
    /// Same expected spending and bills, using only money already in hand.
    pub cash_projection: Projection,
    pub has_future_inflows: bool,
    /// ช่วงที่เป็นไปได้: (ถ้าใช้หนักมือ, ถ้าประหยัด) — None = ไม่มีช่วง (เช่น พอเกิน 1 ปี)
    pub range: Option<(NaiveDate, NaiveDate)>,
    /// ผลจำลองทุกรอบ: เงินอยู่ได้กี่วัน (เรียงน้อย→มาก; มากกว่า horizon = ไม่หมดเลย)
    lasted: Vec<i32>,
    /// Last simulated date; probabilities outside this interval are unknown.
    pub horizon: NaiveDate,
    pub as_of: NaiveDate,
    /// วันที่รู้ยอดจริง (จด หรือยืนยันว่าไม่ได้ใช้) — วันที่ว่างเฉยๆ ไม่นับ
    pub recorded_days: usize,
    /// วันที่ผ่านมาล่าสุดที่ "ไม่รู้ยอด" (ไม่ได้จดและไม่ได้ยืนยันว่าไม่ใช้) ภายใน 3 วัน — ไว้ถามผู้ใช้
    pub unknown_recent: Vec<NaiveDate>,
    /// จับรอบเงินเข้าได้ไหม (ใช้รอบเงินแทนวันที่ในปฏิทิน)
    pub payday_cycle: bool,
    /// ใช้ก้อนใหญ่เฉลี่ยวันละเท่าไหร่ (รวมอยู่ใน per_day แล้ว)
    pub lump_per_day: f64,
    pub insights: Vec<Insight>,
}

impl Mind {
    pub fn has_forecast_history(&self) -> bool {
        self.learned.mape.is_some() && self.recorded_days * 2 >= self.learned.days
    }

    /// โอกาส (0–100%) ที่เงินจะพอถึงวัน `target`
    pub fn chance_until(&self, today: NaiveDate, target: NaiveDate) -> Option<f64> {
        if self.lasted.is_empty() || today != self.as_of || target <= today || target > self.horizon
            || !self.has_forecast_history() {
            return None;
        }
        let need = (target - today).num_days();
        let ok = self.lasted.iter().filter(|d| **d as i64 >= need).count();
        Some(ok as f64 / self.lasted.len() as f64 * 100.0)
    }
}

/// ให้สมองคิด: เรียนรู้ → ทำนาย → จำลอง → จับนิสัย
/// คืน None ถ้าข้อมูลยังไม่ถึง 3 วัน (แอปจะใช้สูตรง่ายแบบเดิมไปก่อน)
pub fn think(w: World) -> Option<Mind> {
    let (txs, today, balance) = (w.txs, w.clock.today, w.balance);
    // เรียนจากข้อมูลถึง "เมื่อวาน" — วันนี้ยังไม่จบวัน ถ้านับจะทำให้ค่าเฉลี่ยต่ำเกินจริง
    let s = series_with(txs, today - Duration::days(1), w.no_spend, w.recs)?;
    if s.days.len() < MIN_DAYS || s.known_days() == 0 {
        return None;
    }
    let mut learned = learn(&s);
    // ข้อมูลยังไม่พอสอบตัวเอง → ผสมกับค่าที่คาดจาก "เกี่ยวกับฉัน"
    // หนักเท่าข้อมูลจริง 3.5–14 วัน: ถ้าที่จดมาแกว่งมาก (วันละ 20 บ้าง 500 บ้าง) ค่าเฉลี่ยยังเชื่อไม่ได้ → เชื่อค่าคาดมากขึ้น
    // ยิ่งจดนาน ค่าจริงยิ่งกลบค่าคาดเดา และพอสอบตัวเองได้ก็เลิกใช้
    let prior = prior_per_day(w.about, w.recs).filter(|_| learned.mape.is_none());
    if let Some(p) = prior {
        let x: Vec<f64> = s.days.iter().zip(&s.known).filter(|k| *k.1).map(|k| *k.0).collect();
        let m = mean(&x);
        let cv = if m > 0.0 { mean(&x.iter().map(|v| (v - m).powi(2)).collect::<Vec<_>>()).sqrt() / m } else { 1.0 };
        let k = 7.0 * (cv / 0.6).clamp(0.5, 2.0);
        let n = x.len() as f64;
        let level = (learned.model.level() * n + p * k) / (n + k);
        learned.model.rescale(level);
    }
    let model = &learned.model;
    let next7: Vec<(NaiveDate, f64)> = (1..=7).map(|i| today + Duration::days(i)).map(|d| (d, model.predict(d))).collect();
    let per_day = next7.iter().map(|x| x.1).sum::<f64>() / 7.0;
    let insights = insights(txs, &s, w.recs, w.clock.tz_offset_min);
    // วันนี้ยังเหลือเวลา → น่าจะใช้เพิ่มอีกส่วนหนึ่ง (เช้า = เกือบทั้งวัน, ดึก = แทบไม่เหลือ)
    let today_more = (model.predict(today) * (1.0 - day_share(txs, &s, w.clock))).max(0.0);

    let horizon_days = w.horizon_days.clamp(1, 3650);
    let horizon = today + Duration::days(horizon_days);
    let schedule = crate::cash::Schedule::new(balance, today, horizon, txs, w.recs, w.loans, w.planned);
    let has_future_inflows = schedule.has_future_inflows();
    let n = s.days.len();
    let unknown_recent: Vec<NaiveDate> = (n.saturating_sub(3)..n).filter(|i| !s.known[*i]).map(|i| s.date(i)).collect();
    let (projection, cash_projection, range, lasted) = if balance + crate::cash::baht(schedule.event(today)) <= 0.0 {
        (Projection::Broke, Projection::Broke, None, vec![])
    } else if model.level() <= 0.0 {
        let projection = schedule.project(None, 0.0);
        (projection, schedule.without_future_income().project(None, 0.0), None, vec![])
    } else {
        let h = horizon_days as usize;
        // เตรียมล่วงหน้า: เงินก้อนเข้า/ออก และยอดคาดการณ์ของแต่ละวัน (index 0 = พรุ่งนี้)
        let dates: Vec<NaiveDate> = (1..=h).map(|i| today + Duration::days(i as i64)).collect();
        let cash: Vec<i64> = dates.iter().map(|d| schedule.event(*d)).collect();
        let reg: Vec<f64> = dates.iter().map(|d| model.regular(*d)).collect();
        let known: Vec<f64> = dates.iter().map(|d| schedule.known_spending(*d)).collect();
        let lump_mean = model.lump_per_day();
        // เดินไปทีละวันจนเงินติดลบ → คืนจำนวนวันที่ยังพอ (h+1 = ไม่หมดในระยะที่จำลอง)
        // เริ่มจากหักส่วนที่น่าจะใช้อีกในวันนี้ก่อน (ถ้าแค่นั้นก็ไม่พอ = พอแค่วันนี้)
        let walk = |flows: &[i64], today_factor: f64, spend: &mut dyn FnMut(usize) -> f64| -> i32 {
            let mut money = schedule.balance() + schedule.event(today) - crate::cash::satang(today_more * today_factor);
            if money < 0 { return -1; } // Tomorrow's salary cannot repair today's insolvency.
            for i in 0..h {
                let extra = (spend(i) - known[i]).max(0.0);
                money += flows[i] - crate::cash::satang(extra);
                if money < 0 { return i as i32; }
            }
            (h + 1) as i32
        };
        let center = walk(&cash, 1.0, &mut |i| reg[i] + lump_mean);
        let cash_center = if has_future_inflows {
            let bills_only: Vec<i64> = dates.iter().map(|d| schedule.event_without_future_income(*d)).collect();
            walk(&bills_only, 1.0, &mut |i| reg[i] + lump_mean)
        } else {
            center
        };
        let pool = residual_pool(&s, model);
        let (sd_start, sd_week) = level_noise(learned.spread, &pool);
        let (rate, lumps) = (model.lump_rate, model.lump_amounts.clone());
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (today.num_days_from_ce() as u64) << 20 ^ n as u64);
        // แต่ละรอบ: สุ่ม "ระดับการใช้" ของรอบนั้น (อาจใช้มือเติบหรือประหยัดกว่าที่คาดทั้งช่วง) ให้ค่อยๆ เปลี่ยนทุกสัปดาห์
        // + สุ่มความแกว่งรายวันจากวันจริง + สุ่มก้อนใหญ่ตามความถี่ที่เคยเกิด
        let mut lasted: Vec<i32> = (0..SIMS)
            .map(|_| {
                let mut level = (sd_start * rng.normal() - sd_start * sd_start / 2.0).exp();
                let first = pool[rng.pick(pool.len())] * level;
                walk(&cash, first, &mut |i| {
                    if i > 0 && i % 7 == 0 {
                        level *= (sd_week * rng.normal() - sd_week * sd_week / 2.0).exp();
                    }
                    let lump = if !lumps.is_empty() && rng.unit() < rate { lumps[rng.pick(lumps.len())] * level } else { 0.0 };
                    reg[i] * level * pool[rng.pick(pool.len())] + lump
                })
            })
            .collect();
        lasted.sort_unstable();
        let date = |d: i32| today + Duration::days(d.max(0) as i64);
        let project = |days: i32| {
            if days > h as i32 {
                Projection::Beyond { horizon }
            } else {
                Projection::Until { until: date(days), days: days.max(0) as i64 }
            }
        };
        // ช่วง 80%: ตัดกรณีสุดโต่ง 10% หัวท้ายทิ้ง
        let (lo, hi) = (lasted[SIMS / 10].min(center), lasted[SIMS * 9 / 10].max(center));
        let range = (center <= h as i32 && hi <= h as i32 && hi > lo).then(|| (date(lo), date(hi)));
        (project(center), project(cash_center), range, lasted)
    };
    Some(Mind {
        per_day,
        next7,
        today_more,
        used_prior: prior.is_some(),
        projection,
        cash_projection,
        has_future_inflows,
        range,
        lasted,
        horizon,
        as_of: today,
        recorded_days: s.known_days(),
        unknown_recent,
        payday_cycle: s.cycle.is_known(),
        lump_per_day: learned.model.lump_per_day(),
        insights,
        learned,
    })
}

// ───────────────────────── 5) จับนิสัย ─────────────────────────

/// สิ่งที่สมองสังเกตเห็น (เก็บเป็นข้อมูล ไม่ใช่ข้อความ — หน้าจอค่อยแปลเป็นไทย/อังกฤษ)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Insight {
    /// วันในสัปดาห์ที่ใช้มากกว่าปกติ `pct`% (weekday: จันทร์=0 … อาทิตย์=6)
    PeakDay { weekday: u8, pct: f64 },
    /// 3 วันแรกหลังเงินเข้า ใช้มากกว่าวันอื่น `pct`%
    Payday { pct: f64 },
    /// หมวดที่เปลี่ยนเยอะ: 4 สัปดาห์ล่าสุดเทียบกับ 4 สัปดาห์ก่อนหน้า (pct ติดลบ = ลดลง)
    Trend { category: String, pct: f64, delta: f64 },
    /// ของที่ซื้อซ้ำบ่อยในช่วง `days` วันล่าสุด (สูงสุด 30) และถ้าทำแบบนี้ทั้งปีจะเป็นเงินเท่าไหร่
    Habit { label: String, category: String, times: u32, total: f64, yearly: f64, #[serde(default = "thirty")] days: u32 },
    /// ของไม่จำเป็นที่ซื้อช่วงดึก (3 ทุ่ม – ตี 4) คิดเป็น `pct`% ของของไม่จำเป็นทั้งหมด (`times` ครั้ง รวม `total`)
    LateNight { pct: f64, times: u32, total: f64 },
    /// จ่ายยอดใกล้เคียงกันทุกเดือน แต่ยังไม่ได้ตั้งเป็นรายการประจำ
    Subscription { label: String, category: String, amount: f64, day: u32 },
    /// เงินที่เข้าเป็นจังหวะ (ทุกสัปดาห์/ทุกเดือน) แต่ยังไม่ได้ตั้งเป็นรายรับประจำ — ตั้งแล้วแอปจะทายเงินแม่นขึ้น
    IncomeRhythm { label: String, category: String, amount: f64, every_days: u32, next: NaiveDate },
}

fn thirty() -> u32 {
    30
}

fn norm(note: &Option<String>) -> Option<String> {
    note.as_deref().map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty())
}

pub fn insights(txs: &[Tx], s: &Series, recs: &[Recurring], tz_offset_min: i32) -> Vec<Insight> {
    let mut out = Vec::new();
    let n = s.days.len();
    let end = s.end();
    let avg = wmean(&s.days, &s.weights());

    // วันที่ใช้เยอะสุดในสัปดาห์ (ต้องเห็นอย่างน้อย 3 สัปดาห์)
    if n >= 21 {
        let wf = weekday_factors(&s.days, &s.weights(), s.start);
        let (d, top) = wf.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 1.0));
        if top >= 1.3 {
            out.push(Insight::PeakDay { weekday: d as u8, pct: (top - 1.0) * 100.0 });
        }
    }

    // หลังเงินเข้าใช้มือเติบไหม (เงินเข้า = รายรับก้อนใหญ่กว่า 7 เท่าของที่ใช้ต่อวัน)
    if avg > 0.0 && n >= 21 {
        let paydays: Vec<NaiveDate> = txs
            .iter()
            .filter(|t| t.kind == Kind::Income && t.amount >= avg * 7.0 && t.date >= s.start && t.date <= end)
            .map(|t| t.date)
            .collect();
        let (mut after, mut other) = (vec![], vec![]);
        for (i, v) in s.days.iter().enumerate().filter(|(i, _)| s.known[*i]) {
            let d = s.date(i);
            if paydays.iter().any(|p| (0..=2).contains(&(d - *p).num_days())) { after.push(*v) } else { other.push(*v) }
        }
        if after.len() >= 4 && other.len() >= 10 && mean(&other) > 0.0 && mean(&after) >= mean(&other) * 1.3 {
            out.push(Insight::Payday { pct: (mean(&after) / mean(&other) - 1.0) * 100.0 });
        }
    }

    // หมวดที่พุ่ง/ลดลง: 28 วันล่าสุด เทียบกับ 28 วันก่อนหน้า
    if n >= 56 {
        let (mid, old) = (end - Duration::days(27), end - Duration::days(55));
        let mut now: BTreeMap<&str, f64> = BTreeMap::new();
        let mut before: BTreeMap<&str, f64> = BTreeMap::new();
        for t in txs.iter().filter(|t| manual(t) && t.date >= old && t.date <= end) {
            *(if t.date >= mid { &mut now } else { &mut before }).entry(&t.category).or_default() += t.amount;
        }
        let total: f64 = now.values().sum();
        let changes: Vec<(&str, f64, f64)> = now
            .keys()
            .chain(before.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter_map(|c| {
                let (a, b) = (now.get(c).copied().unwrap_or(0.0), before.get(c).copied().unwrap_or(0.0));
                let delta = a - b;
                (b > 0.0 && delta.abs() >= total * 0.05 && (delta / b).abs() >= 0.25).then(|| (*c, delta / b * 100.0, delta))
            })
            .collect();
        let trend = |(c, pct, delta): &(&str, f64, f64)| Insight::Trend { category: c.to_string(), pct: *pct, delta: *delta };
        if let Some(up) = changes.iter().filter(|c| c.2 > 0.0).max_by(|a, b| a.2.total_cmp(&b.2)) {
            out.push(trend(up));
        }
        if let Some(down) = changes.iter().filter(|c| c.2 < 0.0).min_by(|a, b| a.2.total_cmp(&b.2)) {
            out.push(trend(down));
        }
    }

    // ซื้อของไม่จำเป็นตอนดึก (ดูจากเวลาที่จด — เฉพาะรายการที่จดวันเดียวกับที่ซื้อ)
    {
        let timed: Vec<(u32, f64)> = txs
            .iter()
            .filter(|t| manual(t) && t.date >= s.start && t.date <= end && !plan::ESSENTIAL.contains(&t.category.as_str()))
            .filter_map(|t| logged_minute(t, tz_offset_min).map(|m| (m, t.amount)))
            .collect();
        let all: f64 = timed.iter().map(|x| x.1).sum();
        let late: Vec<f64> = timed.iter().filter(|x| x.0 >= 21 * 60 || x.0 < 4 * 60).map(|x| x.1).collect();
        let total: f64 = late.iter().sum();
        if timed.len() >= 12 && late.len() >= 4 && all > 0.0 && total / all >= 0.3 {
            out.push(Insight::LateNight { pct: total / all * 100.0, times: late.len() as u32, total });
        }
    }

    // ของที่ซื้อซ้ำบ่อย (โน้ตเดียวกัน ≥ 4 ครั้งใน 30 วัน) — เฉพาะหมวดที่เลือกลดได้
    // (ข้าว ค่าเดินทาง ค่าหอ เป็นของจำเป็น บอกไปก็ลดยาก)
    let window = (n as i64).min(30);
    let from = end - Duration::days(window - 1);
    let mut groups: HashMap<String, (String, String, u32, f64)> = HashMap::new();
    for t in txs.iter().filter(|t| manual(t) && t.date >= from && t.date <= end && !plan::ESSENTIAL.contains(&t.category.as_str())) {
        if let Some(key) = norm(&t.note) {
            let g = groups
                .entry(key)
                .or_insert_with(|| (t.note.clone().unwrap_or_default().trim().to_string(), t.category.clone(), 0, 0.0));
            g.2 += 1;
            g.3 += t.amount;
        }
    }
    let mut habits: Vec<_> = groups.into_values().filter(|g| g.2 >= 4).collect();
    habits.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.0.cmp(&b.0)));
    for (label, category, times, total) in habits.into_iter().take(2) {
        out.push(Insight::Habit { label, category, times, total, yearly: total / window as f64 * 365.0, days: window as u32 });
    }

    // จ่ายทุกเดือนแต่ยังไม่ได้ตั้งเป็นรายการประจำ: เดือนละครั้ง ≥ 3 เดือน ยอดต่างกันไม่เกิน 15% วันที่ใกล้กัน
    let since = end - Duration::days(125);
    type MonthBuckets = BTreeMap<(i32, u32), Vec<(u32, f64)>>;
    let mut monthly: HashMap<(String, String), (String, MonthBuckets)> = HashMap::new();
    for t in txs.iter().filter(|t| manual(t) && t.date >= since && t.date <= end) {
        if let Some(key) = norm(&t.note) {
            let e = monthly
                .entry((key, t.category.clone()))
                .or_insert_with(|| (t.note.clone().unwrap_or_default().trim().to_string(), BTreeMap::new()));
            e.1.entry((t.date.year(), t.date.month())).or_default().push((t.date.day(), t.amount));
        }
    }
    let mut subs = vec![];
    for ((_, category), (label, months)) in monthly {
        if months.len() < 3 || months.values().any(|v| v.len() != 1) {
            continue;
        }
        let mut amounts: Vec<f64> = months.values().map(|v| v[0].1).collect();
        let mut days: Vec<u32> = months.values().map(|v| v[0].0).collect();
        amounts.sort_by(|a, b| a.total_cmp(b));
        days.sort_unstable();
        let (amount, day) = (amounts[amounts.len() / 2], days[days.len() / 2]);
        let steady = amounts.iter().all(|a| (a - amount).abs() <= amount * 0.15) && days[days.len() - 1] - days[0] <= 4;
        let known = recs.iter().any(|r| r.active && r.kind == Kind::Expense && (r.amount - amount).abs() <= amount * 0.15);
        if steady && !known {
            subs.push((label, category, amount, day));
        }
    }
    subs.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    for (label, category, amount, day) in subs.into_iter().take(2) {
        out.push(Insight::Subscription { label, category, amount, day });
    }
    out.extend(income_rhythms(txs, recs, end));
    out
}

/// รายรับที่เข้าเป็นจังหวะ: ชื่อ (หรือหมวด ถ้าไม่มีโน้ต) เดียวกัน ≥ 3 ครั้งใน 125 วัน ห่างกันสม่ำเสมอ
/// (ทุก 7 วัน ±1 หรือทุก 27–33 วัน) ยอดต่างกันไม่เกิน 20% และยังไม่ได้ตั้งเป็นรายรับประจำ
fn income_rhythms(txs: &[Tx], recs: &[Recurring], end: NaiveDate) -> Vec<Insight> {
    let since = end - Duration::days(125);
    type IncomeGroup = (String, Vec<(NaiveDate, f64)>);
    let mut groups: BTreeMap<(String, String), IncomeGroup> = BTreeMap::new();
    for t in txs.iter().filter(|t| t.kind == Kind::Income && !t.is_auto() && t.date >= since && t.date <= end) {
        let key = norm(&t.note).unwrap_or_else(|| format!("#{}", t.category));
        let label = t.note.clone().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_default();
        groups.entry((key, t.category.clone())).or_insert_with(|| (label, vec![])).1.push((t.date, t.amount));
    }
    let mut out = vec![];
    for ((_, category), (label, mut v)) in groups {
        if v.len() < 3 {
            continue;
        }
        v.sort_by_key(|a| a.0);
        let gaps: Vec<i64> = v.windows(2).map(|w| (w[1].0 - w[0].0).num_days()).collect();
        let every = if gaps.iter().all(|g| (6..=8).contains(g)) {
            7
        } else if gaps.iter().all(|g| (27..=33).contains(g)) {
            30
        } else {
            continue;
        };
        let mut amounts: Vec<f64> = v.iter().map(|x| x.1).collect();
        amounts.sort_by(|a, b| a.total_cmp(b));
        let amount = amounts[amounts.len() / 2];
        let (last, _) = *v.last().unwrap_or(&(end, 0.0));
        let fresh = (end - last).num_days() <= every as i64 + 3;
        let steady = amounts.iter().all(|a| (a - amount).abs() <= amount * 0.2);
        let known = recs.iter().any(|r| r.active && r.kind == Kind::Income && (r.amount - amount).abs() <= amount * 0.2);
        if fresh && steady && !known {
            let step = if every == 7 { Duration::days(7) } else { Duration::days(gaps.iter().sum::<i64>() / gaps.len() as i64) };
            out.push(Insight::IncomeRhythm { label, category, amount, every_days: every, next: last + step });
        }
    }
    out.sort_by(|a, b| match (a, b) {
        (Insight::IncomeRhythm { amount: x, .. }, Insight::IncomeRhythm { amount: y, .. }) => y.total_cmp(x),
        _ => std::cmp::Ordering::Equal,
    });
    out.truncate(2);
    out
}

// ───────────────────────── 5½) ถ้าซื้อ… จะพอไหม ─────────────────────────

/// ผลจำลอง "ถ้าซื้อของราคา `amount` วันนี้"
#[derive(Debug, Clone, PartialEq)]
pub struct WhatIf {
    pub amount: f64,
    /// วันที่อยากให้เงินพอ (วันเป้าหมาย / วันก่อนเงินเข้า / สิ้นเดือน)
    pub target: NaiveDate,
    pub before: Projection,
    pub after: Projection,
    /// โอกาสพอถึงวัน target (ถ้าข้อมูลพอบอกเป็น %)
    pub chance_before: Option<f64>,
    pub chance_after: Option<f64>,
    /// ซื้อแล้ว ใช้ได้วันละเท่าไหร่ถึงจะพอถึง target
    pub allowance_after: f64,
    /// ซื้อแล้วใช้ตามปกติ จะขาดรวมเท่าไหร่ก่อนถึง target (0 = พอ)
    pub short_after: f64,
    /// ใช้ตามปกติวันละเท่าไหร่
    pub per_day: f64,
    /// เงินในมือตอนนี้ (ก่อนซื้อ)
    pub balance: f64,
    /// เงินเข้าครั้งถัดไป (ภายใน 60 วัน): วันที่, ยอด
    pub next_income: Option<(NaiveDate, f64)>,
}

/// คำตัดสินสั้นๆ ว่าควรซื้อไหม — คิดในเครื่อง ไม่ให้ AI ตัดสิน
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// เงินในมือไม่พอจ่ายตอนนี้เลย (ขาดเท่าไหร่)
    CantAfford { short: f64 },
    /// จ่ายได้ แต่ที่เหลือไม่พอใช้ถึงวันเป้าหมาย หรือต้องใช้น้อยกว่าครึ่งของปกติ
    TooTight { left: f64, per_day_limit: f64 },
    /// ซื้อได้ แต่ต้องใช้ให้น้อยกว่าปกติ
    Tight { per_day_limit: f64 },
    /// ซื้อได้ ยังพอใช้ตามปกติ
    Fine { per_day_limit: f64 },
}

impl WhatIf {
    pub fn verdict(&self) -> Verdict {
        if self.amount > self.balance + 0.005 {
            return Verdict::CantAfford { short: self.amount - self.balance };
        }
        let limit = self.allowance_after.floor().max(0.0);
        if self.short_after < 1.0 {
            Verdict::Fine { per_day_limit: limit }
        } else if limit < 1.0 || limit < self.per_day * 0.5 {
            Verdict::TooTight { left: self.balance - self.amount, per_day_limit: limit }
        } else {
            Verdict::Tight { per_day_limit: limit }
        }
    }
}

/// จำลอง "ถ้าซื้อวันนี้" เทียบกับไม่ซื้อ — ใช้สมองตัวเดียวกับหน้าแรก (รู้จังหวะ รอบเงิน บิลที่จะมา)
pub fn what_if_buy(w: World, amount: f64, target: NaiveDate, spent_today: f64) -> Option<WhatIf> {
    if !(amount.is_finite() && amount > 0.0) {
        return None;
    }
    let today = w.clock.today;
    let before = think(w)?;
    let after = think(World { balance: w.balance - amount, ..w })?;
    let target = target.max(today);
    let sched = crate::cash::Schedule::new(w.balance - amount, today, target, w.txs, w.recs, w.loans, w.planned);
    let ahead = crate::cash::Schedule::new(w.balance, today, today + Duration::days(60), w.txs, w.recs, w.loans, w.planned);
    let next_income = ahead.events().find(|(d, a)| *d > today && *a > 0.0);
    Some(WhatIf {
        amount,
        target,
        before: before.projection,
        after: after.projection,
        chance_before: before.chance_until(today, target),
        chance_after: after.chance_until(today, target),
        allowance_after: sched.allowance(spent_today).per_day,
        short_after: sched.assess(after.per_day, spent_today).shortfall,
        per_day: after.per_day,
        balance: w.balance,
        next_income,
    })
}

/// ผลจำลองผลกระทบสำหรับหน้า "พักก่อนซื้อ" — ทำงานได้แม้ข้อมูลยังน้อยกว่า 3 วัน
#[derive(Debug, Clone, PartialEq)]
pub struct PurchaseImpact {
    pub amount: f64,
    pub balance_before: f64,
    pub balance_after: f64,
    pub target: NaiveDate,
    pub days_to_target: i64,
    pub daily_before: f64,
    pub daily_after: f64,
    pub verdict: Verdict,
    pub days_lost: Option<i64>,
    pub chance_before: Option<f64>,
    pub chance_after: Option<f64>,
    pub next_income: Option<(NaiveDate, f64)>,
    pub suggested_save_per_day: Option<f64>,
}

/// จำลอง "ถ้าซื้อของราคา `amount` วันนี้" โดยรวมกำหนดการรับ-จ่าย และใช้ `what_if_buy` เมื่อมีประวัติเพียงพอ
#[allow(clippy::too_many_arguments)]
pub fn simulate_purchase(
    balance: f64,
    spent_today: f64,
    amount: f64,
    today: NaiveDate,
    target: NaiveDate,
    txs: &[Tx],
    recs: &[Recurring],
    loans: &[Loan],
    planned: &[Planned],
    world: Option<World>,
) -> Option<PurchaseImpact> {
    if !(amount.is_finite() && amount > 0.0) {
        return None;
    }
    let target = target.max(today);
    let days_to_target = (target - today).num_days() + 1;
    let daily_before = crate::cash::Schedule::new(balance, today, target, txs, recs, loans, planned).allowance(spent_today).per_day;
    let daily_after = crate::cash::Schedule::new(balance - amount, today, target, txs, recs, loans, planned).allowance(spent_today).per_day;
    let ahead = crate::cash::Schedule::new(balance, today, today + Duration::days(60), txs, recs, loans, planned);
    let next_income = ahead.events().find(|(d, a)| *d > today && *a > 0.0);

    let (verdict, days_lost, chance_before, chance_after) = if let Some(wi) = world.and_then(|w| what_if_buy(w, amount, target, spent_today)) {
        let lost = match (wi.before, wi.after) {
            (Projection::Until { days: d1, .. }, Projection::Until { days: d2, .. }) if d1 > d2 => Some((d1 - d2).max(1)),
            (Projection::Until { days: d1, .. }, Projection::Broke) if d1 > 0 => Some(d1),
            (Projection::Beyond { horizon }, Projection::Until { until, .. }) if horizon >= until => Some((horizon - until).num_days().max(1)),
            _ => None,
        };
        (wi.verdict(), lost, wi.chance_before, wi.chance_after)
    } else {
        let limit = daily_after.floor().max(0.0);
        let v = if amount > balance + 0.005 {
            Verdict::CantAfford { short: amount - balance }
        } else if daily_after < 50.0 || (daily_before > 1.0 && daily_after < daily_before * 0.45) {
            Verdict::TooTight { left: balance - amount, per_day_limit: limit }
        } else if daily_before > 1.0 && daily_after < daily_before * 0.75 {
            Verdict::Tight { per_day_limit: limit }
        } else {
            Verdict::Fine { per_day_limit: limit }
        };
        (v, None, None, None)
    };

    let suggested_save_per_day = match verdict {
        Verdict::CantAfford { .. } | Verdict::TooTight { .. } | Verdict::Tight { .. } => {
            let days = next_income.map(|(d, _)| (d - today).num_days().clamp(7, 30)).unwrap_or(14);
            Some((amount / days as f64).ceil())
        }
        Verdict::Fine { .. } => None,
    };

    Some(PurchaseImpact {
        amount,
        balance_before: balance,
        balance_after: balance - amount,
        target,
        days_to_target,
        daily_before,
        daily_after,
        verdict,
        days_lost,
        chance_before,
        chance_after,
        next_income,
        suggested_save_per_day,
    })
}

// ───────────────────────── 6) สรุปรายสัปดาห์ (เก็บลงฐานข้อมูล + ส่งให้ AI เขียนคำแนะนำ) ─────────────────────────

/// สรุปหนึ่งสัปดาห์ (จันทร์–อาทิตย์) — เป็นตัวเลขล้วน AI แค่ "เล่า" จากตัวเลขพวกนี้ ไม่ได้คิดเลขเอง
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeekReport {
    pub week_start: NaiveDate,
    /// ข้อมูลถึงวันไหน (ถ้ายังไม่ครบสัปดาห์จะน้อยกว่าวันอาทิตย์)
    pub through: NaiveDate,
    pub days: u32,
    /// ใช้จ่ายทั่วไป (ไม่รวมรายจ่ายประจำ)
    pub spent: f64,
    pub per_day: f64,
    /// รายจ่ายประจำที่ตัดในสัปดาห์นี้
    pub fixed: f64,
    pub income: f64,
    pub no_spend_days: u32,
    /// อยู่ในงบกี่วัน (ถ้าตั้งงบต่อวันไว้)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_budget_days: Option<u32>,
    /// หมวดที่ใช้มากสุด
    pub top: Vec<(String, f64)>,
    /// รายการที่แพงที่สุด
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub biggest: Option<(String, f64)>,
    /// ช่วงเดียวกันของสัปดาห์ก่อน ใช้ไปเท่าไหร่
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_spent: Option<f64>,
    /// สมองเคยทายสัปดาห์นี้ไว้เท่าไหร่ (ใช้ข้อมูลก่อนเริ่มสัปดาห์เท่านั้น) — ไว้วัดความแม่นจริง
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted: Option<f64>,
    /// คาดว่า 7 วันถัดไปจะใช้เท่าไหร่
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_week: Option<f64>,
    pub model: ModelKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mape: Option<f64>,
    pub learned_days: u32,
    #[serde(default)]
    pub insights: Vec<Insight>,
}

impl WeekReport {
    pub fn is_final(&self) -> bool {
        self.through >= self.week_start + Duration::days(6)
    }
    /// สมองทายสัปดาห์นี้พลาดกี่ %
    pub fn miss_pct(&self) -> Option<f64> {
        self.predicted.filter(|_| self.spent > 0.0).map(|p| (p - self.spent).abs() / self.spent * 100.0)
    }
}

/// วันออกคัมภีร์ล่าสุด: วันเสาร์ที่ใกล้ที่สุดที่ไม่เกินวันนี้
pub fn scroll_day(today: NaiveDate) -> NaiveDate {
    today - Duration::days(((today.weekday().num_days_from_monday() + 2) % 7) as i64)
}

/// ม้วนคัมภีร์ประจำสัปดาห์สรุปช่วงไหน: 7 วันก่อนวันเสาร์ล่าสุด (เสาร์ → ศุกร์)
/// คัมภีร์ม้วนใหม่ออกทุกวันเสาร์ — ต้องมีข้อมูลอย่างน้อย 3 วันในช่วงนั้นถึงจะออก
pub fn report_target(txs: &[Tx], today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let first = txs.iter().filter(|t| manual(t)).map(|t| t.date).min()?;
    let issue = scroll_day(today);
    let (start, end) = (issue - Duration::days(7), issue - Duration::days(1));
    (first <= end - Duration::days(2)).then_some((start, end))
}

/// สร้างสรุปของสัปดาห์ที่เริ่ม `week_start` โดยใช้ข้อมูลถึง `through`
pub fn week_report(txs: &[Tx], week_start: NaiveDate, through: NaiveDate, daily_budget: Option<f64>, recs: &[Recurring], no_spend: &[NaiveDate], tz_offset_min: i32) -> Option<WeekReport> {
    week_report_in_scope(
        txs,
        week_start,
        through,
        daily_budget,
        &crate::discipline::DailyBudgetScope::All,
        recs,
        no_spend,
        tz_offset_min,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn week_report_in_scope(
    txs: &[Tx],
    week_start: NaiveDate,
    through: NaiveDate,
    daily_budget: Option<f64>,
    scope: &crate::discipline::DailyBudgetScope,
    recs: &[Recurring],
    no_spend: &[NaiveDate],
    tz_offset_min: i32,
) -> Option<WeekReport> {
    if week_start > through {
        return None;
    }
    let s = series_with(txs, through, no_spend, recs)?;
    let days = ((through - week_start).num_days() + 1).max(1) as usize;
    let in_week = |t: &&Tx| t.date >= week_start && t.date <= through;
    let day_spend = |d: NaiveDate| -> f64 {
        if d < s.start {
            0.0
        } else {
            s.days.get((d - s.start).num_days() as usize).copied().unwrap_or(0.0)
        }
    };
    let daily: Vec<f64> = (0..days).map(|i| day_spend(week_start + Duration::days(i as i64))).collect();
    let spent: f64 = daily.iter().sum();

    let mut by_cat: BTreeMap<String, f64> = BTreeMap::new();
    for t in txs.iter().filter(|t| manual(t)).filter(in_week) {
        *by_cat.entry(t.category.clone()).or_default() += t.amount;
    }
    let mut top: Vec<(String, f64)> = by_cat.into_iter().collect();
    top.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(4);
    let biggest = txs
        .iter()
        .filter(|t| manual(t))
        .filter(in_week)
        .max_by(|a, b| a.amount.total_cmp(&b.amount))
        .map(|t| (t.note.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| t.category.clone()), t.amount));

    // สัปดาห์ก่อน (จำนวนวันเท่ากัน) — มีก็ต่อเมื่อเริ่มจดก่อนหน้านั้นแล้ว
    let prev_start = week_start - Duration::days(7);
    let prev_spent = (s.start <= prev_start).then(|| (0..days).map(|i| day_spend(prev_start + Duration::days(i as i64))).sum());

    // สมอง ณ ตอนก่อนเริ่มสัปดาห์ ทายสัปดาห์นี้ไว้เท่าไหร่
    let before = series_with(txs, week_start - Duration::days(1), no_spend, recs).filter(|b| b.days.len() >= 7);
    let predicted = before.map(|b| {
        let m = learn(&b).model;
        (0..days).map(|i| m.predict(week_start + Duration::days(i as i64))).sum()
    });
    let learned = learn(&s);
    let next_week = (s.days.len() >= MIN_DAYS).then(|| (1..=7).map(|i| learned.model.predict(through + Duration::days(i))).sum());
    let in_budget_days = daily_budget.map(|b| {
        if scope.is_all() {
            daily.iter().filter(|v| **v <= b + 0.005).count() as u32
        } else {
            (0..days)
                .filter(|i| crate::budget::spent_on_scope(txs, week_start + Duration::days(*i as i64), scope) <= b + 0.005)
                .count() as u32
        }
    });

    Some(WeekReport {
        week_start,
        through,
        days: days as u32,
        spent,
        per_day: spent / days as f64,
        fixed: txs.iter().filter(|t| t.kind == Kind::Expense && t.is_auto()).filter(in_week).map(|t| t.amount).sum(),
        income: txs.iter().filter(|t| t.kind == Kind::Income).filter(in_week).map(|t| t.amount).sum(),
        no_spend_days: daily.iter().filter(|v| **v <= 0.0).count() as u32,
        in_budget_days,
        top,
        biggest,
        prev_spent,
        predicted,
        next_week,
        model: learned.kind,
        mape: learned.mape,
        learned_days: s.days.len() as u32,
        insights: insights(txs, &s, recs, tz_offset_min),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    /// เรียก think แบบสั้น: เวลาสิ้นวัน ไม่มีรายจ่ายล่วงหน้า ไม่มีข้อมูลเกี่ยวกับตัวเอง
    fn think_at(txs: &[Tx], today: NaiveDate, balance: f64, recs: &[Recurring]) -> Option<Mind> {
        think(World { txs, clock: Clock::end_of(today), balance, recs, loans: &[], planned: &[], about: &About::default(), no_spend: &[], horizon_days: 365 })
    }
    fn tx(date: NaiveDate, kind: Kind, amount: f64, cat: &str, note: Option<&str>) -> Tx {
        Tx { id: "x".into(), kind, amount, category: cat.into(), note: note.map(String::from), date, created_at: None, source_key: None }
    }
    /// คนที่ใช้วันธรรมดา ~100 แต่ศุกร์-เสาร์ ~300 (มีแกว่งเล็กน้อยแบบกำหนดตายตัว)
    fn weekend_spender(days: i64, end: NaiveDate) -> Vec<Tx> {
        (0..days)
            .map(|i| {
                let date = end - Duration::days(days - 1 - i);
                let base = if matches!(dow(date), 4 | 5) { 300.0 } else { 100.0 };
                tx(date, Kind::Expense, base + ((i * 37) % 21) as f64 - 10.0, "drink", Some("ชานม"))
            })
            .collect()
    }

    #[test]
    fn series_fills_gaps_and_skips_auto() {
        let mut rent = tx(d("2026-11-03"), Kind::Expense, 3000.0, "housing", None);
        rent.source_key = Some("rec:a:2026-11".into());
        let txs = vec![tx(d("2026-11-01"), Kind::Expense, 50.0, "food", None), rent, tx(d("2026-11-04"), Kind::Expense, 70.0, "food", None)];
        let s = series(&txs, d("2026-11-05")).unwrap();
        assert_eq!(s.days, vec![50.0, 0.0, 0.0, 70.0, 0.0]);
        assert!(series(&txs, d("2026-10-30")).is_none());
    }

    #[test]
    fn learns_weekly_rhythm_and_beats_baseline() {
        let today = d("2026-11-16"); // วันจันทร์
        let txs = weekend_spender(70, today - Duration::days(1));
        let m = think_at(&txs, today, 5000.0, &[]).unwrap();
        assert!(matches!(m.learned.kind, ModelKind::Weekly | ModelKind::WeeklyCalm | ModelKind::Blend), "{:?}", m.learned.kind);
        // ถ้าผสม ต้องมีแต่สูตรที่รู้จังหวะรายสัปดาห์
        assert!(m.learned.model.parts.iter().all(|(_, f)| f.dow != [1.0; 7]));
        // แม่นกว่าสูตรเดิมชัดเจน และพลาดไม่ถึง 10%
        let (mape, base) = (m.learned.mape.unwrap(), m.learned.baseline_mape.unwrap());
        assert!(mape < 10.0 && mape <= base, "mape {mape} base {base}");
        // ทายศุกร์สูงกว่าอังคารเกิน 2 เท่า
        let on = |wd: usize| m.next7.iter().find(|x| dow(x.0) == wd).unwrap().1;
        assert!(on(4) > on(1) * 2.0);
        assert!(m.insights.iter().any(|i| matches!(i, Insight::PeakDay { weekday: 4 | 5, .. })));
        assert!(m.insights.iter().any(|i| matches!(i, Insight::Habit { times, .. } if *times >= 4)));
    }

    #[test]
    fn projection_has_sane_range_and_chance() {
        let today = d("2026-11-16");
        let txs = weekend_spender(70, today - Duration::days(1));
        let m = think_at(&txs, today, 3000.0, &[]).unwrap();
        let Projection::Until { until, days } = m.projection else { panic!("{:?}", m.projection) };
        // ใช้เฉลี่ย ~157/วัน → 3000 อยู่ได้ราว 19 วัน
        assert!((16..=22).contains(&days), "{days}");
        let (lo, hi) = m.range.unwrap();
        assert!(lo <= until && until <= hi && lo < hi);
        // โอกาสพอถึงพรุ่งนี้ ≈ 100%, พอถึงอีก 60 วัน ≈ 0%, และลดลงตามระยะ
        assert!(m.chance_until(today, today + Duration::days(1)).unwrap() > 99.0);
        assert!(m.chance_until(today, today + Duration::days(60)).unwrap() < 1.0);
        let mid = m.chance_until(today, until).unwrap();
        assert!((20.0..=95.0).contains(&mid), "{mid}");
        // คิดซ้ำได้ผลเดิม (ตัวเลขบนจอไม่กระโดด)
        assert_eq!(m, think_at(&txs, today, 3000.0, &[]).unwrap());
        // เงินหมดแล้ว / ยังไม่มีข้อมูลพอ
        assert_eq!(think_at(&txs, today, 0.0, &[]).unwrap().projection, Projection::Broke);
        assert!(think_at(&txs[68..], today, 100.0, &[]).is_none());
    }

    #[test]
    fn messy_real_life_data_stays_finite() {
        // วันไม่จด, วันจ่ายก้อนใหญ่, วันใช้นิดเดียว ปนกัน
        let today = d("2026-11-16");
        let txs: Vec<Tx> = (0..90i64)
            .filter(|i| i % 3 != 0)
            .map(|i| {
                let amt = if i % 29 == 0 { 4000.0 } else { 20.0 + ((i * 53) % 180) as f64 };
                tx(today - Duration::days(90 - i), Kind::Expense, amt, if i % 2 == 0 { "food" } else { "fun" }, None)
            })
            .collect();
        let m = think_at(&txs, today, 8000.0, &[]).unwrap();
        assert!(m.per_day.is_finite() && m.per_day > 0.0);
        assert!(m.learned.mape.unwrap().is_finite());
        assert!(m.next7.iter().all(|x| x.1.is_finite() && x.1 >= 0.0));
        assert!(matches!(m.projection, Projection::Until { .. }));
        let (lo, hi) = m.range.unwrap();
        assert!(lo < hi);
    }

    #[test]
    fn little_data_falls_back_to_recent_average() {
        let today = d("2026-11-16");
        let txs = weekend_spender(10, today - Duration::days(1));
        let m = think_at(&txs, today, 1_000_000.0, &[]).unwrap();
        assert_eq!(m.learned.kind, ModelKind::Recent);
        assert_eq!(m.learned.mape, None);
        assert!(matches!(m.projection, Projection::Beyond { .. }));
        assert_eq!(m.range, None);
    }

    #[test]
    fn spots_unregistered_monthly_bill() {
        let today = d("2026-11-16");
        let mut txs = weekend_spender(120, today - Duration::days(1));
        for (m, day, amt) in [(8, 5, 419.0), (9, 6, 419.0), (10, 5, 429.0), (11, 5, 419.0)] {
            txs.push(tx(NaiveDate::from_ymd_opt(2026, m, day).unwrap(), Kind::Expense, amt, "fun", Some("Netflix")));
        }
        let m = think_at(&txs, today, 5000.0, &[]).unwrap();
        assert!(m.insights.iter().any(|i| matches!(i, Insight::Subscription { label, amount, day: 5, .. } if label == "Netflix" && *amount == 419.0)));
        // ตั้งเป็นรายการประจำแล้ว → ไม่เตือนซ้ำ
        let rec = Recurring { id: "r".into(), kind: Kind::Expense, name: "Netflix".into(), amount: 419.0, day: 5, category: "fun".into(), start_date: d("2026-01-01"), active: true, last_posted: None };
        let m = think_at(&txs, today, 5000.0, &[rec]).unwrap();
        assert!(!m.insights.iter().any(|i| matches!(i, Insight::Subscription { .. })));
    }

    #[test]
    fn weekly_report_and_target() {
        let today = d("2026-11-16"); // จันทร์ → ม้วนล่าสุดออกเสาร์ 14 สรุป เสาร์ 7 – ศุกร์ 13
        assert_eq!(scroll_day(today), d("2026-11-14"));
        assert_eq!(scroll_day(d("2026-11-14")), d("2026-11-14")); // วันเสาร์ = วันออกม้วนใหม่
        assert_eq!(scroll_day(d("2026-11-20")), d("2026-11-14")); // ศุกร์ยังเป็นม้วนเดิม
        let txs = weekend_spender(40, today - Duration::days(1));
        assert_eq!(report_target(&txs, today), Some((d("2026-11-07"), d("2026-11-13"))));
        // ผู้ใช้ใหม่ เริ่มจดวันพุธ 11: มีข้อมูล 3 วันในช่วง (11–13) → ได้ม้วนแรก; เริ่มวันศุกร์ 13 → ยังไม่ได้
        let new = weekend_spender(4, d("2026-11-14"));
        assert_eq!(report_target(&new, d("2026-11-15")), Some((d("2026-11-07"), d("2026-11-13"))));
        assert_eq!(report_target(&new[2..], d("2026-11-15")), None);

        let r = week_report(&txs, d("2026-11-09"), d("2026-11-15"), Some(150.0), &[], &[], 420).unwrap();
        assert!(r.is_final());
        assert_eq!((r.days, r.no_spend_days, r.in_budget_days), (7, 0, Some(5)));
        assert!((r.spent - r.per_day * 7.0).abs() < 1e-9);
        assert_eq!(r.top[0].0, "drink");
        assert!(r.prev_spent.is_some());
        // สมองทายสัปดาห์นี้ไว้ล่วงหน้า และพลาดไม่เกิน 15%
        assert!(r.miss_pct().unwrap() < 15.0, "{:?}", r.miss_pct());
        // เก็บ/อ่านกลับเป็น JSON ได้เหมือนเดิม
        let json = serde_json::to_string(&r).unwrap();
        let back: WeekReport = serde_json::from_str(&json).unwrap();
        assert_eq!((back.week_start, back.days, &back.insights, back.model), (r.week_start, r.days, &r.insights, r.model));
        assert!((back.spent - r.spent).abs() < 1e-6 && (back.next_week.unwrap() - r.next_week.unwrap()).abs() < 1e-6);
        assert!(json.contains("\"t\":\"habit\""));
        // วันที่กด "ไม่ใช้เงิน" ต้องนับเป็นวันงดใช้เงิน (ไม่ถูกเติมค่าเฉลี่ย 50%)
        let without_sat: Vec<Tx> = txs.into_iter().filter(|t| t.date != d("2026-11-14")).collect();
        let r_ns = week_report(&without_sat, d("2026-11-09"), d("2026-11-15"), Some(150.0), &[], &[d("2026-11-14")], 420).unwrap();
        assert_eq!(r_ns.no_spend_days, 1);
    }

    #[test]
    fn known_future_expense_and_time_of_day_shift_the_forecast() {
        let today = d("2026-11-16");
        let txs = weekend_spender(70, today - Duration::days(1));
        let base = think_at(&txs, today, 3000.0, &[]).unwrap();
        let Projection::Until { days: base_days, .. } = base.projection else { panic!() };
        // มีทริป 1,000 อีก 3 วัน → เงินหมดเร็วขึ้นหลายวัน
        let trip = [Planned { id: "p".into(), name: "ทริป".into(), amount: 1000.0, date: today + Duration::days(3), category: "fun".into() }];
        let w = World { txs: &txs, clock: Clock::end_of(today), balance: 3000.0, recs: &[], loans: &[], planned: &trip, about: &About::default(), no_spend: &[], horizon_days: 365 };
        let Projection::Until { days, .. } = think(w).unwrap().projection else { panic!() };
        assert!(days <= base_days - 4, "{days} vs {base_days}");
        // ตอนเช้า (06:00) วันนี้ยังต้องใช้อีกทั้งวัน → เหลือวันน้อยกว่าตอนสิ้นวัน
        assert!(base.today_more < 1.0);
        let morning = think(World { clock: Clock { today, minute: 360, tz_offset_min: 420 }, planned: &[], ..w }).unwrap();
        assert!(morning.today_more > 80.0, "{}", morning.today_more);
        let Projection::Until { days: m_days, .. } = morning.projection else { panic!() };
        assert!(m_days <= base_days);
    }

    #[test]
    fn learns_when_in_the_day_you_spend_and_late_night_habit() {
        let today = d("2026-11-16");
        // ทุกวัน: ข้าวเที่ยง 100 (12:00) + ของเล่นตอน 5 ทุ่ม 100 (23:00) เวลาไทย = 05:00Z และ 16:00Z
        let mut txs = vec![];
        for i in 1..=20 {
            let date = today - Duration::days(i);
            let mut a = tx(date, Kind::Expense, 100.0, "food", None);
            a.created_at = Some(format!("{date}T05:00:00.123456+00:00"));
            let mut b = tx(date, Kind::Expense, 100.0, "fun", None);
            b.created_at = Some(format!("{date}T16:00:00Z"));
            txs.extend([a, b]);
        }
        let at = |minute| think(World { txs: &txs, clock: Clock { today, minute, tz_offset_min: 420 }, balance: 5000.0, recs: &[], loans: &[], planned: &[], about: &About::default(), no_spend: &[], horizon_days: 365 }).unwrap();
        // 10 โมง: ยังไม่ได้ใช้เลย → เหลืออีก ~200 | บ่าย 2: เหลือครึ่งเดียว | เที่ยงคืน: 0
        assert!((at(600).today_more - 200.0).abs() < 1.0);
        assert!((at(840).today_more - 100.0).abs() < 1.0);
        assert!(at(1439).today_more < 1.0);
        assert!(at(600).insights.iter().any(|i| matches!(i, Insight::LateNight { times: 20, pct, .. } if *pct > 99.0)));
        // จดย้อนหลัง (เวลาจดคนละวันกับวันที่ซื้อ) ไม่นับเป็นเวลาซื้อ
        let mut back = tx(d("2026-11-10"), Kind::Expense, 50.0, "fun", None);
        back.created_at = Some("2026-11-12T16:00:00Z".into());
        assert_eq!(logged_minute(&back, 420), None);
    }

    #[test]
    fn about_me_seeds_the_forecast_until_real_data_takes_over() {
        let today = d("2026-11-16");
        let about = About { monthly_income: Some(6080.0), ..Default::default() }; // → คาดว่าใช้ 180/วัน
        assert!((prior_per_day(&about, &[]).unwrap() - 180.0).abs() < 1e-9);
        let run = |days: i64| {
            // ใช้จริงวันละ 100 เป๊ะ
            let txs: Vec<Tx> = (1..=days).map(|i| tx(today - Duration::days(i), Kind::Expense, 100.0, "food", None)).collect();
            think(World { txs: &txs, clock: Clock::end_of(today), balance: 9e6, recs: &[], loans: &[], planned: &[], about: &about, no_spend: &[], horizon_days: 365 }).unwrap()
        };
        // ใช้สม่ำเสมอมาก (ไม่แกว่ง) → เชื่อข้อมูลจริงเร็ว: ค่าคาดหนักเท่าข้อมูลจริง 3.5 วัน
        // 7 วัน: (100×7 + 180×3.5) ÷ 10.5 | 21 วัน: เข้าใกล้ 100 | 40 วัน: ใช้ข้อมูลจริงล้วน
        assert!((run(7).per_day - 380.0 / 3.0).abs() < 1e-6 && run(7).used_prior, "{}", run(7).per_day);
        assert!((run(21).per_day - 2730.0 / 24.5).abs() < 1e-6);
        // ที่จดมาแกว่งมาก → ค่าคาดหนักขึ้น (สูงสุดเท่าข้อมูลจริง 14 วัน)
        let swing: Vec<Tx> = (1..=7).map(|i| tx(today - Duration::days(i), Kind::Expense, if i % 2 == 0 { 20.0 } else { 300.0 }, "food", None)).collect();
        let m = think(World { txs: &swing, clock: Clock::end_of(today), balance: 9e6, recs: &[], loans: &[], planned: &[], about: &about, no_spend: &[], horizon_days: 365 }).unwrap();
        let real = (20.0 * 3.0 + 300.0 * 4.0) / 7.0;
        assert!((m.per_day - (real * 7.0 + 180.0 * 14.0) / 21.0).abs() < 1e-6, "{}", m.per_day);
        assert!((run(40).per_day - 100.0).abs() < 1e-6 && !run(40).used_prior);
        // รายจ่ายประจำกินรายได้หมด → ไม่มีค่าตั้งต้น
        let rent = Recurring { id: "r".into(), kind: Kind::Expense, name: "หอ".into(), amount: 7000.0, day: 1, category: "housing".into(), start_date: d("2026-01-01"), active: true, last_posted: None };
        assert_eq!(prior_per_day(&about, &[rent]), None);
    }

    #[test]
    fn month_rhythm_and_holidays() {
        // วันหยุดราชการนับเป็นวันเสาร์
        assert_eq!((dow(d("2026-12-10")), dow(d("2026-12-09"))), (5, 2));
        assert_eq!((phase(d("2026-11-01")), phase(d("2026-11-10")), phase(d("2026-11-11")), phase(d("2026-11-21")), phase(d("2026-11-30"))), (0, 0, 1, 2, 2));
        // คนที่ต้นเดือนใช้ 300 กลางเดือน 150 ปลายเดือน 60 → สมองเลือกสูตรรายเดือน และทายต้นเดือนสูงกว่าปลายเดือน
        let today = d("2026-11-21");
        let txs: Vec<Tx> = (1..=150)
            .map(|i| {
                let date = today - Duration::days(i);
                tx(date, Kind::Expense, [300.0, 150.0, 60.0][phase(date)] + ((i * 7) % 11) as f64, "food", None)
            })
            .collect();
        let m = think_at(&txs, today, 9e6, &[]).unwrap();
        assert!(matches!(m.learned.kind, ModelKind::Monthly | ModelKind::Blend), "{:?}", m.learned.kind);
        let f = &m.learned.model;
        assert!(f.predict(d("2026-12-03")) > f.predict(d("2026-11-25")) * 2.0);
        assert!(m.learned.mape.unwrap() < m.learned.baseline_mape.unwrap());
    }

    #[test]
    fn blank_days_are_not_assumed_zero_unless_confirmed() {
        // ใช้วันละ 100 แต่จดแค่วันเว้นวัน (อีกวันว่าง)
        let today = d("2026-11-16");
        let txs: Vec<Tx> = (1..=20).filter(|i| i % 2 == 0).map(|i| tx(today - Duration::days(i), Kind::Expense, 100.0, "food", None)).collect();
        let blank = think_at(&txs, today, 9e6, &[]).unwrap();
        // แบบเดิมจะคิดว่าใช้วันละ 50 — ตอนนี้วันว่างนับเป็นศูนย์แค่ครึ่งเดียว → ราว 67
        assert!((blank.per_day - 200.0 / 3.0).abs() < 1.0, "{}", blank.per_day);
        assert!(blank.recorded_days <= 11);
        // ผู้ใช้ยืนยันว่าวันว่างพวกนั้นไม่ได้ใช้เงินจริง → 50
        let zeros: Vec<NaiveDate> = (1..=20).filter(|i| i % 2 == 1).map(|i| today - Duration::days(i)).collect();
        let w = World { txs: &txs, clock: Clock::end_of(today), balance: 9e6, recs: &[], loans: &[], planned: &[], about: &About::default(), no_spend: &zeros, horizon_days: 365 };
        let sure = think(w).unwrap();
        assert!((sure.per_day - 50.0).abs() < 1.0, "{}", sure.per_day);
        // เมื่อวานยังว่างอยู่ → สมองจะถามผู้ใช้
        assert_eq!(blank.unknown_recent, vec![today - Duration::days(1), today - Duration::days(3)].into_iter().rev().collect::<Vec<_>>());
        assert!(sure.unknown_recent.is_empty());
    }

    #[test]
    fn learns_the_payday_cycle_not_the_calendar() {
        // เงินเข้าทุกวันที่ 20: 10 วันแรกหลังเงินเข้าใช้ 300, กลางรอบ 150, ช่วงก่อนเงินเข้า 60
        let today = d("2026-11-18");
        let mut txs = vec![];
        for i in 1..=150 {
            let date = today - Duration::days(i);
            // นับจากวันที่ 20 ล่าสุด
            let last20 = if date.day() >= 20 { date.with_day(20).unwrap() } else { (date.with_day(1).unwrap() - Duration::days(1)).with_day(20).unwrap() };
            let pos = (date - last20).num_days();
            let amt = if pos < 10 { 300.0 } else if pos < 20 { 150.0 } else { 60.0 };
            txs.push(tx(date, Kind::Expense, amt + ((i * 7) % 11) as f64, "food", None));
            if date.day() == 20 {
                txs.push(tx(date, Kind::Income, 9000.0, "salary", None));
            }
        }
        let m = think_at(&txs, today, 9e6, &[]).unwrap();
        assert!(m.payday_cycle);
        let f = &m.learned.model;
        // 2 วันก่อนเงินเข้า (18 พ.ย.) ใช้น้อย — หลังเงินเข้า (22 พ.ย.) ใช้มาก
        assert!(f.predict(d("2026-11-22")) > f.predict(d("2026-11-19")) * 2.5, "{} vs {}", f.predict(d("2026-11-22")), f.predict(d("2026-11-19")));
    }

    #[test]
    fn big_one_offs_are_split_from_daily_spending() {
        let today = d("2026-11-16");
        let mut txs: Vec<Tx> = (1..=60).map(|i| tx(today - Duration::days(i), Kind::Expense, 100.0, "food", Some("ข้าว"))).collect();
        for i in [10, 30, 50] {
            txs.push(tx(today - Duration::days(i), Kind::Expense, 2000.0, "shopping", Some("รองเท้า")));
        }
        let s = series(&txs, today - Duration::days(1)).unwrap();
        assert_eq!(s.lumps.len(), 3);
        let m = think_at(&txs, today, 9e6, &[]).unwrap();
        // ใช้ทั่วไป 100 + ก้อนใหญ่เฉลี่ย 6000/60 = 100 ต่อวัน
        assert!((m.lump_per_day - 100.0).abs() < 1.0, "{}", m.lump_per_day);
        assert!((m.per_day - 200.0).abs() < 8.0, "{}", m.per_day);
    }

    #[test]
    fn spots_regular_income_not_yet_set_up() {
        let today = d("2026-11-16");
        let mut txs = weekend_spender(60, today - Duration::days(1));
        // ค่าขนมจากแม่ทุกวันจันทร์ ฿700
        for w in 1..=6 {
            txs.push(tx(today - Duration::days(7 * w), Kind::Income, if w % 2 == 0 { 700.0 } else { 650.0 }, "received", Some("แม่ให้")));
        }
        let m = think_at(&txs, today, 5000.0, &[]).unwrap();
        assert!(m.insights.iter().any(|i| matches!(i, Insight::IncomeRhythm { label, every_days: 7, next, .. } if label == "แม่ให้" && *next == today)), "{:?}", m.insights);
    }

    #[test]
    fn what_if_buying_something_today() {
        let today = d("2026-11-16");
        let txs = weekend_spender(70, today - Duration::days(1));
        let w = World { txs: &txs, clock: Clock::end_of(today), balance: 3000.0, recs: &[], loans: &[], planned: &[], about: &About::default(), no_spend: &[], horizon_days: 365 };
        let target = today + Duration::days(10);
        let r = what_if_buy(w, 1500.0, target, 0.0).unwrap();
        let (Projection::Until { days: a, .. }, Projection::Until { days: b, .. }) = (r.before, r.after) else { panic!("{r:?}") };
        assert!(b < a && b >= 5, "{a} -> {b}");
        // ซื้อแล้วเหลือ 1,500 ให้ใช้ 11 วัน (รวมวันนี้)
        assert!((r.allowance_after - 1500.0 / 11.0).abs() < 0.5, "{}", r.allowance_after);
        assert!(r.short_after > 0.0);
        assert!(r.chance_after.unwrap() < r.chance_before.unwrap());
        assert!(what_if_buy(w, 0.0, target, 0.0).is_none());
        // คำตัดสิน: ซื้อแล้วไม่พอใช้ตามปกติ แต่ยังเหลือวันละเกินครึ่ง → ต้องรัดเข็มขัด / ของแพงกว่าเงินในมือ → ไม่พอ
        assert!(matches!(r.verdict(), Verdict::Tight { .. } | Verdict::TooTight { .. }), "{:?}", r.verdict());
        let big = what_if_buy(w, 3500.0, target, 0.0).unwrap();
        assert_eq!(big.verdict(), Verdict::CantAfford { short: 500.0 });
        let small = what_if_buy(World { balance: 9000.0, ..w }, 100.0, target, 0.0).unwrap();
        assert!(matches!(small.verdict(), Verdict::Fine { .. }), "{:?}", small.verdict());
        let tight = what_if_buy(w, 2900.0, target, 0.0).unwrap();
        assert!(matches!(tight.verdict(), Verdict::TooTight { per_day_limit, .. } if per_day_limit < 10.0), "{:?}", tight.verdict());
    }

    #[test]
    fn simulate_purchase_covers_thin_and_rich_histories() {
        let today = d("2026-11-16");
        let target = d("2026-11-25"); // 10 วันรวมวันนี้
        // ข้อมูลน้อย (world = None): ใช้ fallback schedule & safety thresholds
        let fine = simulate_purchase(3000.0, 0.0, 200.0, today, target, &[], &[], &[], &[], None).unwrap();
        assert_eq!(fine.days_to_target, 10);
        assert!(matches!(fine.verdict, Verdict::Fine { .. }), "{:?}", fine.verdict);
        assert!(fine.suggested_save_per_day.is_none());

        let tight = simulate_purchase(3000.0, 0.0, 1000.0, today, target, &[], &[], &[], &[], None).unwrap();
        assert!(matches!(tight.verdict, Verdict::Tight { .. }), "{:?}", tight.verdict);
        assert!(tight.suggested_save_per_day.is_some());

        let cant = simulate_purchase(500.0, 0.0, 900.0, today, target, &[], &[], &[], &[], None).unwrap();
        assert_eq!(cant.verdict, Verdict::CantAfford { short: 400.0 });

        // มีประวัติ 70 วัน: ใช้ what_if_buy + days_lost + chance
        let txs = weekend_spender(70, today - Duration::days(1));
        let rec = Recurring {
            id: "s".into(), kind: Kind::Income, name: "เงินเดือน".into(),
            amount: 15000.0, day: 25, category: "salary".into(),
            start_date: d("2026-01-01"), active: true, last_posted: None,
        };
        let recs = [rec];
        let w = World { txs: &txs, clock: Clock::end_of(today), balance: 3000.0, recs: &recs, loans: &[], planned: &[], about: &About::default(), no_spend: &[], horizon_days: 365 };
        let sim = simulate_purchase(3000.0, 0.0, 1500.0, today, target, &txs, &recs, &[], &[], Some(w)).unwrap();
        assert!(sim.chance_before.is_some() && sim.chance_after.is_some());
        assert!(sim.chance_after.unwrap() <= sim.chance_before.unwrap());
        assert_eq!(sim.next_income, Some((d("2026-11-25"), 15000.0)));

        let w_no_inc = World { recs: &[], ..w };
        let sim_runway = simulate_purchase(3000.0, 0.0, 1500.0, today, target, &txs, &[], &[], &[], Some(w_no_inc)).unwrap();
        assert!(sim_runway.chance_after.unwrap() < sim_runway.chance_before.unwrap());
        assert!(sim_runway.days_lost.is_some_and(|d| d > 0));
    }

    #[test]
    fn week_report_in_scope_counts_only_scoped_daily_budget_days() {
        let week_start = d("2026-11-09");
        let through = d("2026-11-15");
        let mut txs = Vec::new();
        for i in 0..7 {
            let day = week_start + Duration::days(i);
            txs.push(tx(day, Kind::Expense, 150.0, "food", Some("ข้าว")));
        }
        txs.push(tx(d("2026-11-11"), Kind::Expense, 1200.0, "bills", Some("ค่าไฟ")));

        let all = week_report(&txs, week_start, through, Some(200.0), &[], &[], 420).unwrap();
        assert_eq!(all.in_budget_days, Some(6));
        assert_eq!(all.spent, 2250.0);

        let food_only = week_report_in_scope(
            &txs,
            week_start,
            through,
            Some(200.0),
            &crate::discipline::DailyBudgetScope::FoodDrinkSnack,
            &[],
            &[],
            420,
        )
        .unwrap();
        assert_eq!(food_only.in_budget_days, Some(7));
        assert_eq!(food_only.spent, 2250.0);
    }
}
