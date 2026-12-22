//! คุยกับแม่หมอเหมียว — แชตถามเรื่องเงินของตัวเองเป็นภาษาคน
//!
//! ขั้นตอนต่อหนึ่งคำถาม:
//! 1. เดาว่าถามเรื่องอะไร (`ask::quick` ในเครื่อง ถ้าไม่ได้ค่อยให้ AI ตีความ)
//! 2. ถ้าเป็นแบบที่คิดเลขได้ → คิดในเครื่องจากรายการจริง (แม่นยำ + มีรายการประกอบให้เปิดดู)
//! 3. ส่ง "สรุปตัวเลข" (ไม่ใช่รายการดิบ) + ผลจากข้อ 2 + บทสนทนาก่อนหน้า ให้ AI เล่าเป็นภาษาคน
//! 4. ถ้า AI ใช้ไม่ได้ → ตอบด้วยตัวเลขจากข้อ 2 ตรงๆ แอปยังใช้ได้
use super::{cat_name, snapshot};
use crate::{api, cast::{sticker, Who}, i18n::{self, tr, Lang}, state::{use_app, AppState}};
use leptos::{prelude::*, task::spawn_local};
use piggy_core::{agent::Action, ask::{self, Answer, Intent}, highlight::{self, Mark}, cash::Schedule, plan::Projection, Kind, Tx};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// ข้อความหนึ่งฟองในแชต
#[derive(Clone)]
pub struct Msg {
    pub id: usize,
    pub sources: Vec<piggy_core::meals::Source>,
    /// true = ผู้ใช้พิมพ์, false = แม่หมอเหมียวตอบ
    pub me: bool,
    pub text: String,
    /// รายการที่ใช้คิดคำตอบ (กดเปิดดูได้)
    pub evidence: Vec<Tx>,
    /// อารมณ์ของแมวตอนตอบ (angry, shocked, smug, happy, proud, sad, thinking, neutral) — เล่นแอนิเมชันตามนี้
    pub mood: String,
    /// เวลาที่ได้คำตอบ (ms) — เพิ่งตอบ → ค่อยๆ พิมพ์ทีละคำ (เปิดแชตดูใหม่ทีหลังไม่ต้องเล่นซ้ำ)
    pub at: f64,
    /// รูปที่ผู้ใช้แนบ (โชว์เฉพาะตอนนี้ ไม่เก็บลงเครื่อง — รูปกินที่)
    pub images: Vec<String>,
    /// งานที่แมวเตรียมไว้ให้กดยืนยัน
    pub actions: Vec<Action>,
    /// โมเดลที่ใช้ตอบ: fast / deep / vision / local (คิดในเครื่อง)
    pub model: String,
    /// รูปนี้คืออะไร (AI อ่านไว้) — เก็บแทนรูป ให้คุยต่อเรื่องรูปเดิมได้
    pub photo_note: Option<String>,
    /// ตัวละครที่พูดฟองนี้ (cat, owl, shiba, …) — ผู้ใช้ = ""
    pub who: String,
    /// ตัวละครกดรีแอ็กชันข้อความของผู้ใช้: (ตัวละคร, อีโมจิ)
    pub reaction: Option<(String, String)>,
    /// ผู้รับบนสลิปของรูปในข้อความนี้ — กดจดการ์ดแล้วแอปจำว่ารายการนั้นมาจากผู้รับไหน
    pub slips: Vec<api::SlipPayee>,
}

impl Msg {
    fn user(text: String, images: Vec<String>) -> Self {
        Msg { id: 0, sources: vec![], me: true, text, evidence: vec![], mood: "neutral".into(), at: 0.0, images, actions: vec![], model: String::new(), photo_note: None, who: String::new(), reaction: None, slips: vec![] }
    }
    fn bot(who: &str, text: String, mood: &str) -> Self {
        Msg { me: false, who: who.into(), mood: mood.into(), ..Msg::user(text, vec![]) }
    }
}

/// สถานะการ์ดงานแต่ละใบ
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Card {
    Pending,
    Working,
    Done(String),
    Cancelled,
    Failed(String),
    Interrupted, // Request may have succeeded; never offer an automatic retry.
}

/// ข้อความที่เก็บลงเครื่อง (ไม่เก็บรูปและรายการประกอบ)
#[derive(Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    sources: Vec<piggy_core::meals::Source>,
    #[serde(default)]
    id: Option<usize>,
    me: bool,
    text: String,
    mood: String,
    at: f64,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    model: String,
    #[serde(default)]
    had_image: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    photo_note: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    who: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reaction: Option<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    slips: Vec<api::SlipPayee>,
}

#[derive(Serialize, Deserialize, Default)]
struct SavedChat {
    msgs: Vec<Saved>,
    #[serde(default)]
    cards: HashMap<String, Card>,
}

fn clear_photos(msgs: &mut [Msg]) {
    for m in msgs.iter_mut().filter(|m| !m.images.is_empty()) {
        m.model = "photo".into();
        m.images.clear();
    }
}

// Preserve stable message IDs when trimming. Old histories have no trustworthy ID mapping:
// keep their text, but disable their action cards instead of risking a second write.
fn restore_cards(saved: &mut SavedChat) {
    let old = std::mem::take(&mut saved.cards);
    for (i, msg) in saved.msgs.iter_mut().enumerate() {
        let legacy = msg.id.is_none();
        let id = *msg.id.get_or_insert(i);
        for n in 0..msg.actions.len() {
            let key = format!("{id}:{n}");
            let state = if legacy { Card::Interrupted } else {
                match old.get(&key).cloned().unwrap_or(Card::Pending) {
                    Card::Working => Card::Interrupted,
                    c => c,
                }
            };
            saved.cards.insert(key, state);
        }
    }
}

/// สถานะแชต เก็บไว้ระดับแอป (context) → ปิดแผ่นแล้วเปิดใหม่ บทสนทนายังอยู่
/// และบันทึกลงเครื่อง (แยกตามบัญชี เก็บ 60 ข้อความล่าสุด) → ปิดแอปแล้วเปิดใหม่ก็ยังอยู่
#[derive(Clone, Copy)]
pub struct Chat {
    pub msgs: RwSignal<Vec<Msg>>,
    pub busy: RwSignal<bool>,
    /// สถานะการ์ดงาน: "msg id:ลำดับ" → สถานะ
    pub cards: RwSignal<HashMap<String, Card>>,
    /// ที่เก็บในเครื่องของบัญชีนี้ (None = ยังไม่ได้โหลด)
    key: RwSignal<Option<String>>,
    /// ระหว่างรอคำตอบ: ใครกำลังทำอะไรอยู่ (โชว์เป็นแถบ "ทีมกำลังทำงาน")
    pub work: RwSignal<Option<Work>>,
    /// ได้คำตอบแล้ว ทีมทยอยพูดทีละตัว: ตัวที่กำลังพิมพ์ฟองถัดไป (โชว์ฟองจุดสามจุด)
    pub typing: RwSignal<Option<Who>>,
    /// ข้อความร่างที่ส่งต่อมาจากหน้าอื่น (เช่น ปรึกษาเรื่องซื้อของใน Wishlist)
    pub draft: RwSignal<Option<String>>,
}

/// ขั้นตอนที่ทีมกำลังทำระหว่างรอคำตอบ — เรียงตามลำดับงานจริงของคำถามนั้น
/// (เช่น มีรูป: แรคคูนอ่านรูป → คุณฮูกเทียบสมุด → แม่หมอคิดคำตอบ) แต่ละขั้นเลื่อนไปตามเวลาโดยประมาณ ขั้นสุดท้ายค้างไว้จนได้คำตอบ
#[derive(Clone)]
pub struct Work {
    pub steps: Vec<(Who, String)>,
    /// ตัวละครที่ร่วมงาน (โชว์เป็นแถวเล็กๆ ขณะสลับกันคิด)
    pub crew: Vec<Who>,
    pub start: f64,
    /// ตอนส่งคำถาม ลูกแก้วหลักพักอยู่ (ใช้ตัวสำรอง ซึ่งช้ากว่า) → บอกผู้ใช้ตั้งแต่แรก
    pub backup: bool,
}
impl Chat {
    pub fn new() -> Self {
        Self { msgs: RwSignal::new(vec![]), busy: RwSignal::new(false), cards: RwSignal::new(HashMap::new()), key: RwSignal::new(None), work: RwSignal::new(None), typing: RwSignal::new(None), draft: RwSignal::new(None) }
    }
    fn push(&self, mut msg: Msg) {
        self.msgs.try_update(|m| {
            msg.id = m.last().map(|x| x.id + 1).unwrap_or(0);
            msg.at = js_sys::Date::now();
            m.push(msg);
        });
        self.save();
    }
    /// โหลดประวัติของบัญชีนี้ (ครั้งแรกที่เปิดแชต)
    fn load(&self, st: AppState) {
        use gloo_storage::{LocalStorage, Storage};
        let Some(sub) = st.session.get_untracked().and_then(|s| piggy_core::jwt::claims(&s.access_token).map(|c| c.sub)) else { return };
        let key = format!("piggynote.chat.{sub}");
        if self.key.get_untracked().as_deref() == Some(key.as_str()) {
            return;
        }
        let mut saved: SavedChat = LocalStorage::get(&key).unwrap_or_default();
        restore_cards(&mut saved);
        let msgs = saved.msgs.into_iter().enumerate().map(|(id, s)| Msg {
            id: s.id.unwrap_or(id), sources: s.sources, me: s.me, text: s.text, evidence: vec![], mood: s.mood, at: s.at,
            images: vec![], actions: s.actions, model: if s.had_image && s.me { "photo".into() } else { s.model }, photo_note: s.photo_note,
            who: if s.me { String::new() } else if s.who.is_empty() { "cat".into() } else { s.who }, reaction: s.reaction, slips: s.slips,
        }).collect();
        // An interrupted write must be reconciled with history before requesting again.
        let cards = saved.cards;
        self.msgs.set(msgs);
        self.cards.set(cards);
        self.key.set(Some(key));
    }
    fn save(&self) {
        use gloo_storage::{LocalStorage, Storage};
        let Some(Some(key)) = self.key.try_get_untracked() else { return };
        let Some(msgs) = self.msgs.try_with_untracked(|m| {
            let from = m.len().saturating_sub(60);
            m[from..].iter().map(|x| Saved {
                id: Some(x.id), sources: x.sources.clone(), me: x.me, text: x.text.clone(), mood: x.mood.clone(), at: x.at,
                actions: x.actions.clone(), model: x.model.clone(), had_image: !x.images.is_empty() || x.model == "photo", photo_note: x.photo_note.clone(),
                who: x.who.clone(), reaction: x.reaction.clone(), slips: x.slips.clone(),
            }).collect::<Vec<_>>()
        }) else { return };
        let Some(cards) = self.cards.try_get_untracked() else { return };
        let mut saved = SavedChat { msgs, cards };
        restore_cards(&mut saved);
        let _ = LocalStorage::set(&key, &saved);
    }
    /// ใส่ "รูปนี้คืออะไร" ให้ข้อความรูปล่าสุดของผู้ใช้
    fn note_photo(&self, note: String) {
        self.msgs.try_update(|m| {
            if let Some(x) = m.iter_mut().rev().find(|x| x.me && !x.images.is_empty()) {
                x.photo_note = Some(note);
            }
        });
        self.save();
    }
    fn release_photos(&self) {
        self.msgs.update(|msgs| clear_photos(msgs));
        self.save();
    }
    fn clear(&self) {
        self.msgs.set(vec![]);
        self.cards.set(HashMap::new());
        self.save();
    }
    fn set_card(&self, key: String, c: Card) {
        self.cards.update(|m| { m.insert(key, c); });
        self.save();
    }
}

#[derive(Clone, Copy)]
struct PersonaMeta {
    id: &'static str,
    emoji: &'static str,
    short_th: &'static str,
    short_en: &'static str,
    name_th: &'static str,
    name_en: &'static str,
    desc_th: &'static str,
    desc_en: &'static str,
    sample_th: &'static str,
    sample_en: &'static str,
}

const CAT_PERSONAS_UI: [PersonaMeta; 6] = [
    PersonaMeta {
        id: "auto",
        emoji: "🔮",
        short_th: "ดั้งเดิม",
        short_en: "Classic",
        name_th: "แม่หมอตัวจริง",
        name_en: "Classic Meow",
        desc_th: "แซบตอนฟุ่มเฟือย ใจดีตอนเครียด",
        desc_en: "Spicy on splurges, gentle on stress",
        sample_th: "“เงินพอถึงสิ้นเดือนนะ แต่อย่าเพิ่งช้อปเพลิน”",
        sample_en: "“You’ll make month-end, just don’t go wild.”",
    },
    PersonaMeta {
        id: "genz",
        emoji: "💅",
        short_th: "เจน Z",
        short_en: "Gen Z",
        name_th: "เจน Z ตัวมัม",
        name_en: "Gen Z Bestie",
        desc_th: "สแลงเจน Z เฟียส ฮา ตรงประเด็น",
        desc_en: "Playful Gen Z slang, real & witty",
        sample_th: "“ช็อตฟีลมากแม่ พักชานมก่อนมั้ย”",
        sample_en: "“Lowkey cooked bestie, skip that latte.”",
    },
    PersonaMeta {
        id: "sweet",
        emoji: "🌸",
        short_th: "ซัพพอร์ต",
        short_en: "Sweet",
        name_th: "สายซัพพอร์ต",
        name_en: "Warm & Gentle",
        desc_th: "ใจดี อบอุ่น ไม่จิกกัด",
        desc_en: "Always kind and encouraging, no roasts",
        sample_th: "“ค่อยๆ ปรับไปด้วยกันนะ เก่งมากแล้ว”",
        sample_en: "“We’ll pace it together — you’re doing great.”",
    },
    PersonaMeta {
        id: "savage",
        emoji: "🔥",
        short_th: "ปากแซบ",
        short_en: "Spicy",
        name_th: "ปากแซบ โหดฮา",
        name_en: "Extra Spicy",
        desc_th: "จิกเรื่องเงินแรงขึ้น ดึงสติไว",
        desc_en: "Sharper reality-checks on splurges",
        sample_th: "“เงินจะหมดแล้วยังจะสั่งอีกเหรอคะ”",
        sample_en: "“Checking out with this balance? Bold move.”",
    },
    PersonaMeta {
        id: "pro",
        emoji: "📊",
        short_th: "สายเป๊ะ",
        short_en: "Pro",
        name_th: "สายเป๊ะ กระชับ",
        name_en: "Crisp & Pro",
        desc_th: "เน้นตัวเลข ชัด ไม่อ้อมค้อม",
        desc_en: "Numbers-first, calm and concise",
        sample_th: "“เหลือ ฿1,200 ใช้ได้วันละ ฿150 ถึง 30 พ.ย.”",
        sample_en: "“฿1,200 left — cap at ฿150/day through Nov 30.”",
    },
    PersonaMeta {
        id: "cute",
        emoji: "🐾",
        short_th: "ขี้อ้อน",
        short_en: "Cute",
        name_th: "แมวขี้อ้อน",
        name_en: "Cuddly Kitty",
        desc_th: "น่ารัก ละมุน เอาใจเก่ง",
        desc_en: "Soft, affectionate kitty voice",
        sample_th: "“เมี้ยว~ เก็บเงินเก่งจังเลยน้า”",
        sample_en: "“Meow~ look at you saving like a champ.”",
    },
];

fn persona_meta(id: Option<&str>) -> &'static PersonaMeta {
    let want = id.unwrap_or("auto");
    CAT_PERSONAS_UI.iter().find(|p| p.id == want).unwrap_or(&CAT_PERSONAS_UI[0])
}

fn active_persona(st: AppState) -> &'static PersonaMeta {
    st.profile.with(|p| persona_meta(p.as_ref().and_then(|p| p.discipline.cat_persona.as_deref())))
}

/// เงินเข้ารอบหน้า (ถ้ามี) — ทางเลือกที่ทำได้จริงเมื่อยังไม่ควรซื้อตอนนี้
const MAX_PHOTOS: usize = 4;

/// รอ ms มิลลิวินาที (ใช้เว้นจังหวะตอนทีมทยอยพูด)
async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

/// เครื่องตั้ง "ลดการเคลื่อนไหว" ไว้ไหม → ไม่ต้องเว้นจังหวะ/เล่นแอนิเมชัน
fn calm() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// ข้อความไม่มีเครื่องหมายไฮไลต์ (ไว้ส่งเป็นประวัติให้ AI)
fn plain(text: &str) -> String {
    text.replace("**", "")
}

/// อีโมจิลอยข้างหน้าแมวตามอารมณ์
fn mood_badge(mood: &str) -> &'static str {
    match mood {
        "angry" => "💢",
        "shocked" => "‼️",
        "smug" => "😏",
        "happy" => "✨",
        "proud" => "⭐",
        "sad" => "💧",
        "thinking" => "💭",
        _ => "",
    }
}

fn projection(l: Lang, p: Projection) -> String {
    match p {
        Projection::Until { until, .. } => i18n::date_long(l, until),
        Projection::Beyond { horizon } => format!("{} {}", tr(l, "เกินช่วงจำลองถึง", "beyond simulation ending"), i18n::date_short(l, horizon)),
        Projection::Broke => tr(l, "เงินใช้ได้หลังกันภาระวันนี้หมดแล้ว", "no spendable cash after today's commitments").into(),
        Projection::NeedData => tr(l, "ข้อมูลยังไม่พอจำลอง", "not enough data").into(),
    }
}

/// คิดคำตอบในเครื่องจากรายการจริง — None ถ้าเป็นคำถามแบบที่คิดเลขตรงๆ ไม่ได้ (ปล่อยให้ AI คุยจากสรุป)
fn local_answer(st: AppState, intent: &Intent, l: Lang) -> Option<Answer> {
    if matches!(intent, Intent::Unsupported) || !intent.valid() {
        return None;
    }
    let today = st.clock.get_untracked().today;
    let mut answer = st.txs.with_untracked(|txs| ask::analyze(intent, txs, today, l == Lang::Th));
    // "ถ้าลดวันละ X บาท": จำลองเงินสดจริง ก่อน/หลังลด
    if let Intent::Scenario { save_per_day: Some(cut) } = intent {
        let snap = snapshot(st);
        if let Some((pace, _)) = snap.pace().filter(|(p, _)| p.is_finite() && *p > 0.0 && *cut > 0.0 && *cut < *p && *cut <= 10000.0) {
            let p = st.profile.get_untracked().unwrap_or_default();
            let recs = st.recurring.get_untracked();
            let loans = st.loans.get_untracked();
            let horizon_end = today + chrono::Duration::days(365);
            let planned = st.txs.with_untracked(|t| piggy_core::utilities::effective_planned(t, &recs, &p.discipline, today, horizon_end));
            let schedule = st.txs.with_untracked(|t| Schedule::new(snap.balance, today, horizon_end, t, &recs, &loans, &planned));
            let before = projection(l, schedule.project(Some(pace), snap.spent_today_sched));
            let after = projection(l, schedule.project(Some(pace - cut), snap.spent_today_sched));
            answer = Answer {
                lines: vec![
                    format!("{} {} → {}", tr(l, "สมมติใช้เฉลี่ยต่อวัน", "Assumed daily spending"), i18n::money(pace), i18n::money(pace - cut)),
                    format!("{} {}", tr(l, "ก่อนปรับ คาดว่าพอถึง:", "Before, expected through:"), before),
                    format!("{} **{}**", tr(l, "หลังลด คาดว่าพอถึง:", "After reduction, expected through:"), after),
                    tr(l, "เป็นการจำลองแบบใช้เฉลี่ยคงที่ รวมบิลและรายรับตามกำหนด ไม่รับรองว่าจะเกิดจริง และยังไม่ได้เปลี่ยนงบ", "Constant daily-spending scenario including scheduled cash flows. Not a guarantee; your budget is unchanged.").into(),
                ],
                evidence: vec![],
            };
        } else {
            answer.lines = vec![tr(l, "ยังไม่มีค่าเฉลี่ยรายจ่าย หรือจำนวนที่ลดมากกว่ารายจ่ายเฉลี่ย จึงยังจำลองไม่ได้", "No spending estimate, or the reduction exceeds estimated spending; cannot simulate.").into()];
        }
    }
    Some(answer)
}

/// "ถ้าซื้อ X บาทวันนี้ จะพอไหม" — จำลองด้วยสมองตัวเดียวกับหน้าแรก (จังหวะ รอบเงิน บิลที่จะมา)
fn purchase_answer(st: AppState, amount: f64, l: Lang) -> Option<(Answer, &'static str)> {
    let snap = snapshot(st);
    let p = st.profile.get_untracked().unwrap_or_default();
    let (recs, loans) = (st.recurring.get_untracked(), st.loans.get_untracked());
    let clock = st.clock.get_untracked();
    let r = st.txs.with_untracked(|t| {
        let horizon_end = clock.today + chrono::Duration::days(365);
        let planned = piggy_core::utilities::effective_planned(t, &recs, &p.discipline, clock.today, horizon_end);
        let reserved = piggy_core::utilities::reserved_kinds(t, &recs, &p.discipline, clock.today);
        let forecast_txs = piggy_core::utilities::txs_for_forecast(t, &reserved, clock.today);
        piggy_core::brain::what_if_buy(
            piggy_core::brain::World {
                txs: &forecast_txs,
                clock,
                balance: snap.balance,
                recs: &recs,
                loans: &loans,
                planned: &planned,
                about: &p.discipline.about,
                no_spend: &p.discipline.no_spend,
                horizon_days: 365,
            },
            amount,
            snap.target,
            snap.spent_today_sched,
        )
    })?;
    use piggy_core::brain::Verdict;
    let m = |v: f64| i18n::money(v.round());
    let target = i18n::date_short(l, r.target);
    let name = p.nickname.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(|n| format!("คุณ{n}")).unwrap_or_else(|| "คุณ".into());
    // เงินเข้ารอบหน้า (ถ้ามี) — ทางเลือกที่ทำได้จริงเมื่อยังไม่ควรซื้อตอนนี้
    let wait = r.next_income.map(|(d, a)| match l {
        Lang::Th => format!("เงินเข้ารอบหน้า {} ({}) ถ้าอยากได้จริง ใส่ไว้ใน \"พักก่อนซื้อ\" แล้วรอถึงตอนนั้นก่อนนะคะ", i18n::date_short(l, d), m(a)),
        Lang::En => format!("Next money in: {} ({}). If you really want it, park it in the Wishlist and wait until then.", i18n::date_short(l, d), m(a)),
    }).unwrap_or_else(|| tr(l, "ถ้าอยากได้จริง ใส่ไว้ใน \"พักก่อนซื้อ\" ก่อน แล้วค่อยกลับมาดูอีกทีนะคะ", "If you really want it, park it in the Wishlist and check back later.").into());
    let verdict = r.verdict();
    let persona = persona_meta(p.discipline.cat_persona.as_deref()).id;
    // น้ำเสียงตามสถานการณ์ + นิสัยแมวที่เลือกไว้
    let pick = |opts: &[String]| opts[(js_sys::Math::random() * opts.len() as f64) as usize % opts.len()].clone();
    let roast_th: Option<String> = (l == Lang::Th).then(|| match (persona, verdict) {
        ("pro", _) => None,
        ("sweet", Verdict::CantAfford { .. } | Verdict::TooTight { .. }) => Some(pick(&[
            format!("ดีใจที่แวะมาถามก่อนนะคะ {name} ค่อยๆ ดูตัวเลขไปด้วยกันนะ 🌸"),
            format!("ใจเย็นนิดนึงน้า {name} รอดูจังหวะงบก่อนดีกว่าค่ะ 🌸"),
        ])),
        ("sweet", Verdict::Fine { .. }) => Some("เก่งมากเลยค่ะที่เช็กก่อนซื้อ แบบนี้ลุยได้แบบสบายใจเลย ✨".into()),
        ("sweet", Verdict::Tight { .. }) => None,
        ("genz", Verdict::CantAfford { .. }) => Some(pick(&[
            format!("ซื้อของ {} ด้วยงบ {} เนี่ยนะแม่? ช็อตฟีลสุดๆ 💢", m(amount), m(r.balance)),
            format!("หยุดก่อน {name} เงินในมือยังขาดอีก {} จะโอนด้วยอะไรเอ่ย 💅", m(amount - r.balance)),
        ])),
        ("genz", Verdict::TooTight { .. }) => Some(pick(&[
            "ถ้ากดตอนนี้คือมาม่ารอแล้วนะแม่ ใจเย็นก่อน!".to_string(),
            format!("พักก่อน {name} ซื้อปุ๊บงบตุยก่อนถึงวันเป้าเลยนะ"),
        ])),
        ("genz", Verdict::Fine { .. }) => Some(pick(&["ตัวมัมงบเหลือๆ จัดไปเลยค่า 💅".into(), "อันนี้จึ้ง งบยังปังอยู่ ลุยได้!".into()])),
        ("genz", Verdict::Tight { .. }) => None,
        ("savage", Verdict::CantAfford { .. }) => Some(pick(&[
            format!("มี {} จะซื้อ {} สติอยู่ไหนก่อนคะ {name}? 💢", m(r.balance), m(amount)),
            format!("ขาดอีกตั้ง {} จะจ่ายเป็นใบไม้แทนเงินเหรอคะ {name} 💢", m(amount - r.balance)),
        ])),
        ("savage", Verdict::TooTight { .. }) => Some(pick(&[
            format!("ซื้อตอนนี้ก็คือจองตั๋วกินมาม่าทั้งอาทิตย์เลยนะคะ {name} 🔥"),
            format!("ใจกล้ามากแม่ {name} กดซื้อคือสิ้นใจกลางทางแน่นอนค่ะ"),
        ])),
        ("savage", Verdict::Fine { .. }) => Some(pick(&["รอบนี้รอดค่ะ เงินพอ ไม่โดนบ่น 🙄".into(), "โอเค ยอมให้ซื้อ อย่าเผลอกดเพิ่มอีกนะ 🔥".into()])),
        ("savage", Verdict::Tight { .. }) => None,
        ("cute", Verdict::CantAfford { .. }) => Some(pick(&[
            format!("แง เมี้ยว~ ตอนนี้เหลือ {} เองน้า {name} ยังไม่พอค่า 🥺", m(r.balance)),
            format!("โอ๋ๆ {name} ขาดอีก {} เก็บอีกนิดแล้วค่อยสอยนะ 🐾", m(amount - r.balance)),
        ])),
        ("cute", Verdict::TooTight { .. }) => Some(pick(&[
            format!("เมี้ยว~ ซื้อตอนนี้เดี๋ยวปลายเดือนหิวน้า รอก่อนเถอะนะคะ {name} 🐾"),
            format!("น้าา {name} เก็บเงินไว้ก่อนดีกว่า จะได้อยู่รอดถึงวันเป้าหมาย ✨"),
        ])),
        ("cute", Verdict::Fine { .. }) => Some(pick(&["เมี้ยว~ เช็กแล้วผ่านฉลุยเลยค่ะ เก่งจัง 🐾".into(), "ซื้อได้เยย เงินยังน่ารักพอดีเป๊ะค่ะ ✨".into()])),
        ("cute", Verdict::Tight { .. }) => None,
        (_, Verdict::CantAfford { .. }) => Some(pick(&[
            format!("จะซื้อของ {} ด้วยเงิน {} เนี่ยนะคะ {name}? ลูกแก้วเหมียวขำจนตกโต๊ะแล้วค่ะ 💢", m(amount), m(r.balance)),
            format!("{name}คะ เงินในมือยังขาดอีก {} จะเอาอะไรไปจ่ายคะ ใบไม้เหรอ 💢", m(amount - r.balance)),
            format!("ฝันได้ค่ะ {name} แต่จ่ายจริงตอนนี้ยังไม่ได้นะ"),
        ])),
        (_, Verdict::TooTight { .. }) => Some(pick(&[
            format!("ซื้อตอนนี้ก็คือเลือกกินมาม่าไปจนเงินเข้าเลยนะคะ {name}"),
            format!("ใจเย็นก่อน {name} ซื้อแล้วเหลือไม่พอให้ตัวเองรอดถึงวันเป้าหมายเลยนะ"),
        ])),
        (_, Verdict::Tight { .. }) => None,
        (_, Verdict::Fine { .. }) => Some(pick(&["ก็ได้ ครั้งนี้ยอมให้ค่ะ ไม่ต้องยิ้มเยอะ 🙄".to_string(), "โอเคค่ะ เงินพอ เหมียวไม่ว่าอะไร... ครั้งนี้นะ".to_string()])),
    }).flatten();
    // ภาษาอังกฤษ: นิสัยเดียวกัน (แซะเรื่องเงินเท่านั้น) เรียกชื่อเล่นถ้ามี
    let nick = p.nickname.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(|n| format!(", {n}")).unwrap_or_default();
    let roast_en: Option<String> = (l == Lang::En).then(|| match (persona, verdict) {
        ("pro", _) => None,
        ("sweet", Verdict::CantAfford { .. } | Verdict::TooTight { .. }) => Some(format!("Glad you checked first{nick} — let’s pace this together 🌸")),
        ("sweet", Verdict::Fine { .. }) => Some("Nice job checking first — you’re good to go comfortably 🌸".into()),
        ("sweet", Verdict::Tight { .. }) => None,
        ("genz", Verdict::CantAfford { .. }) => Some(format!("Trying to buy {} with {}{nick}? Lowkey delulu bestie 💅", m(amount), m(r.balance))),
        ("genz", Verdict::TooTight { .. }) => Some(format!("Bestie pause{nick} — this buy cooks your budget before the goal.")),
        ("genz", Verdict::Fine { .. }) => Some("Slay, your balance clears it cleanly 💅".into()),
        ("genz", Verdict::Tight { .. }) => None,
        ("savage", Verdict::CantAfford { .. }) => Some(format!("{} cost with {} cash{nick}? Bold fantasy 🔥", m(amount), m(r.balance))),
        ("savage", Verdict::TooTight { .. }) => Some(format!("Buy this now{nick} and enjoy instant noodles till payday 🔥")),
        ("savage", Verdict::Fine { .. }) => Some("Shockingly, your balance handles it. Just don't double down 🙄".into()),
        ("savage", Verdict::Tight { .. }) => None,
        ("cute", Verdict::CantAfford { .. }) => Some(format!("Meow~ we only have {} right now{nick}, let’s save a bit more 🐾", m(r.balance))),
        ("cute", Verdict::TooTight { .. }) => Some(format!("Nyaa, if we buy now things get super tight{nick} — wait a little? 🐾")),
        ("cute", Verdict::Fine { .. }) => Some("Meow~ plenty of room in your budget, good job! 🐾".into()),
        ("cute", Verdict::Tight { .. }) => None,
        (_, Verdict::CantAfford { .. }) => Some(pick(&[
            format!("Buying {} with {}{nick}? My crystal ball just rolled off the table laughing 💢", m(amount), m(r.balance)),
            format!("You're still {} short{nick} — planning to pay with leaves? 💢", m(amount - r.balance)),
            format!("Dream big{nick}... just not with this balance."),
        ])),
        (_, Verdict::TooTight { .. }) => Some(pick(&[
            format!("Buy it now and it's instant noodles until payday{nick}."),
            format!("Easy there{nick} — after this you won't make it to your goal date."),
        ])),
        (_, Verdict::Tight { .. }) => None,
        (_, Verdict::Fine { .. }) => Some(pick(&["Fine. Just this once. Don't grin too wide 🙄".to_string(), "Okay, you can afford it. I'm not mad... this time.".to_string()])),
    }).flatten();
    let roast = roast_th.or(roast_en);
    let mood = match verdict {
        Verdict::CantAfford { .. } | Verdict::TooTight { .. } => match persona {
            "sweet" | "cute" => "sad",
            "pro" => "thinking",
            _ => "angry",
        },
        Verdict::Tight { .. } => "thinking",
        Verdict::Fine { .. } => "happy",
    };
    let mut lines = match verdict {
        Verdict::CantAfford { short } => vec![
            match l {
                Lang::Th => format!("ตอนนี้**ยังไม่พอ**ค่ะ {name} 🙀 มีเงินในมือ {} แต่ของราคา {} **ขาดอีก {}**", m(r.balance), m(amount), m(short)),
                Lang::En => format!("**Not enough** right now 🙀 You have {} but it costs {} — **{} short**.", m(r.balance), m(amount), m(short)),
            },
            wait,
        ],
        Verdict::TooTight { left, per_day_limit } => vec![
            match (l, per_day_limit < 1.0) {
                (Lang::Th, true) => format!("**ไม่แนะนำ**ค่ะ {name} ซื้อแล้วเหลือ {} **ไม่พอใช้ถึง {target}** แน่ๆ", m(left)),
                (Lang::Th, false) => format!("**ไม่แนะนำ**ค่ะ {name} ซื้อแล้วเหลือ {} ต้องอยู่ให้ได้**วันละ {}** ถึง {target} ทั้งที่ปกติใช้ราว {}", m(left), m(per_day_limit), m(r.per_day)),
                (Lang::En, true) => format!("**I wouldn't** — you'd have {} left, not enough to reach {target}.", m(left)),
                (Lang::En, false) => format!("**I wouldn't** — you'd have {} left, only **{}/day** until {target} vs your usual ~{}.", m(left), m(per_day_limit), m(r.per_day)),
            },
            wait,
        ],
        Verdict::Tight { per_day_limit } => vec![match l {
            Lang::Th => format!("**ซื้อได้ แต่ต้องรัดเข็มขัด**นิดนึง — ถึง {target} ใช้ได้**วันละไม่เกิน {}** (ปกติราว {})", m(per_day_limit), m(r.per_day)),
            Lang::En => format!("**You can, but tighten up** — keep under **{}/day** until {target} (usually ~{}).", m(per_day_limit), m(r.per_day)),
        }],
        Verdict::Fine { per_day_limit } => vec![match l {
            Lang::Th => format!("**ซื้อได้**ค่ะ {name} ✨ ซื้อแล้วยังพอใช้ถึง {target} สบายๆ (ใช้ได้วันละไม่เกิน {})", m(per_day_limit)),
            Lang::En => format!("**Go for it** ✨ You'll still make it to {target} (up to {}/day).", m(per_day_limit)),
        }],
    };
    if let Some(r) = roast {
        lines.insert(0, r);
    }
    Some((Answer { lines, evidence: vec![] }, mood))
}

/// "ถ้าใช้วันละ X จะอยู่ได้ถึงวันไหน" — คิดในเครื่องด้วยตารางเงินสดจริง (รวมบิล/เงินเข้า/หนี้ที่จะมา)
/// ไม่ส่งให้ AI คิดเลขเอง (เคยตอบผิด: 443/150 แล้วเดาวันเอง)
fn rate_answer(st: AppState, rate: f64, l: Lang) -> Option<(Answer, &'static str)> {
    if !(rate.is_finite() && rate > 0.0 && rate <= 1_000_000.0) {
        return None;
    }
    let snap = snapshot(st);
    let today = snap.today;
    let p = st.profile.get_untracked().unwrap_or_default();
    let (recs, loans) = (st.recurring.get_untracked(), st.loans.get_untracked());
    let horizon_end = today + chrono::Duration::days(365);
    let planned_h = st.txs.with_untracked(|t| piggy_core::utilities::effective_planned(t, &recs, &p.discipline, today, horizon_end));
    let planned_t = st.txs.with_untracked(|t| piggy_core::utilities::effective_planned(t, &recs, &p.discipline, today, snap.target));
    let year = st.txs.with_untracked(|t| Schedule::new(snap.balance, today, horizon_end, t, &recs, &loans, &planned_h));
    let m = |v: f64| i18n::money(v.round());
    let target = i18n::date_short(l, snap.target);
    // ใช้ได้วันละเท่าไหร่ถึงจะพอถึงวันเป้าหมาย (ค้นแบบไบนารีในตารางเดียวกัน)
    let limit = st.txs.with_untracked(|t| Schedule::new(snap.balance, today, snap.target, t, &recs, &loans, &planned_t)).allowance(snap.spent_today_sched).per_day;
    let (lines, mood) = match year.project(Some(rate), snap.spent_today_sched) {
        Projection::Broke => (vec![tr(l, "ตอนนี้**ไม่มีเงินเหลือให้ใช้แล้ว**ค่ะ หลังกันภาระวันนี้ เงินติดลบอยู่", "**No spendable money left** after today's commitments.").to_string()], "sad"),
        Projection::NeedData => return None,
        Projection::Beyond { horizon } => (vec![match l {
            Lang::Th => format!("ถ้าใช้วันละ **{}** เงินพอใช้**เกิน 1 ปี** (ถึง {} ก็ยังไม่หมด) สบายมากค่ะ ✨", m(rate), i18n::date_short(l, horizon)),
            Lang::En => format!("At **{}/day** your money lasts **over a year** (still fine on {}). ✨", m(rate), i18n::date_short(l, horizon)),
        }], "happy"),
        Projection::Until { until, .. } => {
            let days = (until - today).num_days() + 1;
            let mut v = vec![match l {
                Lang::Th => format!("ถ้าใช้วันละ **{}** เงินจะพอถึง **{}** (อีก {} วัน รวมวันนี้)", m(rate), i18n::date_long(l, until), days),
                Lang::En => format!("At **{}/day** your money lasts until **{}** ({} days incl. today).", m(rate), i18n::date_long(l, until), days),
            }];
            let ok = until >= snap.target;
            v.push(match (l, ok) {
                (Lang::Th, true) => format!("เลยวันเป้าหมาย {target} ไปได้ ✓ ใช้ได้สูงสุดวันละ {} ถ้าจะให้พอพอดี", m(limit)),
                (Lang::Th, false) => format!("**ไม่ถึง** {target} ขาดไป {} วัน — ถ้าอยากให้ถึง ใช้ได้**วันละไม่เกิน {}**", (snap.target - until).num_days(), m(limit)),
                (Lang::En, true) => format!("That gets you past {target} ✓ (max {}/day to just make it).", m(limit)),
                (Lang::En, false) => format!("**Falls short** of {target} by {} days — to make it, keep under **{}/day**.", (snap.target - until).num_days(), m(limit)),
            });
            (v, if ok { "happy" } else { "thinking" })
        }
    };
    let mut lines = lines;
    lines.push(tr(l, "คิดจากเงินในมือ + บิล/เงินเข้า/หนี้ที่ตั้งไว้ ถ้าใช้เท่ากันทุกวัน", "Uses money in hand plus scheduled bills/income/loans, spending the same each day.").into());
    Some((Answer { lines, evidence: vec![] }, mood))
}

/// หา @ชื่อตัวละคร ในข้อความ (ชื่อยาวก่อน เช่น "คุณฮูก" ก่อน "ฮูก")
fn mention(st: AppState, text: &str) -> Option<Who> {
    let lower = text.to_lowercase();
    let mut best: Option<(usize, Who)> = None;
    for (at, _) in lower.match_indices('@') {
        let rest = &lower[at + 1..];
        for w in crate::cast::TEAM {
            let custom = w.custom_name(st);
            for a in custom
                .as_deref()
                .into_iter()
                .chain([w.name(Lang::Th), w.name(Lang::En)])
                .chain(w.all_aliases().map(|s: &str| s))
            {
                let a = a.to_lowercase();
                if rest.strip_prefix(&a).is_some_and(|tail| tail.is_empty() || tail.starts_with(|c: char| c.is_whitespace() || c.is_ascii_punctuation()))
                    && best.is_none_or(|(n, _)| a.len() > n) {
                    best = Some((a.len(), w));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|b| b.1)
}

/// ตัวละครกดรีแอ็กชันข้อความของผู้ใช้ — กฎง่ายๆ ในเครื่อง (ไม่ใช้ AI ไม่เสียเวลา)
fn react(st: AppState, text: &str, photos: usize) -> Option<(Who, &'static str)> {
    let q = text.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| q.contains(w));
    if photos > 0 {
        return Some((Who::Raccoon, "📸"));
    }
    if let Some(a) = ask::purchase_amount(text) {
        let bal = snapshot(st).balance;
        return Some(if a > bal { (Who::Pig, "😱") } else if a > bal * 0.3 { (Who::Sloth, "⏳") } else { (Who::Pig, "👀") });
    }
    if has(&["ยืม", "คืนเงิน", "หนี้", "ติดเงิน", "loan", "owe"]) {
        return Some((Who::Fox, "🤝"));
    }
    if has(&["ออม", "เก็บเงิน", "เป้า", "save", "saving"]) {
        return Some((Who::Squirrel, "🌰"));
    }
    if has(&["บิล", "รายเดือน", "ค่าเน็ต", "ค่าห้อง", "ค่าโทร", "ประจำ", "bill", "monthly"]) {
        return Some((Who::Turtle, "📅"));
    }
    if has(&["จด", "บันทึก", "log ", "record"]) {
        // จดแล้วเกินงบวันนี้ → โค้ชชิบะเตือน, ไม่งั้นน้องต่ายรับเรื่อง
        let snap = snapshot(st);
        return Some(if snap.over_today() {
            (Who::Shiba, "💢")
        } else {
            (Who::Rabbit, "✍️")
        });
    }
    if has(&["งบ", "budget", "ประหยัด", "วินัย"]) {
        return Some((Who::Shiba, "🔥"));
    }
    None
}

fn step(who: Who, th: &'static str, en: &'static str, l: Lang) -> (Who, String) {
    (who, tr(l, th, en).to_string())
}

/// ใครทำอะไรระหว่างรอ — เรียงตามงานจริงของคำถามแบบนั้น
fn plan_work(st: AppState, text: &str, photos: usize, speaker: Option<Who>, l: Lang) -> Work {
    let q = text.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| q.contains(w));
    let start = js_sys::Date::now();
    let mut steps = vec![];
    if photos == 0 && piggy_core::meals::is_request(text) {
        let who = speaker.unwrap_or(Who::Cat);
        steps.push(step(who, "กำลังดูราคาสินค้าจากร้าน", "Checking retailer prices", l));
        return Work { crew: vec![who], steps, start, backup: false };
    }
    if photos > 0 {
        steps.push((Who::Raccoon, match l {
            Lang::Th => format!("กำลังอ่านรูป {photos} รูป"),
            Lang::En => format!("Reading {photos} photo{}", if photos > 1 { "s" } else { "" }),
        }));
        steps.push(step(Who::Owl, "กำลังเทียบกับสมุดบัญชีทุกรายการ", "Checking against every entry", l));
        steps.push(step(Who::Cat, "กำลังสรุปผลให้", "Putting the answer together", l));
        return Work { crew: vec![Who::Raccoon, Who::Owl, Who::Cat], steps, start, backup: false };
    }
    if let Some(w) = speaker {
        steps.push((w, match l {
            Lang::Th => format!("{} กำลังเปิดข้อมูล", w.display_name(st, l)),
            Lang::En => format!("{} is opening the files", w.display_name(st, l)),
        }));
        steps.push((w, match l {
            Lang::Th => format!("{} กำลังคิดคำตอบ", w.display_name(st, l)),
            Lang::En => format!("{} is thinking", w.display_name(st, l)),
        }));
        return Work { crew: vec![w], steps, start, backup: false };
    }
    if has(&["จด", "บันทึก", "แก้", "ลบ", "ตั้ง", "เพิ่ม", "ยกเลิก", "record", "log", "edit", "delete", "set ", "add "]) {
        steps.push(step(Who::Cat, "กำลังฟังคำสั่ง", "Listening", l));
        steps.push(step(Who::Owl, "กำลังเช็กข้อมูลเดิม", "Checking existing records", l));
        if has(&["งบ", "budget"]) {
            steps.push(step(Who::Shiba, "กำลังเช็กงบและเตรียมการ์ดให้", "Checking budget & preparing card", l));
        } else if has(&["ประจำ", "บิล", "รายเดือน", "recurring", "bill"]) {
            steps.push(step(Who::Turtle, "กำลังตรวจปฏิทินและเตรียมการ์ดให้", "Checking bills & preparing card", l));
        } else if has(&["หนี้", "ยืม", "คืน", "loan"]) {
            steps.push(step(Who::Fox, "กำลังเช็กสมุดหนี้และเตรียมการ์ดให้", "Checking loans & preparing card", l));
        } else if has(&["ออม", "เป้า", "goal", "saving"]) {
            steps.push(step(Who::Squirrel, "กำลังเช็กเป้าออมและเตรียมการ์ดให้", "Checking savings & preparing card", l));
        } else {
            steps.push(step(Who::Rabbit, "กำลังเตรียมการ์ดให้ยืนยัน", "Preparing cards to confirm", l));
        }
    } else if has(&["ซื้อ", "อยากได้", "อยากกิน", "ช้อป", "คุ้มไหม", "คุ้มมั้ย", "buy", "afford", "worth"]) {
        if st.pack.get_untracked().is_pokemon() {
            steps.push(step(Who::Cat, "กำลังใช้พลังจิตพยากรณ์", "Using Psychic forecast", l));
            steps.push(step(Who::Owl, "กำลังสแกนข้อมูลใน Pokédex", "Scanning your Pokédex ledger", l));
        } else {
            steps.push(step(Who::Cat, "กำลังส่องลูกแก้ว", "Gazing into the crystal ball", l));
            steps.push(step(Who::Owl, "กำลังคำนวณเงินในกระปุก", "Crunching the numbers", l));
        }
        steps.push(step(Who::Sloth, "กำลังชั่งใจก่อนซื้อ", "Weighing if it's worth it", l));
    } else if has(&["หนี้", "ยืม", "ให้ยืม", "ติดเงิน", "คืนเงิน", "loan", "owe", "borrow", "lend"]) {
        steps.push(step(Who::Fox, "กำลังเปิดสมุดหนี้", "Checking the loans desk", l));
        steps.push(step(Who::Cat, "กำลังสรุปให้", "Summarizing", l));
    } else if has(&["บิล", "ประจำ", "คงที่", "รายเดือน", "ค่าห้อง", "ค่าเน็ต", "ค่าน้ำ", "ค่าไฟ", "bill", "recurring", "fixed", "monthly"]) {
        steps.push(step(Who::Turtle, "กำลังเปิดปฏิทินรายจ่ายประจำ", "Checking monthly bills", l));
        steps.push(step(Who::Cat, "กำลังสรุปให้", "Summarizing", l));
    } else if has(&["ออม", "เก็บเงิน", "เป้า", "save", "saving", "goal"]) {
        steps.push(step(Who::Squirrel, "กำลังเช็กกระปุกออม", "Checking your savings stash", l));
        steps.push(step(Who::Cat, "กำลังวางแผนให้", "Putting a plan together", l));
    } else if has(&["งบ", "ประหยัด", "วินัย", "ทำไม", "วางแผน", "เปรียบเทียบ", "เยอะ", "เปลือง", "budget", "plan", "why", "compare"]) {
        steps.push(step(Who::Owl, "กำลังค้นสมุดบัญชี", "Searching the ledger", l));
        steps.push(step(Who::Shiba, "กำลังเช็กวินัยและงบ", "Checking budget & habits", l));
        steps.push(step(Who::Cat, "กำลังสรุปคำแนะนำ", "Wrapping up advice", l));
    } else if has(&["เหลือเงิน", "มีเงิน", "เงินเหลือ", "เงินจะพอ", "พอถึงวันไหน", "อยู่ได้", "money left", "balance", "how long"]) {
        steps.push(step(Who::Pig, "กำลังเช็กเงินในท้องกระปุก", "Checking the piggy bank", l));
        steps.push(step(Who::Cat, "กำลังส่องลูกแก้วพยากรณ์", "Forecasting how long it lasts", l));
    } else if has(&["ยัง", "เมื่อไหร่", "วันไหน", "รายการ", "เท่าไหร่", "เท่าไร", "กี่", "ใช้ไป", "เมื่อวาน", "เดือน", "อาทิตย์", "สัปดาห์", "ล่าสุด", "แพงสุด", "กินอะไร", "when", "how much", "which", "list", "spent"]) {
        steps.push(step(Who::Owl, "กำลังค้นสมุดบัญชี", "Searching the ledger", l));
        steps.push(step(Who::Cat, "กำลังสรุปคำตอบ", "Putting the answer together", l));
    } else {
        steps.push(step(Who::Cat, "กำลังส่องลูกแก้ว", "Gazing into the crystal ball", l));
        steps.push(step(Who::Cat, "กำลังคิดคำตอบ", "Thinking it through", l));
    }
    let mut crew: Vec<Who> = vec![];
    for (w, _) in &steps {
        if !crew.contains(w) {
            crew.push(*w);
        }
    }
    Work { crew, steps, start, backup: false }
}

/// สภากระปุกกำลังประชุม (หลังแม่หมอตัดสินเรื่องซื้อของแล้ว)
fn council_work(l: Lang) -> Work {
    Work {
        steps: vec![
            step(Who::Pig, "เรียกประชุมสภากระปุก", "Calling the piggy council", l),
            step(Who::Shiba, "ทีมกำลังถกกันอยู่", "The team is debating", l),
            step(Who::Sloth, "กำลังสรุปความเห็น", "Wrapping up opinions", l),
        ],
        crew: vec![Who::Pig, Who::Shiba, Who::Sloth, Who::Squirrel],
        start: js_sys::Date::now(),
        backup: false,
    }
}

/// ลูกแก้วตอนคิด: แก้วใส ข้างในมีควันสีพาสเทลหมุนวน
/// - ควัน 3 ชั้น (ชมพู/เขียวมิ้นต์/ม่วง) สร้างจาก noise (feTurbulence → feColorMatrix เป็นสี+ความโปร่ง)
///   แต่ละชั้นหมุนคนละความเร็ว/ทิศ (CSS .orb-swirl) ลาย noise ค่อยๆ ยืดหดเอง ควันจึงไม่ซ้ำ
/// - สายควันบาง 2 เส้น บิดด้วย feDisplacementMap ให้ดูพลิ้ว
/// - mask วงกลมนุ่ม: ควันหนาตรงกลาง จางที่ขอบ (ไม่มีวงแหวน)
/// - ผิวแก้ว: แสงสะท้อนมุมบน + ขอบสว่างบาง + เงาสะท้อนด้านล่าง
const ORB_SVG: &str = r##"<svg viewBox="0 0 100 100" aria-hidden="true">
<defs>
<radialGradient id="wo-base" cx="50%" cy="60%" r="60%"><stop offset="0" stop-color="#34226b"/><stop offset=".65" stop-color="#1d1245"/><stop offset="1" stop-color="#0d0822"/></radialGradient>
<radialGradient id="wo-core" cx="50%" cy="52%" r="50%"><stop offset="0" stop-color="#fff" stop-opacity="1"/><stop offset=".6" stop-color="#fff" stop-opacity=".75"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
<radialGradient id="wo-glow" cx="50%" cy="54%" r="40%"><stop offset="0" stop-color="#f3d9ff" stop-opacity=".55"/><stop offset="1" stop-color="#b48cff" stop-opacity="0"/></radialGradient>
<radialGradient id="wo-edge" cx="50%" cy="50%" r="50%"><stop offset=".7" stop-color="#0b0620" stop-opacity="0"/><stop offset="1" stop-color="#0b0620" stop-opacity=".65"/></radialGradient>
<radialGradient id="wo-low" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="#e6d6ff" stop-opacity=".32"/><stop offset="1" stop-color="#e6d6ff" stop-opacity="0"/></radialGradient>
<filter id="wo-soft"><feGaussianBlur stdDeviation="1.2"/></filter>
<radialGradient id="wo-shine" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="#fff" stop-opacity=".9"/><stop offset=".5" stop-color="#fff" stop-opacity=".25"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
<mask id="wo-mask"><circle cx="50" cy="50" r="46" fill="url(#wo-core)"/></mask>
<filter id="wo-f1" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">
<feTurbulence type="fractalNoise" baseFrequency=".032" numOctaves="4" seed="3"><animate attributeName="baseFrequency" dur="16s" values=".032;.040;.032" repeatCount="indefinite"/></feTurbulence>
<feColorMatrix values="0 0 0 0 1  0 0 0 0 .62  0 0 0 0 .86  2.6 0 0 0 -1.05"/>
<feGaussianBlur stdDeviation=".8"/>
</filter>
<filter id="wo-f2" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">
<feTurbulence type="fractalNoise" baseFrequency=".026" numOctaves="4" seed="11"><animate attributeName="baseFrequency" dur="21s" values=".026;.034;.026" repeatCount="indefinite"/></feTurbulence>
<feColorMatrix values="0 0 0 0 .56  0 0 0 0 .9  0 0 0 0 .84  0 2.6 0 0 -1.1"/>
<feGaussianBlur stdDeviation=".8"/>
</filter>
<filter id="wo-f3" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">
<feTurbulence type="fractalNoise" baseFrequency=".03" numOctaves="4" seed="27"/>
<feColorMatrix values="0 0 0 0 .72  0 0 0 0 .58  0 0 0 0 1  0 0 2.4 0 -.85"/>
<feGaussianBlur stdDeviation=".8"/>
</filter>
<filter id="wo-wisp" x="-20%" y="-20%" width="140%" height="140%">
<feTurbulence type="fractalNoise" baseFrequency=".05" numOctaves="2" seed="5"/>
<feDisplacementMap in="SourceGraphic" scale="14" xChannelSelector="R" yChannelSelector="G"/>
<feGaussianBlur stdDeviation="1.1"/>
</filter>
<clipPath id="wo-clip"><circle cx="50" cy="50" r="50"/></clipPath>
</defs>
<g clip-path="url(#wo-clip)">
<circle cx="50" cy="50" r="50" fill="url(#wo-base)"/>
<circle cx="50" cy="54" r="34" fill="url(#wo-glow)"/>
<g class="orb-smoke" mask="url(#wo-mask)" style="mix-blend-mode:screen">
<g class="orb-swirl"><rect x="-20" y="-20" width="140" height="140" filter="url(#wo-f3)"/></g>
<g class="orb-swirl rev"><rect x="-20" y="-20" width="140" height="140" filter="url(#wo-f1)"/></g>
<g class="orb-swirl slow"><rect x="-20" y="-20" width="140" height="140" filter="url(#wo-f2)"/></g>
<g class="orb-swirl" filter="url(#wo-wisp)" fill="none" stroke-linecap="round">
<path d="M22 58 C30 40 52 34 64 44 S74 66 58 70" stroke="#ffc6ec" stroke-width="2.2" opacity=".8"/>
<path d="M76 42 C68 28 46 26 36 38 S30 60 44 64" stroke="#e7d6ff" stroke-width="1.6" opacity=".7"/>
</g>
</g>
<g class="orb-stars" fill="#fff"><circle cx="40" cy="44" r=".9"/><circle cx="63" cy="57" r=".7"/><circle cx="52" cy="68" r=".8"/><circle cx="58" cy="35" r=".6"/></g>
<circle cx="50" cy="50" r="50" fill="url(#wo-edge)"/>
<ellipse cx="50" cy="88" rx="30" ry="9" fill="url(#wo-low)"/>
<path d="M80 62 A33 33 0 0 1 56 84" fill="none" stroke="#f1e6ff" stroke-width="2.4" stroke-linecap="round" opacity=".35" filter="url(#wo-soft)"/>
<ellipse cx="34" cy="25" rx="17" ry="10" fill="url(#wo-shine)" transform="rotate(-28 34 25)"/>
<circle cx="70" cy="22" r="2" fill="#fff" opacity=".55"/>
</g>
</svg>"##;

/// แถบ "ทีมกำลังทำงาน" ระหว่างรอคำตอบ: ตัวละครที่กำลังทำงานขยับ + บอกว่าทำอะไร + จุดบอกขั้น
#[component]
fn WorkRow() -> impl IntoView {
    let st = use_app();
    let chat = expect_context::<Chat>();
    // นาฬิกาเดินทุก 0.35 วินาทีระหว่างรอ (ใช้เลื่อนขั้น + ทำจุดกระพริบ)
    let now = RwSignal::new(js_sys::Date::now());
    let handle = set_interval_with_handle(move || { now.try_set(js_sys::Date::now()); }, std::time::Duration::from_millis(350)).ok();
    on_cleanup(move || {
        if let Some(h) = handle {
            h.clear();
        }
    });
    // ขั้นที่กำลังทำ (ขั้นละ ~1.5 วินาที ขั้นสุดท้ายค้างไว้จนได้คำตอบ) — Memo: เปลี่ยนเฉพาะตอนขึ้นขั้นใหม่
    // ตัวละครจึงไม่ถูกวาดใหม่ทุกครั้งที่นาฬิกาเดิน (แอนิเมชันไม่สะดุด)
    let idx = Memo::new(move |_| {
        chat.work.with(|w| w.as_ref().map(|w| (((now.get() - w.start) / 1500.0).max(0.0) as usize).min(w.steps.len().saturating_sub(1))).unwrap_or(0))
    });
    // ทำครบทุกขั้นแล้วยังไม่ได้คำตอบ → ข้อความปลอบใจเปลี่ยนทุก 4 วินาที (รู้ว่ายังทำงานอยู่ ไม่ได้ค้าง)
    let wait = Memo::new(move |_| {
        chat.work.with(|w| {
            w.as_ref().and_then(|w| {
                let past = now.get() - w.start - w.steps.len() as f64 * 1500.0;
                (past > 0.0).then(|| (past / 4000.0) as usize)
            })
        })
    });
    // วินาทีที่รอแล้ว (โชว์หลัง 6 วิ) และ "พลังลูกแก้ว" 0–1 (ยิ่งคิดนาน ลูกแก้วยิ่งสว่าง เต็มที่ 12 วิ)
    let secs = Memo::new(move |_| chat.work.with(|w| w.as_ref().map(|w| ((now.get() - w.start) / 1000.0) as u32).unwrap_or(0)));
    view! {
        {move || chat.work.get().map(|w| {
            let l = st.lang.get_untracked();
            let total = w.steps.len();
            let crew = w.crew.clone();
            let backup = w.backup;
            let steps = StoredValue::new(w.steps);
            let cur = move || steps.with_value(|s| s.get(idx.get()).cloned().unwrap_or((Who::Cat, String::new())));
            let who = Memo::new(move |_| cur().0);
            let text = move || match wait.get() {
                None => cur().1,
                Some(k) => {
                    // ข้อแรกครั้งเดียว แล้ววนสองข้อหลัง (รอนานแค่ไหนก็ไม่โกหกว่า "ใกล้เสร็จ")
                    let lines: [&str; 3] = match l {
                        Lang::Th => ["คำถามนี้ต้องคิดหน่อย รอแป๊บนะ", "กำลังตรวจตัวเลขให้แน่ใจ", "ยังทำอยู่นะ ไม่ได้ค้าง"],
                        Lang::En => ["This one takes a little thought", "Double-checking the numbers", "Still working — not stuck"],
                    };
                    lines[if k == 0 { 0 } else { 1 + (k - 1) % 2 }].to_string()
                }
            };
            view! {
                <div class=move || format!("chat-row work-row who-{}", who.get().key()) aria-live="polite">
                    <span class="chat-face work-face">{move || crate::cast::sticker_anim_fixed(who.get(), l, 44, Some(crate::pack::PokeAnim::Charge))}</span>
                    <div class="chat-bubble work-bubble">
                        <span class="chat-who work-who">{move || who.get().display_name(st, l)}<small>{move || who.get().display_role(st, l)}</small></span>
                        <div class="work-main">
                            <span class="work-orb" style=move || format!("--p:{:.2}", (secs.get() as f64 / 12.0).min(1.0)) inner_html=ORB_SVG></span>
                            <span class="work-text">{text}<i class="work-dots"><b></b><b></b><b></b></i></span>
                        </div>
                        {backup.then(|| view! {
                            <span class="work-note">{tr(l, "ลูกแก้วหลักพักอยู่ ใช้ลูกแก้วสำรองแทน อาจช้ากว่าปกตินิดนึง", "Main crystal ball is resting — the backup may be a little slower")}</span>
                        })}
                        <span class="work-meta">
                            {(crew.len() > 1).then(|| view! {
                                <span class="work-crew">{crew.into_iter().map(|c| view! {
                                    <span class:on=move || who.get() == c title=move || c.display_name(st, l)>{sticker(c, l, 24)}</span>
                                }).collect_view()}</span>
                            })}
                            <span class="work-secs">{move || (secs.get() >= 6).then(|| match l {
                                Lang::Th => format!("{} วิ", secs.get()),
                                Lang::En => format!("{}s", secs.get()),
                            })}</span>
                            {(total > 1).then(|| view! {
                                <span class="work-pips">{(0..total).map(|k| view! { <i class:done=move || k < idx.get() class:on=move || k == idx.get()></i> }).collect_view()}</span>
                            })}
                        </span>
                    </div>
                </div>
            }
        })}
    }
}

/// สรุปตัวเลขทั้งหมดที่ AI ใช้ตอบได้: จากประวัติ (core) + สถานะตอนนี้ (เงินในมือ พยากรณ์ งบ)
pub(crate) fn build_facts(st: AppState, l: Lang) -> String {
    let today = st.clock.get_untracked().today;
    let mut f = st.txs.with_untracked(|t| ask::facts(t, today));
    let snap = snapshot(st);
    f.push_str(&format!("\nmoney_in_hand_now={:.0}", snap.balance));
    let explain_forecast = |p| match p {
        Projection::Beyond { .. } if !snap.mind.as_ref().is_some_and(|m| m.has_forecast_history()) => projection(l, Projection::NeedData),
        _ => projection(l, p),
    };
    f.push_str(&format!("\nforecast_from_cash_in_hand_only: {}", explain_forecast(snap.cash_projection)));
    if snap.forecast_has_inflows {
        f.push_str(&format!("\nforecast_if_scheduled_income_arrives: {}", explain_forecast(snap.projection)));
    }
    if let Some((pace, _)) = snap.pace() {
        f.push_str(&format!("\nestimated_spending_per_day={pace:.0}"));
    }
    let profile = st.profile.get_untracked().unwrap_or_default();
    if let Some(b) = snap.today_budget {
        f.push_str(&format!(
            "\nbudget_for_today={:.0} ; daily_budget_scope={} ; budget_spent_today={:.0} ; left_today={:.0} ; total_spent_today={:.0}",
            b,
            snap.daily_scope.summary_key(),
            snap.budget_spent_today,
            b - snap.budget_spent_today,
            snap.spent_today
        ));
    }
    if snap.savings > 0.0 {
        f.push_str(&format!("\nset_aside_in_savings_goals={:.0}", snap.savings));
    }
    let recs_now = st.recurring.get_untracked();
    let util_ov = st.txs.with_untracked(|t| piggy_core::utilities::overview(t, &recs_now, &profile.discipline, today));
    if util_ov.has_any() {
        let fmt_u = |u: &piggy_core::utilities::UtilityStatus| {
            let cur = u.this_month.as_ref().map(|m| format!("{:.0}", m.total)).unwrap_or_else(|| "none".into());
            let prev = u.last_month.as_ref().map(|m| format!("{:.0}", m.total)).unwrap_or_else(|| "none".into());
            format!("{}(this={cur},last={prev})", u.kind.id())
        };
        f.push_str(&format!("\nutility_bills: {}; {}", fmt_u(&util_ov.electricity), fmt_u(&util_ov.water)));
    }
    if let Some(limit) = profile.discipline.monthly_budgets.get(&piggy_core::discipline::month_start(today)) {
        let spent = st.txs.with_untracked(|t| piggy_core::discipline::monthly_spent(t, today, today));
        f.push_str(&format!("\nmonthly_spending_limit={limit:.2}; spent_this_month={spent:.2}; left_in_monthly_budget={:.2}", limit - spent));
    }
    // ชื่อเล่นที่ผู้ใช้ตั้งเอง — ให้ AI เรียกชื่อจริงแทนคำเรียกกลางๆ อย่าง "น้องๆ"
    if let Some(n) = profile.nickname.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        f.push_str(&format!("\nuser_name={}", n.chars().take(30).collect::<String>()));
    }
    let about = profile.discipline.about;
    if let Some(o) = about.occupation { f.push_str(&format!("\noccupation={o}")); }
    if let Some(v) = about.living { f.push_str(&format!("\nliving={v}")); }
    f.push_str(&format!("\ngoal_target_date={}", snap.target));
    let fixed = st.recurring.with_untracked(|r| piggy_core::plan::monthly_fixed_cost(r));
    if fixed > 0.0 {
        f.push_str(&format!("\nmonthly_fixed_cost={fixed:.0}"));
    }
    if let Some(c) = snap.chance() {
        f.push_str(&format!("\nforecast_chance_until_target={:.0}%", c * 100.0));
    }
    if let Some(m) = &snap.mind {
        if m.today_more > 0.5 {
            f.push_str(&format!("\nexpected_more_spend_today={:.0}", m.today_more));
        }
    }
    if let Some(s) = &snap.streak {
        if s.current >= 2 {
            f.push_str(&format!("\nbudget_streak_days={}", s.current));
        }
    }
    let cat_alerts = snap.category_alerts();
    if !cat_alerts.is_empty() {
        let items: Vec<String> = cat_alerts
            .into_iter()
            .map(|c| {
                let lvl = match c.level {
                    piggy_core::discipline::Level::Near => "near",
                    piggy_core::discipline::Level::Over => "over",
                    piggy_core::discipline::Level::Ok => "ok",
                };
                format!("{} spent={:.0}/{:.0} ({lvl})", c.category, c.spent, c.limit)
            })
            .collect();
        f.push_str(&format!("\ncategory_budget_alerts: {}", items.join("; ")));
    }
    if let Some(plan) = &snap.advice {
        f.push_str(&format!(
            "\nCOACH_SAVING_PLAN: shortfall={:.0} need_cut_per_day={:.0} allowed_per_day={:.0} current_per_day={:.0} reach_if_followed={}",
            plan.shortfall, plan.need_cut, plan.allowed_per_day, plan.current_per_day, plan.reach
        ));
        for step in plan.steps.iter().take(4) {
            match step {
                piggy_core::coach::Step::Fewer { label, from_week, to_week, save_per_day, .. } => {
                    f.push_str(&format!("\n- step: fewer \"{label}\" {from_week}->{to_week}/week saves ~{save_per_day:.0}/day"));
                }
                piggy_core::coach::Step::Trim { category, now_per_day, save_per_day } => {
                    f.push_str(&format!("\n- step: trim {category} from {now_per_day:.0}/day saves ~{save_per_day:.0}/day"));
                }
                piggy_core::coach::Step::Cheaper { category, from, to, save_per_day } => {
                    f.push_str(&format!("\n- step: cheaper {category} {from:.0}->{to:.0}/time saves ~{save_per_day:.0}/day"));
                }
            }
        }
        if !plan.rescue.is_empty() {
            let rescue: Vec<String> = plan
                .rescue
                .iter()
                .map(|r| match r {
                    piggy_core::coach::Rescue::UseSavings { amount } => format!("use_savings={amount:.0}"),
                    piggy_core::coach::Rescue::CollectLoans { amount } => format!("collect_loans={amount:.0}"),
                    piggy_core::coach::Rescue::ExtraIncome { amount } => format!("extra_income={amount:.0}"),
                })
                .collect();
            f.push_str(&format!("\n- rescue: {}", rescue.join(", ")));
        }
    }
    f
}

fn action_outcomes(msg_id: usize, actions: &[Action], cards: &HashMap<String, Card>, l: Lang) -> String {
    if actions.is_empty() {
        return String::new();
    }
    let th = l == Lang::Th;
    let parts: Vec<String> = actions
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let desc = piggy_core::agent::describe(a, th);
            let tag = match cards.get(&format!("{msg_id}:{i}")).unwrap_or(&Card::Pending) {
                Card::Done(_) => tr(l, "ยืนยันแล้ว", "confirmed"),
                Card::Cancelled => tr(l, "ยกเลิก", "cancelled"),
                Card::Failed(_) => tr(l, "ไม่สำเร็จ", "failed"),
                Card::Working => tr(l, "กำลังทำ", "working"),
                Card::Interrupted => tr(l, "ไม่แน่ใจผล", "uncertain"),
                Card::Pending => tr(l, "รอยืนยัน", "pending"),
            };
            format!("[{tag}: {desc}]")
        })
        .collect();
    parts.join(" ").chars().take(220).collect()
}

/// ฟองข้อความหนึ่งฟอง (+ ปุ่มเปิดดูรายการประกอบ ถ้ามี)
#[component]
fn Bubble(m: Msg) -> impl IntoView {
    let st = use_app();
    let shown = RwSignal::new(0_usize);
    let count = m.evidence.len();
    let evidence = StoredValue::new(m.evidence);
    // เพิ่งตอบ: ตัวหนังสือค่อยๆ โผล่ทีละคำ + แมวเล่นท่าตามอารมณ์
    let live = !m.me && js_sys::Date::now() - m.at < 1500.0;
    let reveal_words = live && m.model != "food";
    // ข้อความที่เราเพิ่งส่ง → พุ่งขึ้นจากช่องพิมพ์
    let sent = m.me && js_sys::Date::now() - m.at < 1500.0;
    let row = if m.me { format!("chat-row me{}", if sent { " sent" } else { "" }) } else { format!("chat-row mood-{}{}", m.mood, if live { " live" } else { "" }) };
    let badge = mood_badge(&m.mood);
    // ข้อความ + ไฮไลต์ (**…** → แถบสีเน้น) ถ้าเพิ่งตอบ ตัวหนังสือค่อยๆ โผล่ทีละคำ
    let lang = st.lang.get_untracked();
    let mut i = 0usize;
    // คำตอบของแมว: ไฮไลต์ทั้งจุดที่ AI เน้น (**…**) และตัวเลขสำคัญที่แอปหาเจอเอง (ยอดเงิน วันที่ จำนวนวัน)
    // ข้อความของผู้ใช้: ไม่ไฮไลต์ แสดงตามที่พิมพ์
    let marks: Vec<(String, Mark)> = if m.me { vec![(m.text.clone(), Mark::Plain)] } else { highlight::split(&m.text) };
    let parts = marks.into_iter().map(|(seg, mark)| {
        let first = i;
        // ไฮไลต์สั้นๆ (ตัวเลข/วันที่/คำตัดสิน) ห้ามตัดขึ้นบรรทัดใหม่กลางคำ เช่น "150 | บาท"
        let short = seg.chars().count() <= 16;
        let inner = if reveal_words {
            crate::scroll::words(&seg, lang).into_iter().map(|w| {
                i += 1;
                view! { <span class="w" style=format!("--i:{}", (i - 1).min(160))>{w}</span> }.into_any()
            }).collect_view().into_any()
        } else {
            seg.into_any()
        };
        match mark {
            Mark::Key => view! { <mark class="hl" class:short=short style=format!("--i:{}", first.min(160))>{inner}</mark> }.into_any(),
            Mark::Fact => view! { <mark class="hl fact" class:short=short style=format!("--i:{}", first.min(160))>{inner}</mark> }.into_any(),
            Mark::Plain => inner,
        }
    }).collect_view();
    let text = (!m.text.trim().is_empty()).then(|| view! { <p class:type-in=reveal_words>{parts}</p> });
    let photos = m.images.clone();
    let n_photos = photos.len();
    let had_photo = m.me && m.model == "photo";
    let chip = match m.model.as_str() {
        "deep" => Some(("🧠", "คิดลึก", "deep think")),
        "vision" => Some(("👁️", "ดูรูป", "looked at photo")),
        "food" => Some(("🛒", "จัดงบอาหาร", "food budget")),
        "local" => Some(("🧮", "คิดเลขจากข้อมูลจริง", "calculated from your data")),
        "backup" => Some(("🔮", "ลูกแก้วสำรอง", "backup crystal ball")),
        _ => None,
    };
    let sources = m.sources.iter().filter(|s| s.url.starts_with("https://www.allonline.7eleven.co.th/p/")).cloned().collect::<Vec<_>>();
    let (msg_id, actions, slips) = (m.id, m.actions.clone(), m.slips.clone());
    let fresh_msg = m.at > 0.0 && (js_sys::Date::now() - m.at).abs() < 30_000.0;
    // ใครพูดฟองนี้ — แม่หมอไม่ต้องขึ้นชื่อ (เป็นเจ้าของแชตอยู่แล้ว) ตัวอื่นขึ้นชื่อ + หน้าที่
    let who = Who::from_key(&m.who).unwrap_or(Who::Cat);
    let guest = !m.me && who != Who::Cat;
    let row = if guest { format!("{row} guest who-{}", who.key()) } else { row };
    let reaction = m.reaction.clone().and_then(|(k, e)| Who::from_key(&k).map(|w| (w, e)));
    view! {
        <div class=row>
            {(!m.me).then(|| view! {
                <span class="chat-face">
                    {move || crate::cast::sticker_anim_fixed(who, st.lang.get(), if guest { 36 } else { 40 }, Some(crate::pack::PokeAnim::from_chat_mood(&m.mood)))}
                    {(!badge.is_empty()).then(|| view! { <i class="mood-badge" aria-hidden="true">{badge}</i> })}
                </span>
            })}
            <div class="chat-bubble">
                {guest.then(|| view! { <span class="chat-who">{move || who.display_name(st, st.lang.get())}<small>{move || who.display_role(st, st.lang.get())}</small></span> })}
                {reaction.map(|(w, e)| view! {
                    <span class="chat-react" title=move || w.display_name(st, st.lang.get())>{move || crate::cast::sticker_anim_fixed(w, st.lang.get(), 26, None)}<i>{e.clone()}</i></span>
                })}
                {(n_photos > 0).then(|| view! {
                    <div class="chat-photos" class:many={n_photos > 1}>
                        {photos.into_iter().map(|src| view! { <img class="chat-photo" src=src alt=""/> }).collect_view()}
                    </div>
                })}
                {had_photo.then(|| view! { <span class="chat-photo-gone">{move || tr(st.lang.get(), "📷 รูป (ไม่ได้เก็บรูปไว้ในเครื่อง)", "📷 photo (not kept)")}</span> })}
                {text}
                {(!sources.is_empty()).then(|| view! {
                    <div class="ask-evidence">
                        <details><summary>{move || tr(st.lang.get(), "ดูสินค้าและแหล่งราคา", "Products and price sources")}</summary>
                        {sources.into_iter().map(|s| view! { <p><a href=s.url target="_blank" rel="noopener noreferrer">{s.name}</a></p> }).collect_view()}
                        </details>
                    </div>
                })}
                {chip.map(|(icon, th, en)| view! { <span class="model-chip">{icon}" "{move || tr(st.lang.get(), th, en)}</span> })}
                {(!actions.is_empty()).then(|| view! { <ActionCards msg_id=msg_id actions=actions.clone() slips=slips.clone() fresh=fresh_msg/> })}
                {(count > 0).then(|| view! {
                    <button class="chat-more" on:click=move |_| shown.update(|n| *n = if *n == 0 { 30 } else { 0 })>
                        {move || if shown.get() == 0 { format!("{} ({count})", tr(st.lang.get(), "ดูรายการประกอบ", "Supporting entries")) } else { tr(st.lang.get(), "ซ่อนรายการ", "Hide entries").to_string() }}
                    </button>
                })}
                {move || {
                    let l = st.lang.get();
                    let n = shown.get();
                    evidence.with_value(|ev| ev.iter().take(n).map(|t| {
                        let c = piggy_core::category::find_or_other(t.kind, &t.category);
                        let income = t.kind == Kind::Income;
                        let amt = if income { format!("+{}", i18n::money(t.amount)) } else { i18n::money(t.amount) };
                        view! { <div class="ask-evidence"><span>{format!("{} · {}", i18n::date_short(l, t.date), cat_name(l, c))}<br/>{t.note.clone().unwrap_or_default()}</span><b class:income=income>{amt}</b></div> }
                    }).collect_view())
                }}
                <Show when=move || { shown.get() > 0 && shown.get() < count }>
                    <button class="chat-more" on:click=move |_| shown.update(|n| *n += 30)>{move || tr(st.lang.get(), "ดูเพิ่ม", "Show more")}</button>
                </Show>
            </div>
        </div>
    }
}

/// การ์ด "แม่หมอเหมียวจะทำ…" — กดยืนยันก่อนทุกครั้ง แล้วค่อยลงมือ (หรือ AutoSafe แบบ opt-in สำหรับสลิปผู้รับเดิมยอดเล็ก พร้อมปุ่มย้อนกลับ)
#[component]
fn ActionCards(msg_id: usize, actions: Vec<Action>, slips: Vec<api::SlipPayee>, fresh: bool) -> impl IntoView {
    let st = use_app();
    let chat = expect_context::<Chat>();
    let ask_open = use_context::<crate::cast::AskOpen>();
    // ข้อความเก่ามีแค่ยอด จับคู่ได้ถ้าทั้งยอดในสลิปและยอดในการ์ดมีเพียงรายการเดียว
    let payees: Vec<Option<api::SlipPayee>> = actions
        .iter()
        .map(|a| {
            let Action::AddTx { amount, kind, date, .. } = a else { return None };
            let matches = |s: &&api::SlipPayee| {
                (s.amount - *amount).abs() < 0.01 && match s.kind {
                    Some(k) => k == *kind && s.date == *date,
                    None => actions.iter().filter(|a| matches!(a, Action::AddTx { amount: x, .. } if (x - amount).abs() < 0.01)).count() == 1,
                }
            };
            let mut candidates = slips.iter().filter(matches);
            let found = candidates.next()?;
            candidates.next().is_none().then(|| found.clone())
        })
        .collect();
    // การ์ด AddTx: ให้แก้ชื่อ (สำหรับสลิป) และเลือกหมวด/ไอคอนได้ทันทีบนการ์ดก่อนกดยืนยัน
    let notes: Vec<Option<RwSignal<String>>> = actions
        .iter()
        .zip(&payees)
        .map(|(a, p)| match (a, p) {
            (Action::AddTx { note, .. }, Some(_)) => Some(RwSignal::new(note.clone().unwrap_or_default())),
            _ => None,
        })
        .collect();
    let cats: Vec<Option<RwSignal<String>>> = actions
        .iter()
        .map(|a| match a {
            Action::AddTx { category, .. } => Some(RwSignal::new(category.clone())),
            _ => None,
        })
        .collect();
    let picked_cats: Vec<Option<RwSignal<bool>>> = actions
        .iter()
        .map(|a| match a {
            Action::AddTx { .. } => Some(RwSignal::new(false)),
            _ => None,
        })
        .collect();
    let actions = StoredValue::new(actions);
    let payees = StoredValue::new(payees);
    let notes = StoredValue::new(notes);
    let cats = StoredValue::new(cats);
    let picked_cats = StoredValue::new(picked_cats);
    let undoing = RwSignal::new(HashMap::<usize, bool>::new());
    let key = move |i: usize| format!("{msg_id}:{i}");
    let act_key = move |i: usize| format!("chat:{msg_id}:{i}");
    let state = move |i: usize| chat.cards.with(|c| c.get(&key(i)).cloned().unwrap_or(Card::Pending));

    let effective_action = move |i: usize, track: bool| -> Option<Action> {
        let mut a = actions.try_with_value(|v| v.get(i).cloned())??;
        if let Action::AddTx { ref mut note, ref mut category, .. } = a {
            if let Some(sig) = notes.try_with_value(|v| v.get(i).copied().flatten()).flatten() {
                let raw = if track { sig.get() } else { sig.get_untracked() };
                let n: String = raw.trim().chars().take(80).collect();
                *note = (!n.is_empty()).then_some(n);
            }
            if let Some(csig) = cats.try_with_value(|v| v.get(i).copied().flatten()).flatten() {
                *category = if track { csig.get() } else { csig.get_untracked() };
            }
        }
        Some(a)
    };

    let prepare = move |i: usize| -> Option<(Action, Option<api::SlipMeta>)> {
        let a = effective_action(i, false)?;
        let payee = payees.try_with_value(|v| v.get(i).cloned().flatten()).flatten();
        Some((
            a,
            payee.map(|s| api::SlipMeta {
                payee: Some(s.payee),
                account: s.account,
                reference: s.reference,
            }),
        ))
    };

    let run = move |i: usize| {
        let Some((a, payee)) = prepare(i) else { return };
        if !matches!(state(i), Card::Pending | Card::Failed(_)) {
            return;
        }
        chat.set_card(key(i), Card::Working);
        let ak = act_key(i);
        spawn_local(async move {
            let r = crate::agent::run_tracked(st, &ak, crate::agent_log::AgentSource::Chat, a, ask_open, payee).await;
            chat.set_card(key(i), match r { Ok((msg, _)) => Card::Done(msg), Err(e) => Card::Failed(e) });
        });
    };

    // Opt-in Autonomy Tier (AutoSafe): ถ้าผู้ใช้เปิดโหมดจดอัตโนมัติในตั้งค่า → จดสลิปผู้รับเดิมยอดเล็กไม่เกินเพดาน (เฉพาะข้อความใหม่รอบนี้) พร้อมปุ่มย้อนกลับ
    let auto_checked = StoredValue::new(false);
    Effect::new(move |_| {
        if !fresh || auto_checked.get_value() {
            return;
        }
        auto_checked.set_value(true);
        let prefs = st.profile.with_untracked(|p| p.as_ref().map(|x| x.discipline.agent.clone()).unwrap_or_default());
        if prefs.tier != piggy_core::discipline::AutonomyTier::AutoSafe {
            return;
        }
        let uid = crate::agent_log::account_id(st);
        let candidates: Vec<(usize, Action, api::SlipMeta)> = actions.with_value(|v| {
            v.iter()
                .enumerate()
                .filter_map(|(i, a)| {
                    let cur = chat.cards.with_untracked(|c| c.get(&key(i)).cloned().unwrap_or(Card::Pending));
                    if !matches!(cur, Card::Pending) {
                        return None;
                    }
                    let p = payees.with_value(|ps| ps.get(i).cloned().flatten())?;
                    if !p.remembered {
                        return None;
                    }
                    if crate::agent::has_duplicate(st, a) {
                        return None;
                    }
                    let ak = act_key(i);
                    if crate::agent_log::is_executed(&uid, &ak) {
                        return None;
                    }
                    if !piggy_core::agent::can_auto_apply(&prefs, a, true) {
                        return None;
                    }
                    Some((
                        i,
                        a.clone(),
                        api::SlipMeta {
                            payee: Some(p.payee),
                            account: p.account,
                            reference: p.reference,
                        },
                    ))
                })
                .collect()
        });
        for (i, a, slip) in candidates {
            chat.set_card(key(i), Card::Working);
            let ak = act_key(i);
            spawn_local(async move {
                let l = st.lang.get_untracked();
                let r = crate::agent::run_tracked(st, &ak, crate::agent_log::AgentSource::Autopilot, a, ask_open, Some(slip)).await;
                chat.set_card(key(i), match r {
                    Ok((msg, _)) => Card::Done(format!("⚡ {} · {msg}", tr(l, "จดอัตโนมัติ", "Auto-logged"))),
                    Err(e) => Card::Failed(e),
                });
            });
        }
    });

    // "ยืนยันทั้งหมด" ข้ามการ์ดที่น่าจะจดซ้ำ — ต้องกด "จดซ้ำอยู่ดี" ทีละใบเอง
    let dup = move |a: &Action| crate::agent::has_duplicate(st, a);
    let batch = move || actions.with_value(|v| (0..v.len()).filter(|i| v[*i].changes_data() && !dup(&v[*i]) && matches!(state(*i), Card::Pending)).collect::<Vec<usize>>());
    let pending = move || batch().len();
    view! {
        <div class="agent-cards">
            <p class="agent-title">{move || tr(st.lang.get(), "🔮 ทีมเตรียมให้แล้ว — กดยืนยันก่อนนะ", "🔮 The team prepared this — confirm to apply")}</p>
            {move || {
                let l = st.lang.get();
                actions.with_value(|v| v.iter().enumerate().map(|(i, a)| {
                    let s = state(i);
                    let note_sig = notes.with_value(|n| n.get(i).copied().flatten());
                    let cat_sig = cats.with_value(|c| c.get(i).copied().flatten());
                    let picked_sig = picked_cats.with_value(|c| c.get(i).copied().flatten());
                    let payee = payees.with_value(|p| p.get(i).cloned().flatten());
                    let is_pending = matches!(s, Card::Pending);
                    let a_for_text = a.clone();
                    let tx_kind = match a { Action::AddTx { kind, .. } => Some(*kind), _ => None };
                    let tx_amount = match a { Action::AddTx { amount, .. } => Some(*amount), _ => None };
                    let open = !a.changes_data();
                    let twin = matches!(s, Card::Pending) && dup(a);
                    let twin_label = if matches!(a, Action::AddRecurring { .. }) {
                        tr(l, "เพิ่มซ้ำอยู่ดี", "Add anyway")
                    } else {
                        tr(l, "จดซ้ำอยู่ดี", "Record anyway")
                    };
                    let danger = a.destructive() || twin;
                    let cls = format!("agent-card{}{}", if danger { " danger" } else { "" }, match &s { Card::Done(_) => " done", Card::Cancelled => " cancelled", Card::Failed(_) => " failed", _ => "" });
                    let boss = crate::agent::owner(a);
                    let show_edit = matches!(s, Card::Pending | Card::Failed(_)) && note_sig.is_some();
                    let show_cat_pick = matches!(s, Card::Pending | Card::Failed(_)) && cat_sig.is_some() && tx_kind.is_some();
                    let remembered = show_edit && payee.as_ref().is_some_and(|s| s.remembered);
                    let raw_payee_str = payee.as_ref().map(|p| p.payee.clone());
                    let raw_acct_str = payee.as_ref().and_then(|p| p.account.clone());
                    let show_impact = matches!(s, Card::Pending | Card::Failed(_)) && a.changes_data();
                    view! {
                        <div class=cls>
                            <span class="agent-boss" title=boss.display_name(st, l)>{sticker(boss, l, 30)}</span>
                            <span class="agent-text">{move || {
                                let shown = effective_action(i, true).unwrap_or_else(|| a_for_text.clone());
                                crate::agent::card_text(st, &shown, l, is_pending)
                            }}</span>
                            // Impact Preview (ก่อน → หลัง) คำนวณสดจาก cash::Schedule
                            {show_impact.then(|| view! {
                                {move || {
                                    let shown = effective_action(i, true)?;
                                    let imp = crate::agent::preview_actions(st, &[shown])?;
                                    let (txt, risk_cls) = crate::agent::format_impact(&imp, st.lang.get());
                                    (!txt.is_empty()).then(|| view! {
                                        <div class=format!("agent-impact {risk_cls}")>{txt}</div>
                                    })
                                }}
                            })}
                            {show_edit.then(|| {
                                let sig = note_sig.unwrap();
                                let hint = if remembered {
                                    tr(l, "✨ จำชื่อจากสลิปเดิมให้แล้ว (แก้ได้)", "✨ Filled from past slips (editable)")
                                } else {
                                    tr(l, "ตั้งชื่อเรียกไว้ได้เลย ครั้งหน้าสลิปนี้จะเติมให้อัตโนมัติ", "Rename here — remembered for this payee next time")
                                };
                                let raw_for_chips = raw_payee_str.clone();
                                let acct_for_chips = raw_acct_str.clone();
                                view! {
                                    <div class="agent-note-wrap">
                                        <input class="agent-note" type="text" maxlength="80"
                                            placeholder=tr(l, "ชื่อรายการ / ร้าน", "Entry name / shop")
                                            prop:value=move || sig.get()
                                            on:input=move |e| {
                                                let val = event_target_value(&e);
                                                sig.set(val.clone());
                                                if let (Some(k), Some(csig), Some(psig)) = (tx_kind, cat_sig, picked_sig) {
                                                    if !psig.get_untracked() {
                                                        if let Some(g) = st.txs.with_untracked(|txs| piggy_core::guess::category_for(&val, k, txs)) {
                                                            csig.set(g);
                                                        }
                                                    }
                                                }
                                            }/>
                                        // ชิปเลือกเร็วจากประวัติผู้รับคนนี้ (ถ้าเคยใช้หลายอย่าง)
                                        {move || {
                                            let raw = raw_for_chips.as_deref().unwrap_or("");
                                            let acct = acct_for_chips.as_deref();
                                            if raw.is_empty() && acct.is_none() {
                                                return None;
                                            }
                                            let k = tx_kind?;
                                            let csig = cat_sig?;
                                            let psig = picked_sig?;
                                            let picks = crate::smart::suggest_payees(st, raw, acct, k == Kind::Income, tx_amount, 3);
                                            let cur_note = sig.get();
                                            let cur_cat = csig.get();
                                            let useful = picks.len() > 1 || picks.iter().any(|p| p.note != cur_note || p.category != cur_cat);
                                            if picks.is_empty() || !useful {
                                                return None;
                                            }
                                            Some(view! {
                                                <div class="payee-chips">
                                                    {picks.into_iter().map(|p| {
                                                        let c = piggy_core::category::find_or_other(k, &p.category);
                                                        let note_txt = p.note.clone();
                                                        let note_click = p.note.clone();
                                                        let cat_click = c.id.to_string();
                                                        let active = cur_note == p.note && cur_cat == c.id;
                                                        view! {
                                                            <button type="button" class="payee-chip" class:on=active on:click=move |_| {
                                                                sig.set(note_click.clone());
                                                                csig.set(cat_click.clone());
                                                                psig.set(true);
                                                            }>
                                                                <span class="pc-ico" inner_html=crate::icons::svg(c.icon, 15, c.color)></span>
                                                                <span>{note_txt}</span>
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            })
                                        }}
                                        <small class="agent-note-hint">{hint}</small>
                                    </div>
                                }
                            })}
                            // แถวเลือกหมวด/ไอคอนบนการ์ด AddTx ก่อนกดยืนยัน (แก้ไอคอนผิดได้ใน 1 แตะ)
                            {show_cat_pick.then(|| {
                                let k = tx_kind.unwrap();
                                let csig = cat_sig.unwrap();
                                let psig = picked_sig.unwrap();
                                view! {
                                    <div class="agent-cat-row" role="group" aria-label=tr(l, "เลือกหมวดหมู่", "Choose category")>
                                        {piggy_core::category::list(k).iter().map(|c| {
                                            let id = c.id;
                                            view! {
                                                <button type="button" class="agent-cat-btn" class:on=move || csig.get() == id
                                                    title=cat_name(l, c)
                                                    on:click=move |_| {
                                                        csig.set(id.to_string());
                                                        psig.set(true);
                                                    }>
                                                    <span inner_html=crate::icons::svg(c.icon, 18, c.color)></span>
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                }
                            })}
                            <div class="agent-btns">{match s {
                                Card::Pending => view! {
                                    <button class="btn small" on:click=move |_| run(i)>{if open { tr(l, "ไปเลย", "Go") } else if twin { twin_label } else { tr(l, "ยืนยัน", "Confirm") }}</button>
                                    <button class="link small" on:click=move |_| chat.set_card(key(i), Card::Cancelled)>{tr(l, "ไม่เอา", "No")}</button>
                                }.into_any(),
                                Card::Interrupted => view! { <span class="agent-status">{tr(l, "ยังยืนยันผลไม่ได้ กรุณาตรวจประวัติก่อนสั่งใหม่", "Result uncertain. Check your history before requesting again.")}</span> }.into_any(),
                                Card::Working => view! { <span class="agent-status">{tr(l, "กำลังทำ…", "Working…")}</span> }.into_any(),
                                Card::Done(msg) => {
                                    let ak = act_key(i);
                                    view! {
                                        <span class="agent-status ok">"✓ "{msg}</span>
                                        {move || {
                                            crate::agent_log::track_version();
                                            let l = st.lang.get();
                                            let uid = crate::agent_log::account_id(st);
                                            let entry = crate::agent_log::list_log(&uid).into_iter().find(|e| e.action_key == ak)?;
                                            if entry.undone {
                                                return Some(view! { <span class="agent-status">"↩ "{tr(l, "ย้อนกลับแล้ว", "Undone")}</span> }.into_any());
                                            }
                                            entry.undo.as_ref()?;
                                            let eid = entry.id.clone();
                                            let busy_undo = undoing.with(|m| m.get(&i).copied().unwrap_or(false));
                                            Some(view! {
                                                <button type="button" class="link small" disabled=busy_undo on:click=move |_| {
                                                    let eid = eid.clone();
                                                    undoing.update(|m| { m.insert(i, true); });
                                                    spawn_local(async move {
                                                        match crate::agent_log::undo_entry(st, &eid).await {
                                                            Ok(m) => st.notify(m),
                                                            Err(e) => st.notify(e),
                                                        }
                                                        undoing.try_update(|m| { m.insert(i, false); });
                                                    });
                                                }>{if busy_undo { tr(l, "กำลังย้อน…", "Undoing…") } else { tr(l, "↩ ย้อนกลับ", "↩ Undo") }}</button>
                                            }.into_any())
                                        }}
                                    }.into_any()
                                }
                                Card::Cancelled => view! { <span class="agent-status">{tr(l, "ยกเลิกแล้ว", "Cancelled")}</span> }.into_any(),
                                Card::Failed(e) => view! {
                                    <span class="agent-status bad">"✗ "{e}</span>
                                    <button class="link small" on:click=move |_| run(i)>{tr(l, "ลองอีกครั้ง", "Retry")}</button>
                                }.into_any(),
                            }}</div>
                        </div>
                    }
                }).collect_view())
            }}
            <Show when=move || { pending() > 1 }>
                {move || {
                    let todo = batch();
                    let list: Vec<Action> = todo.iter().filter_map(|&i| effective_action(i, true)).collect();
                    let imp = crate::agent::preview_actions(st, &list)?;
                    let (txt, risk_cls) = crate::agent::format_impact(&imp, st.lang.get());
                    (!txt.is_empty()).then(|| view! {
                        <div class=format!("agent-impact bundle {risk_cls}")>
                            {tr(st.lang.get(), "รวมทั้งหมด: ", "Combined: ")}{txt}
                        </div>
                    })
                }}
                <button class="btn small agent-all" on:click=move |_| {
                    // ทีละงานตามลำดับ (บางงานพึ่งงานก่อนหน้า)
                    let todo: Vec<usize> = batch();
                    for i in &todo { chat.set_card(key(*i), Card::Working); }
                    spawn_local(async move {
                        for i in todo {
                            let Some((a, payee)) = prepare(i) else { continue };
                            let ak = act_key(i);
                            let r = crate::agent::run_tracked(st, &ak, crate::agent_log::AgentSource::Chat, a, ask_open, payee).await;
                            chat.set_card(key(i), match r { Ok((msg, _)) => Card::Done(msg), Err(e) => Card::Failed(e) });
                        }
                    });
                }>{move || tr(st.lang.get(), "ยืนยันทั้งหมด", "Confirm all")}</button>
            </Show>
        </div>
    }
}

#[component]
pub fn AskPiggy() -> impl IntoView {
    let st = use_app();
    let chat = expect_context::<Chat>();
    let input = RwSignal::new(String::new());
    let thread = NodeRef::<leptos::html::Div>::new();

    // เติมข้อความตั้งต้นเมื่อผู้ใช้กด "💬 คุยต่อ" จากการ์ด Living AI หรือปุ่มบนแจ้งเตือน
    Effect::new(move |_| {
        if let Some(prefill) = st.ask_prefill.get() {
            input.set(prefill);
            st.ask_prefill.set(None);
        }
    });

    // มีข้อความใหม่ / มีคนกำลังพิมพ์ → เลื่อนลงล่างสุด (ยกเว้นกำลังเลื่อนขึ้นไปอ่านของเก่า แต่ถ้าเราเพิ่งส่งเองก็เลื่อนลง)
    let first_paint = StoredValue::new(true);
    Effect::new(move |_| {
        let mine = chat.msgs.with(|m| m.last().is_some_and(|x| x.me));
        chat.busy.get();
        chat.typing.get();
        let instant = first_paint.get_value();
        first_paint.set_value(false);
        set_timeout(move || {
            if let Some(el) = thread.try_get_untracked().flatten() {
                let away = (el.scroll_height() - el.scroll_top() - el.client_height()) > 160;
                if instant || mine || !away {
                    if instant || calm() {
                        el.set_scroll_top(el.scroll_height());
                    } else {
                        let o = web_sys::ScrollToOptions::new();
                        o.set_top(el.scroll_height() as f64);
                        o.set_behavior(web_sys::ScrollBehavior::Smooth);
                        el.scroll_to_with_scroll_to_options(&o);
                    }
                }
            }
        }, std::time::Duration::from_millis(40));
    });

    // โหลดประวัติแชตของบัญชีนี้ (ครั้งแรกที่เปิด / หลังสลับบัญชี)
    Effect::new(move |_| {
        if st.session.with(|s| s.is_some()) {
            chat.load(st);
        }
    });
    // พลังลูกแก้ววันนี้ (ใช้โควตา AI ไปเท่าไหร่): ถามตอนเปิดแชต และทุกครั้งที่แมวตอบเสร็จ
    // (busy กลับเป็น false) — ถามไม่สำเร็จก็คงค่าเดิมไว้ ไม่รบกวนการคุย
    let power = RwSignal::new(None::<crate::orb::Power>);
    // คำตอบล่าสุดของ AI มาจากลูกแก้วสำรองไหม — รู้แน่กว่าเซิร์ฟเวอร์ (คนละเครื่องอาจยังไม่เห็นว่าลูกหลักล่ม)
    // Some((true, เวลา)) = สำรอง, Some((false, เวลา)) = ลูกหลักตอบ, None = ยังไม่มีคำตอบจาก AI ในรอบนี้
    // เชื่อได้แค่ 30 นาที (เท่ากับที่เซิร์ฟเวอร์พักลูกหลัก) — เปิดแชตค้างไว้ข้ามคืน ลูกแก้วต้องไม่หลับค้างทั้งที่ลูกหลักตื่นแล้ว
    let via_backup = RwSignal::new(None::<(bool, f64)>);
    // ถามพลังใหม่ทุก 5 นาทีด้วย (นาฬิกาแอปเดินทุกนาที → ค่านี้เปลี่ยนทุก 5 นาที) ไม่ใช่แค่ตอนตอบเสร็จ
    let every5 = Memo::new(move |_| {
        st.clock.track();
        (js_sys::Date::now() / 300_000.0) as u64
    });
    Effect::new(move |_| {
        every5.track();
        let idle = !chat.busy.get();
        if idle && st.session.with(|s| s.is_some()) {
            spawn_local(async move {
                if let Ok(q) = api::ai_quota(st).await {
                    let vb = via_backup.try_get_untracked().flatten();
                    power.try_set(q.used.filter(|_| q.limit > 0.0).map(|used| crate::orb::Power {
                        used,
                        limit: q.limit,
                        backup: q.backup,
                        main_ok: match vb {
                            // เพิ่งได้คำตอบจากตัวสำรอง (ภายใน 30 นาที) = ลูกหลักใช้ไม่ได้อยู่ (แม้ตัวเลขจะยังไม่เต็ม)
                            Some((true, at)) if js_sys::Date::now() - at < 30.0 * 60_000.0 => Some(false),
                            _ => q.main.as_deref().and_then(|m| match m {
                                "ok" => Some(true),
                                "empty" => Some(false),
                                _ => None,
                            }),
                        },
                    }));
                }
            });
        }
    });
    // รูปที่แนบรอส่ง (data URL ที่ย่อแล้ว สูงสุด 4 รูปต่อข้อความ) + กำลังย่อรูปอยู่ไหม
    let photos = RwSignal::new(Vec::<String>::new());
    let shrinking = RwSignal::new(false);
    let pick_photo = move |e: leptos::ev::Event| {
        use wasm_bindgen::JsCast;
        let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let room = MAX_PHOTOS.saturating_sub(photos.with_untracked(|p| p.len()));
        let files: Vec<web_sys::File> = el.files().map(|f| (0..f.length()).filter_map(|i| f.get(i)).collect()).unwrap_or_default();
        el.set_value("");
        let l = st.lang.get_untracked();
        if files.len() > room {
            st.notify(match l {
                Lang::Th => format!("แนบได้สูงสุด {MAX_PHOTOS} รูปต่อข้อความนะคะ"),
                Lang::En => format!("Up to {MAX_PHOTOS} photos per message"),
            });
        }
        let files: Vec<web_sys::File> = files.into_iter().take(room).collect();
        if files.is_empty() {
            return;
        }
        shrinking.set(true);
        spawn_local(async move {
            // ทีละรูป: ด้านยาวสุด 1360 px คุณภาพ 0.86 → ตัวอักษรไทยบนสลิปคมชัดขึ้น (ย่ออัตโนมัติถ้าเกิน 1.6MB)
            for file in files {
                match crate::img::fit_jpeg(&file, 1360.0, 0.86).await {
                    Ok(url) if url.len() <= 2_000_000 => {
                        photos.try_update(|p| if p.len() < MAX_PHOTOS { p.push(url) });
                    }
                    _ => st.notify(tr(l, "มีรูปที่เปิดไม่ได้ ลองรูปอื่นนะคะ", "Couldn't open one of the photos")),
                }
            }
            shrinking.try_set(false);
        });
    };

    // คำที่กำลังพิมพ์หลัง @ (ยังไม่เว้นวรรค) → เปิดรายชื่อตัวละครให้เลือก
    let mention_q = Memo::new(move |_| {
        input.with(|t| {
            let at = t.rfind('@')?;
            let q = &t[at + 1..];
            (!q.ends_with(char::is_whitespace) && q.chars().count() <= piggy_core::discipline::MAX_BUDDY_NAME).then(|| q.to_lowercase())
        })
    });
    let submit = move |text: String| {
        if chat.busy.get_untracked() || shrinking.get_untracked() {
            return;
        }
        let text: String = text.trim().chars().take(300).collect();
        let images = photos.get_untracked();
        if text.is_empty() && images.is_empty() {
            return;
        }
        input.set(String::new());
        photos.set(vec![]);
        let l = st.lang.get_untracked();
        // บทสนทนา 8 ข้อความล่าสุด (ฟองทีมรอบเดียวกันนับเป็น 1) พร้อมผลของการ์ดยืนยัน ให้ AI จำบริบทได้ต่อเนื่อง
        // (ประวัติที่เก็บไว้ดูในแอปไม่เสียโควตา — เสียตอนส่งไปให้ AI อ่านเป็นบริบท จึงส่งแค่ท้ายๆ ย่อให้สั้น
        // และไม่ส่งฟองแจ้งข้อผิดพลาดของแมว เช่น "โควตาหมด" ที่ไม่มีประโยชน์ต่อคำตอบ)
        let cards = chat.cards.get_untracked();
        let history: Vec<serde_json::Value> = chat.msgs.with_untracked(|m| {
            let kept: Vec<serde_json::Value> = m.iter().rev().filter(|m| m.me || !m.model.is_empty() || m.mood != "sad").take(20).collect::<Vec<_>>().into_iter().rev().map(|m| {
                let outcomes = if m.me { String::new() } else { action_outcomes(m.id, &m.actions, &cards, l) };
                let text_limit = if outcomes.is_empty() { 300 } else { 240 };
                let mut t: String = plain(&m.text).chars().take(text_limit).collect();
                if m.me && (!m.images.is_empty() || m.model == "photo") {
                    t = match &m.photo_note {
                        Some(n) => match l {
                            Lang::Th => format!("[ส่งรูป: {}] {t}", n.chars().take(300).collect::<String>()),
                            Lang::En => format!("[sent photo: {}] {t}", n.chars().take(300).collect::<String>()),
                        },
                        None => tr(l, "[ส่งรูป] ", "[sent photo] ").to_string() + &t,
                    };
                }
                if !m.me && !m.who.is_empty() && m.who != "cat" {
                    t = format!("[{}] {t}", m.who);
                }
                if !outcomes.is_empty() {
                    if !t.is_empty() { t.push('\n'); }
                    t.push_str(&outcomes);
                }
                serde_json::json!({ "role": if m.me { "user" } else { "assistant" }, "text": t })
            }).collect();
            // ฟองของทีมที่ตอบรอบเดียวกันรวมเป็นข้อความเดียว — AI จะเห็นว่าใครพูดอะไรต่อกัน (และไม่กินโควตาประวัติ)
            let mut merged: Vec<serde_json::Value> = vec![];
            for v in kept {
                let same = merged.last().is_some_and(|p| p["role"] == "assistant" && v["role"] == "assistant");
                if same {
                    let p = merged.last_mut().unwrap();
                    let joined = format!("{}\n{}", p["text"].as_str().unwrap_or(""), v["text"].as_str().unwrap_or(""));
                    p["text"] = serde_json::Value::String(joined);
                } else {
                    merged.push(v);
                }
            }
            let n = merged.len();
            merged.into_iter().skip(n.saturating_sub(8)).collect()
        });
        // @ตัวละคร → คุยกับตัวนั้นตรงๆ / ตัวละครกดรีแอ็กชันข้อความเรา (กฎในเครื่อง ไม่ใช้ AI)
        let speaker = mention(st, &text).filter(|w| *w != Who::Cat);
        let persona = st.profile.with_untracked(|p| persona_meta(p.as_ref().and_then(|p| p.discipline.cat_persona.as_deref())).id);
        let mut me = Msg::user(text.clone(), images.clone());
        me.reaction = react(st, &text, images.len()).map(|(w, e)| (w.key().to_string(), e.to_string()));
        chat.push(me);
        chat.busy.set(true);
        let mut work = plan_work(st, &text, images.len(), speaker, l);
        work.backup = !(images.is_empty() && piggy_core::meals::is_request(&text)) && power.get_untracked().is_some_and(|p| p.main_ok == Some(false));
        chat.work.set(Some(work));
        let owner = st.session.get_untracked().and_then(|s| piggy_core::jwt::claims(&s.access_token).map(|c| c.sub));
        spawn_local(async move {
            // 1) คำถามที่คิดเลขเองได้แน่ๆ — ตอบในเครื่องเลย ไม่ให้ AI ตีความตัวเลข (มีรูปแนบ / เรียก @ = ให้ AI ตอบ)
            let has_photos = !images.is_empty();
            let meal_request = !has_photos && piggy_core::meals::is_request(&text);
            let purchase = if meal_request || has_photos || speaker.is_some() { None } else { ask::purchase_amount(&text).and_then(|a| purchase_answer(st, a, l)) };
            let is_purchase = purchase.is_some();
            let fixed = if meal_request || has_photos || speaker.is_some() {
                None
            } else {
                purchase.or_else(|| ask::spend_rate(&text).and_then(|r| rate_answer(st, r, l)))
            };
            let is_fixed = fixed.is_some();
            let local_mood = fixed.as_ref().map(|p| p.1);
            let fixed = fixed.map(|p| p.0);
            let intent = if meal_request || fixed.is_some() || has_photos {
                None
            } else {
                ask::quick(&text)
            };
            // 2) คิดเลขในเครื่อง (ถ้าทำได้)
            let local = fixed.or_else(|| intent.and_then(|i| local_answer(st, &i, l)));
            // 3) ให้ AI เล่า
            let mut facts = if meal_request { String::new() } else { build_facts(st, l) };
            if let Some(a) = &local {
                facts.push_str("\nCOMPUTED_FOR_THIS_QUESTION:\n");
                facts.push_str(&plain(&a.lines.join("\n")));
            }
            // ถามถึงวัน/เดือน/ปีที่ระบุ: ใช้แฟ้มของคุณฮูกคิดยอดของช่วงนั้นให้แม่นๆ
            let today = st.clock.get_untracked().today;
            if let Some(span) = piggy_core::lookup::parse(&text, today) {
                let r = st.txs.with_untracked(|t| piggy_core::lookup::report(t, span, today));
                let tops: Vec<String> = r.top.iter().map(|(c, a)| format!("{}={:.0}", piggy_core::lookup::cat_label(c, l == Lang::Th), a)).collect();
                facts.push_str(&format!(
                    "\nCOMPUTED_FOR_THIS_QUESTION (period {} to {}): spent={:.2} income={:.2} entries={} avg_per_day={:.2} top_categories: {}",
                    r.from, r.to, r.spent, r.income, r.count, r.per_day, tops.join(", ")
                ));
            }
            let lang = if l == Lang::Th { "th" } else { "en" };
            let alive = move || {
                let current = st.session.get_untracked().and_then(|s| piggy_core::jwt::claims(&s.access_token).map(|c| c.sub));
                owner == current && owner.is_some()
            };
            // ซื้อได้ไหม / ใช้วันละเท่านี้อยู่ได้ถึงไหน → แม่หมอตอบจากตัวเลขในเครื่องตรงๆ (ตัวเลขไม่เพี้ยน)
            if is_fixed {
                if let (Some(a), true) = (local, alive()) {
                    let verdict = plain(&a.lines.join("\n"));
                    let mut m = Msg::bot("cat", a.lines.join("\n"), local_mood.unwrap_or("thinking"));
                    (m.evidence, m.model) = (a.evidence, "local".into());
                    chat.push(m);
                    let theme_id = st.pack.get_untracked().id();
                    // เรื่องซื้อของ → เปิด "สภากระปุก" ให้ทีมออกความเห็นต่อ (คำตัดสินยังเป็นของแอป ทีมแค่เสริม)
                    if is_purchase {
                        chat.work.set(Some(council_work(l)));
                        let body = serde_json::json!({
                            "question": text, "lang": lang, "facts": facts, "history": history,
                            "today": today.to_string(), "council": verdict, "persona": persona, "theme": theme_id,
                        });
                        if let Ok(r) = api::chat(st, &body).await {
                            if alive() {
                                for t in r.turns.into_iter().filter(|t| t.who != "cat" && !t.text.trim().is_empty()) {
                                    chat.push(Msg::bot(&t.who, t.text, &t.mood));
                                }
                            }
                        }
                    }
                }
                chat.work.set(None);
                chat.busy.try_set(false);
                return;
            }
            let theme_id = st.pack.get_untracked().id();
            let mut body = serde_json::json!({
                "question": text, "lang": lang, "facts": facts, "history": history, "today": today.to_string(), "persona": persona, "theme": theme_id,
            });
            if has_photos {
                body["images"] = serde_json::json!(images);
            }
            if let Some(w) = speaker {
                body["speaker"] = serde_json::json!(w.key());
            }
            let reply = api::chat(st, &body).await;
            drop(body);
            drop(images);
            // ระหว่างรอ ถ้าสลับบัญชี/ออกจากระบบ → ทิ้งคำตอบ
            if alive() {
                if let Ok(r) = &reply {
                    if let Some(n) = r.photo.clone().filter(|n| !n.trim().is_empty()) {
                        chat.note_photo(n);
                    }
                }
                chat.release_photos();
                match (reply, local) {
                    (Ok(r), a) => {
                        // แต่ละตัวพูดคนละฟอง — รายการประกอบอยู่ฟองแรก การ์ดงานกับป้ายโมเดลอยู่ฟองสุดท้าย
                        let main = speaker.map(|w| w.key()).unwrap_or("cat");
                        let mut turns: Vec<(String, String, String)> = r.turns.into_iter().filter(|t| !t.text.trim().is_empty()).map(|t| (t.who, t.mood, t.text)).collect();
                        if turns.is_empty() {
                            let text = if r.reply.trim().is_empty() && !r.actions.is_empty() {
                                tr(l, "ได้เลยค่ะ เหมียวเตรียมไว้ให้แล้ว กดยืนยันได้เลย", "Done — confirm below.").to_string()
                            } else {
                                r.reply
                            };
                            turns.push((main.to_string(), r.mood.unwrap_or_else(|| "neutral".into()), text));
                        }
                        let n = turns.len();
                        let mut evidence = a.map(|a| a.evidence).unwrap_or_default();
                        let (mut actions, model, mut sources, mut slips) = (r.actions, r.model, r.sources, r.slips);
                        // ใครตอบ: ลูกแก้วสำรอง → ลูกแก้วบนหัวแชตเปลี่ยนเป็น "ใช้สำรอง" ทันที (ถามพลังใหม่หลังตอบเสร็จ)
                        via_backup.set(Some((model == "backup", js_sys::Date::now())));
                        // ทีมทยอยพูดทีละฟอง: ฟองแรกขึ้นทันที ตัวถัดไปโชว์ "กำลังพิมพ์…" ก่อน
                        // (นานตามความยาวข้อความ 0.7–1.5 วินาที) เหมือนแชตกลุ่มจริง
                        chat.work.set(None);
                        let calm = calm();
                        for (i, (who, mood, text)) in turns.into_iter().enumerate() {
                            if i > 0 && !calm {
                                chat.typing.try_set(Some(Who::from_key(&who).unwrap_or(Who::Cat)));
                                sleep((180 + text.chars().count() as i32 * 4).clamp(250, 600)).await;
                                chat.typing.try_set(None);
                                if !alive() {
                                    break;
                                }
                            }
                            let mut m = Msg::bot(&who, text, &mood);
                            m.evidence = std::mem::take(&mut evidence);
                            if i + 1 == n {
                                m.sources = std::mem::take(&mut sources);
                                m.actions = std::mem::take(&mut actions);
                                m.slips = std::mem::take(&mut slips);
                                m.model = model.clone();
                            }
                            chat.push(m);
                        }
                    }
                    // 4) AI ใช้ไม่ได้ แต่คิดเลขได้ → ตอบตัวเลขตรงๆ
                    (Err(_), Some(a)) => {
                        let mut m = Msg::bot("cat", a.lines.join("\n"), local_mood.unwrap_or("thinking"));
                        (m.evidence, m.model) = (a.evidence, "local".into());
                        chat.push(m);
                    }
                    (Err(e), None) => {
                        let msg = if e == "ai_quota" {
                            tr(l, "โควตา AI วันนี้หมดแล้ว 🔮 กลับมาใหม่ 7 โมงเช้า (ยังถาม \"ซื้อ X บาทพอไหม\" หรือ \"ใช้วันละ X อยู่ได้กี่วัน\" ได้ปกตินะ)", "AI quota used up for today 🔮 Back at 7 AM Thai time (\"Can I afford X?\" and \"How long will X/day last?\" still work).")
                        } else if e == "context_unavailable" {
                            tr(l, "ตอนนี้โหลดข้อมูลบัญชีไม่สำเร็จ จึงยังตอบจากประวัติไม่ได้ กรุณาลองใหม่ค่ะ", "Your account data could not be loaded. Please try again.")
                        } else if e == "offline" {
                            tr(l, "ตอนนี้ไม่มีเน็ตค่ะ ต่อเน็ตแล้วถามใหม่ได้เลย (คำถามตัวอย่างด้านล่างบางข้อใช้ได้แม้ออฟไลน์)", "You're offline — reconnect and ask again.")
                        } else {
                            tr(l, "ตอนนี้เหมียวติดต่อ AI ไม่ได้ ลองใหม่อีกครั้ง หรือกดคำถามตัวอย่างด้านล่างได้เลย (ใช้ได้แม้ไม่มี AI)", "I can't reach the AI right now. Try again, or tap an example below (those work without AI).")
                        };
                        chat.push(Msg::bot("cat", msg.to_string(), "sad"));
                    }
                }
            }
            chat.work.set(None);
            chat.busy.try_set(false);
        });
    };

    let samples = if st.pack.get_untracked().is_pokemon() {
        [
            ("มีงบอาหาร 100 บาท ช่วยจัด 3 มื้อให้พอ 1 วันหน่อย", "Plan three meals for one day on a budget of 100 baht"),
            ("เงินจะพอใช้ถึงวันไหน?", "How long will my money last?"),
            ("ถ้าใช้วันละ 150 จะอยู่ได้ถึงวันไหน?", "If I spend 150 a day, how long will it last?"),
            ("ถ้าซื้อของ 1,500 บาทวันนี้ จะพอไหม?", "Can I afford a 1,500 baht buy today?"),
            ("จดข้าวมันไก่ 50 บาท", "Log chicken rice 50 baht"),
            ("ตั้งงบวันละ 300 บาท", "Set my daily budget to 300"),
            ("ทำไมอาทิตย์นี้ใช้เยอะขึ้น?", "Why did spending change this week?"),
            ("เดือนนี้ซื้อกาแฟไปเท่าไหร่?", "How much did I spend on coffee this month?"),
            ("ช่วยแนะนำวิธีประหยัดที่เหมาะกับเราหน่อย", "Suggest saving tips that fit my habits"),
            ("@โรวเล็ต เดือนนี้ใช้อะไรไปบ้าง", "@Rowlet what did I spend on this month?"),
            ("@การ์ดี ช่วยคุมงบให้หน่อย", "@Growlithe help me stick to my budget"),
        ]
    } else {
        [
            ("มีงบอาหาร 100 บาท ช่วยจัด 3 มื้อให้พอ 1 วันหน่อย", "Plan three meals for one day on a budget of 100 baht"),
            ("เงินจะพอใช้ถึงวันไหน?", "How long will my money last?"),
            ("ถ้าใช้วันละ 150 จะอยู่ได้ถึงวันไหน?", "If I spend 150 a day, how long will it last?"),
            ("ถ้าซื้อของ 1,500 บาทวันนี้ จะพอไหม?", "Can I afford a 1,500 baht buy today?"),
            ("จดข้าวมันไก่ 50 บาท", "Log chicken rice 50 baht"),
            ("ตั้งงบวันละ 300 บาท", "Set my daily budget to 300"),
            ("ทำไมอาทิตย์นี้ใช้เยอะขึ้น?", "Why did spending change this week?"),
            ("เดือนนี้ซื้อกาแฟไปเท่าไหร่?", "How much did I spend on coffee this month?"),
            ("ช่วยแนะนำวิธีประหยัดที่เหมาะกับเราหน่อย", "Suggest saving tips that fit my habits"),
            ("@คุณฮูก เดือนนี้ใช้อะไรไปบ้าง", "@Hoot what did I spend on this month?"),
            ("@โค้ชชิบะ ช่วยคุมงบให้หน่อย", "@Shiba help me stick to my budget"),
        ]
    };
    // ── หน้าแชต ──
    let close = crate::cast::chat_closer();
    // ปัดหัวแชตลงเพื่อปิด (มือถือ): ระยะที่ลากอยู่ → ขยับทั้งหน้าตามนิ้ว ปล่อยเกิน 110px = ปิด
    let drag = RwSignal::new(0.0_f64);
    let drag_from = StoredValue::new(None::<f64>);
    let touch_y = |ev: &leptos::ev::TouchEvent| ev.touches().get(0).map(|t| t.client_y() as f64);
    // เมนู ⋯ + พื้นหลังแชต (chatbg.rs จำไว้ในเครื่อง)
    let menu = RwSignal::new(false);
    let initial_bg = {
        let saved = crate::chatbg::load_for(st.pack.get_untracked());
        if crate::chatbg::is_pokemon_bg(saved) && !st.owns_pack(crate::pack::ThemePack::Pokemon) {
            "notebook"
        } else {
            saved
        }
    };
    let bg = RwSignal::new(initial_bg);
    Effect::new(move |_| {
        let pack = st.pack.get();
        if crate::chatbg::is_pokemon_bg(bg.get_untracked()) && !st.owns_pack(crate::pack::ThemePack::Pokemon) {
            bg.set("notebook");
        } else if !crate::chatbg::has_saved() {
            bg.set(crate::chatbg::load_for(pack));
        }
    });
    let bg_open = RwSignal::new(false);
    let persona_open = RwSignal::new(false);
    let friends_open = RwSignal::new(false);
    let composer = NodeRef::<leptos::html::Textarea>::new();
    // ข้อความร่างที่ส่งมาจากหน้าอื่น (เช่น Wishlist) → ใส่ลงช่องพิมพ์และโฟกัสให้พร้อมส่ง
    Effect::new(move |_| {
        if let Some(d) = chat.draft.get() {
            input.set(d);
            chat.draft.set(None);
            set_timeout(move || {
                if let Some(field) = composer.get_untracked() {
                    let _ = field.focus();
                }
            }, std::time::Duration::from_millis(60));
        }
    });
    // เลื่อนขึ้นไปอ่านข้อความเก่า → ไม่ดึงลงล่างเอง และโชว์ปุ่ม "ข้อความใหม่ ↓"
    let away = RwSignal::new(false);
    let to_bottom = move |smooth: bool| {
        if let Some(el) = thread.get_untracked() {
            if smooth {
                let o = web_sys::ScrollToOptions::new();
                o.set_top(el.scroll_height() as f64);
                o.set_behavior(web_sys::ScrollBehavior::Smooth);
                el.scroll_to_with_scroll_to_options(&o);
            } else {
                el.set_scroll_top(el.scroll_height());
            }
        }
    };
    // สถานะใต้ชื่อ: ใครกำลังพิมพ์ / ทีมกำลังคิด / พร้อมคุย
    let status = Memo::new(move |_| {
        let l = st.lang.get();
        if let Some(w) = chat.typing.get() {
            return (true, match l { Lang::Th => format!("{} กำลังพิมพ์…", w.display_name(st, l)), Lang::En => format!("{} is typing…", w.display_name(st, l)) });
        }
        if chat.busy.get() {
            return (true, tr(l, "ทีมกำลังคิด…", "The team is thinking…").to_string());
        }
        if st.pack.get().is_pokemon() {
            (false, tr(l, "ทีมโปเกม่อนพร้อมช่วยค่ะ ⚡", "Your Pokémon team is here ⚡").to_string())
        } else {
            (false, tr(l, "ทีมกระปุกพร้อมช่วยค่ะ", "Your piggy team is here").to_string())
        }
    });
    let nickname = StoredValue::new(st.profile.with_untracked(|p| p.as_ref().and_then(|p| p.nickname.clone()).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())));
    // การ์ดคำถามแนะนำตอนยังไม่ได้คุย (4 ข้อแรก) + ไอคอน
    let starters = [("🛒", 0usize), ("🔮", 1), ("🛍️", 3), ("✍️", 4)];
    view! {
        <section class="ask-piggy chat" aria-label=move || {
            let l = st.lang.get();
            format!("{}{}", tr(l, "คุยกับ", "Chat with "), Who::Cat.display_name(st, l))
        }
            class:dragging={move || drag.get() > 0.0}
            style=move || format!("--drag:{:.0}px", drag.get())>
            <crate::chatbg::ChatBg kind=bg/>
            <header class="chat-top"
                on:touchstart=move |ev| drag_from.set_value(touch_y(&ev))
                on:touchmove=move |ev| {
                    if let (Some(from), Some(y)) = (drag_from.get_value(), touch_y(&ev)) {
                        drag.set((y - from).max(0.0));
                    }
                }
                on:touchend=move |_| {
                    drag_from.set_value(None);
                    if drag.get_untracked() > 110.0 { close(); } else { drag.set(0.0); }
                }
                on:touchcancel=move |_| {
                    drag_from.set_value(None);
                    drag.set(0.0);
                }>
                <span class="chat-grip" aria-hidden="true"></span>
                <button type="button" class="chat-back" on:click=move |_| close() aria-label=move || tr(st.lang.get(), "ปิดแชต", "Close chat")>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d="M6 9.5l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
                </button>
                <span class="chat-ava">{move || sticker(Who::Cat, st.lang.get(), 44)}<i class="chat-online" aria-hidden="true"></i></span>
                <div class="chat-title">
                    <b class="hand">{move || Who::Cat.display_name(st, st.lang.get())}</b>
                    {move || {
                        let (busy, text) = status.get();
                        view! { <small class="chat-status" class:busy=busy>{text}{busy.then(|| view! { <i class="work-dots"><b></b><b></b><b></b></i> })}</small> }
                    }}
                </div>
                // ลูกแก้วพลัง (โควตา AI วันนี้) — แตะดูรายละเอียด (orb.rs)
                <crate::orb::PowerOrb st=st power=power/>
                <div class="chat-menu-wrap">
                    <button type="button" class="chat-menu-btn" aria-haspopup="menu" aria-expanded=move || menu.get().to_string()
                        aria-label=move || tr(st.lang.get(), "ตัวเลือกแชต", "Chat options") on:click=move |_| menu.update(|m| *m = !*m)>
                        <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><circle cx="5" cy="12" r="2.1" fill="currentColor"/><circle cx="12" cy="12" r="2.1" fill="currentColor"/><circle cx="19" cy="12" r="2.1" fill="currentColor"/></svg>
                    </button>
                    <Show when=move || menu.get()>
                        <div class="chat-menu-scrim" on:click=move |_| menu.set(false)></div>
                        <div class="chat-menu" role="menu">
                            <button type="button" role="menuitem" disabled=move || chat.msgs.with(|m| m.is_empty()) || chat.busy.get()
                                on:click=move |_| { chat.clear(); menu.set(false); }>
                                <span aria-hidden="true">"✨"</span>{move || tr(st.lang.get(), "เริ่มแชตใหม่", "New chat")}
                            </button>
                            <button type="button" role="menuitem" on:click=move |_| { menu.set(false); bg_open.set(true); }>
                                <span aria-hidden="true">"🎨"</span>{move || tr(st.lang.get(), "เปลี่ยนพื้นหลัง", "Change background")}
                                <small class="chat-menu-sub">{move || crate::chatbg::name(bg.get(), st.lang.get())}</small>
                            </button>
                            <button type="button" role="menuitem" on:click=move |_| { menu.set(false); persona_open.set(true); }>
                                <span aria-hidden="true">{move || active_persona(st).emoji}</span>
                                {move || if st.pack.get().is_pokemon() {
                                    tr(st.lang.get(), "นิสัยคู่หู (Nature)", "Partner Nature")
                                } else {
                                    tr(st.lang.get(), "นิสัยแม่หมอ", "Cat personality")
                                }}
                                <small class="chat-menu-sub">{move || { let p = active_persona(st); tr(st.lang.get(), p.short_th, p.short_en) }}</small>
                            </button>
                            <button type="button" role="menuitem" on:click=move |_| { menu.set(false); friends_open.set(true); }>
                                <span aria-hidden="true">"✏️"</span>{move || tr(st.lang.get(), "ตั้งชื่อเพื่อน", "Name your friends")}
                            </button>
                            <button type="button" role="menuitem" on:click=move |_| { menu.set(false); close(); }>
                                <span aria-hidden="true">"👋"</span>{move || tr(st.lang.get(), "ปิดแชต", "Close chat")}
                            </button>
                        </div>
                    </Show>
                </div>
            </header>
            <div class="chat-body">
            <div class="chat-thread" node_ref=thread aria-live="polite"
                on:scroll=move |_| {
                    if let Some(el) = thread.get_untracked() {
                        away.set((el.scroll_height() - el.scroll_top() - el.client_height()) > 160);
                    }
                }>
                // ยังไม่ได้คุย: แม่หมอโบกมือทักทาย + การ์ดคำถามแนะนำ
                <Show when=move || chat.msgs.with(|m| m.is_empty())>
                    <div class="chat-hello">
                        <span class="hello-cat">{move || crate::cast::sticker_anim_fixed(Who::Cat, st.lang.get(), 108, Some(crate::pack::PokeAnim::Hop))}</span>
                        <h4 class="hand">{move || {
                            let l = st.lang.get();
                            let is_poke = st.pack.get().is_pokemon();
                            match (nickname.get_value(), l, is_poke) {
                                (Some(n), Lang::Th, true) => format!("สวัสดีเทรนเนอร์ {n} ⚡"),
                                (Some(n), Lang::En, true) => format!("Hi Trainer {n} ⚡"),
                                (None, _, true) => tr(l, "สวัสดีเทรนเนอร์ ⚡", "Hi Trainer ⚡").to_string(),
                                (Some(n), Lang::Th, false) => format!("สวัสดีค่ะ คุณ{n} 🔮"),
                                (Some(n), Lang::En, false) => format!("Hi {n} 🔮"),
                                (None, _, false) => tr(l, "สวัสดีค่ะ 🔮", "Hi there 🔮").to_string(),
                            }
                        }}</h4>
                        <p>{move || tr(st.lang.get(),
                            "ถามเรื่องเงิน จดรายการ ตั้งงบ หรือส่งสลิปได้เลย",
                            "Ask about money, log entries, set budgets, or send slips.")}</p>
                        <div class="hello-grid">
                            {starters.into_iter().enumerate().map(|(k, (icon, i))| {
                                let (th, en) = samples[i];
                                view! {
                                    <button type="button" class="hello-card" style=format!("--k:{k}") disabled=move || chat.busy.get()
                                        on:click=move |_| submit(tr(st.lang.get_untracked(), th, en).into())>
                                        <span class="hello-ico" aria-hidden="true">{icon}</span>
                                        <span>{move || tr(st.lang.get(), th, en)}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                </Show>
                <For each=move || chat.msgs.get() key=|m| m.id children=|m| view! { <Bubble m=m/> }/>
                <WorkRow/>
                // ทีมทยอยพูด: ตัวถัดไปกำลังพิมพ์
                {move || chat.typing.get().map(|w| view! {
                    <div class=format!("chat-row typing-row who-{}", w.key())>
                        <span class="chat-face">{sticker(w, st.lang.get_untracked(), 36)}</span>
                        <div class="chat-bubble typing" aria-label=move || tr(st.lang.get(), "กำลังพิมพ์", "typing")><i></i><i></i><i></i></div>
                    </div>
                })}
            </div>
            <Show when=move || away.get()>
                <button type="button" class="chat-jump" on:click=move |_| to_bottom(true) aria-label=move || tr(st.lang.get(), "ไปข้อความล่าสุด", "Jump to latest")>
                    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path d="M12 5v13M6 12l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
                </button>
            </Show>
            </div>
            <div class="chat-dock">
            <div class="chat-shortcuts" aria-label=move || tr(st.lang.get(), "ทางลัดแชต", "Chat shortcuts")>
                <button type="button" disabled=move || chat.busy.get() || input.with(|q| !q.trim().is_empty()) || photos.with(|p| !p.is_empty()) on:click=move |_| {
                    let (th, en) = samples[0];
                    input.set(tr(st.lang.get_untracked(), th, en).into());
                    if let Some(field) = composer.get_untracked() { let _ = field.focus(); }
                }>{move || tr(st.lang.get(), "🛒 จัดมื้อประหยัด", "🛒 Plan cheap meals")}</button>
                <button type="button" disabled=move || chat.busy.get() on:click=move |_| {
                    input.update(|q| {
                        if !q.is_empty() && !q.ends_with(char::is_whitespace) { q.push(' '); }
                        q.push('@');
                    });
                    if let Some(field) = composer.get_untracked() { let _ = field.focus(); }
                }>{move || tr(st.lang.get(), "@ เรียกเพื่อน", "@ Pick a friend")}</button>
                <button type="button" class:persona-on=move || active_persona(st).id != "auto"
                    on:click=move |_| persona_open.set(true)>
                    {move || {
                        let p = active_persona(st);
                        let l = st.lang.get();
                        if p.id == "auto" {
                            format!("🎭 {}", tr(l, "นิสัยแมว", "Cat vibe"))
                        } else {
                            format!("{} {}", p.emoji, tr(l, p.short_th, p.short_en))
                        }
                    }}
                </button>
            </div>
            <Show when=move || chat.msgs.with(|m| !m.is_empty()) && input.with(|t| t.is_empty()) && photos.with(|p| p.is_empty())>
                <div class="chat-chips">{samples.into_iter().map(|(th, en)| view! {
                    <button disabled=move || chat.busy.get() on:click=move |_| submit(tr(st.lang.get_untracked(), th, en).into())>{move || tr(st.lang.get(), th, en)}</button>
                }).collect_view()}</div>
            </Show>
            <Show when=move || photos.with(|p| !p.is_empty()) || shrinking.get()>
                <div class="chat-attach">
                    <div class="chat-attach-strip">
                        {move || photos.get().into_iter().enumerate().map(|(i, src)| view! {
                            <span class="chat-attach-item">
                                <img src=src alt=""/>
                                <button type="button" class="chat-attach-x" aria-label=move || tr(st.lang.get(), "เอารูปนี้ออก", "Remove this photo")
                                    on:click=move |_| photos.update(|p| { if i < p.len() { p.remove(i); } })>"✕"</button>
                            </span>
                        }).collect_view()}
                        <Show when=move || shrinking.get()>
                            <span class="chat-attach-wait">{move || tr(st.lang.get(), "กำลังย่อรูป…", "Preparing…")}</span>
                        </Show>
                        <Show when=move || !shrinking.get() && photos.with(|p| !p.is_empty() && p.len() < MAX_PHOTOS)>
                            <label class="chat-attach-more" aria-label=move || tr(st.lang.get(), "เพิ่มรูป", "Add photo")>
                                <input type="file" accept="image/*" multiple hidden on:change=pick_photo/>"+"
                            </label>
                        </Show>
                    </div>
                    <span class="chat-attach-hint">{move || {
                        let n = photos.with(|p| p.len());
                        match st.lang.get() {
                            Lang::Th => format!("{n}/{MAX_PHOTOS} รูป — ส่งให้เช็กสลิป/ใบเสร็จ"),
                            Lang::En => format!("{n}/{MAX_PHOTOS} photos — send to check slips/receipts"),
                        }
                    }}</span>
                </div>
            </Show>
            // พิมพ์ @ → เลือกตัวละครที่จะคุยด้วย
            {move || mention_q.get().map(|q| {
                let l = st.lang.get();
                let list: Vec<Who> = crate::cast::TEAM.into_iter().filter(|w| q.is_empty()
                    || w.display_name(st, l).to_lowercase().starts_with(&q)
                    || w.all_aliases().any(|a| a.to_lowercase().starts_with(&q))).collect();
                (!list.is_empty()).then(|| view! {
                    <div class="mention-pop" role="listbox" aria-label=tr(l, "เลือกตัวละคร", "Pick a character")>
                        {list.into_iter().map(|w| view! {
                            <button type="button" role="option" on:click=move |_| {
                                let name = w.display_name(st, st.lang.get_untracked());
                                input.update(|t| {
                                    if let Some(at) = t.rfind('@') {
                                        t.truncate(at);
                                    }
                                    t.push_str(&format!("@{name} "));
                                });
                                if let Some(field) = composer.get_untracked() { let _ = field.focus(); }
                            }>
                                {sticker(w, l, 30)}
                                <span><b>{w.display_name(st, l)}</b><small>{w.display_role(st, l)}</small></span>
                            </button>
                        }).collect_view()}
                    </div>
                })
            })}
            <form class="chat-input" on:submit=move |ev| { ev.prevent_default(); submit(input.get_untracked()); }>
                <label class="chat-cam" class:busy=move || shrinking.get() aria-label=move || tr(st.lang.get(), "แนบรูป", "Attach photo")>
                    <input type="file" accept="image/*" multiple hidden on:change=pick_photo/>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.5" fill="none" stroke="currentColor" stroke-width="2"/></svg>
                </label>
                <textarea rows="1" maxlength="300" enterkeyhint="send" node_ref=composer
                    aria-label=move || tr(st.lang.get(), "พิมพ์คำถาม", "Type a question")
                    prop:value=move || input.get()
                    on:input=move |ev| input.set(event_target_value(&ev))
                    // Enter = ส่ง, Shift+Enter = ขึ้นบรรทัดใหม่
                    on:keydown=move |ev| { if ev.key() == "Enter" && !ev.shift_key() && !ev.is_composing() { ev.prevent_default(); submit(input.get_untracked()); } }
                    placeholder=move || if photos.with(|p| !p.is_empty()) { tr(st.lang.get(), "ถามเกี่ยวกับรูปนี้ (หรือส่งเลย)…", "Ask about this photo (or just send)…") } else { tr(st.lang.get(), "สั่งหรือถามได้เลย เช่น \"จดกาแฟ 60\"…", "Ask or tell me, e.g. \"log coffee 60\"…") }></textarea>
                <button class="chat-send" type="submit" disabled=move || chat.busy.get() || shrinking.get() || (input.get().trim().is_empty() && photos.with(|p| p.is_empty()))
                    aria-label=move || tr(st.lang.get(), "ส่ง", "Send")>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d="M12 19V6M6 11.5l6-6 6 6" fill="none" stroke="currentColor" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/></svg>
                </button>
            </form>
            </div>
            <Show when=move || bg_open.get()>
                <crate::chatbg::BgPicker lang=Signal::derive(move || st.lang.get()) current=bg open=bg_open/>
            </Show>
            <Show when=move || persona_open.get()>
                <CatPersonaSheet open=persona_open/>
            </Show>
            <Show when=move || friends_open.get()>
                <FriendNames open=friends_open/>
            </Show>
        </section>
    }
}

#[component]
fn CatPersonaSheet(open: RwSignal<bool>) -> impl IntoView {
    let st = use_app();
    let close = move || if !st.preferences_saving.get_untracked() { open.set(false); };
    let pick = move |p: &'static PersonaMeta| {
        if st.preferences_saving.get_untracked() || active_persona(st).id == p.id {
            return;
        }
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match st.save_preferences(move |d| {
                d.cat_persona = (p.id != "auto").then(|| p.id.to_string());
            }).await {
                Ok(()) => {
                    let msg = match l {
                        Lang::Th => format!("{} เปลี่ยนเป็น \"{}\"", p.emoji, p.name_th),
                        Lang::En => format!("{} Switched to \"{}\"", p.emoji, p.name_en),
                    };
                    st.notify(msg);
                }
                Err(e) => st.notify(e),
            }
        });
    };
    view! {
        <div class="bg-scrim" on:click=move |_| close()></div>
        <section class="bg-sheet persona-sheet" role="dialog" aria-modal="true" aria-labelledby="persona-sheet-title"
            on:keydown=move |e| { if e.key() == "Escape" { e.stop_propagation(); close(); } }>
            <div class="bg-sheet-head">
                <b id="persona-sheet-title" class="hand">{move || if st.pack.get().is_pokemon() {
                    tr(st.lang.get(), "นิสัยคู่หู (Nature)", "Partner Nature")
                } else {
                    tr(st.lang.get(), "นิสัยแม่หมอ", "Cat personality")
                }}</b>
                <button type="button" class="bg-done" disabled=move || st.preferences_saving.get() on:click=move |_| close()>
                    {move || tr(st.lang.get(), "เสร็จ", "Done")}
                </button>
            </div>
            <div class="persona-grid">
                {CAT_PERSONAS_UI.iter().map(|p| view! {
                    <button type="button" class="persona-tile" class:on=move || active_persona(st).id == p.id
                        disabled=move || st.preferences_saving.get()
                        aria-pressed=move || (active_persona(st).id == p.id).to_string()
                        on:click=move |_| pick(p)>
                        <span class="persona-top">
                            <span aria-hidden="true">{p.emoji}</span>
                            <b>{move || tr(st.lang.get(), p.name_th, p.name_en)}</b>
                        </span>
                        <small class="persona-desc">{move || tr(st.lang.get(), p.desc_th, p.desc_en)}</small>
                        <small class="persona-sample">{move || tr(st.lang.get(), p.sample_th, p.sample_en)}</small>
                    </button>
                }).collect_view()}
            </div>
        </section>
    }
}

#[component]
fn FriendNames(open: RwSignal<bool>) -> impl IntoView {
    use piggy_core::discipline::{valid_buddy_name, MAX_BUDDY_NAME};
    let st = use_app();
    let selected = RwSignal::new(Who::Cat);
    let draft = RwSignal::new(None::<String>);
    let field_value = move || draft.get().or_else(|| selected.get().custom_name(st)).unwrap_or_default();
    let close = move || if !st.preferences_saving.get_untracked() { open.set(false); };
    let save = move |name: Option<String>| {
        let who = selected.get_untracked();
        let l = st.lang.get_untracked();
        if let Some(name) = &name {
            if !valid_buddy_name(name) {
                st.notify(tr(l, "ใช้ชื่อ 1–24 ตัวอักษร และเว้นเครื่องหมาย @ ไว้เรียกเพื่อน", "Use 1–24 characters and leave out @"));
                return;
            }
            let lower = name.to_lowercase();
            if crate::cast::TEAM.into_iter().any(|w| w != who && (
                w.custom_name(st).is_some_and(|name| name.to_lowercase() == lower)
                    || [w.name(Lang::Th), w.name(Lang::En)].into_iter().chain(w.all_aliases()).any(|a| a.to_lowercase() == lower)
            )) {
                st.notify(tr(l, "ชื่อนี้มีเพื่อนใช้อยู่แล้ว", "A friend already uses that name"));
                return;
            }
        }
        spawn_local(async move {
            match st.save_preferences(move |d| {
                if let Some(name) = &name {
                    d.buddy_names.insert(who.key().into(), name.clone());
                } else {
                    d.buddy_names.remove(who.key());
                }
            }).await {
                Ok(()) => {
                    draft.try_set(None);
                    st.notify(tr(l, "บันทึกชื่อเพื่อนแล้ว", "Friend name saved"));
                }
                Err(e) => st.notify(e),
            }
        });
    };
    view! {
        <div class="bg-scrim" on:click=move |_| close()></div>
        <section class="bg-sheet friend-sheet" role="dialog" aria-modal="true" aria-labelledby="friend-sheet-title"
            on:keydown=move |e| { if e.key() == "Escape" { e.stop_propagation(); close(); } }>
            <div class="bg-sheet-head">
                <b id="friend-sheet-title" class="hand">{move || tr(st.lang.get(), "ตั้งชื่อเพื่อน", "Name your friends")}</b>
                <button type="button" class="bg-done" disabled=move || st.preferences_saving.get() on:click=move |_| close()>
                    {move || tr(st.lang.get(), "เสร็จ", "Done")}
                </button>
            </div>
            <div class="friend-grid">
                {crate::cast::TEAM.into_iter().map(|who| view! {
                    <button type="button" class="friend-tile" class:on=move || selected.get() == who
                        disabled=move || st.preferences_saving.get() aria-pressed=move || (selected.get() == who).to_string()
                        on:click=move |_| { draft.set(None); selected.set(who); }>
                        <span aria-hidden="true">{move || sticker(who, st.lang.get(), 38)}</span>
                        <b>{move || who.display_name(st, st.lang.get())}</b>
                    </button>
                }).collect_view()}
            </div>
            <form class="friend-form" on:submit=move |e| {
                e.prevent_default();
                let name = field_value().trim().to_string();
                save((!name.is_empty()).then_some(name));
            }>
                <label>
                    <span>{move || format!("{} · {}", tr(st.lang.get(), "ชื่อเพื่อน", "Friend name"), selected.get().display_role(st, st.lang.get()))}</span>
                    <input type="text" maxlength=MAX_BUDDY_NAME inputmode="text" autocomplete="off"
                        disabled=move || st.preferences_saving.get()
                        placeholder=move || {
                            let l = st.lang.get();
                            if st.pack.get().is_pokemon() { crate::pack::poke_name(selected.get(), l) } else { selected.get().name(l) }
                        }
                        prop:value=field_value on:input=move |e| draft.set(Some(event_target_value(&e)))/>
                </label>
                <button type="submit" class="btn primary" disabled=move || st.preferences_saving.get()>
                    {move || tr(st.lang.get(), "บันทึกชื่อ", "Save name")}
                </button>
            </form>
            <Show when=move || selected.get().custom_name(st).is_some()>
                <button type="button" class="link small" disabled=move || st.preferences_saving.get() on:click=move |_| save(None)>
                    {move || tr(st.lang.get(), "ใช้ชื่อเดิม", "Restore default name")}
                </button>
            </Show>
        </section>
    }
}

#[cfg(test)]
mod chat_safety_tests {
    use super::*;
    fn saved(id: Option<usize>) -> Saved {
        Saved { id, sources: vec![], me: false, text: "test".into(), mood: "neutral".into(), at: 0.0,
            actions: vec![Action::DeleteLastTx], model: String::new(), had_image: false,
            photo_note: None, who: "cat".into(), reaction: None, slips: vec![] }
    }
    #[test]
    fn completed_action_stays_completed_after_trimming_and_reload() {
        let mut s = SavedChat { msgs: (1..=60).map(|id| saved(Some(id))).collect(),
            cards: HashMap::from([("60:0".into(), Card::Done("done".into())), ("0:0".into(), Card::Cancelled)]) };
        restore_cards(&mut s);
        let mut loaded: SavedChat = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        restore_cards(&mut loaded);
        assert_eq!(loaded.msgs.last().unwrap().id, Some(60));
        assert_eq!(loaded.cards.get("60:0"), Some(&Card::Done("done".into())));
        assert!(!loaded.cards.contains_key("0:0"));
    }
    #[test]
    fn legacy_and_interrupted_writes_cannot_be_retried() {
        let mut s = SavedChat { msgs: vec![saved(None), saved(Some(61))],
            cards: HashMap::from([("61:0".into(), Card::Working)]) };
        restore_cards(&mut s);
        assert_eq!(s.cards.get("0:0"), Some(&Card::Interrupted));
        assert_eq!(s.cards.get("61:0"), Some(&Card::Interrupted));
    }
    #[test]
    fn photos_are_released_without_losing_the_summary() {
        let mut m = Msg::user("photo".into(), vec!["data:image/jpeg;base64,private".into()]);
        m.photo_note = Some("receipt 35 baht".into());
        let mut msgs = vec![m];
        clear_photos(&mut msgs);
        assert!(msgs[0].images.is_empty());
        assert_eq!(msgs[0].model, "photo");
        assert_eq!(msgs[0].photo_note.as_deref(), Some("receipt 35 baht"));
    }
    #[test]
    fn formats_action_card_outcomes_for_history() {
        let actions = vec![
            Action::SetDailyBudget { amount: Some(150.0) },
            Action::DeleteLastTx,
            Action::AddTx { kind: Kind::Expense, amount: 45.0, category: "drink".into(), note: None, date: None },
            Action::SetTheme { theme: "dark".into() },
        ];
        let cards = HashMap::from([
            ("7:0".into(), Card::Done("เรียบร้อย".into())),
            ("7:1".into(), Card::Cancelled),
            ("7:3".into(), Card::Failed("err".into())),
        ]);
        let th = action_outcomes(7, &actions, &cards, Lang::Th);
        assert!(th.contains("[ยืนยันแล้ว: ตั้งงบวันละ ฿150]"), "{th}");
        assert!(th.contains("[ยกเลิก: ลบรายการล่าสุดที่จดไว้]"), "{th}");
        assert!(th.contains("[รอยืนยัน:"), "{th}");
        let en = action_outcomes(7, &actions, &cards, Lang::En);
        assert!(en.contains("[confirmed: Set daily budget to ฿150]"), "{en}");
        assert!(en.contains("[cancelled: Delete the latest entry]"), "{en}");
        assert!(en.contains("[failed: Switch to dark theme]"), "{en}");
    }
    #[test]
    fn persona_meta_maps_every_valid_id_and_falls_back_to_auto() {
        for id in piggy_core::discipline::CAT_PERSONAS {
            let m = super::persona_meta(Some(id));
            assert_eq!(m.id, id);
            assert!(!m.name_th.is_empty() && !m.name_en.is_empty());
        }
        assert_eq!(super::persona_meta(None).id, "auto");
        assert_eq!(super::persona_meta(Some("unknown")).id, "auto");
    }
}
