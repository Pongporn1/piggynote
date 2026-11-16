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

/// ยอดใช้รายวัน เรียงจากวัน `start` ถึงวันสุดท้าย (วันที่ไม่ได้จด = 0)
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub start: NaiveDate,
    pub days: Vec<f64>,
}

impl Series {
    pub fn date(&self, i: usize) -> NaiveDate {
        self.start + Duration::days(i as i64)
    }
    pub fn end(&self) -> NaiveDate {
        self.date(self.days.len().saturating_sub(1))
    }
    fn head(&self, n: usize) -> Series {
        Series { start: self.start, days: self.days[..n].to_vec() }
    }
}

/// วันหยุดราชการไทยที่วันที่ตายตัว (เดือน, วัน) — วันหยุดตามจันทรคติ (มาฆบูชา ฯลฯ) เปลี่ยนทุกปี ไม่ได้ใส่
const HOLIDAYS: [(u32, u32); 15] = [
    (1, 1), (4, 6), (4, 13), (4, 14), (4, 15), (5, 1), (5, 4), (6, 3), (7, 28), (8, 12), (10, 13), (10, 23), (12, 5), (12, 10), (12, 31),
];

pub fn is_holiday(d: NaiveDate) -> bool {
    HOLIDAYS.contains(&(d.month(), d.day()))
}

/// "ชนิดของวัน" 0–6 (จันทร์=0 … อาทิตย์=6) — วันหยุดราชการนับเป็นวันเสาร์ เพราะคนใช้เงินแบบวันหยุด
fn dow(d: NaiveDate) -> usize {
    if is_holiday(d) { 5 } else { d.weekday().num_days_from_monday() as usize }
}

/// ช่วงของเดือน: 0 = ต้นเดือน (1–10), 1 = กลางเดือน (11–20), 2 = ปลายเดือน (21–สิ้นเดือน)
fn phase(d: NaiveDate) -> usize {
    ((d.day() - 1) / 10).min(2) as usize
}

/// รายจ่ายที่ "จดเอง" (ไม่นับรายจ่ายประจำที่แอปลงให้ — พวกนั้นรู้วันล่วงหน้าอยู่แล้ว ไม่ต้องทาย)
fn manual(t: &Tx) -> bool {
    t.kind == Kind::Expense && !t.is_auto()
}

/// สร้างชุดข้อมูลรายวัน ตั้งแต่วันแรกที่จด ถึง `through`
pub fn series(txs: &[Tx], through: NaiveDate) -> Option<Series> {
    let first = txs.iter().filter(|t| manual(t)).map(|t| t.date).min()?;
    if first > through {
        return None;
    }
    let start = first.max(through - Duration::days(MAX_HISTORY - 1));
    let mut days = vec![0.0; ((through - start).num_days() + 1) as usize];
    for t in txs.iter().filter(|t| manual(t) && t.date >= start && t.date <= through) {
        days[(t.date - start).num_days() as usize] += t.amount;
    }
    Some(Series { start, days })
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
    /// Weekly + ช่วงของเดือน (ต้นเดือนมือเติบ ปลายเดือนรัดเข็มขัด) — ต้องมีข้อมูล 60 วันขึ้นไป
    Monthly,
}

const ALL_MODELS: [ModelKind; 6] =
    [ModelKind::Recent, ModelKind::Steady, ModelKind::Smooth, ModelKind::Weekly, ModelKind::WeeklyCalm, ModelKind::Monthly];

/// สูตรที่ "ฟิต" แล้ว: ระดับการใช้ต่อวัน × ตัวคูณของวันในสัปดาห์ × ตัวคูณของช่วงเดือน
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub level: f64,
    /// จันทร์=0 … อาทิตย์=6
    pub dow: [f64; 7],
    /// ต้นเดือน / กลางเดือน / ปลายเดือน
    pub phase: [f64; 3],
}

impl Fit {
    pub fn predict(&self, d: NaiveDate) -> f64 {
        self.level * self.dow[dow(d)] * self.phase[phase(d)]
    }
}

fn mean(x: &[f64]) -> f64 {
    if x.is_empty() { 0.0 } else { x.iter().sum::<f64>() / x.len() as f64 }
}

/// ค่าเฉลี่ยถ่วงน้ำหนัก: วันล่าสุดหนักสุด และทุก `half_life` วันที่ย้อนไป น้ำหนักเหลือครึ่งหนึ่ง
fn ewma(x: &[f64], half_life: f64) -> f64 {
    let decay = 0.5f64.powf(1.0 / half_life);
    let (mut sum, mut wsum, mut w) = (0.0, 0.0, 1.0);
    for v in x.iter().rev() {
        sum += v * w;
        wsum += w;
        w *= decay;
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
fn winsorize(x: &[f64]) -> Vec<f64> {
    let mut sorted = x.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p90 = quantile(&sorted, 0.9);
    if p90 <= 0.0 {
        return x.to_vec();
    }
    x.iter().map(|v| v.min(p90 * 2.0)).collect()
}

/// ตัวคูณของแต่ละวันในสัปดาห์ เทียบกับค่าเฉลี่ย (1.3 = วันนั้นใช้มากกว่าปกติ 30%)
/// ข้อมูลน้อย → ดึงเข้าหา 1.0 (เหมือนมี "วันธรรมดา" ปลอมๆ 3 วันผสมอยู่) กันสรุปเร็วเกินจากศุกร์เดียว
fn weekday_factors(x: &[f64], start: NaiveDate) -> [f64; 7] {
    let m = mean(x);
    if m <= 0.0 {
        return [1.0; 7];
    }
    const PRIOR: f64 = 3.0;
    let (mut sum, mut cnt) = ([0.0; 7], [0.0; 7]);
    for (i, v) in x.iter().enumerate() {
        let d = dow(start + Duration::days(i as i64));
        sum[d] += v;
        cnt[d] += 1.0;
    }
    let mut f = [1.0; 7];
    for d in 0..7 {
        f[d] = (sum[d] + PRIOR * m) / (cnt[d] + PRIOR) / m;
    }
    // ปรับให้เฉลี่ยทั้ง 7 วัน = 1 พอดี (ระดับการใช้อยู่ที่ level อย่างเดียว)
    let avg = f.iter().sum::<f64>() / 7.0;
    f.map(|v| v / avg)
}

/// ตัวคูณของช่วงเดือน (หลังเอาผลของวันในสัปดาห์ออกแล้ว) — ดึงเข้าหา 1.0 แรงกว่า (เท่ากับวันธรรมดาปลอม 10 วัน)
/// เพราะใน 60 วันเห็นแต่ละช่วงแค่ 2 รอบ
fn phase_factors(flat_days: &[f64], start: NaiveDate) -> [f64; 3] {
    let m = mean(flat_days);
    if m <= 0.0 {
        return [1.0; 3];
    }
    const PRIOR: f64 = 10.0;
    let (mut sum, mut cnt) = ([0.0; 3], [0.0; 3]);
    for (i, v) in flat_days.iter().enumerate() {
        let p = phase(start + Duration::days(i as i64));
        sum[p] += v;
        cnt[p] += 1.0;
    }
    let mut f = [1.0; 3];
    for p in 0..3 {
        f[p] = (sum[p] + PRIOR * m) / (cnt[p] + PRIOR) / m;
    }
    let avg = f.iter().sum::<f64>() / 3.0;
    f.map(|v| v / avg)
}

/// ฟิตสูตรหนึ่งกับข้อมูล
pub fn fit(kind: ModelKind, s: &Series) -> Fit {
    let x = &s.days;
    let flat = |level: f64| Fit { level, dow: [1.0; 7], phase: [1.0; 3] };
    let weekly = |x: &[f64], monthly: bool| {
        let f = weekday_factors(x, s.start);
        // เอาผลของวันในสัปดาห์ออกก่อน แล้วค่อยหาระดับ (ไม่งั้นถ้าข้อมูลจบวันเสาร์ ระดับจะสูงเกินจริง)
        let mut flat_days: Vec<f64> = x.iter().enumerate().map(|(i, v)| v / f[dow(s.date(i))]).collect();
        let ph = if monthly && x.len() >= 60 { phase_factors(&flat_days, s.start) } else { [1.0; 3] };
        flat_days.iter_mut().enumerate().for_each(|(i, v)| *v /= ph[phase(s.date(i))]);
        Fit { level: ewma(&flat_days, 21.0), dow: f, phase: ph }
    };
    match kind {
        ModelKind::Recent => flat(mean(&x[x.len().saturating_sub(14)..])),
        ModelKind::Steady => flat(mean(x)),
        ModelKind::Smooth => flat(ewma(x, 10.0)),
        ModelKind::Weekly => weekly(x, false),
        ModelKind::WeeklyCalm => weekly(&winsorize(x), false),
        ModelKind::Monthly => weekly(x, true),
    }
}

// ───────────────────────── 3) สอบตัวเอง ─────────────────────────

/// ผลการเรียนรู้: ใช้สูตรไหน แม่นแค่ไหน
#[derive(Debug, Clone, PartialEq)]
pub struct Learned {
    pub kind: ModelKind,
    pub fit: Fit,
    /// เรียนจากกี่วัน
    pub days: usize,
    /// ทายยอดใช้สะสมในสัปดาห์ถัดไปพลาดเฉลี่ยกี่ % (None = ข้อมูลยังไม่พอสอบ)
    pub mape: Option<f64>,
    /// สูตรเดิม (เฉลี่ย 14 วัน) พลาดกี่ % — ไว้บอกว่าดีขึ้นเท่าไหร่
    pub baseline_mape: Option<f64>,
}

/// ย้อนเวลาไปที่แต่ละวัน t: ให้ทุกสูตรเห็นข้อมูลแค่ก่อนวัน t แล้วทาย 7 วันถัดไป
///
/// วัดความพลาดของ "ยอดสะสม" ทุกวัน (ผ่านไป 1 วันใช้ไปเท่าไหร่, 2 วัน, … 7 วัน) แล้วเฉลี่ย
/// — เพราะสิ่งที่เราอยากรู้จริงๆ คือ "เงินในกระเป๋าจะเหลือเท่าไหร่ในแต่ละวัน"
/// (ถ้าวัดแค่ยอดรวม 7 วัน สูตรที่รู้ว่าศุกร์ใช้เยอะจะไม่ได้คะแนนเพิ่มเลย เพราะทุก 7 วันมีศุกร์หนึ่งวันเสมอ)
///
/// คืน (ความพลาดเฉลี่ยของแต่ละสูตร, ยอดสะสมจริงเฉลี่ย) — ให้น้ำหนักการสอบช่วงหลังๆ มากกว่า
fn backtest(s: &Series) -> Option<(Vec<(ModelKind, f64)>, f64)> {
    let n = s.days.len();
    if n < BACKTEST_DAYS {
        return None;
    }
    let first = 14.max(n.saturating_sub(HORIZON + 90));
    let mut err = [0.0; ALL_MODELS.len()];
    let (mut actual_sum, mut wsum) = (0.0, 0.0);
    for t in first..=(n - HORIZON) {
        let w = 0.98f64.powi((n - HORIZON - t) as i32);
        let past = s.head(t);
        for (k, kind) in ALL_MODELS.iter().enumerate() {
            let f = fit(*kind, &past);
            let (mut cum_pred, mut cum_actual, mut e) = (0.0, 0.0, 0.0);
            for j in 0..HORIZON {
                cum_pred += f.predict(s.date(t + j));
                cum_actual += s.days[t + j];
                e += (cum_pred - cum_actual).abs();
            }
            err[k] += w * e / HORIZON as f64;
        }
        let mut cum = 0.0;
        actual_sum += w * s.days[t..t + HORIZON].iter().map(|v| { cum += v; cum }).sum::<f64>() / HORIZON as f64;
        wsum += w;
    }
    Some((ALL_MODELS.iter().enumerate().map(|(k, m)| (*m, err[k] / wsum)).collect(), actual_sum / wsum))
}

/// เรียนรู้จากข้อมูล: เลือกสูตรที่สอบได้ดีที่สุด (ต้องชนะสูตรเดิมอย่างน้อย 5% ไม่งั้นใช้สูตรเดิม กันฟลุก)
pub fn learn(s: &Series) -> Learned {
    let n = s.days.len();
    let Some((scores, actual)) = backtest(s) else {
        // ข้อมูลยังน้อย: ใช้ค่าเฉลี่ยล่าสุดไปก่อน
        return Learned { kind: ModelKind::Recent, fit: fit(ModelKind::Recent, s), days: n, mape: None, baseline_mape: None };
    };
    let base = scores[0].1;
    let (mut kind, mut best) = scores.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or(scores[0]);
    if best > base * 0.95 {
        (kind, best) = (ModelKind::Recent, base);
    }
    let pct = |mae: f64| (actual > 0.0).then(|| (mae / actual * 100.0).min(999.0));
    Learned { kind, fit: fit(kind, s), days: n, mape: pct(best), baseline_mape: pct(base) }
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
}

/// "ความแกว่ง" ของแต่ละวันจริงเทียบกับที่สูตรคาด (1.0 = ตรงเป๊ะ, 0 = วันไม่ใช้เงิน, 3.0 = วันหนัก)
/// เก็บจาก 60 วันล่าสุด แล้วปรับให้เฉลี่ย = 1
fn residual_pool(s: &Series, f: &Fit) -> Vec<f64> {
    let n = s.days.len();
    let mut pool: Vec<f64> = (n.saturating_sub(60)..n)
        .filter_map(|i| {
            let p = f.predict(s.date(i));
            (p > 0.0).then(|| s.days[i] / p)
        })
        .collect();
    let m = mean(&pool);
    if pool.is_empty() || m <= 0.0 {
        return vec![1.0];
    }
    pool.iter_mut().for_each(|r| *r /= m);
    pool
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
    /// ช่วงที่เป็นไปได้: (ถ้าใช้หนักมือ, ถ้าประหยัด) — None = ไม่มีช่วง (เช่น พอเกิน 1 ปี)
    pub range: Option<(NaiveDate, NaiveDate)>,
    /// ผลจำลองทุกรอบ: เงินอยู่ได้กี่วัน (เรียงน้อย→มาก; มากกว่า horizon = ไม่หมดเลย)
    lasted: Vec<i32>,
    /// Last simulated date; probabilities outside this interval are unknown.
    pub horizon: NaiveDate,
    pub as_of: NaiveDate,
    /// Days with at least one manual expense (unlogged days may not mean zero spending).
    pub recorded_days: usize,
    pub insights: Vec<Insight>,
}

impl Mind {
    /// โอกาส (0–100%) ที่เงินจะพอถึงวัน `target`
    pub fn chance_until(&self, today: NaiveDate, target: NaiveDate) -> Option<f64> {
        if self.lasted.is_empty() || today != self.as_of || target <= today || target > self.horizon
            || self.learned.mape.is_none() || self.recorded_days * 2 < self.learned.days {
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
    let s = series(txs, today - Duration::days(1))?;
    if s.days.len() < MIN_DAYS {
        return None;
    }
    let mut learned = learn(&s);
    // ข้อมูลยังไม่พอสอบตัวเอง → ผสมกับค่าที่คาดจาก "เกี่ยวกับฉัน" (หนักเท่าข้อมูลจริง 7 วัน)
    // ยิ่งจดนาน ค่าจริงยิ่งกลบค่าคาดเดา และพอครบ 28 วันก็เลิกใช้
    let prior = prior_per_day(w.about, w.recs).filter(|_| learned.mape.is_none());
    if let Some(p) = prior {
        let n = s.days.len() as f64;
        learned.fit.level = (learned.fit.level * n + p * 7.0) / (n + 7.0);
    }
    let f = learned.fit;
    let next7: Vec<(NaiveDate, f64)> = (1..=7).map(|i| today + Duration::days(i)).map(|d| (d, f.predict(d))).collect();
    let per_day = next7.iter().map(|x| x.1).sum::<f64>() / 7.0;
    let insights = insights(txs, &s, w.recs, w.clock.tz_offset_min);
    // วันนี้ยังเหลือเวลา → น่าจะใช้เพิ่มอีกส่วนหนึ่ง (เช้า = เกือบทั้งวัน, ดึก = แทบไม่เหลือ)
    let today_more = (f.predict(today) * (1.0 - day_share(txs, &s, w.clock))).max(0.0);

    let horizon_days = w.horizon_days.clamp(1, 3650);
    let horizon = today + Duration::days(horizon_days);
    let schedule = crate::cash::Schedule::new(balance, today, horizon, txs, w.recs, w.loans, w.planned);
    let recorded_days = s.days.iter().filter(|a| **a > 0.0).count();
    let (projection, range, lasted) = if balance + crate::cash::baht(schedule.event(today)) <= 0.0 {
        (Projection::Broke, None, vec![])
    } else if f.level <= 0.0 {
        (schedule.project(None, 0.0), None, vec![])
    } else {
        let h = horizon_days as usize;
        // เตรียมล่วงหน้า: เงินก้อนเข้า/ออก และยอดคาดการณ์ของแต่ละวัน (index 0 = พรุ่งนี้)
        let cash: Vec<i64> = (1..=h).map(|i| schedule.event(today + Duration::days(i as i64))).collect();
        let pred: Vec<f64> = (1..=h).map(|i| f.predict(today + Duration::days(i as i64))).collect();
        // เดินไปทีละวันจนเงินติดลบ → คืนจำนวนวันที่ยังพอ (h+1 = ไม่หมดในระยะที่จำลอง)
        // เริ่มจากหักส่วนที่น่าจะใช้อีกในวันนี้ก่อน (ถ้าแค่นั้นก็ไม่พอ = พอแค่วันนี้)
        let walk = |today_factor: f64, spend: &mut dyn FnMut(usize) -> f64| -> i32 {
            let mut money = schedule.balance() + schedule.event(today) - crate::cash::satang(today_more * today_factor);
            if money < 0 { return -1; } // Tomorrow's salary cannot repair today's insolvency.
            for i in 0..h {
                let day = today + Duration::days(i as i64 + 1);
                let extra = (spend(i) - schedule.known_spending(day)).max(0.0);
                money += cash[i] - crate::cash::satang(extra);
                if money < 0 { return i as i32; }
            }
            (h + 1) as i32
        };
        let center = walk(1.0, &mut |i| pred[i]);
        let pool = residual_pool(&s, &f);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (today.num_days_from_ce() as u64) << 20 ^ s.days.len() as u64);
        let mut lasted: Vec<i32> = (0..SIMS)
            .map(|_| {
                let first = pool[rng.pick(pool.len())];
                walk(first, &mut |i| pred[i] * pool[rng.pick(pool.len())])
            })
            .collect();
        lasted.sort_unstable();
        let date = |d: i32| today + Duration::days(d.max(0) as i64);
        let projection = if center > h as i32 {
            Projection::Beyond { horizon }
        } else {
            Projection::Until { until: date(center), days: center.max(0) as i64 }
        };
        // ช่วง 80%: ตัดกรณีสุดโต่ง 10% หัวท้ายทิ้ง
        let (lo, hi) = (lasted[SIMS / 10].min(center), lasted[SIMS * 9 / 10].max(center));
        let range = (center <= h as i32 && hi <= h as i32 && hi > lo).then(|| (date(lo), date(hi)));
        (projection, range, lasted)
    };
    Some(Mind { learned, per_day, next7, today_more, used_prior: prior.is_some(), projection, range, lasted, horizon, as_of: today, recorded_days, insights })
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
    let avg = mean(&s.days);

    // วันที่ใช้เยอะสุดในสัปดาห์ (ต้องเห็นอย่างน้อย 3 สัปดาห์)
    if n >= 21 {
        let wf = weekday_factors(&s.days, s.start);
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
        for (i, v) in s.days.iter().enumerate() {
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
    let mut monthly: HashMap<(String, String), (String, BTreeMap<(i32, u32), Vec<(u32, f64)>>)> = HashMap::new();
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
    out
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
pub fn week_report(txs: &[Tx], week_start: NaiveDate, through: NaiveDate, daily_budget: Option<f64>, recs: &[Recurring], tz_offset_min: i32) -> Option<WeekReport> {
    let s = series(txs, through)?;
    let days = ((through - week_start).num_days() + 1).max(1) as usize;
    let in_week = |t: &&Tx| t.date >= week_start && t.date <= through;
    let day_spend = |d: NaiveDate| -> f64 { if d < s.start { 0.0 } else { s.days[(d - s.start).num_days() as usize] } };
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
    let before = series(txs, week_start - Duration::days(1)).filter(|b| b.days.len() >= 7);
    let predicted = before.map(|b| {
        let f = learn(&b).fit;
        (0..days).map(|i| f.predict(week_start + Duration::days(i as i64))).sum()
    });
    let learned = learn(&s);
    let next_week = (s.days.len() >= MIN_DAYS).then(|| (1..=7).map(|i| learned.fit.predict(through + Duration::days(i))).sum());

    Some(WeekReport {
        week_start,
        through,
        days: days as u32,
        spent,
        per_day: spent / days as f64,
        fixed: txs.iter().filter(|t| t.kind == Kind::Expense && t.is_auto()).filter(in_week).map(|t| t.amount).sum(),
        income: txs.iter().filter(|t| t.kind == Kind::Income).filter(in_week).map(|t| t.amount).sum(),
        no_spend_days: daily.iter().filter(|v| **v <= 0.0).count() as u32,
        in_budget_days: daily_budget.map(|b| daily.iter().filter(|v| **v <= b + 0.005).count() as u32),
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
        think(World { txs, clock: Clock::end_of(today), balance, recs, loans: &[], planned: &[], about: &About::default(), horizon_days: 365 })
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
        assert!(matches!(m.learned.kind, ModelKind::Weekly | ModelKind::WeeklyCalm), "{:?}", m.learned.kind);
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

        let r = week_report(&txs, d("2026-11-09"), d("2026-11-15"), Some(150.0), &[], 420).unwrap();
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
    }

    #[test]
    fn known_future_expense_and_time_of_day_shift_the_forecast() {
        let today = d("2026-11-16");
        let txs = weekend_spender(70, today - Duration::days(1));
        let base = think_at(&txs, today, 3000.0, &[]).unwrap();
        let Projection::Until { days: base_days, .. } = base.projection else { panic!() };
        // มีทริป 1,000 อีก 3 วัน → เงินหมดเร็วขึ้นหลายวัน
        let trip = [Planned { id: "p".into(), name: "ทริป".into(), amount: 1000.0, date: today + Duration::days(3), category: "fun".into() }];
        let w = World { txs: &txs, clock: Clock::end_of(today), balance: 3000.0, recs: &[], loans: &[], planned: &trip, about: &About::default(), horizon_days: 365 };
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
        let at = |minute| think(World { txs: &txs, clock: Clock { today, minute, tz_offset_min: 420 }, balance: 5000.0, recs: &[], loans: &[], planned: &[], about: &About::default(), horizon_days: 365 }).unwrap();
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
            think(World { txs: &txs, clock: Clock::end_of(today), balance: 9e6, recs: &[], loans: &[], planned: &[], about: &about, horizon_days: 365 }).unwrap()
        };
        // 7 วัน: ครึ่งทางระหว่าง 100 กับ 180 | 21 วัน: เข้าใกล้ 100 | 40 วัน: ใช้ข้อมูลจริงล้วน
        assert!((run(7).per_day - 140.0).abs() < 1e-6 && run(7).used_prior);
        assert!((run(21).per_day - 120.0).abs() < 1e-6);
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
        assert_eq!(m.learned.kind, ModelKind::Monthly);
        let f = m.learned.fit;
        assert!(f.predict(d("2026-12-03")) > f.predict(d("2026-11-25")) * 2.0);
        assert!(m.learned.mape.unwrap() < m.learned.baseline_mape.unwrap());
    }
}
