//! หน้าพักก่อนซื้อ: ของที่อยากได้ต้องรอ 24 ชั่วโมงก่อนกดซื้อ
//! กันซื้อตามอารมณ์ — ถ้าผ่านไปแล้วยังอยากได้จริงค่อยซื้อ ถ้าไม่อยากแล้วก็นับเป็นเงินที่ประหยัดได้

use super::ask::Chat;
use super::{cat_name, new_id, parse_money, snapshot, SubHeader};
use crate::api;
use crate::cast::{sticker, AskOpen, Who};
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::{use_app, AppState};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::brain::{self, PurchaseImpact, Verdict, World};
use piggy_core::category::{self, PINK};
use piggy_core::discipline::{self as dis, SavingsGoal, Wish, WishStatus, WISH_WAIT_MS};
use piggy_core::{Kind, NewTx};
use std::time::Duration;

fn simulate_wish(st: AppState, amount: f64) -> Option<PurchaseImpact> {
    let snap = snapshot(st);
    let p = st.profile.get().unwrap_or_default();
    let recs = st.recurring.get();
    let loans = st.loans.get();
    let today = st.today.get();
    let c = st.clock.get_untracked();
    let clock = piggy_core::brain::Clock { today, minute: (c.minute / 30) * 30, tz_offset_min: c.tz_offset_min };
    st.txs.with(|t| {
        let horizon_end = clock.today + chrono::Duration::days(365);
        let planned = piggy_core::utilities::effective_planned(t, &recs, &p.discipline, clock.today, horizon_end);
        let reserved = piggy_core::utilities::reserved_kinds(t, &recs, &p.discipline, clock.today);
        let forecast_txs = piggy_core::utilities::txs_for_forecast(t, &reserved, clock.today);
        let w = World {
            txs: &forecast_txs,
            clock,
            balance: snap.balance,
            recs: &recs,
            loans: &loans,
            planned: &planned,
            about: &p.discipline.about,
            no_spend: &p.discipline.no_spend,
            horizon_days: 365,
        };
        brain::simulate_purchase(
            snap.balance,
            snap.spent_today_sched,
            amount,
            clock.today,
            snap.target,
            &forecast_txs,
            &recs,
            &loans,
            &planned,
            Some(w),
        )
    })
}

fn verdict_badge(l: Lang, v: Verdict) -> (&'static str, &'static str) {
    match v {
        Verdict::Fine { .. } => (tr(l, "ซื้อได้สบาย", "Fits budget"), "sim-ok"),
        Verdict::Tight { .. } => (tr(l, "ตึงนิดหน่อย", "A bit tight"), "sim-warn"),
        Verdict::TooTight { .. } => (tr(l, "หนักเกินไป", "Too tight"), "sim-bad"),
        Verdict::CantAfford { .. } => (tr(l, "เงินยังไม่พอ", "Not enough yet"), "sim-bad"),
    }
}

fn impact_pill_text(l: Lang, sim: &PurchaseImpact) -> String {
    let m = |v: f64| money(v.floor().max(0.0));
    match sim.verdict {
        Verdict::CantAfford { short } => match l {
            Lang::Th => format!("ขาดอีก {}", money(short)),
            Lang::En => format!("{} short", money(short)),
        },
        _ => match l {
            Lang::Th => format!("งบ/วัน {} → {}", m(sim.daily_before), m(sim.daily_after)),
            Lang::En => format!("Daily {} → {}", m(sim.daily_before), m(sim.daily_after)),
        },
    }
}

#[component]
pub fn WishlistPage() -> impl IntoView {
    let st = use_app();
    let name = RwSignal::new(String::new());
    let price = RwSignal::new(String::new());
    let cat = RwSignal::new("shopping".to_string());
    let expanded = RwSignal::new(None::<String>);
    let buying = RwSignal::new(false);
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
        let l = st.lang.get_untracked();
        if buy {
            if buying.get_untracked() {
                return;
            }
            buying.set(true);
            let tx = NewTx { kind: Kind::Expense, amount: w.price, category: w.category.clone(), note: Some(w.name.clone()), date: i18n::today() };
            spawn_local(async move {
                // บันทึกรายจ่ายให้สำเร็จ (หรือเข้าคิวออฟไลน์) ก่อนค่อยเปลี่ยนสถานะเป็นซื้อแล้ว — กันค้างซื้อแล้วโดยไม่ตัดเงิน
                match api::add_tx_or_queue(st, &tx).await {
                    Ok((saved, _queued)) => {
                        st.txs.update(|v| {
                            v.insert(0, saved);
                            v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                        });
                        st.update_discipline(move |d| {
                            if let Some(x) = d.wishlist.iter_mut().find(|x| x.id == id) {
                                x.status = WishStatus::Bought;
                            }
                        });
                        st.persist_cache();
                        st.notify(tr(st.lang.get_untracked(), "คิดมาดีแล้ว บันทึกการซื้อแล้ว", "Thought through — purchase recorded"));
                    }
                    Err(e) => st.notify(e),
                }
                buying.try_set(false);
            });
        } else {
            st.update_discipline(move |d| {
                if let Some(x) = d.wishlist.iter_mut().find(|x| x.id == id) {
                    x.status = WishStatus::Skipped;
                }
            });
            let msg = match l {
                Lang::Th => format!("เก่งมาก! ประหยัดไปได้ {}", money(w.price)),
                Lang::En => format!("Nice! You saved {}", money(w.price)),
            };
            st.notify(msg);
        }
    };

    let move_to_savings = move |w: Wish| {
        let l = st.lang.get_untracked();
        let target_name = w.name.trim().to_lowercase();
        let wish_name = w.name.clone();
        let wid = w.id.clone();
        st.update_discipline(move |d| {
            if let Some(x) = d.wishlist.iter_mut().find(|x| x.id == wid) {
                x.status = WishStatus::Skipped;
            }
            if !d.goals.iter().any(|g| g.name.trim().to_lowercase() == target_name) {
                d.goals.push(SavingsGoal {
                    id: new_id(),
                    name: w.name.clone(),
                    target: w.price,
                    saved: 0.0,
                    deadline: None,
                    icon: "star".into(),
                });
            }
        });
        expanded.set(None);
        st.notify(match l {
            Lang::Th => format!("ย้าย \"{wish_name}\" ไปหน้าเป้าออมเงินแล้ว 🐿️"),
            Lang::En => format!("Moved \"{wish_name}\" to Savings goals 🐿️"),
        });
    };

    let ask_cat = move |w: Wish| {
        let l = st.lang.get_untracked();
        let msg = match l {
            Lang::Th => format!("ช่วยดูหน่อย ถ้าจะซื้อ {} ราคา {} บาท ควรซื้อเลยหรือรอก่อนดี", w.name, w.price.round()),
            Lang::En => format!("Should I buy {} for ฿{} now or wait?", w.name, w.price.round()),
        };
        if let Some(chat) = use_context::<Chat>() {
            chat.draft.set(Some(msg));
        }
        if let Some(open) = use_context::<AskOpen>() {
            open.0.set(true);
        }
    };

    view! {
        <SubHeader th="พักก่อนซื้อ" en="Wait before buying" icon="hourglass" color=PINK buddy=crate::cast::Who::Sloth/>
        <p class="muted small">{move || tr(st.lang.get(),
            "จดไว้รอ 24 ชม. ค่อยตัดสินใจ",
            "Park it for 24h before deciding")}</p>

        {move || {
            let l = st.lang.get();
            let saved = st.profile.with(|p| p.as_ref().map(|p| dis::wish_saved(&p.discipline)).unwrap_or(0.0));
            view! {
                <div class="card tilt-l pop saved-card" style="--i:0">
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
                    let wid = w.id.clone();
                    let wid_btn = w.id.clone();
                    let sim_opt = if waiting { simulate_wish(st, w.price) } else { None };
                    let is_open = expanded.get().as_deref() == Some(wid.as_str());
                    let (w_buy, w_skip, w_del, w_save, w_ask) = (w.clone(), w.clone(), w.id.clone(), w.clone(), w.clone());
                    view! {
                        <div class="loan" class:done=!waiting>
                            <div class="tx">
                                <span class="tx-ic" class:bob=waiting && !ready inner_html=icons::svg(if waiting && !ready { "hourglass" } else { c.icon }, 38, c.color)></span>
                                <span class="tx-main">
                                    <b>{w.name.clone()}</b>
                                    <small>{format!("{} · {}", cat_name(l, c), status)}</small>
                                    {sim_opt.as_ref().map(|sim| {
                                        let (_, cls) = verdict_badge(l, sim.verdict);
                                        view! { <span class=format!("wish-impact-pill {cls}")>{impact_pill_text(l, sim)}</span> }
                                    })}
                                </span>
                                <span class="amt">{money(w.price)}</span>
                            </div>
                            <div class="row loan-actions">
                                {if waiting {
                                    view! {
                                        <button class="chip" disabled=!ready on:click=move |_| decide(w_buy.clone(), true)>
                                            {if ready { tr(l, "ซื้อเลย", "Buy it") } else { tr(l, "ยังซื้อไม่ได้", "Not yet") }}
                                        </button>
                                        <button class="chip ok" on:click=move |_| decide(w_skip.clone(), false)>{tr(l, "ไม่ซื้อแล้ว", "Skip it")}</button>
                                        <button class="chip ghost" class:on=is_open on:click=move |_| {
                                            expanded.update(|cur| {
                                                *cur = if cur.as_deref() == Some(wid_btn.as_str()) { None } else { Some(wid_btn.clone()) };
                                            });
                                        }>{tr(l, "🔮 จำลองก่อนซื้อ", "🔮 Simulate")}</button>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button class="chip ghost" on:click=move |_| { let id = w_del.clone(); st.update_discipline(move |d| d.wishlist.retain(|x| x.id != id)); }>
                                            {tr(l, "ลบ", "Remove")}
                                        </button>
                                    }.into_any()
                                }}
                            </div>
                            {sim_opt.filter(|_| waiting && is_open).map(|sim| {
                                render_impact_panel(l, &sim, false, Some((
                                    Callback::new(move |_| move_to_savings(w_save.clone())),
                                    Callback::new(move |_| ask_cat(w_ask.clone())),
                                )))
                            })}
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
                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" prop:value=move || price.get() on:input=move |e| price.set(event_target_value(&e))/>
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
            {move || {
                let l = st.lang.get();
                parse_money(&price.get())
                    .filter(|p| *p > 0.0)
                    .and_then(|p| simulate_wish(st, p).map(|sim| render_impact_panel(l, &sim, true, None)))
            }}
            <button class="btn primary big" on:click=add>{move || tr(st.lang.get(), "พักไว้ 24 ชม.", "Park for 24h")}</button>
        </div>
    }
}

fn render_impact_panel(
    l: Lang,
    sim: &PurchaseImpact,
    compact: bool,
    actions: Option<(Callback<()>, Callback<()>)>,
) -> impl IntoView {
    let m_round = |v: f64| money(v.round());
    let (verdict_txt, cls) = verdict_badge(l, sim.verdict);
    let target_s = i18n::date_short(l, sim.target);
    let daily_txt = format!("{} → {}/{}", m_round(sim.daily_before.floor().max(0.0)), m_round(sim.daily_after.floor().max(0.0)), tr(l, "วัน", "day"));
    let second_label = match sim.verdict {
        Verdict::CantAfford { .. } => tr(l, "เงินในมือตอนนี้", "Current cash"),
        _ => tr(l, "เงินเหลือหลังซื้อ", "Left after buy"),
    };
    let second_val = match sim.verdict {
        Verdict::CantAfford { short } => match l {
            Lang::Th => format!("{} (ขาด {})", m_round(sim.balance_before), m_round(short)),
            Lang::En => format!("{} ({} short)", m_round(sim.balance_before), m_round(short)),
        },
        _ => m_round(sim.balance_after.max(0.0)),
    };
    let days_chip = sim.days_lost.filter(|d| *d > 0).map(|d| match l {
        Lang::Th => format!("⏳ เงินหมดเร็วขึ้น {d} วัน"),
        Lang::En => format!("⏳ -{d}d runway"),
    });
    let chance_chip = sim.chance_before.zip(sim.chance_after).map(|(b, a)| match l {
        Lang::Th => format!("🔮 โอกาสพอถึงเป้า {b:.0}% → {a:.0}%"),
        Lang::En => format!("🔮 Goal odds {b:.0}% → {a:.0}%"),
    });
    let tip = match (&sim.verdict, sim.next_income, sim.suggested_save_per_day) {
        (Verdict::Fine { .. }, _, _) => tr(l, "ยังเหลืองบชีวิตประจำวันพอถึงเป้าหมาย ถ้าคิดครบ 24 ชม. แล้วยังอยากได้ จัดได้เลย", "Leaves enough for daily essentials through your goal — safe if you still want it after 24h.").to_string(),
        (_, Some((d, a)), _) => match l {
            Lang::Th => format!("เงินเข้ารอบหน้า {} ({}) — ลองย้ายไปเป้าออมแล้วรอซื้อตอนนั้นจะสบายใจกว่า", i18n::date_short(l, d), m_round(a)),
            Lang::En => format!("Next money in {} ({}) — moving to a savings goal keeps daily essentials safe.", i18n::date_short(l, d), m_round(a)),
        },
        (_, None, Some(save_day)) => match l {
            Lang::Th => format!("เก็บแยกวันละราว {} สัก 2 สัปดาห์ จะซื้อได้โดยไม่กระทบค่ากินอยู่", m_round(save_day)),
            Lang::En => format!("Setting aside ~{}/day lets you buy it without squeezing daily essentials.", m_round(save_day)),
        },
        _ => tr(l, "พักไว้ก่อนเพื่อไม่ให้เบียดงบกินอยู่ประจำวัน", "Holding off protects your daily essentials budget.").to_string(),
    };

    view! {
        <div class="wish-sim" class:compact=compact>
            <div class="wish-sim-head">
                {sticker(Who::Cat, l, 36)}
                <b>{tr(l, "แม่หมอจำลองผลกระทบ", "Impact simulation")}</b>
                <span class=format!("chip {cls}")>{verdict_txt}</span>
            </div>
            <div class="wish-sim-grid">
                <div class="wish-sim-stat">
                    <small class="muted">{match l { Lang::Th => format!("งบต่อวันถึง {target_s}"), Lang::En => format!("Daily budget to {target_s}") }}</small>
                    <b>{daily_txt}</b>
                </div>
                <div class="wish-sim-stat">
                    <small class="muted">{second_label}</small>
                    <b>{second_val}</b>
                </div>
            </div>
            {(days_chip.is_some() || chance_chip.is_some()).then(|| view! {
                <div class="wish-sim-extra">
                    {days_chip.map(|t| view! { <span class="chip">{t}</span> })}
                    {chance_chip.map(|t| view! { <span class="chip">{t}</span> })}
                </div>
            })}
            <p class="wish-sim-tip small muted">{tip}</p>
            {actions.map(|(on_save, on_ask)| view! {
                <div class="wish-sim-actions">
                    <button type="button" class="btn small" on:click=move |_| on_save.run(())>
                        {tr(l, "🐿️ ย้ายไปเป้าออม", "🐿️ Move to Savings")}
                    </button>
                    <button type="button" class="btn small primary" on:click=move |_| on_ask.run(())>
                        {tr(l, "🔮 ปรึกษาแม่หมอ", "🔮 Ask Cat")}
                    </button>
                </div>
            })}
        </div>
    }
}
