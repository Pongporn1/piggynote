//! คำพูดประจำวันของทีม — AI แต่งใหม่ทุกวัน ไม่ซ้ำเดิม ตามบทบาทของแต่ละตัว + สภาพเงินจริง
//!
//! - ขอ AI วันละครั้ง (หรือเมื่อเปลี่ยนภาษา / พลังทีมเปลี่ยนระดับ) แล้วเก็บไว้ในเครื่อง → ใช้โควต้าน้อยมาก
//! - ส่งไปแค่ตัวเลขสรุป (แบบเดียวกับแชตแม่หมอเหมียว) ไม่ใช่รายการดิบ
//! - AI ใช้ไม่ได้ → กลับไปใช้คำพูดประจำตัวเดิม แอปใช้ได้ปกติ

use crate::cast::Who;
use crate::i18n::Lang;
use crate::state::AppState;
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const KEY: &str = "piggynote.lines";

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Saved {
    /// แต่งให้วันไหน + ภาษาอะไร + ตอนพลังทีมระดับไหน
    stamp: String,
    lines: HashMap<String, String>,
}

thread_local! {
    // สัญญาณกลาง: หน้าไหนก็อ่านได้ และอัปเดตจากงานเบื้องหลังได้ (ไม่ผูกกับ component)
    // ใช้ ArcRwSignal (ไม่ผูกกับ component/effect ใด) — RwSignal ธรรมดาจะถูกทิ้งไปพร้อมเจ้าของที่สร้างมันครั้งแรก
    // แล้วอ่านอีกทีแอปพังทั้งแอป (ปุ่มกดไม่ได้)
    static LINES: ArcRwSignal<Saved> = ArcRwSignal::new(LocalStorage::get(KEY).unwrap_or_default());
    // สภาพที่ควรเป็นตอนนี้ (วัน|ภาษา|พลังทีม|จดวันนี้แล้วหรือยัง) — คำพูดที่แต่งตอนสภาพต่างจากนี้ถือว่าเก่า ไม่โชว์
    static WANT: ArcRwSignal<String> = ArcRwSignal::new(String::new());
    static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    // AI ขอไม่สำเร็จ (ล่ม / โควตาหมด) → พักก่อนขอใหม่ ไม่งั้นนาฬิกาแอป (ทุก 60 วิ) จะยิงซ้ำทุกนาที
    // (ห้ามลองใหม่ก่อน, จำนวนครั้งที่ล้มติดกัน) — พัก 15 นาที แล้วเพิ่มเป็น 2 เท่า สูงสุด 2 ชั่วโมง
    // จำไว้ในเครื่องด้วย → ปิดเปิดแอปใหม่ระหว่างพักก็ไม่ยิงซ้ำ
    static BACKOFF: std::cell::Cell<(f64, u32)> = std::cell::Cell::new(LocalStorage::get(BACKOFF_KEY).unwrap_or((0.0, 0)));
}

const BACKOFF_KEY: &str = "piggynote.lines_backoff";

fn set_backoff(v: (f64, u32)) {
    BACKOFF.with(|b| b.set(v));
    if v.1 == 0 {
        LocalStorage::delete(BACKOFF_KEY);
    } else {
        let _ = LocalStorage::set(BACKOFF_KEY, v);
    }
}

/// ล้างคำพูดประจำวันและเวลาพักในหน่วยความจำ + localStorage (ใช้ตอนออกจากระบบ / สลับบัญชี / ล้างข้อมูล)
pub fn clear() {
    LocalStorage::delete(KEY);
    set_backoff((0.0, 0));
    LINES.with(|s| s.set(Saved::default()));
    WANT.with(|w| w.set(String::new()));
}

const BACKOFF_FIRST_MS: f64 = 15.0 * 60_000.0;
const BACKOFF_MAX_MS: f64 = 120.0 * 60_000.0;

fn backoff_delay(fails: u32) -> f64 {
    (BACKOFF_FIRST_MS * 2f64.powi(fails.saturating_sub(1).min(8) as i32)).min(BACKOFF_MAX_MS)
}

fn stamp(st: AppState, l: Lang) -> String {
    let snap = crate::pages::snapshot(st);
    let today = st.clock.get_untracked().today;
    // จดรายจ่ายวันนี้แล้วหรือยัง: เช้ายังไม่จด → น้องต่ายเตือน · จดแล้ว → ต้องแต่งใหม่ ไม่งั้นยังเตือนคำเดิมทั้งวัน
    let logged = st.txs.with_untracked(|t| t.iter().any(|x| x.date == today && x.kind == piggy_core::model::Kind::Expense));
    format!("{}|{}|{}|{}", today, if l == Lang::Th { "th" } else { "en" }, crate::vital::Vital::pick(&snap).id(), if logged { "logged" } else { "none" })
}

/// คอยดูข้อมูล: จดรายการใหม่ / เปลี่ยนภาษา / ข้ามวัน / พลังทีมเปลี่ยนระดับ → ขอคำพูดชุดใหม่
/// (ขอใหม่เฉพาะตอนสภาพเปลี่ยนจริง เช่น จากยังไม่จด → จดแล้ว จึงเพิ่มแค่ไม่กี่ครั้งต่อวัน)
pub fn watch(st: AppState) {
    let today = Memo::new(move |_| st.clock.get().today);
    Effect::new(move |_| {
        st.txs.track();
        today.track();
        let l = st.lang.get();
        let want = stamp(st, l);
        let changed = WANT.with(|w| {
            if w.get_untracked() == want {
                false
            } else {
                w.set(want);
                true
            }
        });
        if changed {
            leptos::task::spawn_local(refresh(st));
        }
    });
}

/// คำพูดวันนี้ของตัวนี้ (ถ้ามีและเป็นของวันนี้ ภาษานี้)
pub fn today(who: Who, l: Lang) -> Option<String> {
    // ต้องเป็นของวันนี้และภาษานี้เท่านั้น (ของเมื่อวานอาจพูดถึงตัวเลขที่เก่าแล้ว)
    let prefix = format!("{}|{}|", crate::i18n::today(), if l == Lang::Th { "th" } else { "en" });
    let want = WANT.with(|w| w.get());
    LINES.with(|s| s.with(|v| {
        // สภาพเปลี่ยนไปแล้ว (เช่น เพิ่งจดรายการ) → คำพูดเก่าใช้ไม่ได้ รอชุดใหม่ (ระหว่างนั้นใช้คำพูดสำรอง)
        let fresh = if want.is_empty() { v.stamp.starts_with(&prefix) } else { v.stamp == want };
        if fresh { v.lines.get(who.key()).cloned() } else { None }
    }))
}

/// ขอคำพูดชุดใหม่ถ้ายังไม่มีของวันนี้ (เรียกหลังโหลดข้อมูลเสร็จ)
pub async fn refresh(st: AppState) {
    // กันขอซ้ำซ้อนตอนข้อมูลเปลี่ยนติดๆ กัน (เช่น โหลดเสร็จ + นาฬิกาเดิน)
    if BUSY.with(|b| b.replace(true)) {
        return;
    }
    struct BusyGuard;
    impl Drop for BusyGuard {
        fn drop(&mut self) {
            BUSY.with(|b| b.set(false));
        }
    }
    let _guard = BusyGuard;
    refresh_inner(st).await;
}

async fn refresh_inner(st: AppState) {
    let gen = crate::api::session_gen();
    let l = st.lang.get_untracked();
    let want = stamp(st, l);
    if LINES.with(|s| s.with_untracked(|v| v.stamp == want)) {
        return;
    }
    if st.phase.get_untracked() != crate::state::Phase::Ready || st.txs.with_untracked(|t| t.is_empty()) {
        return; // ยังไม่มีข้อมูลให้พูดถึง
    }
    let now = js_sys::Date::now();
    if BACKOFF.with(|b| now < b.get().0) {
        return; // เพิ่งล้มไป ยังอยู่ในช่วงพัก (ระหว่างนี้ใช้คำพูดสำรองประจำตัว)
    }
    let mut facts = crate::pages::ask::build_facts(st, l);
    let snap = crate::pages::snapshot(st);
    facts.push_str(&format!("\nteam_energy={}", crate::vital::Vital::pick(&snap).id()));
    let today = st.clock.get_untracked().today;
    let n = st.txs.with_untracked(|t| t.iter().filter(|x| x.date == today && x.kind == piggy_core::model::Kind::Expense).count());
    facts.push_str(&format!("\nexpenses_logged_today={n}"));
    let lang = if l == Lang::Th { "th" } else { "en" };
    match crate::api::ai_lines(st, lang, &facts).await {
        Ok(lines) => {
            if crate::api::session_gen() != gen || st.session.get_untracked().is_none() || st.lang.get_untracked() != l {
                return;
            }
            set_backoff((0.0, 0));
            let saved = Saved { stamp: want, lines };
            let _ = LocalStorage::set(KEY, &saved);
            LINES.with(|s| s.set(saved));
        }
        Err(_) => {
            if crate::api::session_gen() != gen || st.session.get_untracked().is_none() {
                return;
            }
            let fails = BACKOFF.with(|b| b.get().1) + 1;
            set_backoff((js_sys::Date::now() + backoff_delay(fails), fails));
        }
    }
}
