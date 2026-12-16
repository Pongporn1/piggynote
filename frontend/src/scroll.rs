//! 📜 ม้วนคัมภีร์ประจำสัปดาห์ของแม่หมอเหมียว
//!
//! - ทุกวันเสาร์ ระบบคำนวณใหม่ (สรุป 7 วันก่อนหน้า เสาร์ → ศุกร์) แล้วม้วนคัมภีร์ที่ยังผนึกอยู่จะมาส่ง
//! - แตะเพื่อแกะผนึก: ตราประทับแตก → กระดาษค่อยๆ คลี่ออก → กระดาษเปล่า → ตัวหนังสือค่อยๆ ปรากฏทีละคำ
//! - เปิดแล้วคำแนะนำยังอยู่ให้อ่านทั้งสัปดาห์ (จำในเครื่องว่าเปิดม้วนไหนไปแล้ว)
//! - เสาร์หน้าม้วนใหม่มาแทน

use crate::api::BrainWeek;
use crate::i18n::{self, money, tr, Lang};
use crate::state::use_app;
use chrono::{Datelike, Duration, Weekday};
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;

/// จำว่าเปิดม้วนของสัปดาห์ไหนไปแล้ว (เก็บวันเริ่มของม้วน)
const KEY: &str = "piggynote.scroll";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// ยังผนึกอยู่ รอแกะ
    Sealed,
    /// กำลังคลี่ (เล่นแอนิเมชันครั้งเดียว)
    Opening,
    /// เปิดแล้ว อ่านได้ตามปกติ
    Open,
}

/// ตัดข้อความเป็นคำด้วยตัวตัดคำของเบราว์เซอร์ (window.piggyWords ใน index.html) — ภาษาไทยไม่มีเว้นวรรค
pub(crate) fn words(text: &str, l: Lang) -> Vec<String> {
    let fallback = || text.split_inclusive(' ').map(String::from).collect();
    let Some(w) = web_sys::window() else { return fallback() };
    let Ok(f) = js_sys::Reflect::get(&w, &"piggyWords".into()) else { return fallback() };
    let Some(f) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f) else { return fallback() };
    let lang = if l == Lang::Th { "th" } else { "en" };
    match f.call2(&w, &text.into(), &lang.into()) {
        Ok(v) => js_sys::Array::from(&v).iter().filter_map(|x| x.as_string()).collect(),
        Err(_) => fallback(),
    }
}

/// เนื้อหาบนกระดาษ: (หัวเรื่อง, บรรทัดตัวเลข, ย่อหน้าคำแนะนำ)
fn content(l: Lang, w: &BrainWeek) -> (String, String, Vec<String>) {
    let title = match l {
        Lang::Th => format!("คัมภีร์ประจำสัปดาห์ {} – {}", i18n::date_short(l, w.week_start), i18n::date_short(l, w.through)),
        Lang::En => format!("Scroll of the week {} – {}", i18n::date_short(l, w.week_start), i18n::date_short(l, w.through)),
    };
    let r = &w.report;
    let facts = match l {
        Lang::Th => format!("ใช้ไป {} · เฉลี่ยวันละ {}", money(r.spent.round()), money(r.per_day.round())),
        Lang::En => format!("Spent {} · {}/day on average", money(r.spent.round()), money(r.per_day.round())),
    };
    let paras: Vec<String> = match &w.ai_text {
        Some(t) => t.split('\n').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect(),
        None => vec![tr(l, "สัปดาห์นี้ลูกแก้วมัวไปนิด แม่หมอเหมียวเลยเขียนคำทำนายไม่ทัน แต่ตัวเลขด้านบนคือของจริงทั้งหมดนะคะ", "The crystal ball was cloudy this week, so there's no written reading — but the numbers above are all real.").into()],
    };
    (title, facts, paras)
}

// ───────────────────────── ภาพม้วนคัมภีร์ (วาดเอง) ─────────────────────────
// สีไล่ระดับกำหนดในแต่ละภาพ (id ซ้ำกันได้เพราะนิยามเหมือนกันทุกครั้ง)

/// ม้วนคัมภีร์ที่ยังผูกริบบิ้น + ตราครั่งอุ้งเท้า — ใช้ทั้งตอนผนึกรอแกะ และตอนแตก
fn sealed_art() -> &'static str {
    r##"<svg class="ss" viewBox="0 0 300 190" aria-hidden="true">
<defs>
  <radialGradient id="ssAura"><stop offset="0" stop-color="#ffe27a" stop-opacity=".75"/><stop offset=".55" stop-color="#ffd54f" stop-opacity=".25"/><stop offset="1" stop-color="#ffd54f" stop-opacity="0"/></radialGradient>
  <linearGradient id="ssRoll" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fffaf0"/><stop offset=".22" stop-color="#fbedc9"/><stop offset=".62" stop-color="#efd8a2"/><stop offset="1" stop-color="#c99a5b"/></linearGradient>
  <linearGradient id="ssCap" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#e6c88f"/><stop offset="1" stop-color="#f9ebc8"/></linearGradient>
  <linearGradient id="ssWood" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#b9773f"/><stop offset=".45" stop-color="#7a4520"/><stop offset="1" stop-color="#4e2a12"/></linearGradient>
  <radialGradient id="ssGold" cx=".35" cy=".3"><stop offset="0" stop-color="#fff6c8"/><stop offset=".45" stop-color="#ffd54f"/><stop offset="1" stop-color="#c98a12"/></radialGradient>
  <linearGradient id="ssRibbon" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#a51d36"/><stop offset=".5" stop-color="#e5455c"/><stop offset="1" stop-color="#a51d36"/></linearGradient>
  <radialGradient id="ssWax" cx=".38" cy=".32"><stop offset="0" stop-color="#ff8a8a"/><stop offset=".5" stop-color="#d42f45"/><stop offset="1" stop-color="#8e1529"/></radialGradient>
  <clipPath id="ssSealClip"><circle cx="150" cy="92" r="24"/></clipPath>
</defs>
<ellipse class="ss-aura" cx="150" cy="92" rx="150" ry="95" fill="url(#ssAura)"/>
<ellipse class="ss-shadow" cx="150" cy="168" rx="112" ry="9" fill="#3b3355" opacity=".18"/>
<g class="ss-body">
  <!-- แกนไม้ทะลุม้วน + หัวทองสองข้าง -->
  <rect x="20" y="83" width="260" height="14" rx="7" fill="url(#ssWood)" stroke="#3b3355" stroke-width="2.5"/>
  <g class="ss-finial"><path d="M20 84 h-4 v12 h4" fill="#e0a42a" stroke="#3b3355" stroke-width="2"/><circle cx="9" cy="90" r="10" fill="url(#ssGold)" stroke="#3b3355" stroke-width="2.5"/><circle cx="6" cy="86" r="2.6" fill="#fff" opacity=".85"/><path d="M-1 90 h-4" stroke="#3b3355" stroke-width="2.5" stroke-linecap="round"/></g>
  <g class="ss-finial"><path d="M280 84 h4 v12 h-4" fill="#e0a42a" stroke="#3b3355" stroke-width="2"/><circle cx="291" cy="90" r="10" fill="url(#ssGold)" stroke="#3b3355" stroke-width="2.5"/><circle cx="288" cy="86" r="2.6" fill="#fff" opacity=".85"/><path d="M301 90 h4" stroke="#3b3355" stroke-width="2.5" stroke-linecap="round"/></g>
  <!-- ม้วนกระดาษ -->
  <rect x="42" y="58" width="216" height="64" rx="12" fill="url(#ssRoll)" stroke="#3b3355" stroke-width="3"/>
  <path d="M58 70 H120 M180 70 H244" stroke="#fff" stroke-width="3" stroke-linecap="round" opacity=".8"/>
  <path d="M60 106 H118 M182 108 H240" stroke="#b98a4c" stroke-width="1.6" stroke-linecap="round" opacity=".55"/>
  <!-- ปลายกระดาษที่ห้อยออกมา -->
  <path d="M168 120 L170 134 Q196 142 226 132 L224 119" fill="#f6e2b4" stroke="#3b3355" stroke-width="2.5" stroke-linejoin="round"/>
  <path d="M176 128 Q196 132 216 128" stroke="#c89a5c" stroke-width="1.2" fill="none" opacity=".6"/>
  <!-- หน้าตัดปลายม้วน: เห็นกระดาษขดเป็นวง -->
  <ellipse cx="44" cy="90" rx="12" ry="32" fill="url(#ssCap)" stroke="#3b3355" stroke-width="3"/>
  <path d="M44 90 m-1.5 0 a1.5 3 0 1 1 3 0 a4.5 9 0 1 1 -7.5 0 a7 16 0 1 1 12 0 a9 23 0 1 1 -16 0" fill="none" stroke="#b98a4c" stroke-width="1.4"/>
  <ellipse cx="256" cy="90" rx="12" ry="32" fill="url(#ssCap)" stroke="#3b3355" stroke-width="3"/>
  <path d="M256 90 m1.5 0 a1.5 3 0 1 0 -3 0 a4.5 9 0 1 0 7.5 0 a7 16 0 1 0 -12 0 a9 23 0 1 0 16 0" fill="none" stroke="#b98a4c" stroke-width="1.4"/>
  <!-- ริบบิ้นพันรอบม้วน + ชายห้อย -->
  <g class="ss-ribbon">
    <rect x="139" y="55" width="22" height="70" rx="3" fill="url(#ssRibbon)" stroke="#3b3355" stroke-width="2.5"/>
    <path d="M144 58 V120" stroke="#ff9aa8" stroke-width="2" stroke-linecap="round" opacity=".7"/>
    <path class="ss-tail-l" d="M146 112 L132 152 L140 148 L143 157 L154 116 Z" fill="url(#ssRibbon)" stroke="#3b3355" stroke-width="2.2" stroke-linejoin="round"/>
    <path class="ss-tail-r" d="M154 112 L170 150 L162 147 L160 156 L148 116 Z" fill="url(#ssRibbon)" stroke="#3b3355" stroke-width="2.2" stroke-linejoin="round"/>
  </g>
  <!-- ตราครั่ง: ขอบหยดย้อย + อุ้งเท้านูน + แสงวาบ -->
  <g class="ss-seal">
    <path d="M150 64 C160 63 167 67 172 73 C178 74 179 82 177 87 C181 93 179 101 173 105 C172 113 164 118 156 117 C150 122 141 121 137 116 C129 116 123 109 124 102 C118 97 119 88 124 84 C122 76 129 69 136 69 C140 65 145 64 150 64 Z" fill="url(#ssWax)" stroke="#3b3355" stroke-width="2.8"/>
    <circle cx="150" cy="92" r="17" fill="none" stroke="#8e1529" stroke-width="2.4" opacity=".75"/>
    <circle cx="150" cy="92" r="17" fill="none" stroke="#ff9a9a" stroke-width="1" opacity=".55" transform="translate(-.8 -.8)"/>
    <g fill="#9e1a30" stroke="#ff8f8f" stroke-width=".8">
      <ellipse cx="150" cy="97" rx="6.4" ry="5.2"/><ellipse cx="142.5" cy="89" rx="2.6" ry="3.3"/><ellipse cx="147.5" cy="85" rx="2.6" ry="3.4"/><ellipse cx="152.5" cy="85" rx="2.6" ry="3.4"/><ellipse cx="157.5" cy="89" rx="2.6" ry="3.3"/>
    </g>
    <path d="M136 80 C139 74 145 71 151 71" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round" opacity=".7"/>
    <g clip-path="url(#ssSealClip)"><rect class="ss-gloss" x="110" y="60" width="14" height="70" fill="#fff" opacity=".55" transform="rotate(25 150 92)"/></g>
    <path class="ss-crack" d="M140 70 L147 84 L142 92 L152 101 L148 116" fill="none" stroke="#3b3355" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" pathLength="1"/>
  </g>
</g>
<g class="ss-sparks" fill="#ffd54f" stroke="#3b3355" stroke-width="1">
  <path class="ss-sp" style="--k:0" d="M36 34 l2 -6 l2 6 l6 2 l-6 2 l-2 6 l-2 -6 l-6 -2 Z"/>
  <path class="ss-sp" style="--k:1" d="M262 40 l1.6 -5 l1.6 5 l5 1.6 l-5 1.6 l-1.6 5 l-1.6 -5 l-5 -1.6 Z" fill="#fff6c8"/>
  <path class="ss-sp" style="--k:2" d="M276 136 l1.4 -4 l1.4 4 l4 1.4 l-4 1.4 l-1.4 4 l-1.4 -4 l-4 -1.4 Z"/>
  <path class="ss-sp" style="--k:3" d="M22 140 l1.4 -4 l1.4 4 l4 1.4 l-4 1.4 l-1.4 4 l-1.4 -4 l-4 -1.4 Z" fill="#fff6c8"/>
  <circle class="ss-sp" style="--k:4" cx="110" cy="30" r="2.4"/><circle class="ss-sp" style="--k:5" cx="200" cy="24" r="2"/>
</g>
</svg>"##
}

fn finial(id: &str) -> String {
    format!(
        r##"<svg class="fin" viewBox="0 0 34 40" aria-hidden="true"><defs><radialGradient id="{id}" cx=".35" cy=".3"><stop offset="0" stop-color="#fff6c8"/><stop offset=".45" stop-color="#ffd54f"/><stop offset="1" stop-color="#c98a12"/></radialGradient></defs>
<rect x="22" y="13" width="12" height="14" fill="#7a4520" stroke="#3b3355" stroke-width="2.5"/><rect x="17" y="11" width="7" height="18" rx="2" fill="#e0a42a" stroke="#3b3355" stroke-width="2.2"/>
<circle cx="11" cy="20" r="9.5" fill="url(#{id})" stroke="#3b3355" stroke-width="2.5"/><circle cx="8" cy="16.5" r="2.4" fill="#fff" opacity=".85"/><path d="M1.5 20 h-1" stroke="#3b3355" stroke-width="3" stroke-linecap="round"/></svg>"##
    )
}

/// แกนม้วนกระดาษบน/ล่างตอนเปิด: หัวทอง + ม้วนกระดาษทรงกระบอก + หัวทอง
fn roller(bottom: bool) -> impl IntoView {
    let side = if bottom { "bot" } else { "top" };
    let left = finial(&format!("rlGold-{side}-l"));
    let right = finial(&format!("rlGold-{side}-r"));
    view! {
        <div class="roller" class:bottom=bottom>
            <span class="fin-wrap" inner_html=left></span>
            <span class="roll"></span>
            <span class="fin-wrap r" inner_html=right></span>
        </div>
    }
}

/// เครื่องประดับหัวกระดาษ: พระจันทร์เสี้ยว + ดาว + เส้นลาย
const HEAD_ORNAMENT: &str = r##"<svg viewBox="0 0 220 26" aria-hidden="true"><path d="M8 13 H84 M136 13 H212" stroke="#b8862f" stroke-width="1.6" stroke-linecap="round"/><path d="M84 13 l5 -4 l5 4 l-5 4 Z M126 13 l5 -4 l5 4 l-5 4 Z" fill="#d9a53a" stroke="#8a5a1a" stroke-width="1"/><circle cx="8" cy="13" r="2.2" fill="#d9a53a"/><circle cx="212" cy="13" r="2.2" fill="#d9a53a"/>
<path d="M114 4 A9.5 9.5 0 1 0 114 22 A7.6 7.6 0 1 1 114 4 Z" fill="#ffd54f" stroke="#8a5a1a" stroke-width="1.4"/><path d="M118 8 l1 -2.6 l1 2.6 l2.6 1 l-2.6 1 l-1 2.6 l-1 -2.6 l-2.6 -1 Z" fill="#fff3b0" stroke="#8a5a1a" stroke-width=".7"/></svg>"##;
/// เส้นคั่นลายเถา
const DIVIDER: &str = r##"<svg viewBox="0 0 220 16" aria-hidden="true"><path d="M20 8 C50 2 70 14 100 8 M120 8 C150 2 170 14 200 8" fill="none" stroke="#c4964f" stroke-width="1.6" stroke-linecap="round"/><path d="M110 3 l3 5 l-3 5 l-3 -5 Z" fill="#d9a53a" stroke="#8a5a1a" stroke-width=".9"/></svg>"##;
/// ตราครั่งเล็กท้ายลายเซ็น
const STAMP: &str = r##"<svg viewBox="0 0 40 40" aria-hidden="true"><defs><radialGradient id="stWax" cx=".38" cy=".32"><stop offset="0" stop-color="#ff8a8a"/><stop offset=".5" stop-color="#d42f45"/><stop offset="1" stop-color="#8e1529"/></radialGradient></defs><path d="M20 3 C26 3 29 7 32 9 C37 11 37 17 36 20 C38 26 34 31 30 33 C27 37 22 38 18 36 C12 37 7 33 6 28 C2 24 3 17 6 14 C6 8 11 4 16 4 Z" fill="url(#stWax)" stroke="#3b3355" stroke-width="2"/><g fill="#9e1a30" stroke="#ff8f8f" stroke-width=".6"><ellipse cx="20" cy="23" rx="4.4" ry="3.6"/><ellipse cx="14.8" cy="17.4" rx="1.8" ry="2.3"/><ellipse cx="18.3" cy="14.6" rx="1.8" ry="2.3"/><ellipse cx="21.7" cy="14.6" rx="1.8" ry="2.3"/><ellipse cx="25.2" cy="17.4" rx="1.8" ry="2.3"/></g><path d="M10 12 C12 8 15 7 18 7" fill="none" stroke="#fff" stroke-width="1.6" stroke-linecap="round" opacity=".7"/></svg>"##;

#[component]
pub fn WeeklyScroll() -> impl IntoView {
    let st = use_app();
    // ม้วนล่าสุด = แถวแรกที่เริ่มวันเสาร์ (แถวแบบเก่าที่เริ่มวันจันทร์ไม่นับ)
    let current = Memo::new(move |_| st.weeks.with(|w| w.iter().find(|w| w.week_start.weekday() == Weekday::Sat).cloned()));
    let phase = RwSignal::new(Phase::Sealed);
    // ม้วนเปลี่ยน (เสาร์ใหม่มาถึง) → เช็กว่าเคยเปิดม้วนนี้หรือยัง
    Effect::new(move |_| {
        let opened = LocalStorage::get::<String>(KEY).ok();
        phase.set(match current.get() {
            Some(w) if opened.as_deref() == Some(w.week_start.to_string().as_str()) => Phase::Open,
            _ => Phase::Sealed,
        });
    });
    let open = move |_| {
        if let Some(w) = current.get_untracked() {
            let _ = LocalStorage::set(KEY, w.week_start.to_string());
            if crate::fx::reduced_motion() {
                phase.set(Phase::Open);
            } else {
                phase.set(Phase::Opening);
                set_timeout(
                    move || {
                        if phase.try_get_untracked() == Some(Phase::Opening) {
                            phase.try_set(Phase::Open);
                        }
                    },
                    std::time::Duration::from_millis(5500),
                );
            }
        }
    };

    view! {
        <section class="card scroll-card">
            {move || {
                let l = st.lang.get();
                let today = st.today.get();
                let next_issue = piggy_core::brain::scroll_day(today) + Duration::days(7);
                let days_left = (next_issue - today).num_days();
                match (current.get(), phase.get()) {
                    // ยังไม่มีม้วน: ม้วนแรกกำลังเดินทางมา (นับถอยหลังถึงวันเสาร์)
                    (None, _) => {
                        // วันที่จดรายจ่ายเองไว้แล้ว — ถ้ายังไม่ถึง 3 วันค่อยบอกให้จดเพิ่ม
                        let logged_days = st.txs.with(|t| {
                            t.iter().filter(|t| t.kind == piggy_core::Kind::Expense && !t.is_auto()).map(|t| t.date).collect::<std::collections::BTreeSet<_>>().len()
                        });
                        let when = match l {
                            Lang::Th => if days_left == 1 { "พรุ่งนี้ (วันเสาร์)".to_string() } else { format!("วันเสาร์ที่ {}", i18n::date_short(l, next_issue)) },
                            Lang::En => if days_left == 1 { "tomorrow (Saturday)".to_string() } else { format!("on Saturday {}", i18n::date_short(l, next_issue)) },
                        };
                        view! {
                            <div class="scroll-stage waiting">
                                <div class="ss-wrap" inner_html=sealed_art()></div>
                                <span class="moon-badge">
                                    <b>{days_left}</b>
                                    <small>{tr(l, "วัน", if days_left == 1 { "day" } else { "days" })}</small>
                                </span>
                            </div>
                            <p class="scroll-cap">
                                <b>{tr(l, "คัมภีร์ม้วนแรกกำลังเดินทางมา", "Your first scroll is on its way")}</b><br/>
                                {match l { Lang::Th => format!("จะมาถึง{when}", ), Lang::En => format!("Arrives {when}") }}
                                {(logged_days < 3).then(|| view! {
                                    <><br/><small class="muted">{tr(l, "จดรายจ่ายให้ได้อย่างน้อย 3 วัน แม่หมอเหมียวถึงจะอ่านดวงการเงินได้นะคะ", "Log at least 3 days of spending so Madam Meow can read your fortune")}</small></>
                                })}
                            </p>
                        }.into_any()
                    }
                    // มาแล้ว ยังผนึกอยู่: แตะเพื่อแกะ
                    (Some(w), Phase::Sealed) => view! {
                        <button class="scroll-stage sealed" on:click=open aria-label=move || tr(st.lang.get(), "แกะผนึกม้วนคัมภีร์", "Break the seal")>
                            <div class="ss-wrap" inner_html=sealed_art()></div>
                        </button>
                        <p class="scroll-cap">
                            <b class="hand scroll-new">{tr(l, "คัมภีร์ม้วนใหม่มาถึงแล้ว!", "A new scroll has arrived!")}</b><br/>
                            {match l {
                                Lang::Th => format!("คำทำนายสัปดาห์ {} – {}", i18n::date_short(l, w.week_start), i18n::date_short(l, w.through)),
                                Lang::En => format!("Reading for {} – {}", i18n::date_short(l, w.week_start), i18n::date_short(l, w.through)),
                            }}<br/>
                            <span class="tap-hint">{tr(l, "แตะที่ตราประทับเพื่อแกะผนึก", "Tap the seal to break it")}</span>
                        </p>
                    }.into_any(),
                    // กำลังคลี่ / เปิดแล้ว
                    (Some(w), ph) => {
                        let (title, facts, paras) = content(l, &w);
                        let animate = ph == Phase::Opening;
                        // ตัวหนังสือทีละคำ: ทุกคำมีลำดับต่อกันทั้งม้วน (หัวเรื่อง → ตัวเลข → คำแนะนำ → ลายเซ็น)
                        let counter = std::cell::Cell::new(0_usize);
                        let ink = |text: &str| -> AnyView {
                            if !animate {
                                return text.to_string().into_any();
                            }
                            words(text, l).into_iter().map(|w| {
                                let i = counter.get();
                                counter.set(i + 1);
                                view! { <span class="ink" style=format!("--i:{i}")>{w}</span> }
                            }).collect_view().into_any()
                        };
                        let title_v = ink(&title);
                        let facts_v = ink(&facts);
                        let paras_v: Vec<AnyView> = paras.iter().map(|p| { let v = ink(p); view! { <p class="scroll-p">{v}</p> }.into_any() }).collect();
                        let sign_v = ink(tr(l, "— แม่หมอเหมียว", "— Madam Meow"));
                        // จำนวนคำทั้งหมด → ตราครั่งท้ายลายเซ็นประทับลงหลังคำสุดท้ายพอดี
                        let total = counter.get();
                        view! {
                            <div class="scroll" class:opening=animate class:open=!animate style=format!("--n:{total}")>
                                // ตอนแกะ: ม้วนผนึกเดิมโผล่ค้างไว้ ตราร้าว → แตก → จางหาย แล้วกระดาษค่อยคลี่
                                {animate.then(|| view! { <div class="ss-wrap cracking" inner_html=sealed_art()></div> })}
                                {roller(false)}
                                <div class="paper">
                                    <div class="paper-in">
                                        <i class="corner tl"></i><i class="corner tr"></i><i class="corner bl"></i><i class="corner br"></i>
                                        <div class="orn" inner_html=HEAD_ORNAMENT></div>
                                        <h3 class="hand scroll-title">{title_v}</h3>
                                        <p class="scroll-facts">{facts_v}</p>
                                        <div class="orn div" inner_html=DIVIDER></div>
                                        {paras_v}
                                        <div class="scroll-sign">
                                            <span class="hand">{sign_v}</span>
                                            <span class="stamp" inner_html=STAMP></span>
                                        </div>
                                    </div>
                                </div>
                                {roller(true)}
                            </div>
                            <p class="scroll-cap small muted">{match l {
                                Lang::Th => format!("ม้วนใหม่จะมาแทนวันเสาร์ที่ {} · เขียนโดย AI จากตัวเลขจริงของคุณ", i18n::date_short(l, next_issue)),
                                Lang::En => format!("A new scroll replaces this one on Sat {} · written by AI from your real numbers", i18n::date_short(l, next_issue)),
                            }}</p>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}
