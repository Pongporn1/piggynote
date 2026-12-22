//! ระบบช่วยสร้างวินัยการใช้เงิน
//!
//! - สตรีค: นับวันที่ใช้ไม่เกินงบติดกัน + หมูมีอารมณ์ตามพฤติกรรม + เหรียญรางวัล
//! - งบรายหมวด: จำกัดงบต่อเดือนแยกหมวด เตือนเมื่อใกล้เต็ม
//! - ชาเลนจ์ประจำสัปดาห์
//! - เป้าออมเงิน: แบ่งเงินไปใส่กระปุกออม (เงินในมือลดลง)
//! - พักก่อนซื้อ: ของที่อยากได้ต้องรอ 24 ชั่วโมงก่อนกดซื้อ
//!
//! ข้อมูลทั้งหมดเก็บเป็น JSON ก้อนเดียวในโปรไฟล์ (คอลัมน์ discipline)

use crate::model::{Kind, Tx};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// รอกี่มิลลิวินาทีก่อนซื้อของในรายการอยากได้
pub const WISH_WAIT_MS: f64 = 24.0 * 3600.0 * 1000.0;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Discipline {
    /// งบต่อเดือนแยกหมวด เช่น {"drink": 600}
    #[serde(default)]
    pub category_limits: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub monthly_budgets: BTreeMap<NaiveDate, f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub buddy_names: BTreeMap<String, String>,
    #[serde(default)]
    pub goals: Vec<SavingsGoal>,
    #[serde(default)]
    pub challenge: Option<Challenge>,
    /// ประวัติชาเลนจ์ที่จบแล้ว
    #[serde(default)]
    pub history: Vec<ChallengeResult>,
    #[serde(default)]
    pub wishlist: Vec<Wish>,
    /// รายจ่ายก้อนที่รู้ล่วงหน้า (ทริป ของขวัญ ค่าเทอม) — สมองหักไว้ในคำทำนายตามวันที่
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<Planned>,
    /// ข้อมูลเกี่ยวกับตัวผู้ใช้ (กรอกหรือไม่ก็ได้) — ช่วยทำนายช่วงแรกที่ข้อมูลยังน้อย
    #[serde(default, skip_serializing_if = "About::is_empty")]
    pub about: About,
    /// วันที่ผู้ใช้กดยืนยันว่า "ไม่ได้ใช้เงินเลย" (เก็บล่าสุด 120 วัน) — สมองจะได้ไม่เข้าใจผิดว่าลืมจด
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_spend: Vec<NaiveDate>,
    /// ของประจำที่ผู้ใช้อนุญาตให้ "จดให้เอง" (ดู routine.rs)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auto_log: Vec<crate::routine::AutoLog>,
    /// กิจวัตรที่ผู้ใช้ตอบว่า "ไม่ต้องจดให้" (ไม่เสนอซ้ำ)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auto_no: Vec<String>,
    /// ชั่วโมงที่อยากให้แจ้งเตือนให้จด (เวลาไทย, REMIND_HOURS) — ไม่ตั้ง = ให้แอปเรียนรู้จากเวลาที่มักจดเอง
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind_hour: Option<u8>,
    /// ผู้รับเงินบนสลิป ↔ รายการที่จดจากสลิปนั้น — ใช้เติมชื่อที่ผู้ใช้ชอบตั้งให้ผู้รับเดิม (ดู payee.rs)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payees: Vec<crate::payee::PayeeLink>,
    /// นิสัยแม่หมอเหมียวในแชต (None = "auto" แม่หมอดั้งเดิม)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cat_persona: Option<String>,
    /// ความจำกฎ/เป้าหมายการเงินระยะยาวของผู้ใช้ (สูงสุด 20 ข้อ — AI ใช้อ้างอิงทุกครั้งที่คุย)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memories: Vec<MemoryRule>,
    /// การตั้งค่าผู้ช่วย AI Agent (ระดับความอัตโนมัติแบบ opt-in + การ์ดเตือนเชิงรุก)
    #[serde(default, skip_serializing_if = "AgentPrefs::is_default")]
    pub agent: AgentPrefs,
    /// ขอบเขตหมวดของงบรายวัน (ค่าเริ่มต้น = ค่าอาหาร + เครื่องดื่ม + ขนม)
    #[serde(default, skip_serializing_if = "DailyBudgetScope::is_default")]
    pub daily_budget_scope: DailyBudgetScope,
    /// การตั้งค่าบิลค่าน้ำ-ค่าไฟ (กันเงินสำรองในคำทำนายล่วงหน้าจากเดือนก่อน + วันที่จ่ายปกติ)
    #[serde(default, skip_serializing_if = "UtilityPrefs::is_default")]
    pub utilities: UtilityPrefs,
    /// ธีม UI/UX ที่กำลังใช้อยู่ (None = "classic" ค่าเริ่มต้น, Some("pokemon") = ธีม Pokémon)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_theme: Option<String>,
    /// รายการธีมที่ปลดล็อกแล้ว (ซิงค์จากเซิร์ฟเวอร์ — "classic" มีให้เสมอในคลัง)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlocked_themes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DailyBudgetScope {
    #[default]
    FoodDrinkSnack,
    FoodOnly,
    All,
    Custom {
        categories: Vec<String>,
    },
}

impl DailyBudgetScope {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::FoodDrinkSnack)
    }

    pub fn is_all(&self) -> bool {
        matches!(self, Self::All)
    }

    pub fn includes(&self, category: &str) -> bool {
        match self {
            Self::FoodDrinkSnack => matches!(category, "food" | "drink" | "snack"),
            Self::FoodOnly => category == "food",
            Self::All => true,
            Self::Custom { categories } => categories.iter().any(|c| c == category),
        }
    }

    pub fn selected_categories(&self) -> Vec<&'static str> {
        crate::category::EXPENSE
            .iter()
            .map(|c| c.id)
            .filter(|id| self.includes(id))
            .collect()
    }

    pub fn from_categories(cats: Vec<String>) -> Self {
        let mut clean: Vec<String> = cats
            .into_iter()
            .filter(|c| crate::category::find(Kind::Expense, c).is_some())
            .collect();
        clean.sort();
        clean.dedup();
        if clean.is_empty() || (clean.len() == 1 && clean[0] == "food") {
            Self::FoodOnly
        } else if clean.len() == 3
            && clean[0] == "drink"
            && clean[1] == "food"
            && clean[2] == "snack"
        {
            Self::FoodDrinkSnack
        } else if clean.len() == crate::category::EXPENSE.len() {
            Self::All
        } else {
            Self::Custom { categories: clean }
        }
    }

    pub fn summary_key(&self) -> String {
        match self {
            Self::FoodDrinkSnack => "food+drink+snack".into(),
            Self::FoodOnly => "food".into(),
            Self::All => "all".into(),
            Self::Custom { categories } => categories.join(","),
        }
    }
}

pub fn effective_daily_scope(profile: &crate::Profile) -> DailyBudgetScope {
    if profile.daily_budget.is_some() {
        profile.discipline.daily_budget_scope.clone()
    } else {
        DailyBudgetScope::All
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UtilityPrefs {
    #[serde(default = "default_true")]
    pub reserve_in_forecast: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub electricity_day: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water_day: Option<u32>,
}

impl Default for UtilityPrefs {
    fn default() -> Self {
        Self { reserve_in_forecast: true, electricity_day: None, water_day: None }
    }
}

impl UtilityPrefs {
    pub fn is_default(&self) -> bool {
        self.reserve_in_forecast && self.electricity_day.is_none() && self.water_day.is_none()
    }
}

/// ชั่วโมงที่เลือกให้แจ้งเตือนได้ (6 โมงเช้า – 5 ทุ่ม) — Worker ส่งทุกต้นชั่วโมงตามนี้
pub const REMIND_HOURS: std::ops::RangeInclusive<u8> = 6..=23;
pub const MAX_MONTHLY_BUDGET: f64 = 10_000_000.0;
pub const MAX_BUDDY_NAME: usize = 24;
const BUDDIES: [&str; 10] = ["pig", "cat", "owl", "shiba", "rabbit", "squirrel", "sloth", "fox", "turtle", "raccoon"];
pub const CAT_PERSONAS: [&str; 6] = ["auto", "genz", "sweet", "savage", "pro", "cute"];
pub const THEME_CLASSIC: &str = "classic";
pub const THEME_POKEMON: &str = "pokemon";
pub const KNOWN_THEMES: [&str; 2] = [THEME_CLASSIC, THEME_POKEMON];
/// เปิดให้ทุกคนใช้ธีม Pokémon ได้ฟรีชั่วคราวโดยไม่ต้องกรอกโค้ด (เปลี่ยนเป็น false เพื่อกลับมาล็อกด้วยโค้ด)
pub const POKEMON_FREE_ACCESS: bool = true;

pub fn valid_cat_persona(p: &str) -> bool {
    CAT_PERSONAS.contains(&p)
}

pub fn valid_theme_pack(id: &str) -> bool {
    KNOWN_THEMES.contains(&id)
}

/// ธีมนี้เปิดให้ทุกคนใช้ได้ฟรีโดยไม่ต้องกรอกโค้ดไหม
pub fn is_free_theme(id: &str) -> bool {
    id == THEME_CLASSIC || (POKEMON_FREE_ACCESS && id == THEME_POKEMON)
}

pub fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).expect("day 1 exists in every month")
}

pub fn valid_monthly_budget(amount: f64) -> bool {
    (0.01..=MAX_MONTHLY_BUDGET).contains(&amount)
}

pub fn valid_buddy_name(name: &str) -> bool {
    name == name.trim() && (1..=MAX_BUDDY_NAME).contains(&name.chars().count())
        && !name.contains(|c: char| c.is_control() || c == '@')
}

impl Discipline {
    /// กด/ยกเลิก "วันนี้ไม่ได้ใช้เงิน" แล้วตัดของเก่าเกิน 120 รายการทิ้ง
    pub fn toggle_no_spend(&mut self, day: NaiveDate, on: bool) {
        self.no_spend.retain(|d| *d != day);
        if on {
            self.no_spend.push(day);
        }
        self.no_spend.sort_unstable();
        let extra = self.no_spend.len().saturating_sub(120);
        self.no_spend.drain(..extra);
    }

    /// ธีม UI/UX ที่กำลังใช้อยู่ (fallback เป็น classic เสมอ)
    pub fn active_theme_id(&self) -> &str {
        self.active_theme
            .as_deref()
            .filter(|t| valid_theme_pack(t) && self.owns_theme(t))
            .unwrap_or(THEME_CLASSIC)
    }

    /// ผู้ใช้มีธีมนี้ในคลังไหม ("classic" เป็นค่าเริ่มต้น และธีมที่เปิดฟรีใช้ได้ทุกคน)
    pub fn owns_theme(&self, id: &str) -> bool {
        is_free_theme(id) || self.unlocked_themes.iter().any(|t| t == id)
    }
}

/// รายจ่ายครั้งเดียวที่รู้ล่วงหน้าว่าจะเกิดวันไหน
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Planned {
    pub id: String,
    pub name: String,
    pub amount: f64,
    pub date: NaiveDate,
    pub category: String,
}

/// ข้อมูลเกี่ยวกับตัวผู้ใช้ — ทุกช่องไม่บังคับ
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct About {
    /// "student" | "employee" | "freelance" | "other"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupation: Option<String>,
    /// "dorm" (หอ/เช่า) | "family" (อยู่กับครอบครัว) | "own" (บ้านตัวเอง)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub living: Option<String>,
    /// รายได้/เงินที่ได้ใช้ต่อเดือนโดยประมาณ
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_income: Option<f64>,
}

pub const OCCUPATIONS: [&str; 4] = ["student", "employee", "freelance", "other"];
pub const LIVINGS: [&str; 3] = ["dorm", "family", "own"];

impl About {
    pub fn is_empty(&self) -> bool {
        self.occupation.is_none() && self.living.is_none() && self.monthly_income.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavingsGoal {
    pub id: String,
    pub name: String,
    pub target: f64,
    /// ออมไปแล้วเท่าไหร่
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub deadline: Option<NaiveDate>,
    /// ชื่อไอคอน (ใช้ไอคอนหมวดได้)
    #[serde(default = "default_goal_icon")]
    pub icon: String,
}

fn default_goal_icon() -> String {
    "star".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeKind {
    /// มีวันที่ไม่ใช้เงินเลยอย่างน้อย N วันในสัปดาห์
    NoSpendDays,
    /// หมวดหนึ่งใช้ไม่เกิน X บาททั้งสัปดาห์
    CategoryCap,
    /// ไม่ช้อปปิ้งเลยทั้งสัปดาห์
    NoShopping,
    /// ใช้ไม่เกินงบทุกวันทั้งสัปดาห์
    StayInBudget,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Challenge {
    pub kind: ChallengeKind,
    /// วันจันทร์ของสัปดาห์ที่เริ่ม
    pub week: NaiveDate,
    /// จำนวนวัน (NoSpendDays) หรือจำนวนเงิน (CategoryCap)
    #[serde(default)]
    pub target: f64,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeResult {
    pub kind: ChallengeKind,
    pub week: NaiveDate,
    pub won: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WishStatus {
    Waiting,
    Bought,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wish {
    pub id: String,
    pub name: String,
    pub price: f64,
    #[serde(default = "default_wish_cat")]
    pub category: String,
    /// เวลาที่เพิ่ม (มิลลิวินาที แบบ Date.now())
    pub added_ms: f64,
    pub status: WishStatus,
}

fn default_wish_cat() -> String {
    "shopping".into()
}

/// ชนิดของความจำการเงินที่ผู้ใช้ให้ AI จำระยะยาว
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// ข้อห้าม/ขอบเขต เช่น "ห้ามแตะเงินฉุกเฉิน 5,000"
    Constraint,
    /// เป้าหมายระยะกลาง/ยาว เช่น "กำลังเก็บเงินซื้อ MacBook ปลายปี"
    Goal,
    /// นิสัย/ความชอบ เช่น "ชอบกินกาแฟทุกเช้า อย่าบอกให้เลิก"
    #[default]
    Preference,
}

/// กฎหรือข้อเท็จจริงการเงิน 1 ข้อที่ AI จะจำข้ามแชต
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryRule {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub kind: MemoryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<NaiveDate>,
}

pub const MAX_MEMORIES: usize = 20;
pub const MAX_MEMORY_LEN: usize = 120;
pub const MIN_AUTO_MAX_BAHT: f64 = 10.0;
pub const MAX_AUTO_MAX_BAHT: f64 = 5_000.0;
pub const DEFAULT_AUTO_MAX_BAHT: f64 = 100.0;

/// ระดับความอัตโนมัติของ AI Agent (ค่าเริ่มต้นปลอดภัยสุดคือ ConfirmAll เสมอ)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyTier {
    /// ยืนยันทุกครั้งก่อนแก้ข้อมูล (ค่าเริ่มต้น)
    #[default]
    ConfirmAll,
    /// อนุญาตให้จดรายจ่ายที่มั่นใจสูง (สลิปผู้รับเดิม/กิจวัตรประจำ) ไม่เกินเพดานอัตโนมัติ พร้อมปุ่มย้อนกลับได้ทุกเมื่อ
    AutoSafe,
}

/// ระดับความมีชีวิตชีวาของทีม AI เบื้องหลัง (Living AI)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivingLevel {
    /// เงียบ — แสดงเฉพาะเรื่องสำคัญ (บิล/นัดคืน/เงินขาดมือ) ไม่ทักอัตโนมัติ
    Quiet,
    /// พอดี (ค่าเริ่มต้น) — ทักเช้า/ค่ำ + ทักทันทีหลังจดเมื่อมีจังหวะสำคัญ + เรียนรู้ความจำอัตโนมัติ
    #[default]
    Balanced,
    /// เพื่อนซี้ — ทักเช้า/บ่าย/ค่ำ + ขัดเกลาคำพูดด้วย AI ให้มีชีวิตชีวา + แจ้งเตือนทันทีหลังจดรายการสำคัญ
    Bestie,
}

fn default_auto_max_baht() -> f64 {
    DEFAULT_AUTO_MAX_BAHT
}
fn default_true() -> bool {
    true
}

/// การตั้งค่าผู้ช่วย AI Agent แบบ opt-in
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentPrefs {
    #[serde(default)]
    pub tier: AutonomyTier,
    #[serde(default = "default_auto_max_baht")]
    pub auto_max_baht: f64,
    /// แสดงการ์ดเตือนเชิงรุก (Cash-Cliff / Payday Autopilot / Watchdog) บนหน้าแรก
    #[serde(default = "default_true")]
    pub proactive: bool,
    /// ความมีชีวิตชีวาของทีม AI เบื้องหลัง (Quiet / Balanced / Bestie)
    #[serde(default)]
    pub living: LivingLevel,
}

impl Default for AgentPrefs {
    fn default() -> Self {
        Self {
            tier: AutonomyTier::ConfirmAll,
            auto_max_baht: DEFAULT_AUTO_MAX_BAHT,
            proactive: true,
            living: LivingLevel::Balanced,
        }
    }
}

impl AgentPrefs {
    pub fn is_default(&self) -> bool {
        self.tier == AutonomyTier::ConfirmAll
            && (self.auto_max_baht - DEFAULT_AUTO_MAX_BAHT).abs() < 1e-9
            && self.proactive
            && self.living == LivingLevel::Balanced
    }
}

/// ตรวจข้อมูลก่อนบันทึก (Worker เรียก) — กันข้อมูลเพี้ยน/ใหญ่เกิน
pub fn validate(d: &Discipline) -> Result<(), &'static str> {
    let ok_money = |v: f64| v.is_finite() && (0.0..=100_000_000.0).contains(&v);
    let ok_name = |s: &str| (1..=40).contains(&s.trim().chars().count());
    let ok_date = crate::model::valid_date;
    if d.category_limits.len() > 20 || d.goals.len() > 20 || d.wishlist.len() > 100 || d.history.len() > 200 {
        return Err("too many items");
    }
    if d.no_spend.len() > 150 || d.auto_log.len() > 30 || d.auto_no.len() > 100 {
        return Err("too many items");
    }
    if d.memories.len() > MAX_MEMORIES {
        return Err("too many items");
    }
    if d.memories.iter().any(|m| {
        let t = m.text.trim();
        m.id.is_empty()
            || m.id.len() > 40
            || m.id.chars().any(char::is_control)
            || !(1..=MAX_MEMORY_LEN).contains(&t.chars().count())
            || m.text.chars().any(char::is_control)
            || m.created.is_some_and(|day| !ok_date(day))
    }) {
        return Err("invalid memory");
    }
    if !d.agent.auto_max_baht.is_finite() || !(MIN_AUTO_MAX_BAHT..=MAX_AUTO_MAX_BAHT).contains(&d.agent.auto_max_baht) {
        return Err("invalid agent preferences");
    }
    crate::payee::validate(&d.payees)?;
    if d.no_spend.iter().any(|day| !ok_date(*day)) {
        return Err("invalid date");
    }
    if d.auto_no.iter().any(|k| k.is_empty() || k.chars().count() > 120) {
        return Err("invalid auto_no");
    }
    if d.auto_log.iter().any(|a| {
        a.key.is_empty()
            || a.key.chars().count() > 120
            || a.note.trim().is_empty()
            || a.note.chars().count() > 80
            || !ok_money(a.amount)
            || a.amount < 0.01
            || a.after >= 1440
            || crate::category::find(a.kind, &a.category).is_none()
    }) {
        return Err("invalid auto_log");
    }
    if d.category_limits.iter().any(|(c, v)| crate::category::find(Kind::Expense, c).is_none() || !ok_money(*v) || *v == 0.0) {
        return Err("invalid category limit");
    }
    if d.monthly_budgets.len() > 120
        || d.monthly_budgets.iter().any(|(m, v)| m.day() != 1 || !ok_date(*m) || !valid_monthly_budget(*v))
    {
        return Err("invalid monthly budget");
    }
    let mut names = std::collections::HashSet::new();
    if d.buddy_names.iter().any(|(id, name)| {
        !BUDDIES.contains(&id.as_str()) || !valid_buddy_name(name) || !names.insert(name.to_lowercase())
    }) {
        return Err("invalid or duplicate friend name");
    }
    if d.goals.iter().any(|g| {
        !ok_name(&g.name)
            || !ok_money(g.target)
            || g.target == 0.0
            || !ok_money(g.saved)
            || g.id.len() > 40
            || g.icon.is_empty()
            || g.icon.len() > 32
            || !g.icon.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || g.deadline.is_some_and(|day| !ok_date(day))
    }) {
        return Err("invalid savings goal");
    }
    if d.wishlist.iter().any(|w| {
        !ok_name(&w.name)
            || !ok_money(w.price)
            || w.id.len() > 40
            || !w.added_ms.is_finite()
            || w.added_ms < 0.0
            || crate::category::find(Kind::Expense, &w.category).is_none()
    }) {
        return Err("invalid wish");
    }
    if d.planned.len() > 40
        || d.planned.iter().any(|p| {
            !ok_name(&p.name)
                || !ok_money(p.amount)
                || p.amount == 0.0
                || p.id.len() > 40
                || !ok_date(p.date)
                || crate::category::find(Kind::Expense, &p.category).is_none()
        })
    {
        return Err("invalid planned expense");
    }
    let a = &d.about;
    if a.occupation.as_deref().is_some_and(|o| !OCCUPATIONS.contains(&o))
        || a.living.as_deref().is_some_and(|o| !LIVINGS.contains(&o))
        || a.monthly_income.is_some_and(|m| !ok_money(m))
    {
        return Err("invalid about info");
    }
    if let Some(c) = &d.challenge {
        if !ok_date(c.week)
            || !ok_money(c.target)
            || (c.kind == ChallengeKind::NoSpendDays && !(1.0..=7.0).contains(&c.target))
            || c.category.as_deref().is_some_and(|x| crate::category::find(Kind::Expense, x).is_none())
        {
            return Err("invalid challenge");
        }
    }
    if d.remind_hour.is_some_and(|h| !REMIND_HOURS.contains(&h)) {
        return Err("reminder hour must be 6-23");
    }
    if d.cat_persona.as_deref().is_some_and(|p| !valid_cat_persona(p)) {
        return Err("invalid cat persona");
    }
    if let DailyBudgetScope::Custom { categories } = &d.daily_budget_scope {
        let mut seen = std::collections::HashSet::new();
        if categories.is_empty()
            || categories.len() > 20
            || categories
                .iter()
                .any(|c| crate::category::find(Kind::Expense, c).is_none() || !seen.insert(c.as_str()))
        {
            return Err("invalid daily budget scope");
        }
    }
    if d.utilities.electricity_day.is_some_and(|day| !(1..=31).contains(&day))
        || d.utilities.water_day.is_some_and(|day| !(1..=31).contains(&day))
    {
        return Err("invalid utility bill day");
    }
    if d.active_theme.as_deref().is_some_and(|t| !valid_theme_pack(t)) {
        return Err("invalid theme pack");
    }
    if d.unlocked_themes.len() > 32 {
        return Err("too many items");
    }
    let mut seen_themes = std::collections::HashSet::new();
    if d.unlocked_themes
        .iter()
        .any(|t| !valid_theme_pack(t) || !seen_themes.insert(t.as_str()))
    {
        return Err("invalid theme pack");
    }
    Ok(())
}

// ───────────────────────── สตรีค & อารมณ์หมู ─────────────────────────

/// รายจ่ายรายวัน (ไม่นับรายจ่ายประจำที่ลงอัตโนมัติ — จ่ายค่าหอไม่ควรทำให้สตรีคขาด)
fn spent_by_day(txs: &[Tx]) -> HashMap<NaiveDate, f64> {
    let mut m: HashMap<NaiveDate, i64> = HashMap::new();
    for t in txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto()) {
        *m.entry(t.date).or_default() += crate::cash::satang(t.amount);
    }
    m.into_iter().map(|(d, c)| (d, crate::cash::baht(c))).collect()
}

fn spent_by_day_scope(txs: &[Tx], scope: &DailyBudgetScope) -> HashMap<NaiveDate, f64> {
    let mut m: HashMap<NaiveDate, i64> = HashMap::new();
    for t in txs
        .iter()
        .filter(|t| t.kind == Kind::Expense && !t.is_auto() && scope.includes(&t.category))
    {
        *m.entry(t.date).or_default() += crate::cash::satang(t.amount);
    }
    m.into_iter().map(|(d, c)| (d, crate::cash::baht(c))).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Streak {
    /// อยู่ในงบติดกันกี่วัน (รวมวันนี้ถ้าวันนี้ยังไม่เกิน)
    pub current: u32,
    /// สถิติดีที่สุด
    pub best: u32,
    /// วันที่ไม่ใช้เงินเลยใน 30 วันล่าสุด
    pub no_spend_30: u32,
}

/// นับสตรีคจากวันแรกที่เริ่มจด ถึงวันนี้ — วันที่ใช้ ≤ `limit` ถือว่าผ่าน
pub fn streak(txs: &[Tx], today: NaiveDate, limit: f64) -> Streak {
    streak_in_scope(txs, today, limit, &DailyBudgetScope::All)
}

/// นับสตรีคโดยคิดยอดรายวันเฉพาะหมวดที่อยู่ใน `scope` (แต่วันงดใช้เงิน 30 วันยังนับเมื่อไม่ใช้เลยทุกหมวด)
pub fn streak_in_scope(txs: &[Tx], today: NaiveDate, limit: f64, scope: &DailyBudgetScope) -> Streak {
    let all_by_day = spent_by_day(txs);
    let Some(first) = all_by_day.keys().min().copied().filter(|f| *f <= today) else {
        return Streak { current: 0, best: 0, no_spend_30: 0 };
    };
    let scoped;
    let budget_by_day = if scope.is_all() {
        &all_by_day
    } else {
        scoped = spent_by_day_scope(txs, scope);
        &scoped
    };
    let (mut run, mut best) = (0u32, 0u32);
    let mut d = first;
    while d <= today {
        if budget_by_day.get(&d).copied().unwrap_or(0.0) <= limit + 0.005 {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
        d += Duration::days(1);
    }
    let from30 = (today - Duration::days(29)).max(first);
    let no_spend_30 = (0..=(today - from30).num_days())
        .filter(|i| all_by_day.get(&(from30 + Duration::days(*i))).copied().unwrap_or(0.0) == 0.0)
        .count() as u32;
    Streak { current: run, best, no_spend_30 }
}

/// เหรียญรางวัลตามสตรีคที่ดีที่สุด
pub const BADGES: [u32; 6] = [3, 7, 14, 30, 60, 100];

pub fn badges_earned(best: u32) -> usize {
    BADGES.iter().filter(|b| best >= **b).count()
}

/// เป้าเหรียญถัดไป
pub fn next_badge(current: u32) -> Option<u32> {
    BADGES.iter().copied().find(|b| *b > current)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// ใช้น้อย อยู่ในงบสบายๆ
    Happy,
    /// ปกติ
    Okay,
    /// ใช้ไปเกิน 80% ของงบวันนี้ หรือแนวโน้มจะไม่พอ
    Worried,
    /// เกินงบวันนี้แล้ว
    Sad,
}

pub fn mood(spent_today: f64, today_budget: Option<f64>, trending_short: bool, streak: u32) -> Mood {
    if let Some(b) = today_budget {
        if spent_today > b + 0.005 {
            return Mood::Sad;
        }
        if spent_today >= b * 0.8 && b > 0.0 {
            return Mood::Worried;
        }
    }
    if trending_short {
        return Mood::Worried;
    }
    if streak >= 3 || today_budget.is_some_and(|b| spent_today <= b * 0.5) {
        Mood::Happy
    } else {
        Mood::Okay
    }
}

// ───────────────────────── งบรายหมวด ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    /// ใช้ไป ≥ 80%
    Near,
    /// เกินงบ
    Over,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CategoryStatus {
    pub category: String,
    pub limit: f64,
    pub spent: f64,
    pub level: Level,
}

/// เดือนนี้ใช้ไปแต่ละหมวดเท่าไหร่ เทียบกับงบ (เรียงจากหมวดที่น่าห่วงก่อน)
pub fn category_status(limits: &BTreeMap<String, f64>, txs: &[Tx], today: NaiveDate) -> Vec<CategoryStatus> {
    let mut spent: HashMap<&str, i64> = HashMap::new();
    for t in month_expenses(txs, month_start(today), today) {
        *spent.entry(t.category.as_str()).or_default() += crate::cash::satang(t.amount);
    }
    let mut v: Vec<CategoryStatus> = limits
        .iter()
        .filter(|(_, lim)| lim.is_finite() && **lim > 0.0)
        .map(|(c, lim)| {
            let s = crate::cash::baht(spent.get(c.as_str()).copied().unwrap_or(0));
            let level = if s > lim + 0.005 { Level::Over } else if s + 0.005 >= lim * 0.8 { Level::Near } else { Level::Ok };
            CategoryStatus { category: c.clone(), limit: *lim, spent: s, level }
        })
        .collect();
    v.sort_by(|a, b| b.level.cmp(&a.level).then((b.spent / b.limit).total_cmp(&(a.spent / a.limit))));
    v
}

fn month_expenses(txs: &[Tx], month: NaiveDate, today: NaiveDate) -> impl Iterator<Item = &Tx> {
    txs.iter().filter(move |t| t.kind == Kind::Expense && t.date <= today && month_start(t.date) == month)
}

pub fn monthly_spent(txs: &[Tx], month: NaiveDate, today: NaiveDate) -> f64 {
    let total: i64 = month_expenses(txs, month_start(month), today).map(|t| crate::cash::satang(t.amount)).sum();
    crate::cash::baht(total)
}

/// หลังจดรายจ่าย: หมวดนี้เพิ่งข้ามเส้น 80% หรือ 100% ไหม (คืนระดับใหม่ถ้าข้าม)
pub fn crossed(limit: f64, before: f64, after: f64) -> Option<Level> {
    if before <= limit + 0.005 && after > limit + 0.005 {
        Some(Level::Over)
    } else if before + 0.005 < limit * 0.8 && after + 0.005 >= limit * 0.8 && after <= limit + 0.005 {
        Some(Level::Near)
    } else {
        None
    }
}

// ───────────────────────── ชาเลนจ์ ─────────────────────────

pub fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// ค่าปัจจุบัน (จำนวนวัน หรือ จำนวนเงิน)
    pub value: f64,
    pub target: f64,
    /// ชนะแน่นอนแล้ว / แพ้แน่นอนแล้ว / ยังไม่รู้
    pub won: Option<bool>,
    /// สัปดาห์จบแล้ว
    pub finished: bool,
    pub days_left: i64,
}

pub fn challenge_progress(c: &Challenge, txs: &[Tx], today: NaiveDate, daily_limit: f64) -> Progress {
    challenge_progress_in_scope(c, txs, today, daily_limit, &DailyBudgetScope::All)
}

pub fn challenge_progress_in_scope(
    c: &Challenge,
    txs: &[Tx],
    today: NaiveDate,
    daily_limit: f64,
    scope: &DailyBudgetScope,
) -> Progress {
    let end = c.week + Duration::days(6);
    let last = today.min(end);
    let finished = today > end;
    let days_left = (end - today).num_days().max(0) + if finished { 0 } else { 1 };
    let all_by_day = spent_by_day(txs);
    let days: Vec<NaiveDate> = (0..7).map(|i| c.week + Duration::days(i)).filter(|d| *d <= last).collect();
    // วันนี้ยังไม่จบ → ยังไม่นับเป็นวันงดใช้เงินจนกว่าจะผ่านไป (แต่ถ้าใช้ไปแล้วก็รู้ผลเลย)
    let complete_days: Vec<&NaiveDate> = days.iter().filter(|d| **d < today || finished).collect();
    match c.kind {
        ChallengeKind::NoSpendDays => {
            let n = complete_days.iter().filter(|d| all_by_day.get(**d).copied().unwrap_or(0.0) == 0.0).count() as f64;
            let today_in_week = today >= c.week && today <= end;
            let today_spent = today_in_week && all_by_day.get(&today).copied().unwrap_or(0.0) > 0.0;
            let remaining_possible = (days_left.min(7) - i64::from(today_spent)).max(0) as f64;
            let won = if n >= c.target { Some(true) } else if n + remaining_possible < c.target { Some(false) } else { None };
            Progress { value: n, target: c.target, won, finished, days_left }
        }
        ChallengeKind::CategoryCap | ChallengeKind::NoShopping => {
            let cat = if c.kind == ChallengeKind::NoShopping { "shopping" } else { c.category.as_deref().unwrap_or("other") };
            let cap = if c.kind == ChallengeKind::NoShopping { 0.0 } else { c.target };
            let spent_c: i64 = txs
                .iter()
                .filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.category == cat && t.date >= c.week && t.date <= last)
                .map(|t| crate::cash::satang(t.amount))
                .sum();
            let spent = crate::cash::baht(spent_c);
            let won = if spent > cap + 0.005 { Some(false) } else if finished { Some(true) } else { None };
            Progress { value: spent, target: cap, won, finished, days_left }
        }
        ChallengeKind::StayInBudget => {
            let scoped;
            let by_day = if scope.is_all() {
                &all_by_day
            } else {
                scoped = spent_by_day_scope(txs, scope);
                &scoped
            };
            let bad = days.iter().any(|d| by_day.get(d).copied().unwrap_or(0.0) > daily_limit + 0.005);
            let good = days.iter().filter(|d| by_day.get(*d).copied().unwrap_or(0.0) <= daily_limit + 0.005).count() as f64;
            let won = if bad { Some(false) } else if finished { Some(true) } else { None };
            Progress { value: good, target: 7.0, won, finished, days_left }
        }
    }
}

// ───────────────────────── เป้าออม & อยากได้ ─────────────────────────

/// เงินที่แบ่งไปไว้ในกระปุกออมทั้งหมด (หักออกจากเงินในมือ)
pub fn savings_total(d: &Discipline) -> f64 {
    crate::cash::baht(d.goals.iter().map(|g| crate::cash::satang(g.saved)).sum())
}

/// ต้องออมวันละเท่าไหร่ถึงจะทันวันที่ตั้งไว้ (None ถ้าไม่มีกำหนด/ครบแล้ว)
pub fn goal_per_day(g: &SavingsGoal, today: NaiveDate) -> Option<f64> {
    let left = g.target - g.saved;
    if left <= 0.0 {
        return None;
    }
    let deadline = g.deadline?;
    let days = (deadline - today).num_days() + 1;
    Some(if days <= 0 { left } else { left / days as f64 })
}

/// ซื้อได้หรือยัง (ผ่าน 24 ชม.)
pub fn wish_ready(w: &Wish, now_ms: f64) -> bool {
    now_ms - w.added_ms >= WISH_WAIT_MS
}

/// เงินที่ประหยัดได้จากการตัดสินใจไม่ซื้อ
pub fn wish_saved(d: &Discipline) -> f64 {
    crate::cash::baht(d.wishlist.iter().filter(|w| w.status == WishStatus::Skipped).map(|w| crate::cash::satang(w.price)).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn exp(date: &str, amount: f64, cat: &str) -> Tx {
        Tx { id: format!("{date}{cat}{amount}"), kind: Kind::Expense, amount, category: cat.into(), note: None, date: d(date), created_at: None, source_key: None }
    }

    #[test]
    fn streak_counts_and_resets() {
        let t = d("2026-11-13");
        let txs = vec![
            exp("2026-11-06", 100.0, "food"),
            exp("2026-11-07", 300.0, "food"), // เกิน
            exp("2026-11-08", 100.0, "food"),
            exp("2026-11-09", 150.0, "food"),
            // 10-12 ไม่ได้ใช้เงิน
            exp("2026-11-13", 90.0, "food"),
        ];
        let s = streak(&txs, t, 150.0);
        assert_eq!(s.current, 6); // 8..13
        assert_eq!(s.best, 6);
        assert_eq!(s.no_spend_30, 3);
        let s = streak(&[exp("2026-11-13", 999.0, "fun")], t, 150.0);
        assert_eq!((s.current, s.best), (0, 0));
        assert_eq!(badges_earned(7), 2);
        assert_eq!(next_badge(7), Some(14));
    }

    #[test]
    fn piggy_moods() {
        assert_eq!(mood(200.0, Some(150.0), false, 10), Mood::Sad);
        assert_eq!(mood(130.0, Some(150.0), false, 10), Mood::Worried);
        assert_eq!(mood(10.0, Some(150.0), true, 10), Mood::Worried);
        assert_eq!(mood(10.0, Some(150.0), false, 0), Mood::Happy);
        assert_eq!(mood(100.0, Some(150.0), false, 0), Mood::Okay);
        assert_eq!(mood(0.0, None, false, 0), Mood::Okay);
    }

    #[test]
    fn calendar_budgets_and_friend_names_roundtrip_with_existing_profiles() {
        let mut discipline: Discipline = serde_json::from_str(r#"{"category_limits":{"food":800}}"#).unwrap();
        assert!(discipline.monthly_budgets.is_empty());
        assert!(discipline.buddy_names.is_empty());
        let today = d("2026-11-20");
        discipline.monthly_budgets.insert(month_start(today), 2500.0);
        discipline.monthly_budgets.insert(d("2026-12-01"), 3000.0);
        discipline.buddy_names.insert("cat".into(), "ปลาเส้น".into());
        let loaded: Discipline = serde_json::from_str(&serde_json::to_string(&discipline).unwrap()).unwrap();
        assert_eq!(loaded, discipline);
        assert!(validate(&loaded).is_ok());
        let txs = [exp("2026-10-31", 900.0, "food"), exp("2026-11-01", 500.0, "food"), exp("2026-11-20", 600.0, "travel"), exp("2026-11-21", 100.0, "food")];
        assert_eq!(monthly_spent(&txs, today, today), 1100.0);
        assert_eq!(monthly_spent(&txs, d("2026-10-01"), today), 900.0);
        assert_eq!(monthly_spent(&txs, d("2026-12-01"), today), 0.0);
        discipline.buddy_names.insert("owl".into(), "ปลาเส้น".into());
        assert!(validate(&discipline).is_err());
    }

    #[test]
    fn category_limits() {
        let mut lim = BTreeMap::new();
        lim.insert("drink".to_string(), 600.0);
        lim.insert("shopping".to_string(), 1000.0);
        let txs = vec![exp("2026-11-02", 500.0, "drink"), exp("2026-10-30", 999.0, "drink"), exp("2026-11-10", 1200.0, "shopping")];
        let s = category_status(&lim, &txs, d("2026-11-13"));
        assert_eq!(s[0].category, "shopping");
        assert_eq!(s[0].level, Level::Over);
        assert_eq!(s[1].spent, 500.0); // ไม่นับเดือนที่แล้ว
        assert_eq!(s[1].level, Level::Near);
        assert_eq!(crossed(600.0, 400.0, 500.0), Some(Level::Near));
        assert_eq!(crossed(600.0, 500.0, 650.0), Some(Level::Over));
        assert_eq!(crossed(600.0, 100.0, 200.0), None);
    }

    #[test]
    fn challenges() {
        let week = d("2026-11-09"); // จันทร์
        assert_eq!(week_start(d("2026-11-13")), week);
        let txs = vec![exp("2026-11-09", 50.0, "food"), exp("2026-11-11", 80.0, "drink")];
        // งดใช้เงิน 2 วัน: วันที่ 10, 12 ไม่ได้ใช้ (วันนี้ 13 ยังไม่นับ)
        let c = Challenge { kind: ChallengeKind::NoSpendDays, week, target: 2.0, category: None };
        let p = challenge_progress(&c, &txs, d("2026-11-13"), 200.0);
        assert_eq!((p.value, p.won, p.days_left), (2.0, Some(true), 3));
        // เครื่องดื่มไม่เกิน 60 → แพ้แล้ว
        let c = Challenge { kind: ChallengeKind::CategoryCap, week, target: 60.0, category: Some("drink".into()) };
        assert_eq!(challenge_progress(&c, &txs, d("2026-11-13"), 200.0).won, Some(false));
        // ไม่ช้อปปิ้ง: จบสัปดาห์แล้วไม่ได้ช้อป → ชนะ
        let c = Challenge { kind: ChallengeKind::NoShopping, week, target: 0.0, category: None };
        let p = challenge_progress(&c, &txs, d("2026-11-16"), 200.0);
        assert!(p.finished);
        assert_eq!(p.won, Some(true));
        // อยู่ในงบทุกวัน: งบ 60 วันที่ 11 ใช้ 80 → แพ้
        let c = Challenge { kind: ChallengeKind::StayInBudget, week, target: 7.0, category: None };
        assert_eq!(challenge_progress(&c, &txs, d("2026-11-13"), 60.0).won, Some(false));
    }

    #[test]
    fn goals_and_wishes() {
        let g = SavingsGoal { id: "g".into(), name: "iPhone".into(), target: 30000.0, saved: 6000.0, deadline: Some(d("2027-02-28")), icon: "phone".into() };
        // เหลือ 24000 ใน 108 วัน (13 พ.ย. ถึง 28 ก.พ.)
        let per = goal_per_day(&g, d("2026-11-13")).unwrap();
        assert!((per - 24000.0 / 108.0).abs() < 1e-9);
        let dis = Discipline { goals: vec![g], ..Default::default() };
        assert_eq!(savings_total(&dis), 6000.0);
        let w = Wish { id: "w".into(), name: "รองเท้า".into(), price: 1500.0, category: "shopping".into(), added_ms: 0.0, status: WishStatus::Waiting };
        assert!(!wish_ready(&w, WISH_WAIT_MS - 1.0));
        assert!(wish_ready(&w, WISH_WAIT_MS));
        assert!(validate(&dis).is_ok());
        let mut bad = dis.clone();
        bad.category_limits.insert("rockets".into(), 5.0);
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn reminder_hour_is_optional_and_bounded() {
        let auto: Discipline = serde_json::from_str("{}").unwrap();
        assert_eq!(auto.remind_hour, None);
        assert!(!serde_json::to_string(&auto).unwrap().contains("remind_hour"), "ไม่ตั้ง = ไม่ต้องเก็บ");
        let set: Discipline = serde_json::from_str(r#"{"remind_hour":21}"#).unwrap();
        assert_eq!(set.remind_hour, Some(21));
        assert!(validate(&set).is_ok());
        for bad in [0u8, 5, 24] {
            assert!(validate(&Discipline { remind_hour: Some(bad), ..Default::default() }).is_err(), "{bad}");
        }
    }

    #[test]
    fn json_roundtrip_and_defaults() {
        let d0: Discipline = serde_json::from_str("{}").unwrap();
        assert_eq!(d0, Discipline::default());
        let c = Challenge { kind: ChallengeKind::NoSpendDays, week: d("2026-11-09"), target: 2.0, category: None };
        let s = serde_json::to_string(&c).unwrap();
        assert!(s.contains("\"no_spend_days\""));
    }

    #[test]
    fn cat_persona_is_optional_and_validated() {
        let auto: Discipline = serde_json::from_str("{}").unwrap();
        assert_eq!(auto.cat_persona, None);
        assert!(!serde_json::to_string(&auto).unwrap().contains("cat_persona"));
        for p in CAT_PERSONAS {
            let d = Discipline { cat_persona: Some(p.into()), ..Default::default() };
            assert!(validate(&d).is_ok(), "{p}");
            let rt: Discipline = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
            assert_eq!(rt.cat_persona.as_deref(), Some(p));
        }
        for bad in ["pirate", "", "GenZ", "villain"] {
            assert!(validate(&Discipline { cat_persona: Some(bad.into()), ..Default::default() }).is_err(), "{bad}");
        }
    }

    #[test]
    fn category_status_and_challenges_handle_satang_zero_limit_and_auto_bills() {
        let today = d("2026-11-13");
        let mut lim = BTreeMap::new();
        lim.insert("drink".to_string(), 300.0);
        lim.insert("bad".to_string(), 0.0);
        // 3 * 80.0 via decimals that could drift in f64
        let txs = vec![
            exp("2026-11-01", 79.90, "drink"),
            exp("2026-11-02", 80.05, "drink"),
            exp("2026-11-03", 80.05, "drink"),
            Tx { source_key: Some("rec:1:2026-11".into()), ..exp("2026-11-10", 500.0, "shopping") },
        ];
        let s = category_status(&lim, &txs, today);
        assert_eq!(s.len(), 1); // zero-limit ignored
        assert_eq!(s[0].spent, 240.0);
        assert_eq!(s[0].level, Level::Near);
        // Auto-logged recurring bill does not fail NoShopping challenge
        let c = Challenge { kind: ChallengeKind::NoShopping, week: d("2026-11-09"), target: 0.0, category: None };
        let p = challenge_progress(&c, &txs, today, 200.0);
        assert_eq!(p.value, 0.0);
        assert_ne!(p.won, Some(false));
    }

    #[test]
    fn memories_and_agent_prefs_validate_and_roundtrip() {
        // Legacy JSON without memories/agent still deserializes cleanly to safe defaults
        let legacy: Discipline = serde_json::from_str("{}").unwrap();
        assert!(legacy.memories.is_empty());
        assert_eq!(legacy.agent.tier, AutonomyTier::ConfirmAll);
        assert_eq!(legacy.agent.auto_max_baht, DEFAULT_AUTO_MAX_BAHT);
        assert!(legacy.agent.proactive);
        assert_eq!(legacy.agent.living, LivingLevel::Balanced);
        assert!(validate(&legacy).is_ok());

        let mut ok = Discipline::default();
        ok.memories.push(MemoryRule {
            id: "m1234567".into(),
            text: "ห้ามแตะเงินสำรองฉุกเฉิน 5,000 บาท".into(),
            kind: MemoryKind::Constraint,
            created: Some(d("2026-11-15")),
        });
        ok.agent = AgentPrefs {
            tier: AutonomyTier::AutoSafe,
            auto_max_baht: 250.0,
            proactive: true,
            living: LivingLevel::Bestie,
        };
        assert!(validate(&ok).is_ok());
        let rt: Discipline = serde_json::from_str(&serde_json::to_string(&ok).unwrap()).unwrap();
        assert_eq!(rt.memories.len(), 1);
        assert_eq!(rt.agent.tier, AutonomyTier::AutoSafe);
        assert_eq!(rt.agent.living, LivingLevel::Bestie);

        // Bounds checks
        let bad_cap = Discipline { agent: AgentPrefs { auto_max_baht: 9999.0, ..Default::default() }, ..Default::default() };
        assert!(validate(&bad_cap).is_err());
        let bad_mem = Discipline {
            memories: vec![MemoryRule { id: "m1".into(), text: "bad\nline".into(), kind: MemoryKind::Goal, created: None }],
            ..Default::default()
        };
        assert!(validate(&bad_mem).is_err());
    }

    #[test]
    fn daily_budget_scope_and_utility_prefs_work_and_validate() {
        let legacy: Discipline = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.daily_budget_scope, DailyBudgetScope::FoodDrinkSnack);
        assert!(legacy.utilities.reserve_in_forecast);
        assert!(!serde_json::to_string(&legacy).unwrap().contains("daily_budget_scope"));
        assert!(!serde_json::to_string(&legacy).unwrap().contains("utilities"));

        let scope = DailyBudgetScope::FoodDrinkSnack;
        assert!(scope.includes("food") && scope.includes("drink") && scope.includes("snack"));
        assert!(!scope.includes("bills") && !scope.includes("shopping"));
        assert_eq!(DailyBudgetScope::from_categories(vec!["snack".into(), "food".into(), "drink".into()]), DailyBudgetScope::FoodDrinkSnack);
        assert_eq!(DailyBudgetScope::from_categories(vec!["food".into()]), DailyBudgetScope::FoodOnly);
        assert_eq!(
            DailyBudgetScope::from_categories(crate::category::EXPENSE.iter().map(|c| c.id.to_string()).collect()),
            DailyBudgetScope::All
        );

        let t = d("2026-11-12");
        let txs = vec![
            exp("2026-11-10", 120.0, "food"),
            exp("2026-11-11", 100.0, "food"),
            exp("2026-11-11", 1200.0, "bills"),
            exp("2026-11-12", 150.0, "food"),
            exp("2026-11-12", 500.0, "shopping"),
        ];
        // Under All, day 11 and 12 exceed 200 -> current streak = 0
        assert_eq!(streak(&txs, t, 200.0).current, 0);
        // Under FoodDrinkSnack, food-only spending is <= 200 every day -> current streak = 3
        let s = streak_in_scope(&txs, t, 200.0, &DailyBudgetScope::FoodDrinkSnack);
        assert_eq!((s.current, s.best, s.no_spend_30), (3, 3, 0));

        // StayInBudget challenge uses scope
        let ch = Challenge { kind: ChallengeKind::StayInBudget, week: d("2026-11-09"), target: 7.0, category: None };
        assert_eq!(challenge_progress_in_scope(&ch, &txs, t, 200.0, &DailyBudgetScope::FoodDrinkSnack).won, None);
        assert_eq!(challenge_progress_in_scope(&ch, &txs, t, 200.0, &DailyBudgetScope::All).won, Some(false));

        // Validation rejections
        assert!(validate(&Discipline {
            daily_budget_scope: DailyBudgetScope::Custom { categories: vec![] },
            ..Default::default()
        }).is_err());
        assert!(validate(&Discipline {
            daily_budget_scope: DailyBudgetScope::Custom { categories: vec!["food".into(), "food".into()] },
            ..Default::default()
        }).is_err());
        assert!(validate(&Discipline {
            daily_budget_scope: DailyBudgetScope::Custom { categories: vec!["rockets".into()] },
            ..Default::default()
        }).is_err());
        assert!(validate(&Discipline {
            utilities: UtilityPrefs { electricity_day: Some(32), ..Default::default() },
            ..Default::default()
        }).is_err());
    }

    #[test]
    fn theme_packs_validate_and_roundtrip() {
        // Legacy JSON without theme fields defaults to classic (always owned)
        let legacy: Discipline = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.active_theme_id(), THEME_CLASSIC);
        assert!(legacy.owns_theme(THEME_CLASSIC));
        assert_eq!(legacy.owns_theme(THEME_POKEMON), POKEMON_FREE_ACCESS);
        assert!(!legacy.owns_theme("digimon"));
        assert!(!serde_json::to_string(&legacy).unwrap().contains("active_theme"));
        assert!(validate(&legacy).is_ok());

        // Requesting pokemon without explicit unlock follows POKEMON_FREE_ACCESS
        let unowned = Discipline { active_theme: Some(THEME_POKEMON.into()), ..Default::default() };
        let expected_unowned = if POKEMON_FREE_ACCESS { THEME_POKEMON } else { THEME_CLASSIC };
        assert_eq!(unowned.active_theme_id(), expected_unowned);

        // Owned pokemon theme activates cleanly and roundtrips
        let owned = Discipline {
            active_theme: Some(THEME_POKEMON.into()),
            unlocked_themes: vec![THEME_POKEMON.into()],
            ..Default::default()
        };
        assert!(validate(&owned).is_ok());
        assert!(owned.owns_theme(THEME_POKEMON));
        assert_eq!(owned.active_theme_id(), THEME_POKEMON);
        let rt: Discipline = serde_json::from_str(&serde_json::to_string(&owned).unwrap()).unwrap();
        assert_eq!(rt.active_theme_id(), THEME_POKEMON);

        // Unknown / duplicate theme IDs are rejected
        assert!(validate(&Discipline { active_theme: Some("digimon".into()), ..Default::default() }).is_err());
        assert!(validate(&Discipline { unlocked_themes: vec!["digimon".into()], ..Default::default() }).is_err());
        assert!(validate(&Discipline { unlocked_themes: vec![THEME_POKEMON.into(), THEME_POKEMON.into()], ..Default::default() }).is_err());
    }
}
