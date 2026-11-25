//! แอนิเมชันทักทายตอนเปิดแอป (วันละครั้ง)
//!
//! ลำดับ: หมูน้อยเด้ง → "สวัสดี" + ชื่อ เขียนทีละตัวแบบลายมือ → ม่านเลื่อนขึ้น
//! → การ์ดในหน้าหลักค่อยๆ เด้งเข้ามาทีละใบ (CSS: .intro-on .pop)
//! แตะหน้าจอเพื่อข้ามได้

use crate::i18n::{self, tr};
use crate::icons;
use crate::state::use_app;
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use std::time::Duration;

const KEY: &str = "piggynote.intro";

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Hidden,
    Hello,
    Leaving,
}

fn body_class(name: &str, on: bool) {
    if let Some(b) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) {
        let cl = b.class_list();
        let _ = if on { cl.add_1(name) } else { cl.remove_1(name) };
    }
}

#[component]
pub fn Intro() -> impl IntoView {
    let st = use_app();
    let today = i18n::today().to_string();
    let seen_today = LocalStorage::get::<String>(KEY).ok().as_deref() == Some(today.as_str());
    let reduce_motion = web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches());
    let play = !seen_today && !reduce_motion;
    let stage = RwSignal::new(if play { Stage::Hello } else { Stage::Hidden });

    // ให้การ์ดเด้งเข้าตอนเปิดแอปครั้งแรกของ session (หลังจากนั้นไม่เด้งซ้ำทุกครั้งที่ข้อมูลเปลี่ยน)
    body_class("anim", true);
    body_class("intro-on", play);
    set_timeout(move || body_class("anim", false), Duration::from_millis(if play { 5400 } else { 1600 }));

    if play {
        let _ = LocalStorage::set(KEY, &today);
        set_timeout(move || if stage.try_get_untracked() == Some(Stage::Hello) { stage.try_set(Stage::Leaving); }, Duration::from_millis(3300));
        set_timeout(move || { stage.try_set(Stage::Hidden); body_class("intro-on", false); }, Duration::from_millis(4000));
    }
    let skip = move |_| {
        stage.try_set(Stage::Leaving);
        set_timeout(move || { stage.try_set(Stage::Hidden); body_class("intro-on", false); }, Duration::from_millis(500));
    };

    // "สวัสดี บอน!" แยกเป็นตัวอักษร ให้แต่ละตัวโผล่ตามกันเหมือนกำลังเขียน
    let greeting = move || {
        let l = st.lang.get();
        let name = st.profile.with(|p| p.as_ref().and_then(|p| p.nickname.clone())).unwrap_or_default();
        let hi = tr(l, "สวัสดี", "Hello");
        let text = if name.is_empty() { format!("{hi}!") } else { format!("{hi} {name}!") };
        // ภาษาไทยมีสระ/วรรณยุกต์ซ้อน → แยกตามกลุ่มตัวอักษร (ตัวหลัก + สระบน/ล่างที่ตามมา)
        let mut groups: Vec<String> = Vec::new();
        for ch in text.chars() {
            let combining = matches!(ch as u32, 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E);
            match groups.last_mut() {
                Some(g) if combining => g.push(ch),
                _ => groups.push(ch.to_string()),
            }
        }
        groups
            .into_iter()
            .enumerate()
            .map(|(i, g)| {
                let style = format!("--d:{}ms", 350 + i * 80);
                if g == " " {
                    view! { <span class="ch space" style=style>" "</span> }.into_any()
                } else {
                    view! { <span class="ch" style=style>{g}</span> }.into_any()
                }
            })
            .collect_view()
    };

    view! {
        <Show when=move || stage.get() != Stage::Hidden>
            <div class="intro" class:leave=move || stage.get() == Stage::Leaving on:click=skip>
                <span class="intro-pig" inner_html=icons::svg("piggy", 120, "#ffc2d1")></span>
                <h1 class="intro-hello">{greeting}</h1>
                <p class="intro-sub">{move || tr(st.lang.get(), "มาดูกระปุกวันนี้กัน~", "Let's check today's piggy bank~")}</p>
                <span class="intro-coin" inner_html=icons::svg("coin", 40, "#ffe59a")></span>
            </div>
        </Show>
    }
}
