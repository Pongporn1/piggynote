//! ความฉลาดเสริมฝั่งเครื่อง: จำคำทายไว้ตรวจย้อนหลัง, จำแผนโค้ชไว้ดูว่าทำได้จริงไหม,
//! ถามวันที่ว่าง ("ไม่ได้ใช้เงิน" หรือ "ลืมจด"), และปุ่มเดาใจในหน้าจด
//!
//! ทุกอย่างเก็บใน localStorage ของเครื่องนี้ (ไม่ส่งขึ้นเซิร์ฟเวอร์) ยกเว้นวันที่กด "ไม่ได้ใช้เงิน"
//! ซึ่งเก็บในโปรไฟล์ เพื่อให้ทุกเครื่องและแจ้งเตือน 2 ทุ่มรู้ด้วย

use crate::api;
use crate::i18n::{self, tr, Lang};
use crate::icons;
use crate::state::{use_app, AppState, Prefill, Tab};
use chrono::{Duration, NaiveDate};
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::coach::{self, Step, StepKind};
use piggy_core::{Kind, Tx};
use serde::{Deserialize, Serialize};

const FORECAST_LOG: &str = "piggynote.fclog";
const COACH_LOG: &str = "piggynote.coachlog";
const ASKED: &str = "piggynote.asked_days";
/// คำตอบ "วันนี้ไม่ได้ซื้อ" ของวันนี้ (กุญแจกิจวัตร) — {วันที่: [กุญแจ]}
const ANSWERED: &str = "piggynote.routine_answered";
/// รายการที่จดให้อัตโนมัติวันนี้ — {วันที่: [(กุญแจ, id รายการ)]}
const AUTO_DONE: &str = "piggynote.auto_done";
/// วันที่เสนอ "จดให้เอง" ไปแล้ว (วันละครั้งพอ ไม่ตื๊อ)
const OFFERED: &str = "piggynote.auto_offered";

fn manual_spent(txs: &[Tx], from: NaiveDate, to: NaiveDate) -> f64 {
    txs.iter().filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date >= from && t.date <= to).map(|t| t.amount).sum()
}

// ───────────────────────── 1) สมองตรวจตัวเอง ─────────────────────────

/// คำทายที่เคยบอกไว้: วันที่ทาย และยอดที่ทายว่าจะใช้ใน 7 วันถัดไป
#[derive(Clone, Serialize, Deserialize)]
struct Said {
    d: NaiveDate,
    p7: f64,
}

/// จำคำทายของวันนี้ไว้ (วันละครั้ง เก็บ 60 วันล่าสุด)
pub fn remember_forecast(today: NaiveDate, next7_total: f64) {
    if !(next7_total.is_finite() && next7_total > 0.0) {
        return;
    }
    let mut log: Vec<Said> = LocalStorage::get(FORECAST_LOG).unwrap_or_default();
    if log.iter().any(|s| s.d == today) {
        return;
    }
    log.push(Said { d: today, p7: next7_total });
    log.retain(|s| s.d >= today - Duration::days(60));
    let _ = LocalStorage::set(FORECAST_LOG, &log);
}

/// คำทายที่ครบ 7 วันแล้ว (ล่าสุดไม่เกิน 8 ครั้ง): (พลาดเฉลี่ย %, จำนวนครั้ง, ครั้งล่าสุด: ทาย/จริง)
pub fn forecast_check(txs: &[Tx], today: NaiveDate) -> Option<(f64, usize, (f64, f64))> {
    let log: Vec<Said> = LocalStorage::get(FORECAST_LOG).unwrap_or_default();
    let mut done: Vec<(f64, f64)> = log
        .iter()
        .filter(|s| s.d + Duration::days(7) < today)
        .map(|s| (s.p7, manual_spent(txs, s.d + Duration::days(1), s.d + Duration::days(7))))
        .filter(|(_, a)| *a > 0.0)
        .collect();
    if done.is_empty() {
        return None;
    }
    let last = *done.last()?;
    let n = done.len();
    done.drain(..n.saturating_sub(8));
    let miss = done.iter().map(|(p, a)| (p - a).abs() / a * 100.0).sum::<f64>() / done.len() as f64;
    Some((miss, done.len(), last))
}

// ───────────────────────── 2) โค้ชจำว่าแผนแบบไหนทำได้จริง ─────────────────────────

#[derive(Clone, Serialize, Deserialize)]
struct Shown {
    d: NaiveDate,
    steps: Vec<Step>,
}

/// จำแผนที่โชว์ไว้ (สัปดาห์ละครั้ง จะได้วัดผลทีละสัปดาห์เต็ม)
pub fn remember_plan(today: NaiveDate, steps: &[Step]) {
    if steps.is_empty() {
        return;
    }
    let mut log: Vec<Shown> = LocalStorage::get(COACH_LOG).unwrap_or_default();
    if log.last().is_some_and(|s| s.d + Duration::days(7) > today) {
        return;
    }
    log.push(Shown { d: today, steps: steps.to_vec() });
    let extra = log.len().saturating_sub(12);
    log.drain(..extra);
    let _ = LocalStorage::set(COACH_LOG, &log);
}

/// ผลของแผนที่ครบสัปดาห์แล้ว: ชนิดขั้น + ทำได้ไหม
pub fn plan_history(txs: &[Tx], today: NaiveDate) -> Vec<(StepKind, bool)> {
    let log: Vec<Shown> = LocalStorage::get(COACH_LOG).unwrap_or_default();
    log.iter()
        .filter(|s| s.d + Duration::days(7) < today)
        .flat_map(|s| s.steps.iter().map(move |st| (st.kind(), st.kept(txs, s.d + Duration::days(1), s.d + Duration::days(7)))))
        .collect()
}

/// ลำดับขั้นที่โค้ชควรเสนอก่อน (None = ยังไม่มีประวัติ ใช้ลำดับปกติ)
pub fn coach_order(txs: &[Tx], today: NaiveDate) -> Option<[StepKind; 3]> {
    let h = plan_history(txs, today);
    (!h.is_empty()).then(|| coach::preferred_order(&h))
}

// ───────────────────────── 3) วันที่ว่าง: ไม่ได้ใช้เงิน หรือ ลืมจด ─────────────────────────

/// กด/ยกเลิก "วันนี้ไม่ได้ใช้เงิน" — อัปเดตทันที แล้วบันทึกลงโปรไฟล์ (ไม่สำเร็จ = ย้อนกลับ)
pub fn set_no_spend(st: AppState, day: NaiveDate, on: bool) {
    let l = st.lang.get_untracked();
    st.update_discipline(move |d| d.toggle_no_spend(day, on));
    if on {
        st.notify(tr(l, "รับทราบ! สมองจะนับวันนั้นเป็นวันไม่ใช้เงิน", "Got it — counted as a no-spend day"));
    }
}

fn asked() -> Vec<NaiveDate> {
    LocalStorage::get(ASKED).unwrap_or_default()
}
fn mark_asked(day: NaiveDate) {
    let mut v = asked();
    v.push(day);
    let extra = v.len().saturating_sub(30);
    v.drain(..extra);
    let _ = LocalStorage::set(ASKED, &v);
}

/// การ์ดเล็กบนหน้าแรก:
/// - เมื่อวาน (หรือ 2–3 วันก่อน) ยังว่าง → "ไม่ได้ใช้เงินจริง" / "ลืมจด (จดย้อนหลัง)" / "ไว้ก่อน"
/// - หลัง 6 โมงเย็น วันนี้ยังไม่มีรายจ่าย → ปุ่ม "วันนี้ไม่ได้ใช้เงิน"
#[component]
pub fn BlankDayPrompt() -> impl IntoView {
    let st = use_app();
    let tick = RwSignal::new(0u32); // บังคับวาดใหม่หลังกด "ไว้ก่อน"
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct SmartClock {
        today: NaiveDate,
        bucket: u32,
        tz: i32,
    }
    let clk = Memo::new(move |_| {
        let c = st.clock.get();
        SmartClock { today: c.today, bucket: c.minute / 5, tz: c.tz_offset_min }
    });
    move || {
        tick.get();
        let l = st.lang.get();
        let s = clk.get();
        let clock = piggy_core::brain::Clock { today: s.today, minute: s.bucket * 5, tz_offset_min: s.tz };
        let today = clock.today;
        let marks = st.profile.with(|p| p.as_ref().map(|p| p.discipline.no_spend.clone()).unwrap_or_default());
        let skipped = asked();
        let blank = st.mind.with(|m| {
            m.as_ref().and_then(|m| m.unknown_recent.iter().rev().copied().find(|d| !marks.contains(d) && !skipped.contains(d)))
        });
        if let Some(day) = blank {
            let when = if day == today - Duration::days(1) {
                tr(l, "เมื่อวาน", "Yesterday").to_string()
            } else {
                i18n::date_long(l, day)
            };
            let q = match l {
                Lang::Th => format!("{when} ไม่มีรายการ — ไม่ได้ใช้เงิน หรือลืมจด?"),
                Lang::En => format!("{when} has no entries — spent ฿0 or forgot?"),
            };
            return view! {
                <div class="card blank-day pop">
                    <span class="bd-icon" inner_html=icons::svg("calendar", 34, "#ffe59a")></span>
                    <div class="bd-body">
                        <p>{q}</p>
                        <div class="bd-actions">
                            <button class="btn small" on:click=move |_| set_no_spend(st, day, true)>{tr(l, "ไม่ได้ใช้เงินจริง", "Spent nothing")}</button>
                            <button class="btn small ghost" on:click=move |_| {
                                st.prefill.set(Some(Prefill { kind: Kind::Expense, category: "food".into(), amount: None, note: None, date: Some(day) }));
                                st.tab.set(Tab::Add);
                            }>{tr(l, "ลืมจด → จดย้อนหลัง", "Forgot → log it")}</button>
                            <button class="link small" on:click=move |_| { mark_asked(day); tick.update(|t| *t += 1); }>{tr(l, "ไว้ก่อน", "Later")}</button>
                        </div>
                    </div>
                </div>
            }.into_any();
        }
        // วันนี้: จดให้แล้ว / ลืมจดไหม / เสนอจดให้เอง (ดู TodayHelper)
        if let Some(v) = today_helper(st, l, &clock, tick) {
            return v;
        }
        // หลัง 18:00 วันนี้ยังไม่มีรายจ่ายที่จดเอง
        let spent_today = st.txs.with(|t| t.iter().any(|t| t.kind == Kind::Expense && !t.is_auto() && t.date == today));
        if clock.minute >= 18 * 60 && !spent_today && st.mind.with(|m| m.is_some()) {
            let marked = marks.contains(&today);
            return view! {
                <div class="card blank-day today pop" class:done=marked>
                    <span class="bd-icon" inner_html=icons::svg(if marked { "sparkle" } else { "jar" }, 32, "#bdebd3")></span>
                    <div class="bd-body">
                        <p>{if marked { tr(l, "บันทึกไว้แล้ว: วันนี้ไม่ได้ใช้เงินเลย เก่งมาก!", "Saved: no spending today — nice!") }
                            else { tr(l, "วันนี้ยังไม่ได้ใช้เงินเลยเหรอ?", "No spending today?") }}</p>
                        <div class="bd-actions">
                            {if marked {
                                view! { <button class="link small" on:click=move |_| set_no_spend(st, today, false)>{tr(l, "ยกเลิก", "Undo")}</button> }.into_any()
                            } else {
                                view! { <button class="btn small" on:click=move |_| set_no_spend(st, today, true)>{tr(l, "วันนี้ไม่ได้ใช้เงิน", "No spending today")}</button> }.into_any()
                            }}
                        </div>
                    </div>
                </div>
            }.into_any();
        }
        ().into_any()
    }
}

// ───────────────────────── 4) เดาใจ: แตะเดียวจด ─────────────────────────

/// ปุ่มเดาใจบนหน้าจด: "ตอนนี้น่าจะจด…" กดแล้วจดทันที (แก้ไขทีหลังได้ในประวัติ)
#[component]
pub fn GuessChips(on_pick: Callback<piggy_core::guess::Guess>) -> impl IntoView {
    let st = use_app();
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct GuessClock {
        today: NaiveDate,
        bucket: u32,
        tz: i32,
    }
    let clk = Memo::new(move |_| {
        let c = st.clock.get();
        GuessClock { today: c.today, bucket: c.minute / 5, tz: c.tz_offset_min }
    });
    move || {
        let l = st.lang.get();
        let c = clk.get();
        let guesses = st.txs.with(|t| piggy_core::guess::next(t, c.today, c.bucket * 5, c.tz, 3));
        if guesses.is_empty() {
            return ().into_any();
        }
        let chips = guesses
            .into_iter()
            .map(|g| {
                let c = piggy_core::category::find_or_other(g.kind, &g.category);
                let label = format!("{} {}", g.note, i18n::money(g.amount));
                let g2 = g.clone();
                view! {
                    <button class="guess-chip" on:click=move |_| on_pick.run(g2.clone())>
                        <span inner_html=icons::svg(c.icon, 26, c.color)></span>
                        <span>{label}</span>
                    </button>
                }
            })
            .collect_view();
        view! {
            <div class="card guess-card">
                <label>{tr(l, "เดาใจ: ตอนนี้น่าจะจด…", "Quick guess: logging one of these?")}</label>
                <div class="guess-row">{chips}</div>
                <p class="small muted">{tr(l, "แตะเดียวจดเลย · แก้ได้ในประวัติ", "One tap to log · edit in History")}</p>
            </div>
        }
        .into_any()
    }
}

// ───────────────────────── 5) รู้ใจ: ลืมจดไหม + จดให้เอง ─────────────────────────

#[derive(Clone, Default, Serialize, Deserialize)]
struct DayList<T> {
    d: Option<NaiveDate>,
    items: Vec<T>,
}

/// อ่านรายการของ "วันนี้" (ข้ามวันแล้ว = เริ่มใหม่)
fn day_list<T: for<'de> Deserialize<'de> + Serialize + Clone>(key: &str, today: NaiveDate) -> Vec<T> {
    let v: DayList<T> = LocalStorage::get(key).unwrap_or(DayList { d: None, items: vec![] });
    if v.d == Some(today) { v.items } else { vec![] }
}
fn day_push<T: for<'de> Deserialize<'de> + Serialize + Clone>(key: &str, today: NaiveDate, item: T) {
    let mut items = day_list::<T>(key, today);
    items.push(item);
    let _ = LocalStorage::set(key, &DayList { d: Some(today), items });
}

fn answered(today: NaiveDate) -> Vec<String> {
    day_list(ANSWERED, today)
}

/// จดรายการหนึ่งรายการของวันนี้ทันที (ใช้ทั้งปุ่ม ✓ และจดให้เอง) — คืน id ที่ได้
async fn log_now(st: AppState, kind: Kind, note: &str, category: &str, amount: f64, day: NaiveDate) -> Result<String, String> {
    let tx = piggy_core::NewTx { kind, amount, category: category.to_string(), note: Some(note.to_string()), date: day };
    let (saved, _) = api::add_tx_or_queue(st, &tx).await?;
    let id = saved.id.clone();
    st.txs.update(|v| {
        v.insert(0, saved);
        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
    });
    st.persist_cache();
    Ok(id)
}

thread_local! {
    /// ข้อมูลในเครื่องตรงกับเซิร์ฟเวอร์แล้วหรือยัง (โหลดสำเร็จอย่างน้อยครั้งหนึ่ง) — ยังไม่ตรง = ห้ามจดให้เอง
    /// (กันจดซ้ำ: อีกเครื่องอาจจดให้ไปแล้ว แต่แคชในเครื่องนี้ยังไม่เห็น)
    static SYNCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// เรียกหลังโหลดข้อมูลจากเซิร์ฟเวอร์สำเร็จ
pub fn mark_synced() {
    SYNCED.with(|s| s.set(true));
}

/// รีเซ็ตสถานะซิงก์ (เรียกตอนออกจากระบบ / สลับบัญชี / ล้างข้อมูล)
pub fn reset() {
    SYNCED.with(|s| s.set(false));
    RUNNING.with(|r| r.set(false));
}

/// จดของประจำที่ผู้ใช้อนุญาตไว้ ถ้าถึงเวลาแล้ววันนี้ยังไม่ได้จด (เรียกทุกนาทีจากนาฬิกาแอป)
pub fn run_autos(st: AppState) {
    if !SYNCED.with(|s| s.get()) || RUNNING.with(|r| r.get()) {
        return;
    }
    let clock = st.clock.get_untracked();
    let Some(p) = st.profile.get_untracked() else { return };
    if p.discipline.auto_log.is_empty() {
        return;
    }
    let done: Vec<(String, String)> = day_list(AUTO_DONE, clock.today);
    let mut skip = answered(clock.today);
    skip.extend(done.iter().map(|d| d.0.clone()));
    let due: Vec<piggy_core::routine::AutoLog> = st.txs.with_untracked(|t| {
        piggy_core::routine::due_autos(&p.discipline.auto_log, t, clock.today, clock.minute, &p.discipline.no_spend, &skip).into_iter().cloned().collect()
    });
    if due.is_empty() {
        return;
    }
    RUNNING.with(|r| r.set(true));
    spawn_local(async move {
        let uid = crate::agent_log::account_id(st);
        let l = st.lang.get_untracked();
        for a in due {
            if let Ok(id) = log_now(st, a.kind, &a.note, &a.category, a.amount, clock.today).await {
                let undo = (!id.starts_with("local-")).then(|| crate::agent_log::UndoOp::DeleteTx { id: id.clone() });
                let summary = match l {
                    Lang::Th => format!("จดกิจวัตรอัตโนมัติ {} {}", a.note, i18n::money(a.amount)),
                    Lang::En => format!("Auto-logged {} {}", a.note, i18n::money(a.amount)),
                };
                let ak = format!("auto:{}:{}", clock.today, a.key);
                crate::agent_log::mark_executed(&uid, &ak);
                crate::agent_log::record_log(&uid, &ak, crate::agent_log::AgentSource::Autopilot, summary, undo);
                day_push(AUTO_DONE, clock.today, (a.key.clone(), id));
            }
        }
        RUNNING.with(|r| r.set(false));
    });
}

/// บันทึกโปรไฟล์ผ่านคิว `update_discipline` (เรียงลำดับกัน race condition + ย้อนกลับถ้าพัง)
pub(crate) fn save_profile_change(st: AppState, change: impl FnOnce(&mut piggy_core::Profile), ok: &'static str, ok_en: &'static str) {
    let l = st.lang.get_untracked();
    st.update_discipline(move |d| {
        let mut p = piggy_core::Profile { discipline: std::mem::take(d), ..Default::default() };
        change(&mut p);
        *d = p.discipline;
    });
    if !ok.is_empty() {
        st.notify(tr(l, ok, ok_en));
    }
}

/// การ์ด "วันนี้" บนหน้าแรก — โชว์อย่างเดียวตามลำดับความสำคัญ:
/// 1. ลืมจดไหม (ของที่ปกติซื้อเกือบทุกวัน และเลยเวลาแล้ว) → แตะ ✓ จดเลย / ✗ วันนี้ไม่ได้ซื้อ
/// 2. จดให้แล้วอัตโนมัติวันนี้ → แตะ "ไม่ได้ซื้อ" เพื่อลบ
/// 3. เสนอจดให้เอง (ของที่ซื้อทุกวัน ราคาเดิม) — วันละครั้ง ตอบครั้งเดียวจบ
fn today_helper(st: AppState, l: Lang, clock: &piggy_core::brain::Clock, tick: RwSignal<u32>) -> Option<AnyView> {
    let today = clock.today;
    let profile = st.profile.get()?;
    let no_spend = profile.discipline.no_spend.clone();
    let ans = answered(today);
    let missing = st.txs.with(|t| piggy_core::routine::missing(t, today, clock.minute, clock.tz_offset_min, &no_spend, &ans, 3));
    let money = |v: f64| i18n::money(v);
    if !missing.is_empty() {
        let rows = missing.into_iter().map(|h| {
            let c = piggy_core::category::find_or_other(h.kind, &h.category);
            let key = h.key();
            let label = format!("{} {}", h.note, money(h.amount));
            let busy = RwSignal::new(false);
            let yes = {
                let h = h.clone();
                move |_| {
                    if busy.get_untracked() {
                        return;
                    }
                    busy.set(true);
                    let h = h.clone();
                    spawn_local(async move {
                        let l = st.lang.get_untracked();
                        match log_now(st, h.kind, &h.note, &h.category, h.amount, today).await {
                            Ok(_) => st.notify(match l {
                                Lang::Th => format!("จด{} {} แล้ว", h.note, i18n::money(h.amount)),
                                Lang::En => format!("Logged {} {}", h.note, i18n::money(h.amount)),
                            }),
                            Err(e) => {
                                busy.try_set(false);
                                st.notify(e);
                            }
                        }
                    });
                }
            };
            let no = move |_| {
                day_push(ANSWERED, today, key.clone());
                tick.update(|t| *t += 1);
            };
            view! {
                <li class="miss-row">
                    <span inner_html=icons::svg(c.icon, 26, c.color)></span>
                    <span class="miss-name">{label}</span>
                    <button class="miss-btn yes" disabled=move || busy.get() aria-label=tr(l, "จดเลย", "Log it") on:click=yes>"✓"</button>
                    <button class="miss-btn no" aria-label=tr(l, "วันนี้ไม่ได้ซื้อ", "Didn't buy today") on:click=no>"✕"</button>
                </li>
            }
        }).collect_view();
        return Some(view! {
            <div class="card blank-day miss pop">
                <span class="bd-icon">{crate::cast::sticker(crate::cast::Who::Rabbit, l, 40)}</span>
                <div class="bd-body">
                    <p><b>{tr(l, "วันนี้ลืมจดอะไรไหมคะ?", "Forgot to log something today?")}</b></p>
                    <p class="small muted">{tr(l, "ปกติวันแบบนี้คุณซื้อของพวกนี้ · ✓ จดเลย · ✕ วันนี้ไม่ได้ซื้อ", "You usually buy these on a day like this · ✓ log · ✕ not today")}</p>
                    <ul class="miss-list">{rows}</ul>
                </div>
            </div>
        }.into_any());
    }
    // จดให้แล้ววันนี้
    let done: Vec<(String, String)> = day_list(AUTO_DONE, today);
    let done_txs: Vec<(String, Tx)> = st.txs.with(|t| done.iter().filter_map(|(k, id)| t.iter().find(|x| &x.id == id).map(|x| (k.clone(), x.clone()))).collect());
    if !done_txs.is_empty() {
        let rows = done_txs.into_iter().map(|(key, tx)| {
            let label = format!("{} {}", tx.note.clone().unwrap_or_default(), money(tx.amount));
            let undo = move |_| {
                let (id, key) = (tx.id.clone(), key.clone());
                spawn_local(async move {
                    match api::delete_tx(st, &id).await {
                        Ok(()) => {
                            st.txs.update(|v| v.retain(|t| t.id != id));
                            st.persist_cache();
                            day_push(ANSWERED, today, key);
                            tick.try_update(|t| *t += 1);
                            st.notify(tr(st.lang.get_untracked(), "ลบออกแล้ว วันนี้ไม่ได้ซื้อ", "Removed — not bought today"));
                        }
                        Err(e) => st.notify(e),
                    }
                });
            };
            view! {
                <li class="miss-row">
                    <span class="miss-name">{label}</span>
                    <button class="link small" on:click=undo>{tr(l, "ไม่ได้ซื้อ", "Didn't buy")}</button>
                </li>
            }
        }).collect_view();
        return Some(view! {
            <div class="card blank-day today pop">
                <span class="bd-icon">{crate::cast::sticker(crate::cast::Who::Rabbit, l, 40)}</span>
                <div class="bd-body">
                    <p>{tr(l, "น้องต่ายจดของประจำให้แล้ววันนี้", "Bun logged your regulars today")}</p>
                    <ul class="miss-list">{rows}</ul>
                </div>
            </div>
        }.into_any());
    }
    // เสนอจดให้เอง: วันละครั้ง เฉพาะหลังจดของนั้นเองวันนี้ (ตอนที่เพิ่งนึกถึงพอดี)
    let offered: Vec<NaiveDate> = LocalStorage::get(OFFERED).unwrap_or_default();
    if offered.contains(&today) {
        return None;
    }
    let mut skip = profile.discipline.auto_no.clone();
    skip.extend(profile.discipline.auto_log.iter().map(|a| a.key.clone()));
    let offer = st.txs.with(|t| {
        piggy_core::routine::steady(t, today, clock.tz_offset_min, &no_spend, &skip)
            .filter(|h| h.weekend == piggy_core::routine::is_weekend(today))
            .filter(|h| t.iter().any(|x| x.date == today && x.note.as_deref().is_some_and(|n| n.trim().eq_ignore_ascii_case(&h.note))))
    })?;
    let when = if offer.weekend { tr(l, "วันหยุด", "on days off") } else { tr(l, "วันทำงาน", "on workdays") };
    let q = match l {
        Lang::Th => format!("{} {} ซื้อทุก{}เลยนะ ให้น้องต่ายจดให้เองทุกวันไหมคะ?", offer.note, money(offer.amount), when),
        Lang::En => format!("{} {} every day {} — want Bun to log it for you?", offer.note, money(offer.amount), when),
    };
    let mark = move || {
        tick.update(|t| *t += 1);
        let mut o: Vec<NaiveDate> = LocalStorage::get(OFFERED).unwrap_or_default();
        o.push(today);
        let extra = o.len().saturating_sub(30);
        o.drain(..extra);
        let _ = LocalStorage::set(OFFERED, &o);
    };
    let auto = piggy_core::routine::AutoLog::from_habit(&offer);
    let key = auto.key.clone();
    Some(view! {
        <div class="card blank-day today pop">
            <span class="bd-icon">{crate::cast::sticker(crate::cast::Who::Rabbit, l, 40)}</span>
            <div class="bd-body">
                <p>{q}</p>
                <p class="small muted">{tr(l, "จดให้หลังเวลาที่คุณมักซื้อ ถ้าวันไหนไม่ได้ซื้อ แตะลบได้ · ปิดได้ในตั้งค่า", "Logged after your usual time — tap to remove on days you skip it")}</p>
                <div class="bd-actions">
                    <button class="btn small" on:click=move |_| {
                        mark();
                        let a = auto.clone();
                        save_profile_change(st, move |p| p.discipline.auto_log.push(a), "ตั้งแล้ว! จะจดให้ทุกวันเลย", "Done — it'll be logged for you");
                    }>{tr(l, "จดให้เองเลย", "Yes, log it for me")}</button>
                    <button class="link small" on:click=move |_| {
                        mark();
                        let k = key.clone();
                        save_profile_change(st, move |p| p.discipline.auto_no.push(k), "", "");
                    }>{tr(l, "ไม่ต้อง", "No thanks")}</button>
                </div>
            </div>
        </div>
    }.into_any())
}

// ───────────────────────── 6) จำชื่อผู้รับบนสลิป ─────────────────────────

/// หาชื่อ (และหมวด) ที่ผู้ใช้ชอบตั้งให้ผู้รับบนสลิปนี้จากประวัติในโปรไฟล์ (ใช้ลายนิ้วมือเลขบัญชี + ยอดเงินช่วยแยก)
pub fn pick_payee(
    st: AppState,
    raw_payee: &str,
    account: Option<&str>,
    income: bool,
    amount: Option<f64>,
) -> Option<piggy_core::payee::Pick> {
    let links = st.profile.with_untracked(|p| p.as_ref().map(|p| p.discipline.payees.clone()).unwrap_or_default());
    if links.is_empty() {
        return None;
    }
    st.txs.with_untracked(|txs| {
        let entries = txs.iter().map(|t| piggy_core::payee::Entry {
            id: &t.id,
            income: t.kind == Kind::Income,
            note: t.note.as_deref().unwrap_or(""),
            category: &t.category,
            date: t.date,
            amount: t.amount,
        });
        piggy_core::payee::pick_with_account(&links, raw_payee, account, income, amount, entries)
    })
}

/// คืนตัวเลือกประวัติชื่อ+หมวดของผู้รับบนสลิปนี้สูงสุด `limit` รายการ (ไว้แสดงเป็นชิปเลือกเร็วบนหน้าสแกน/แชท)
pub fn suggest_payees(
    st: AppState,
    raw_payee: &str,
    account: Option<&str>,
    income: bool,
    amount: Option<f64>,
    limit: usize,
) -> Vec<piggy_core::payee::Pick> {
    let links = st.profile.with_untracked(|p| p.as_ref().map(|p| p.discipline.payees.clone()).unwrap_or_default());
    if links.is_empty() {
        return Vec::new();
    }
    st.txs.with_untracked(|txs| {
        let entries = txs.iter().map(|t| piggy_core::payee::Entry {
            id: &t.id,
            income: t.kind == Kind::Income,
            note: t.note.as_deref().unwrap_or(""),
            category: &t.category,
            date: t.date,
            amount: t.amount,
        });
        piggy_core::payee::suggest_with_account(&links, raw_payee, account, income, amount, entries, limit)
    })
}

/// คืนรายชื่อผู้รับที่เคยจำไว้สูงสุด `limit` ราย เพื่อส่งเป็น OCR spelling hint ให้ Vision AI
pub fn payee_hints(st: AppState, limit: usize) -> Vec<String> {
    let links = st.profile.with_untracked(|p| p.as_ref().map(|p| p.discipline.payees.clone()).unwrap_or_default());
    if links.is_empty() {
        return Vec::new();
    }
    st.txs.with_untracked(|txs| {
        let entries = txs.iter().map(|t| piggy_core::payee::Entry {
            id: &t.id,
            income: t.kind == Kind::Income,
            note: t.note.as_deref().unwrap_or(""),
            category: &t.category,
            date: t.date,
            amount: t.amount,
        });
        piggy_core::payee::known_hints(&links, entries, limit)
    })
}

/// ชิปร้านเดิมที่แนะนำให้แตะผูกใน 1 คลิกเมื่อสลิปยังไม่เคยอยู่ในความจำ (เช่น ร้านที่เคยจดมือด้วยยอดเดียวกัน)
pub fn fallback_shops(st: AppState, amount: Option<f64>, limit: usize) -> Vec<piggy_core::payee::Pick> {
    let today = st.clock.get_untracked().today;
    st.txs.with_untracked(|txs| {
        let entries = txs.iter().map(|t| piggy_core::payee::Entry {
            id: &t.id,
            income: t.kind == Kind::Income,
            note: t.note.as_deref().unwrap_or(""),
            category: &t.category,
            date: t.date,
            amount: t.amount,
        });
        piggy_core::payee::fallback_shop_suggestions(entries, amount, today, limit)
    })
}
