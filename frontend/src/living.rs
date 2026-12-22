//! การ์ด Living AI บนหน้าแรก: แสดงบันทึกสดจากทีม AI ที่คอยดูแลอยู่เบื้องหลัง
//!
//! - มีจุดสถานะ `● กำลังดูแลอยู่` (compositor-only pulse animation, เคารพ prefers-reduced-motion)
//! - รองรับทั้งธีม Classic (น้องหมู/แม่หมอเหมียว/...) และธีม Pokémon (คู่หูโปเกม่อน + อนิเมชัน)
//! - กด "💬 คุยต่อ" เพื่อเปิดแชตพร้อมเติมคำถามบริบททันที · กด "ไปดู →" ข้ามหน้าได้ · กด "✓ รับทราบ" พับเป็นแถบจิ๋ว

use crate::api;
use crate::cast::{sticker_anim, Who};
use crate::i18n::{tr, Lang};
use crate::pack::PokeAnim;
use crate::state::{use_app, Tab};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::discipline::LivingLevel;
use piggy_core::living::FeedItem;

fn tab_from_str(s: &str) -> Option<Tab> {
    match s {
        "add" => Some(Tab::Add),
        "stats" => Some(Tab::Stats),
        "history" => Some(Tab::History),
        "recurring" => Some(Tab::Recurring),
        "loans" => Some(Tab::Loans),
        "discipline" => Some(Tab::Discipline),
        "savings" => Some(Tab::Savings),
        "wishlist" => Some(Tab::Wishlist),
        "settings" => Some(Tab::Settings),
        _ => None,
    }
}

fn relative_time(iso: Option<&str>, l: Lang) -> String {
    let Some(raw) = iso else {
        return tr(l, "เมื่อสักครู่", "just now").to_string();
    };
    let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) else {
        return tr(l, "วันนี้", "today").to_string();
    };
    let now_s = (js_sys::Date::now() / 1000.0) as i64;
    let diff = (now_s - dt.timestamp()).max(0);
    if diff < 90 {
        tr(l, "เมื่อสักครู่", "just now").to_string()
    } else if diff < 3600 {
        let m = diff / 60;
        match l {
            Lang::Th => format!("{m} นาทีก่อน"),
            Lang::En => format!("{m}m ago"),
        }
    } else if diff < 86_400 {
        let h = diff / 3600;
        match l {
            Lang::Th => format!("{h} ชม.ก่อน"),
            Lang::En => format!("{h}h ago"),
        }
    } else {
        let d = diff / 86_400;
        match l {
            Lang::Th => format!("{d} วันก่อน"),
            Lang::En => format!("{d}d ago"),
        }
    }
}

fn anim_for_mood(mood: &str) -> PokeAnim {
    match mood {
        "alert" => PokeAnim::Hurt,
        "happy" | "proud" => PokeAnim::Hop,
        "sleepy" => PokeAnim::Sleep,
        _ => PokeAnim::Idle,
    }
}

fn kind_badge(kind: &str, l: Lang, is_poke: bool) -> &'static str {
    match (kind, is_poke) {
        ("reaction", true) => tr(l, "⚡ ทักทันที", "⚡ Live reaction"),
        ("reaction", false) => tr(l, "✨ ทักทันที", "✨ Live note"),
        ("memory", _) => tr(l, "🧠 จำนิสัยใหม่", "🧠 Learned"),
        ("alert", true) => tr(l, "⚡ เตือนด่วน", "⚡ Alert"),
        ("alert", false) => tr(l, "🔔 เตือนล่วงหน้า", "🔔 Heads up"),
        (_, true) => tr(l, "กำลังดูแลอยู่", "Active"),
        (_, false) => tr(l, "กำลังดูแลอยู่", "Live"),
    }
}

#[component]
pub fn LivingFeed() -> impl IntoView {
    let st = use_app();
    let show_diary = RwSignal::new(false);

    view! {
        {move || {
            let l = st.lang.get();
            let profile = st.profile.get().unwrap_or_default();
            let living = profile.discipline.agent.living;
            if living == LivingLevel::Quiet {
                return None;
            }
            let items: Vec<FeedItem> = st.feed.get();
            if items.is_empty() {
                return None;
            }
            let is_poke = st.pack.get().is_pokemon();
            let unread_idx = items.iter().position(|x| !x.read);

            // ถ้าอ่านครบแล้วทั้งหมด → แสดงแถบจิ๋ว "กำลังเฝ้าดูให้" + กดกางดูบันทึกย้อนหลังได้
            let Some(idx) = unread_idx else {
                let count = items.len();
                let diary_items: Vec<FeedItem> = items.into_iter().take(4).collect();
                let expanded = show_diary.get();
                return Some(view! {
                    <div class="living-wrap pop" style="--i:1">
                        <button type="button" class="living-idle"
                            aria-expanded=move || if show_diary.get() { "true" } else { "false" }
                            on:click=move |_| show_diary.update(|v| *v = !*v)>
                            <span class="living-dot" aria-hidden="true"></span>
                            <span class="living-idle-txt">
                                {if is_poke {
                                    tr(l, "คู่หูกำลังเฝ้าดูแลอยู่", "Partner AI is watching")
                                } else {
                                    tr(l, "ทีม AI กำลังเฝ้าดูแลอยู่", "AI team is actively watching")
                                }}
                                " · "
                                {match l {
                                    Lang::Th => format!("บันทึกล่าสุด {count}"),
                                    Lang::En => format!("{count} recent"),
                                }}
                            </span>
                            <span class="living-chev">{if expanded { "▴" } else { "▾" }}</span>
                        </button>
                        <Show when=move || show_diary.get()>
                            <div class="living-diary">
                                {diary_items.clone().into_iter().map(|it| render_diary_row(st, it, l, is_poke)).collect_view()}
                            </div>
                        </Show>
                    </div>
                }.into_any());
            };

            let top = items[idx].clone();
            let older: Vec<FeedItem> = items
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != idx)
                .map(|(_, x)| x.clone())
                .take(3)
                .collect();
            let older_count = older.len();

            let who = Who::from_key(&top.who).unwrap_or(Who::Cat);
            let who_name = who.display_name(st, l);
            let mood_cls = match top.mood.as_str() {
                "alert" => "mood-alert",
                "happy" => "mood-happy",
                "proud" => "mood-proud",
                "sleepy" => "mood-sleepy",
                _ => "mood-warm",
            };
            let badge = kind_badge(&top.kind, l, is_poke);
            let ago = relative_time(top.created_at.as_deref(), l);
            let id_read = top.id.clone();
            let id_dismiss = top.id.clone();
            let ask_prompt = top.ask_prompt.clone();
            let target_tab = top.target_tab.as_deref().and_then(tab_from_str);
            let id_for_ask = top.id.clone();

            Some(view! {
                <div class="living-wrap pop" style="--i:1">
                    <div class=format!("card living-card {mood_cls}")>
                        <div class="living-head">
                            <span class="living-avatar">
                                {sticker_anim(who, l, if is_poke { 44 } else { 34 }, Some(anim_for_mood(&top.mood)))}
                            </span>
                            <div class="living-meta">
                                <div class="living-status-row">
                                    <span class="living-live">
                                        <span class="living-dot" aria-hidden="true"></span>
                                        {badge}
                                    </span>
                                    <span class="living-who small muted">{who_name}" · "{ago}</span>
                                </div>
                                <b class="living-title">{top.title.clone()}</b>
                            </div>
                            <button type="button" class="link small living-close"
                                aria-label=tr(l, "ซ่อนบันทึกนี้", "Dismiss note")
                                on:click=move |_| {
                                    let id = id_dismiss.clone();
                                    spawn_local(api::mark_feed_read(st, id, true));
                                }>"✕"</button>
                        </div>
                        <p class="small living-body">{top.body.clone()}</p>
                        <div class="living-actions">
                            {ask_prompt.map(|prompt| {
                                let id_mark = id_for_ask.clone();
                                view! {
                                    <button type="button" class="btn small living-chat-btn" on:click=move |_| {
                                        st.ask_prefill.set(Some(prompt.clone()));
                                        let id = id_mark.clone();
                                        spawn_local(api::mark_feed_read(st, id, false));
                                    }>
                                        {tr(l, "💬 คุยต่อ", "💬 Chat")}
                                    </button>
                                }
                            })}
                            {target_tab.map(|tab| {
                                let id_mark = top.id.clone();
                                view! {
                                    <button type="button" class="link small" on:click=move |_| {
                                        st.tab.set(tab);
                                        let id = id_mark.clone();
                                        spawn_local(api::mark_feed_read(st, id, false));
                                    }>
                                        {tr(l, "ไปดู →", "Open →")}
                                    </button>
                                }
                            })}
                            <button type="button" class="link small living-ack" on:click=move |_| {
                                let id = id_read.clone();
                                spawn_local(api::mark_feed_read(st, id, false));
                            }>
                                {tr(l, "✓ รับทราบ", "✓ Got it")}
                            </button>
                        </div>
                        {(older_count > 0).then(|| {
                            let older_list = older.clone();
                            view! {
                                <div class="living-more-wrap">
                                    <button type="button" class="link small living-more-btn"
                                        on:click=move |_| show_diary.update(|v| *v = !*v)>
                                        {move || match (l, show_diary.get()) {
                                            (Lang::Th, false) => format!("บันทึกก่อนหน้า ({older_count}) ▾"),
                                            (Lang::Th, true) => "ซ่อนบันทึกก่อนหน้า ▴".to_string(),
                                            (Lang::En, false) => format!("Earlier notes ({older_count}) ▾"),
                                            (Lang::En, true) => "Hide earlier ▴".to_string(),
                                        }}
                                    </button>
                                    <Show when=move || show_diary.get()>
                                        <div class="living-diary">
                                            {older_list.clone().into_iter().map(|it| render_diary_row(st, it, l, is_poke)).collect_view()}
                                        </div>
                                    </Show>
                                </div>
                            }
                        })}
                    </div>
                </div>
            }.into_any())
        }}
    }
}

fn render_diary_row(st: crate::state::AppState, it: FeedItem, l: Lang, is_poke: bool) -> impl IntoView {
    let who = Who::from_key(&it.who).unwrap_or(Who::Cat);
    let ago = relative_time(it.created_at.as_deref(), l);
    let prompt = it.ask_prompt.clone();
    view! {
        <div class="living-diary-row">
            <span class="living-diary-ic">{sticker_anim(who, l, if is_poke { 28 } else { 24 }, None)}</span>
            <div class="living-diary-txt">
                <div class="living-diary-top">
                    <b>{it.title}</b>
                    <span class="small muted">{ago}</span>
                </div>
                <p class="small muted">{it.body}</p>
            </div>
            {prompt.map(|p| view! {
                <button type="button" class="link small"
                    aria-label=tr(l, "คุยเรื่องนี้ต่อ", "Chat about this")
                    on:click=move |_| st.ask_prefill.set(Some(p.clone()))>"💬"</button>
            })}
        </div>
    }
}
