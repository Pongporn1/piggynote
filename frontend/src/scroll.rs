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
fn words(text: &str, l: Lang) -> Vec<String> {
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
            phase.set(if crate::fx::reduced_motion() { Phase::Open } else { Phase::Opening });
        }
    };

    view! {
        <section class="card scroll-card">
            {move || {
                let l = st.lang.get();
                let today = st.clock.get().today;
                let next_issue = piggy_core::brain::scroll_day(today) + Duration::days(7);
                let tomorrow = next_issue - today == Duration::days(1);
                match (current.get(), phase.get()) {
                    // ยังไม่มีม้วน: ม้วนแรกกำลังเดินทางมา
                    (None, _) => view! {
                        <div class="scroll sealed waiting">
                            <i class="rod"></i><div class="paper rolled"></div><i class="rod"></i>
                        </div>
                        <p class="scroll-cap">{match l {
                            Lang::Th => format!("ม้วนคัมภีร์ม้วนแรกจะมาถึง{} — จดรายจ่ายให้ได้อย่างน้อย 3 วันก่อนนะคะ",
                                if tomorrow { "พรุ่งนี้ (วันเสาร์)".to_string() } else { format!("วันเสาร์ที่ {}", i18n::date_short(l, next_issue)) }),
                            Lang::En => format!("Your first scroll arrives {} — log at least 3 days of spending first",
                                if tomorrow { "tomorrow (Saturday)".to_string() } else { format!("on Saturday {}", i18n::date_short(l, next_issue)) }),
                        }}</p>
                    }.into_any(),
                    // มาแล้ว ยังผนึกอยู่
                    (Some(w), Phase::Sealed) => view! {
                        <button class="scroll sealed" on:click=open aria-label=move || tr(st.lang.get(), "แกะผนึกม้วนคัมภีร์", "Break the seal")>
                            <i class="scroll-glow"></i>
                            <i class="rod"></i>
                            <div class="paper rolled"><i class="ribbon"></i></div>
                            <i class="rod"></i>
                            <span class="seal">"🐾"</span>
                            <i class="spark s1">"✦"</i><i class="spark s2">"✦"</i><i class="spark s3">"✧"</i>
                        </button>
                        <p class="scroll-cap"><b>{match l {
                            Lang::Th => format!("คัมภีร์ประจำสัปดาห์ {} – {} มาถึงแล้ว!", i18n::date_short(l, w.week_start), i18n::date_short(l, w.through)),
                            Lang::En => format!("This week's scroll ({} – {}) has arrived!", i18n::date_short(l, w.week_start), i18n::date_short(l, w.through)),
                        }}</b><br/>{tr(l, "แตะที่ตราประทับเพื่อแกะผนึก", "Tap the seal to open it")}</p>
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
                        let paras_v: Vec<AnyView> = paras.iter().map(|p| { let v = ink(p); view! { <p>{v}</p> }.into_any() }).collect();
                        let sign_v = ink(tr(l, "— แม่หมอเหมียว", "— Madam Meow"));
                        view! {
                            <div class="scroll" class:opening=animate class:open=!animate>
                                <i class="rod"></i>
                                <div class="paper">
                                    <div class="paper-in">
                                        <h3 class="hand scroll-title">{title_v}</h3>
                                        <p class="scroll-facts">{facts_v}</p>
                                        <i class="scroll-rule"></i>
                                        {paras_v}
                                        <p class="scroll-sign hand">{sign_v}</p>
                                    </div>
                                </div>
                                <i class="rod"></i>
                                {animate.then(|| view! { <span class="seal breaking">"🐾"</span> })}
                            </div>
                            <p class="scroll-cap small muted">{match l {
                                Lang::Th => format!("ม้วนใหม่จะมาแทนวันเสาร์ {} · เขียนโดย AI จากตัวเลขจริงของคุณ", i18n::date_short(l, next_issue)),
                                Lang::En => format!("A new scroll replaces this one on Sat {} · written by AI from your real numbers", i18n::date_short(l, next_issue)),
                            }}</p>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}
