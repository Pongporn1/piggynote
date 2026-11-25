//! หนังสั้นหน้าเข้าสู่ระบบ "หนึ่งวันของกระปุก" (~20 วินาที)
//!
//! เรื่อง: กลางคืนเงินหาย → น้องต่ายกับแรคคูนช่วยจด → คุณฮูก/จิ้งจอก/ลุงเต่าคุมบัญชี
//!        → แม่หมอเหมียวทำนายอนาคต (ชิบะคุมวินัย สลอธให้ใจเย็น กระรอกหยอดเหรียญ)
//!        → เหรียญบินกลับเข้ากระปุก ทั้งทีมโพสท่า โลโก้ขึ้น
//!
//! ทำด้วย SVG + CSS ทั้งหมด (ไม่ใช่ไฟล์วิดีโอ): เบา คมทุกจอ ใช้ตัวละครชุดเดียวกับในแอป
//! จังหวะทุกอย่างอยู่ใน style.css ช่วง FILM:BEGIN–END ซึ่งสร้างจาก tools/film_css.py
//!
//! - เล่นเต็มเรื่องแค่ครั้งแรกของเครื่องนี้ ครั้งต่อไปเปิดมาที่ฉากจบ (มีปุ่ม "ดูอีกครั้ง")
//! - กด "ข้าม" ได้ตลอด · เครื่องที่ตั้ง "ลดการเคลื่อนไหว" จะเห็นฉากจบนิ่งๆ ไม่เล่นเอง
//! - ฟอร์มเข้าสู่ระบบอยู่ข้างๆ กดได้ตลอด ไม่ต้องรอหนังจบ

use crate::cast::{sticker, Who};
use crate::i18n::tr;
use crate::state::use_app;
use leptos::prelude::*;

/// ดาวบนฟ้ากลางคืน (x cqw, y cqh)
const STARS: [(u8, u8); 10] = [(6, 10), (18, 24), (29, 7), (41, 18), (55, 6), (63, 26), (88, 30), (12, 42), (93, 12), (70, 9)];

const SEEN_KEY: &str = "piggynote.film_seen";
/// ความยาวหนัง (ต้องตรงกับ DUR ใน tools/film_css.py)
const LENGTH_MS: u64 = 20_000;

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// ตัวละครในหนัง: (ใคร, ชื่อคลาส) — ตำแหน่ง/ท่าทางของแต่ละตัวอยู่ใน CSS .f-<ชื่อ>
const CAST: [(Who, &str); 9] = [
    (Who::Owl, "owl"),
    (Who::Shiba, "shiba"),
    (Who::Cat, "cat"),
    (Who::Fox, "fox"),
    (Who::Sloth, "sloth"),
    (Who::Squirrel, "squirrel"),
    (Who::Rabbit, "rabbit"),
    (Who::Raccoon, "raccoon"),
    (Who::Turtle, "turtle"),
];

const COIN: &str = r##"<svg viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="17" fill="#ffd36e" stroke="#3b3355" stroke-width="3"/><circle cx="20" cy="20" r="11" fill="none" stroke="#e8a93a" stroke-width="2.5"/><text x="20" y="26.5" text-anchor="middle" font-size="17" font-weight="800" fill="#b5741c" font-family="system-ui,sans-serif">฿</text></svg>"##;
const NOTE: &str = r##"<svg viewBox="0 0 40 48" aria-hidden="true"><path d="M4 3h32v40l-5-3-5 3-5-3-5 3-5-3-7 3z" fill="#fffdf6" stroke="#3b3355" stroke-width="2.5" stroke-linejoin="round"/><path d="M10 13h20M10 20h20M10 27h13" stroke="#b9a3ef" stroke-width="3" stroke-linecap="round"/></svg>"##;
const BARS: &str = r##"<svg viewBox="0 0 120 90" aria-hidden="true"><path d="M6 84h108" stroke="#3b3355" stroke-width="4" stroke-linecap="round"/><rect class="fb1" x="14" y="44" width="22" height="38" rx="5" fill="#ffc2d1" stroke="#3b3355" stroke-width="3"/><rect class="fb2" x="49" y="26" width="22" height="56" rx="5" fill="#b9e4c9" stroke="#3b3355" stroke-width="3"/><rect class="fb3" x="84" y="8" width="22" height="74" rx="5" fill="#ffe59a" stroke="#3b3355" stroke-width="3"/></svg>"##;
const FORECAST: &str = r##"<svg viewBox="0 0 300 100" aria-hidden="true"><path d="M8 92h284" stroke="currentColor" stroke-width="2" stroke-dasharray="4 7" opacity=".45"/><path class="ff-line" d="M10 80 C50 74 70 86 105 66 S165 62 190 46 S250 30 268 16" fill="none" stroke="#ffe59a" stroke-width="7" stroke-linecap="round" pathLength="1"/><g class="ff-flag"><path d="M268 16V-6" stroke="#fffdf6" stroke-width="3" stroke-linecap="round"/><path d="M268 -6l22 7-22 7z" fill="#7ee0a8" stroke="#3b3355" stroke-width="2" stroke-linejoin="round"/><circle cx="268" cy="16" r="7" fill="#ffe59a" stroke="#3b3355" stroke-width="3"/></g></svg>"##;
const MOON: &str = r##"<svg viewBox="0 0 60 60" aria-hidden="true"><path d="M40 6a24 24 0 1 0 14 40A20 20 0 0 1 40 6z" fill="#fff3c4"/></svg>"##;
const SUN: &str = r##"<svg viewBox="0 0 80 80" aria-hidden="true"><g stroke="#ffb347" stroke-width="5" stroke-linecap="round"><path d="M40 4v10M40 66v10M4 40h10M66 40h10M14 14l7 7M59 59l7 7M14 66l7-7M59 21l7-7"/></g><circle cx="40" cy="40" r="17" fill="#ffd36e" stroke="#3b3355" stroke-width="3"/></svg>"##;
const SPARKS: &str = r##"<svg viewBox="0 0 120 80" aria-hidden="true"><g fill="#ffe59a" stroke="#3b3355" stroke-width="2" stroke-linejoin="round"><path class="fs1" d="M14 30l4-10 4 10 10 4-10 4-4 10-4-10-10-4z"/><path class="fs2" d="M96 14l3-8 3 8 8 3-8 3-3 8-3-8-8-3z"/><path class="fs3" d="M104 58l3-8 3 8 8 3-8 3-3 8-3-8-8-3z"/><path class="fs2" d="M30 66l2-6 2 6 6 2-6 2-2 6-2-6-6-2z"/></g></svg>"##;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Play,
    Done,
}

#[component]
pub fn Film() -> impl IntoView {
    let st = use_app();
    let seen = storage().and_then(|s| s.get_item(SEEN_KEY).ok().flatten()).is_some();
    // ครั้งแรกเล่นเอง / เคยดูแล้ว หรือเครื่องขอให้ลดการเคลื่อนไหว → เปิดมาที่ฉากจบ
    let mode = RwSignal::new(if seen || reduced_motion() { Mode::Done } else { Mode::Play });
    // รอบการเล่น — กันตัวจับเวลาของรอบเก่ามาปิดหนังรอบใหม่
    let round = StoredValue::new(0u32);
    let finish = move || {
        mode.try_set(Mode::Done);
        if let Some(s) = storage() {
            let _ = s.set_item(SEEN_KEY, "1");
        }
    };
    let schedule = move || {
        let Some(cur) = round.try_get_value() else { return };
        let my = cur + 1;
        round.try_set_value(my);
        set_timeout(
            move || {
                if round.try_get_value() == Some(my) && mode.try_get_untracked() == Some(Mode::Play) {
                    finish();
                }
            },
            std::time::Duration::from_millis(LENGTH_MS + 300),
        );
    };
    if mode.get_untracked() == Mode::Play {
        schedule();
    }
    let replay = move |_| {
        round.try_update_value(|r| *r += 1);
        mode.try_set(Mode::Done);
        // ถอดคลาส play ออกก่อน 1 เฟรม แล้วใส่กลับ → แอนิเมชันเริ่มนับใหม่จากวินาทีที่ 0
        request_animation_frame(move || {
            if mode.try_set(Mode::Play).is_some() {
                schedule();
            }
        });
    };
    let skip = move |_| {
        round.update_value(|r| *r += 1);
        finish();
    };
    let t = move |th: &'static str, en: &'static str| move || tr(st.lang.get(), th, en);
    view! {
        <div class="film" class:play=move || mode.get() == Mode::Play class:done=move || mode.get() == Mode::Done
            role="img" aria-label=t("หนังสั้นแนะนำแอป: ทีมกระปุกจดช่วยกันจดรายจ่าย ดูบัญชี ทำนายเงิน จนเหรียญกลับเข้ากระปุก",
                                     "Intro film: the PiggyNote team records spending, keeps the books and forecasts money until the coins come home")>
            // 3 ชั้นซ้อนกัน วางตรงตำแหน่งเดียวกันเป๊ะ (กล่องฉาก 4:3 ดู .film-sky / .film-cast / .film-fx ใน style.css):
            //   film-sky  = ฉากหลังที่ยืดออกไปเต็มจอ (ไม่ตัดขอบ)
            //   film-cast = ตัวละคร + ของประกอบ (ตัดขอบซ้าย/ขวา ตัวที่เดินเข้าฉากจะโผล่จากขอบกล่อง ไม่ลอยค้างกลางจอ)
            //   film-fx   = แฟลชกล้อง (ทับทุกอย่าง เต็มจอ)
            <div class="film-sky" aria-hidden="true">
                // ฉากหลัง: กลางวัน (ล่างสุด) → กลางคืน (ทับอยู่ตอนต้นเรื่อง) → แสงลูกแก้ว (ตอนแม่หมอทำนาย)
                <i class="f-day"></i>
                <span class="f-el f-sun" inner_html=SUN></span>
                <i class="f-floor"></i>
                <div class="f-el f-night">
                    <span class="f-moon" inner_html=MOON></span>
                    {STARS.iter().enumerate().map(|(i, (x, y))| view! { <i class="f-star" style=format!("--k:{i};left:{x}cqw;top:{y}cqh")></i> }).collect_view()}
                </div>
                <i class="f-el f-mystic"></i>
            </div>
            <div class="film-cast" aria-hidden="true">
                <span class="f-el f-fore" inner_html=FORECAST></span>
                <span class="f-el f-glow"></span>
                // ตัวละคร (ลำดับ = ใครยืนหน้าใคร)
                {move || {
                    let l = st.lang.get();
                    CAST.iter().map(|(w, k)| view! {
                        <span class=format!("f-el f-actor f-{k}")><span class="f-in"><span class="f-bob">{sticker(*w, l, 100)}</span></span></span>
                    }).collect_view()
                }}
                <span class="f-el f-actor f-pig"><span class="f-in"><span class="f-bob" inner_html=move || crate::mascot::svg(st.lang.get())></span></span></span>
                // ของประกอบ
                <span class="f-el f-coin f-coin0" inner_html=COIN></span>
                {(0..3).map(|i| view! { <span class=format!("f-el f-note f-note{i}") inner_html=NOTE></span> }).collect_view()}
                <span class="f-el f-bars" inner_html=BARS></span>
                {(1..=6).map(|i| view! { <span class=format!("f-el f-coin f-coin{i}") inner_html=COIN></span> }).collect_view()}
                <span class="f-el f-coin f-toss" inner_html=COIN></span>
                <span class="f-el f-say f-snap">{t("แชะ!", "Snap!")}</span>
                <span class="f-el f-say f-foxsay">{t("ต้นยังติด ฿200 นะ", "Ton still owes ฿200")}</span>
                <span class="f-el f-say f-whistle">{t("ปี๊ดด! คุมงบ!", "Tweet! Budget!")}</span>
                <span class="f-el f-say f-wait">{t("รอก่อน… ค่อยซื้อ…", "Wait… buy later…")}</span>
                <span class="f-el f-sparks" inner_html=SPARKS></span>
                // คำบรรยาย
                <p class="f-el f-cap hand f-cap1">{t("เงินหายไปไหนหมด…?", "Where did all my money go…?")}</p>
                <p class="f-el f-cap hand f-cap2">{t("จดง่าย พิมพ์ก็ได้ ถ่ายสลิปก็ได้", "Log it fast — type it or snap the slip")}</p>
                <p class="f-el f-cap hand f-cap3">{t("รู้ทันทุกบาท ใครยืม บิลไหนจะมา", "Know every baht, every loan, every bill")}</p>
                <p class="f-el f-cap hand f-cap4">{t("แม่หมอทำนาย เงินจะพอถึงวันไหน", "See how long your money will last")}</p>
                <div class="f-el f-logo hand">{t("กระปุกจด", "PiggyNote")}</div>
                <div class="f-el f-tag">{t("จดง่าย · รู้ทัน · เงินพอ", "Log it · Know it · Make it last")}</div>
            </div>
            <div class="film-fx" aria-hidden="true"><i class="f-el f-flash"></i></div>
            <i class="film-bar" aria-hidden="true"></i>
            <Show when=move || mode.get() == Mode::Play>
                <button class="film-btn film-skip" on:click=skip>{t("ข้าม ›", "Skip ›")}</button>
            </Show>
            <Show when=move || mode.get() == Mode::Done>
                <button class="film-btn film-replay" on:click=replay aria-label=t("ดูหนังสั้นอีกครั้ง", "Watch the intro again")>{t("↻ ดูอีกครั้ง", "↻ Replay")}</button>
            </Show>
        </div>
    }
}
