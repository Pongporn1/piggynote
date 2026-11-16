//! คุณฮูกค้นแฟ้ม — ถามยอดใช้จ่ายของวัน / สัปดาห์ / เดือน / ปี ไหนก็ได้
//!
//! พิมพ์ถามเป็นภาษาพูด ("วันที่ 3 พ.ย.", "ตุลาคมปีที่แล้ว", "ปี 2568") หรือแตะทางลัด / เลือกจากปฏิทิน
//! ทุกอย่างคิดในเครื่องจากรายการจริง (piggy_core::lookup) — เร็ว แม่นยำ ไม่ต้องใช้ AI

use super::TxRow;
use crate::cast::{sticker, Who};
use crate::i18n::{self, money, tr, Lang};
use crate::state::use_app;
use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use piggy_core::lookup::{self, Report, Span};

/// ชื่อช่วงเวลาแบบอ่านง่าย
fn span_label(l: Lang, s: Span, today: NaiveDate) -> String {
    match s {
        Span::Day(d) if d == today => tr(l, "วันนี้", "Today").into(),
        Span::Day(d) if d == today - chrono::Duration::days(1) => format!("{} ({})", tr(l, "เมื่อวาน", "Yesterday"), i18n::date_long(l, d)),
        Span::Day(d) => i18n::date_long(l, d),
        Span::Week(m) => format!("{} {} – {}", tr(l, "สัปดาห์", "Week of"), i18n::date_short(l, m), i18n::date_short(l, m + chrono::Duration::days(6))),
        Span::Month(y, m) => i18n::month_name(l, y, m),
        Span::Year(y) => match l {
            Lang::Th => format!("ปี {} (พ.ศ.)", y + 543),
            Lang::En => format!("Year {y}"),
        },
    }
}

/// คำตอบของคุณฮูก (ประโยคหลัก)
fn answer(l: Lang, r: &Report, today: NaiveDate) -> String {
    let what = span_label(l, r.span, today);
    if r.count == 0 {
        return match l {
            Lang::Th => format!("{what} ไม่มีรายการในแฟ้มเลยครับ"),
            Lang::En => format!("No entries filed for {what}."),
        };
    }
    match l {
        Lang::Th => format!("{what} ใช้ไปทั้งหมด {} ครับ", money(r.spent)),
        Lang::En => format!("{what}: you spent {} in total.", money(r.spent)),
    }
}

/// เปิดปฏิทินของเครื่อง (input.showPicker) — เบราว์เซอร์เก่าที่ไม่มีคำสั่งนี้ จะเปิดเองตอนแตะช่องอยู่แล้ว
fn open_picker(input: NodeRef<leptos::html::Input>) {
    if let Some(el) = input.get_untracked() {
        let el: &wasm_bindgen::JsValue = el.as_ref();
        if let Ok(f) = js_sys::Reflect::get(el, &"showPicker".into()) {
            if let Some(f) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f) {
                let _ = f.call0(el);
            }
        }
    }
}

#[component]
pub fn OwlLookup() -> impl IntoView {
    let st = use_app();
    let text = RwSignal::new(String::new());
    let span = RwSignal::new(None::<Span>);
    let miss = RwSignal::new(false);
    let show_list = RwSignal::new(false);
    let month_open = RwSignal::new(false);
    let pick_year = RwSignal::new(st.clock.get_untracked().today.year());
    let day_input = NodeRef::<leptos::html::Input>::new();

    let ask = move |q: String| {
        let today = st.clock.get_untracked().today;
        match lookup::parse(&q, today) {
            Some(s) => { span.set(Some(s)); miss.set(false); show_list.set(false); }
            None => { miss.set(true); }
        }
    };
    let quick = move |s: Span| { span.set(Some(s)); miss.set(false); show_list.set(false); text.set(String::new()); };
    let chips: [(&'static str, &'static str, &'static str); 6] = [
        ("วันนี้", "Today", "วันนี้"),
        ("เมื่อวาน", "Yesterday", "เมื่อวาน"),
        ("อาทิตย์นี้", "This week", "อาทิตย์นี้"),
        ("เดือนนี้", "This month", "เดือนนี้"),
        ("เดือนที่แล้ว", "Last month", "เดือนที่แล้ว"),
        ("ปีนี้", "This year", "ปีนี้"),
    ];

    view! {
        <section class="card owl-lookup">
            <div class="owl-head">
                {move || sticker(Who::Owl, st.lang.get(), 64)}
                <div>
                    <h3 class="hand">{move || tr(st.lang.get(), "ให้คุณฮูกค้นแฟ้ม", "Ask Mr. Hoot to check the files")}</h3>
                    <p class="small muted">{move || tr(st.lang.get(), "ถามวันไหน เดือนไหน ปีไหนก็ได้ เช่น “วันที่ 3 พ.ย.” “ตุลาคม” “ปี 2568”", "Any day, month or year — e.g. “Nov 3”, “October”, “2025”")}</p>
                </div>
            </div>
            <form class="owl-ask" on:submit=move |ev| { ev.prevent_default(); ask(text.get_untracked()); }>
                <input type="search" enterkeyhint="search" maxlength="80" prop:value=move || text.get()
                    on:input=move |ev| text.set(event_target_value(&ev))
                    aria-label=move || tr(st.lang.get(), "ถามคุณฮูก", "Ask Mr. Hoot")
                    placeholder=move || tr(st.lang.get(), "เช่น เดือนที่แล้วใช้ไปเท่าไหร่", "e.g. how much last month")/>
                <button class="btn primary" type="submit" disabled=move || text.get().trim().is_empty()>{move || tr(st.lang.get(), "ค้น", "Find")}</button>
            </form>
            <div class="owl-chips">
                {chips.into_iter().map(|(th, en, q)| view! {
                    <button class:on=move || { let t = st.clock.get().today; span.get() == lookup::parse(q, t) && span.get().is_some() }
                        on:click=move |_| { if let Some(s) = lookup::parse(q, st.clock.get_untracked().today) { quick(s); } }>
                        {move || tr(st.lang.get(), th, en)}
                    </button>
                }).collect_view()}
                // เลือกวัน: ปุ่มสั่งเปิดปฏิทินของเครื่องตรงๆ (showPicker) — PC คลิกในช่องวันที่เฉยๆ ปฏิทินไม่เปิด
                <span class="owl-pick">
                    <span aria-hidden="true">{move || tr(st.lang.get(), "เลือกวัน", "Pick day")}</span>
                    <input type="date" node_ref=day_input
                        aria-label=move || tr(st.lang.get(), "เลือกวัน", "Pick day")
                        max=move || st.clock.get().today.format("%Y-%m-%d").to_string()
                        on:click=move |_| open_picker(day_input)
                        on:change=move |ev| { if let Ok(d) = NaiveDate::parse_from_str(&event_target_value(&ev), "%Y-%m-%d") { quick(Span::Day(d)); } }/>
                </span>
                // เลือกเดือน: แผงที่ทำเอง (ช่อง type=month ใช้ไม่ได้บน Safari/Firefox)
                <button class="owl-pick" class:on=move || month_open.get()
                    on:click=move |_| { month_open.update(|o| *o = !*o); pick_year.set(st.clock.get_untracked().today.year()); }>
                    {move || tr(st.lang.get(), "เลือกเดือน", "Pick month")}
                </button>
            </div>
            <Show when=move || month_open.get()>
                <div class="month-panel">
                    <div class="mp-year">
                        <button aria-label="prev" on:click=move |_| pick_year.update(|y| *y -= 1)>"‹"</button>
                        <b>{move || { let y = pick_year.get(); if st.lang.get() == Lang::Th { format!("พ.ศ. {}", y + 543) } else { y.to_string() } }}</b>
                        <button aria-label="next" disabled=move || { pick_year.get() >= st.clock.get().today.year() }
                            on:click=move |_| pick_year.update(|y| *y += 1)>"›"</button>
                    </div>
                    <div class="mp-grid">
                        {(1..=12u32).map(|m| view! {
                            <button
                                // เดือนที่ยังมาไม่ถึง กดไม่ได้
                                disabled=move || { let t = st.clock.get().today; pick_year.get() > t.year() || (pick_year.get() == t.year() && m > t.month()) }
                                class:on=move || span.get() == Some(Span::Month(pick_year.get(), m))
                                on:click=move |_| { quick(Span::Month(pick_year.get_untracked(), m)); month_open.set(false); }>
                                {move || i18n::month_short(st.lang.get(), m)}
                            </button>
                        }).collect_view()}
                    </div>
                    <button class="mp-year-all" on:click=move |_| { quick(Span::Year(pick_year.get_untracked())); month_open.set(false); }>
                        {move || tr(st.lang.get(), "ดูทั้งปีนี้", "Whole year")}
                    </button>
                </div>
            </Show>
            <Show when=move || miss.get()>
                <p class="owl-miss">{move || tr(st.lang.get(), "คุณฮูกยังไม่เข้าใจว่าเป็นวันไหนครับ ลองบอกวันที่ ชื่อเดือน หรือปี เช่น “5 ต.ค.” หรือ “ปีนี้”", "I couldn't tell which date you mean. Try a date, month or year, like “Oct 5” or “this year”.")}</p>
            </Show>
            {move || span.get().map(|s| {
                let l = st.lang.get();
                let today = st.clock.get().today;
                let r = st.txs.with(|t| lookup::report(t, s, today));
                let th = l == Lang::Th;
                let max = r.top.first().map(|(_, a)| *a).unwrap_or(1.0).max(1.0);
                let multi_day = !matches!(s, Span::Day(_));
                let items = r.items.clone();
                let count = r.count;
                view! {
                    <div class="owl-result">
                        <p class="owl-say hand">{answer(l, &r, today)}</p>
                        {(count > 0).then(|| view! {
                            <div class="owl-stats">
                                <div><small>{tr(l, "รายจ่าย", "Spent")}</small><b class="red">{money(r.spent)}</b></div>
                                <div><small>{tr(l, "รายรับ", "Income")}</small><b class="green">{money(r.income)}</b></div>
                                <div><small>{tr(l, "รายการ", "Entries")}</small><b>{r.count}</b></div>
                                {multi_day.then(|| view! { <div><small>{tr(l, "เฉลี่ย/วัน", "Avg/day")}</small><b>{money(r.per_day)}</b></div> })}
                            </div>
                            {(!r.top.is_empty()).then(|| view! {
                                <div class="owl-cats">
                                    {r.top.iter().map(|(c, a)| view! {
                                        <div class="owl-cat">
                                            <span>{lookup::cat_label(c, th)}</span>
                                            <i style=format!("--w:{:.0}%", a / max * 100.0)></i>
                                            <b>{money(*a)}</b>
                                        </div>
                                    }).collect_view()}
                                </div>
                            })}
                            {r.biggest.as_ref().filter(|_| multi_day).map(|b| view! {
                                <p class="small muted">{format!("{} {} {} ({})", tr(l, "จ่ายก้อนใหญ่สุด:", "Biggest:"),
                                    b.note.clone().unwrap_or_else(|| lookup::cat_label(&b.category, th).into()), money(b.amount), i18n::date_short(l, b.date))}</p>
                            })}
                            <button class="btn" on:click=move |_| show_list.update(|v| *v = !*v)>
                                {move || if show_list.get() { tr(st.lang.get(), "ซ่อนรายการ", "Hide entries").to_string() } else { format!("{} ({count})", tr(st.lang.get(), "ดูรายการทั้งหมด", "Show all entries")) }}
                            </button>
                            <Show when=move || show_list.get()>
                                <div class="card list owl-list">
                                    {items.iter().take(200).cloned().map(|t| view! { <TxRow tx=t show_date=multi_day/> }).collect_view()}
                                </div>
                            </Show>
                        })}
                    </div>
                }
            })}
        </section>
    }
}
