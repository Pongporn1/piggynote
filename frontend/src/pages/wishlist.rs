//! หน้าพักก่อนซื้อ: ของที่อยากได้ต้องรอ 24 ชั่วโมงก่อนกดซื้อ
//! กันซื้อตามอารมณ์ — ถ้าผ่านไปแล้วยังอยากได้จริงค่อยซื้อ ถ้าไม่อยากแล้วก็นับเป็นเงินที่ประหยัดได้

use super::{cat_name, new_id, parse_money, SubHeader};
use crate::api;
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::use_app;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, PINK};
use piggy_core::discipline::{self as dis, Wish, WishStatus, WISH_WAIT_MS};
use piggy_core::{Kind, NewTx};
use std::time::Duration;

#[component]
pub fn WishlistPage() -> impl IntoView {
    let st = use_app();
    let name = RwSignal::new(String::new());
    let price = RwSignal::new(String::new());
    let cat = RwSignal::new("shopping".to_string());
    // นาฬิกา: อัปเดตทุกนาทีให้นับถอยหลังขยับ
    let now = RwSignal::new(js_sys::Date::now());
    if let Ok(h) = set_interval_with_handle(move || now.set(js_sys::Date::now()), Duration::from_secs(60)) {
        on_cleanup(move || h.clear());
    }

    let add = move |_| {
        let l = st.lang.get_untracked();
        let n = name.get_untracked().trim().chars().take(40).collect::<String>();
        if n.is_empty() {
            st.notify(tr(l, "อยากได้อะไร ใส่ชื่อก่อนนะ", "What do you want? Add a name"));
            return;
        }
        let Some(p) = parse_money(&price.get_untracked()).filter(|p| *p > 0.0) else {
            st.notify(tr(l, "ใส่ราคาก่อนนะ", "Enter a price"));
            return;
        };
        let w = Wish { id: new_id(), name: n, price: p, category: cat.get_untracked(), added_ms: js_sys::Date::now(), status: WishStatus::Waiting };
        st.update_discipline(move |d| d.wishlist.insert(0, w));
        name.set(String::new());
        price.set(String::new());
        st.notify(tr(l, "เก็บไว้ก่อน อีก 24 ชั่วโมงค่อยตัดสินใจนะ", "Parked — decide in 24 hours"));
    };

    let decide = move |w: Wish, buy: bool| {
        let id = w.id.clone();
        st.update_discipline(move |d| {
            if let Some(x) = d.wishlist.iter_mut().find(|x| x.id == id) {
                x.status = if buy { WishStatus::Bought } else { WishStatus::Skipped };
            }
        });
        let l = st.lang.get_untracked();
        if buy {
            let tx = NewTx { kind: Kind::Expense, amount: w.price, category: w.category.clone(), note: Some(w.name.clone()), date: i18n::today() };
            spawn_local(async move {
                match api::add_tx(st, &tx).await {
                    Ok(saved) => {
                        st.txs.update(|v| v.insert(0, saved));
                        st.persist_cache();
                        st.notify(tr(st.lang.get_untracked(), "คิดมาดีแล้ว บันทึกการซื้อแล้ว", "Thought through — purchase recorded"));
                    }
                    Err(e) => st.notify(e),
                }
            });
        } else {
            let msg = match l {
                Lang::Th => format!("เก่งมาก! ประหยัดไปได้ {}", money(w.price)),
                Lang::En => format!("Nice! You saved {}", money(w.price)),
            };
            st.notify(msg);
        }
    };

    view! {
        <SubHeader th="พักก่อนซื้อ" en="Wait before buying" icon="hourglass" color=PINK buddy=crate::cast::Who::Sloth/>
        <p class="muted small">{move || tr(st.lang.get(),
            "อยากได้อะไร จดไว้ก่อน รอ 24 ชั่วโมงแล้วค่อยตัดสินใจ ส่วนใหญ่พอผ่านไปจะไม่อยากได้แล้ว",
            "Park anything you want to buy. After 24 hours, decide — most cravings fade")}</p>

        {move || {
            let l = st.lang.get();
            let saved = st.profile.with(|p| p.as_ref().map(|p| dis::wish_saved(&p.discipline)).unwrap_or(0.0));
            view! {
                <div class="card tilt-l pop saved-card" style="--i:0">
                    <span class="corner" inner_html=icons::svg("sparkle", 40, "#ffe59a")></span>
                    <div class="label">{tr(l, "ประหยัดได้จากการไม่ซื้อ", "Saved by not buying")}</div>
                    <div class="huge green">{money(saved)}</div>
                </div>
            }
        }}

        <div class="card list pop" style="--i:1">
            {move || {
                let l = st.lang.get();
                let t = now.get();
                let items = st.profile.with(|p| p.as_ref().map(|p| p.discipline.wishlist.clone()).unwrap_or_default());
                if items.is_empty() {
                    return view! { <div class="empty"><p>{tr(l, "ยังไม่มีของที่อยากได้", "Nothing parked yet")}</p></div> }.into_any();
                }
                items.into_iter().map(|w| {
                    let c = category::find_or_other(Kind::Expense, &w.category);
                    let ready = dis::wish_ready(&w, t);
                    let hours_left = ((WISH_WAIT_MS - (t - w.added_ms)) / 3_600_000.0).ceil().max(0.0) as i64;
                    let status = match (w.status, ready, l) {
                        (WishStatus::Bought, _, Lang::Th) => "ซื้อแล้ว".to_string(),
                        (WishStatus::Bought, _, Lang::En) => "Bought".to_string(),
                        (WishStatus::Skipped, _, Lang::Th) => "ไม่ซื้อ ประหยัดได้!".to_string(),
                        (WishStatus::Skipped, _, Lang::En) => "Skipped — saved!".to_string(),
                        (WishStatus::Waiting, true, Lang::Th) => "ครบ 24 ชม. แล้ว ยังอยากได้ไหม?".to_string(),
                        (WishStatus::Waiting, true, Lang::En) => "24h passed — still want it?".to_string(),
                        (WishStatus::Waiting, false, Lang::Th) => format!("รออีก {hours_left} ชม."),
                        (WishStatus::Waiting, false, Lang::En) => format!("{hours_left}h to go"),
                    };
                    let waiting = w.status == WishStatus::Waiting;
                    let (w_buy, w_skip, w_del) = (w.clone(), w.clone(), w.id.clone());
                    view! {
                        <div class="loan" class:done=!waiting>
                            <div class="tx">
                                <span class="tx-ic" class:bob=waiting && !ready inner_html=icons::svg(if waiting && !ready { "hourglass" } else { c.icon }, 38, c.color)></span>
                                <span class="tx-main"><b>{w.name.clone()}</b><small>{format!("{} · {}", cat_name(l, c), status)}</small></span>
                                <span class="amt">{money(w.price)}</span>
                            </div>
                            <div class="row loan-actions">
                                {if waiting {
                                    view! {
                                        <button class="chip" disabled=!ready on:click=move |_| decide(w_buy.clone(), true)>
                                            {if ready { tr(l, "ซื้อเลย", "Buy it") } else { tr(l, "ยังซื้อไม่ได้", "Not yet") }}
                                        </button>
                                        <button class="chip ok" on:click=move |_| decide(w_skip.clone(), false)>{tr(l, "ไม่ซื้อแล้ว", "Skip it")}</button>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button class="chip ghost" on:click=move |_| { let id = w_del.clone(); st.update_discipline(move |d| d.wishlist.retain(|x| x.id != id)); }>
                                            {tr(l, "ลบ", "Remove")}
                                        </button>
                                    }.into_any()
                                }}
                            </div>
                        </div>
                    }
                }).collect_view().into_any()
            }}
        </div>

        <div class="card tape pop" style="--i:2">
            <h3 class="hand">{move || tr(st.lang.get(), "อยากได้อะไร?", "What do you want?")}</h3>
            <div class="two-col">
                <div>
                    <label>{move || tr(st.lang.get(), "ชื่อของ", "Item")}</label>
                    <input type="text" maxlength="40" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
                </div>
                <div>
                    <label>{move || tr(st.lang.get(), "ราคา", "Price")}</label>
                    <div class="money-input"><span>"฿"</span>
                        <input type="number" inputmode="decimal" prop:value=move || price.get() on:input=move |e| price.set(event_target_value(&e))/>
                    </div>
                </div>
            </div>
            <label>{move || tr(st.lang.get(), "หมวด", "Category")}</label>
            <div class="mini-cats">
                {move || category::list(Kind::Expense).iter().map(|c| {
                    let id = c.id;
                    let l = st.lang.get();
                    view! { <button class="mini-cat" class:on=move || cat.get() == id title=cat_name(l, c) on:click=move |_| cat.set(id.to_string())
                        inner_html=icons::svg(c.icon, 26, c.color)></button> }
                }).collect_view()}
            </div>
            <button class="btn primary big" on:click=add>{move || tr(st.lang.get(), "พักไว้ 24 ชม.", "Park for 24h")}</button>
        </div>
    }
}
