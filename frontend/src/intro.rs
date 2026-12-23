//! แอนิเมชันทักทายตอนเปิดแอป
//!
//! - ธีม Pokémon: เล่นวิดีโอพื้นหลัง 3D Parallax เต็มจอตอนเข้าแอปใหม่ครั้งแรก กด "ข้าม" ได้ทันที
//!   ถ้าไม่กด จะเล่นจนจบคลิปแล้วค่อยเปิดเข้าแอป (เมื่อเข้าแอปแล้วพื้นหลังจะหยุดนิ่ง ไม่ลายตา)
//! - ธีมปกติ: หมูน้อยเด้ง → "สวัสดี" + ชื่อ (วันละครั้ง) แตะเพื่อข้ามได้

use crate::i18n::{self, tr, Lang};
use crate::icons;
use crate::state::use_app;
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use std::cell::Cell;
use std::time::Duration;

const KEY: &str = "piggynote.intro";

thread_local! {
    /// เล่นวิดีโอเปิดแอปธีม Pokémon แค่ครั้งเดียวต่อการเปิดแอปใหม่แต่ละครั้ง (เปลี่ยนแท็บไม่เล่นซ้ำ)
    static POKE_INTRO_SHOWN: Cell<bool> = const { Cell::new(false) };
}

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
    let reduce_motion = web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches());

    if st.pack.get_untracked().is_pokemon() {
        return view! { <PokemonVideoIntro reduce_motion=reduce_motion/> }.into_any();
    }

    let today = i18n::today().to_string();
    let seen_today = LocalStorage::get::<String>(KEY).ok().as_deref() == Some(today.as_str());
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
        if stage.try_get_untracked() != Some(Stage::Hello) {
            return;
        }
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
    .into_any()
}

/// ฉากเปิดแอปแบบวิดีโอ 3D Parallax เต็มจอ (เล่นครั้งเดียวจนจบแล้วเข้าแอป · แตะตรงไหนก็ได้เพื่อข้ามทันที)
#[component]
fn PokemonVideoIntro(reduce_motion: bool) -> impl IntoView {
    let st = use_app();
    let should_play = !reduce_motion && !POKE_INTRO_SHOWN.with(|s| s.replace(true));
    if !should_play {
        body_class("anim", true);
        set_timeout(move || body_class("anim", false), Duration::from_millis(1200));
        return None;
    }

    let stage = RwSignal::new(Stage::Hello);
    let progress = RwSignal::new(0.0f64);
    let needs_tap = RwSignal::new(false);
    let video_err = RwSignal::new(false);
    let vid = NodeRef::<leptos::html::Video>::new();

    let c = st.clock.get_untracked();
    let wp = crate::pack::poke_wallpaper_for(c.today, c.minute);
    let scene_key = wp.key;
    let poster_url = wp.url;
    let video_url = crate::pack::scene_video_for_key(scene_key).unwrap_or(crate::pack::SCENE_TOTODILE_VIDEO);

    body_class("chat-lock", true);
    on_cleanup(move || body_class("chat-lock", false));

    let finish = move || {
        if stage.try_get_untracked() != Some(Stage::Hello) {
            return;
        }
        if let Some(el) = vid.try_get_untracked().flatten() {
            let _ = el.pause();
        }
        stage.try_set(Stage::Leaving);
        body_class("chat-lock", false);
        set_timeout(move || { stage.try_set(Stage::Hidden); }, Duration::from_millis(420));
    };

    // เริ่มเล่นทันทีที่ <video> mount (loop = false เพื่อเล่นจนจบแล้วเปิดแอป)
    Effect::new(move |_| {
        if let Some(el) = vid.get() {
            crate::pack::play_inline_video(&el, false);
        }
    });

    // กันกรณีโหมดประหยัดแบต iOS บล็อก autoplay → ขึ้นภาพนิ่งไว้และพาเข้าแอปเองไม่ให้ค้าง (แตะตรงไหนก็ได้เข้าทันที)
    set_timeout(
        move || {
            if stage.try_get_untracked() != Some(Stage::Hello) {
                return;
            }
            let stalled = vid
                .try_get_untracked()
                .flatten()
                .is_some_and(|el| el.paused() && el.current_time() < 0.05);
            if stalled {
                needs_tap.try_set(true);
                set_timeout(
                    move || {
                        let still_stalled = vid
                            .try_get_untracked()
                            .flatten()
                            .is_some_and(|el| el.paused() && el.current_time() < 0.1);
                        if still_stalled {
                            finish();
                        }
                    },
                    Duration::from_millis(2400),
                );
            }
        },
        Duration::from_millis(1200),
    );

    // Watchdog เผื่อเน็ตค้างระหว่างสตรีม (คลิปยาว 10 วินาที → สูงสุด 13 วิเข้าแอปเสมอ)
    set_timeout(finish, Duration::from_millis(13_000));

    let try_play = move |_| {
        if stage.try_get_untracked() != Some(Stage::Hello) {
            return;
        }
        if let Some(el) = vid.try_get_untracked().flatten() {
            crate::pack::play_inline_video(&el, false);
            if !el.paused() {
                needs_tap.try_set(false);
            }
        }
    };

    let on_timeupdate = move |_| {
        if let Some(el) = vid.try_get_untracked().flatten() {
            let dur = el.duration();
            let cur = el.current_time();
            if cur > 0.05 {
                needs_tap.try_set(false);
            }
            if dur.is_finite() && dur > 0.0 {
                progress.try_set((cur / dur * 100.0).clamp(0.0, 100.0));
            }
        }
    };

    let on_ended = move |_| {
        progress.try_set(100.0);
        finish();
    };

    let on_error = move |_| {
        video_err.try_set(true);
        set_timeout(finish, Duration::from_millis(1400));
    };

    let on_skip_any = move |_| {
        finish();
    };

    let on_keydown = move |ev: leptos::ev::KeyboardEvent| {
        if matches!(ev.key().as_str(), "Escape" | "Enter" | " ") {
            ev.prevent_default();
            finish();
        }
    };

    Some(view! {
        <Show when=move || stage.get() != Stage::Hidden>
            <div
                class="poke-intro"
                class:leave=move || stage.get() == Stage::Leaving
                role="dialog"
                aria-modal="true"
                tabindex="0"
                aria-label=move || tr(st.lang.get(), "วิดีโอเปิดแอป แตะตรงไหนก็ได้เพื่อข้าม", "Opening animation, tap anywhere to skip")
                on:click=on_skip_any
                on:keydown=on_keydown
            >
                // ภาพนิ่งรองพื้นทันที กันจอดำระหว่างบัฟเฟอร์หรือตอนโหมดประหยัดแบต
                <img
                    class=format!("poke-intro-poster scene-{scene_key}")
                    src=poster_url
                    alt=""
                    decoding="async"
                />
                <Show when=move || !video_err.get()>
                    <video
                        node_ref=vid
                        class=format!("poke-intro-vid scene-{scene_key}")
                        src=video_url
                        poster=poster_url
                        autoplay=true
                        r#loop=false
                        muted=true
                        prop:muted=true
                        playsinline=true
                        preload="auto"
                        on:loadeddata=try_play
                        on:canplay=try_play
                        on:timeupdate=on_timeupdate
                        on:ended=on_ended
                        on:error=on_error
                    ></video>
                </Show>

                <button
                    type="button"
                    class="poke-intro-skip"
                    on:click=move |ev| {
                        ev.stop_propagation();
                        finish();
                    }
                >
                    {move || tr(st.lang.get(), "ข้าม ›", "Skip ›")}
                </button>

                <div class="poke-intro-foot">
                    <div class="poke-intro-meta">
                        <b class="hand">{move || {
                            let l = st.lang.get();
                            let name = st.profile.with(|p| p.as_ref().and_then(|p| p.nickname.clone())).unwrap_or_default();
                            let name = name.trim().to_string();
                            match (name.is_empty(), l) {
                                (false, Lang::Th) => format!("สวัสดีเทรนเนอร์ {name} ⚡"),
                                (false, Lang::En) => format!("Hi Trainer {name} ⚡"),
                                (true, _) => tr(l, "กระปุกจด · PokéWallet ⚡", "PiggyNote · PokéWallet ⚡").to_string(),
                            }
                        }}</b>
                        <small>{move || {
                            let l = st.lang.get();
                            if needs_tap.get() {
                                tr(l, "แตะตรงไหนก็ได้เพื่อเข้าแอป", "Tap anywhere to enter")
                            } else {
                                tr(l, "แตะตรงไหนก็ได้เพื่อข้าม", "Tap anywhere to skip")
                            }
                        }}</small>
                    </div>
                    <div class="poke-intro-bar" aria-hidden="true">
                        <i style=move || format!("width:{:.1}%", progress.get())></i>
                    </div>
                </div>
            </div>
        </Show>
    })
}
