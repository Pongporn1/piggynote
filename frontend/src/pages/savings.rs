//! หน้าเป้าออมเงิน: ตั้งเป้า → หยอดกระปุก → ครบแล้วกดซื้อ
//! เงินที่หยอดจะถูกหักออกจาก "เงินคงเหลือ" (แยกไว้ ไม่เผลอใช้) ถอนคืนได้ตลอด

use super::{new_id, parse_money, SubHeader};
use crate::api;
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::sketch;
use crate::state::use_app;
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::MINT;
use piggy_core::discipline::{self as dis, SavingsGoal};
use piggy_core::{Kind, NewTx};

/// ไอคอนที่เลือกให้เป้าได้
const GOAL_ICONS: [&str; 8] = ["star", "phone", "bag", "gift", "house", "bus", "book", "heart"];

#[component]
pub fn SavingsPage() -> impl IntoView {
    let st = use_app();
    let name = RwSignal::new(String::new());
    let target = RwSignal::new(String::new());
    let deadline = RwSignal::new(String::new());
    let icon = RwSignal::new("star".to_string());
    // กำลังหยอด/ถอนของเป้าไหน และจำนวนเท่าไหร่
    let active = RwSignal::new(None::<String>);
    let amt = RwSignal::new(String::new());
    let buying = RwSignal::new(false);

    let add_goal = move |_| {
        let l = st.lang.get_untracked();
        let n = name.get_untracked().trim().chars().take(40).collect::<String>();
        if n.is_empty() {
            st.notify(tr(l, "ตั้งชื่อเป้าก่อนนะ", "Name your goal"));
            return;
        }
        let Some(t) = parse_money(&target.get_untracked()).filter(|t| *t > 0.0) else {
            st.notify(tr(l, "ใส่ยอดเป้าหมายก่อนนะ", "Enter a target amount"));
            return;
        };
        let g = SavingsGoal {
            id: new_id(),
            name: n,
            target: t,
            saved: 0.0,
            deadline: NaiveDate::parse_from_str(&deadline.get_untracked(), "%Y-%m-%d").ok(),
            icon: icon.get_untracked(),
        };
        st.update_discipline(move |d| d.goals.push(g));
        name.set(String::new());
        target.set(String::new());
        deadline.set(String::new());
        st.notify(tr(l, "ตั้งเป้าออมแล้ว!", "Savings goal created!"));
    };

    // หยอด (+) หรือ ถอน (−)
    let move_money = move |id: String, sign: f64| {
        let l = st.lang.get_untracked();
        let Some(a) = parse_money(&amt.get_untracked()).filter(|a| *a > 0.0) else {
            st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
            return;
        };
        if sign > 0.0 && a > super::snapshot(st).balance + 0.005 {
            st.notify(tr(l, "เงินในมือไม่พอ", "Not enough money on hand"));
            return;
        }
        if sign < 0.0 {
            let current_saved = st.profile.with_untracked(|p| {
                p.as_ref().and_then(|p| p.discipline.goals.iter().find(|g| g.id == id)).map(|g| g.saved).unwrap_or(0.0)
            });
            if a > current_saved + 0.005 {
                st.notify(tr(l, "เงินในกระปุกนี้ไม่พอถอน", "Not enough saved in this goal"));
                return;
            }
        }
        let mut done = false;
        st.update_discipline(|d| {
            if let Some(g) = d.goals.iter_mut().find(|g| g.id == id) {
                let next_c = piggy_core::cash::satang(g.saved) + if sign > 0.0 { piggy_core::cash::satang(a) } else { -piggy_core::cash::satang(a) };
                g.saved = piggy_core::cash::baht(next_c).clamp(0.0, 100_000_000.0);
                done = sign > 0.0 && g.saved + 0.005 >= g.target;
            }
        });
        active.set(None);
        amt.set(String::new());
        st.notify(if done {
            tr(l, "ครบเป้าแล้ว! เก่งที่สุด", "Goal reached — amazing!")
        } else if sign > 0.0 {
            tr(l, "หยอดกระปุกแล้ว", "Saved!")
        } else {
            tr(l, "ถอนคืนเข้าเงินในมือแล้ว", "Moved back to your balance")
        });
    };

    // ครบเป้าแล้วซื้อของ: บันทึกเป็นรายจ่ายให้สำเร็จก่อน แล้วค่อยเอาเป้าออก (กันเป้าหายถ้ารายจ่ายบันทึกไม่ผ่าน)
    let complete = move |g: SavingsGoal| {
        if buying.get_untracked() {
            return;
        }
        buying.set(true);
        let tx = NewTx { kind: Kind::Expense, amount: g.saved, category: "shopping".into(), note: Some(g.name.clone()), date: i18n::today() };
        let id = g.id.clone();
        spawn_local(async move {
            // เข้าคิวในเครื่องเมื่อออฟไลน์ — การซื้อต้องถูกจดแม้ไม่มีเน็ต
            match api::add_tx_or_queue(st, &tx).await {
                Ok((saved, _queued)) => {
                    st.txs.update(|v| {
                        v.insert(0, saved);
                        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                    });
                    st.update_discipline(move |d| d.goals.retain(|x| x.id != id));
                    st.persist_cache();
                    st.notify(tr(st.lang.get_untracked(), "ยินดีด้วย! บันทึกการซื้อแล้ว", "Congrats! Purchase recorded"));
                }
                Err(e) => st.notify(e),
            }
            buying.try_set(false);
        });
    };

    view! {
        <SubHeader th="เป้าออมเงิน" en="Savings goals" icon="jar" color=MINT buddy=crate::cast::Who::Squirrel/>
        {move || {
            let l = st.lang.get();
            let snap = super::snapshot(st);
            view! {
                <div class="stat-grid pop" style="--i:0">
                    <div class="card tilt-l stat">
                        <div class="label">{tr(l, "อยู่ในกระปุกออม", "In savings")}</div>
                        <div class="mid green">{money(snap.savings)}</div>
                    </div>
                    <div class="card tilt-r stat">
                        <div class="label">{tr(l, "เงินในมือ", "On hand")}</div>
                        <div class="mid">{money(snap.balance)}</div>
                    </div>
                </div>
            }
        }}

        {move || {
            let l = st.lang.get();
            let today = i18n::today();
            let goals = st.profile.with(|p| p.as_ref().map(|p| p.discipline.goals.clone()).unwrap_or_default());
            if goals.is_empty() {
                return view! { <div class="card empty"><span class="bob" inner_html=icons::for_pack(st.pack.get(), "jar", 56, MINT)></span>
                    <p>{tr(l, "ยังไม่มีเป้า ลองตั้งเป้าของที่อยากได้ด้านล่าง", "No goals yet — add one below")}</p></div> }.into_any();
            }
            let pack = st.pack.get();
            let is_poke = pack.is_pokemon();
            goals.into_iter().enumerate().map(|(i, g)| {
                let pct = if g.target > 0.0 { g.saved / g.target } else { 1.0 };
                let reached = g.saved + 0.005 >= g.target;
                let per_day = dis::goal_per_day(&g, today).map(|p| match l {
                    Lang::Th => format!("ออมวันละ {} ถึงจะทัน {}", money(p.ceil()), i18n::date_short(l, g.deadline.unwrap_or(today))),
                    Lang::En => format!("Save {}/day to make {}", money(p.ceil()), i18n::date_short(l, g.deadline.unwrap_or(today))),
                });
                let id = g.id.clone();
                let id_in = g.id.clone();
                let id_out = g.id.clone();
                let id_del = g.id.clone();
                let g_done = g.clone();
                let open = { let id = g.id.clone(); move || active.get().as_deref() == Some(id.as_str()) };
                view! {
                    <div class="card goal-card pop" class:reached=reached style=format!("--i:{}", i + 1)>
                        <div class="row">
                            <span class:bob=reached inner_html=icons::svg(&g.icon, 44, MINT)></span>
                            <div class="cat-row-main">
                                <div class="row between"><b>{g.name.clone()}</b><span>{format!("{:.0}%", (pct * 100.0).min(100.0))}</span></div>
                                <span class="w100" inner_html=sketch::progress_themed(is_poke, pct, MINT, &g.id, sketch::BarKind::Exp)></span>
                                <small>{format!("{} / {}", money(g.saved), money(g.target))}</small>
                            </div>
                        </div>
                        {per_day.map(|t| view! { <p class="small muted">{t}</p> })}
                        {if reached {
                            view! {
                                <p class="good"><span inner_html=icons::for_pack(pack, "trophy", 24, "#ffe59a")></span>{tr(l, "ครบเป้าแล้ว!", "Goal reached!")}</p>
                                <button class="btn primary" on:click=move |_| complete(g_done.clone())>{tr(l, "ซื้อเลย (บันทึกเป็นรายจ่าย)", "Buy it (record expense)")}</button>
                            }.into_any()
                        } else { ().into_any() }}
                        <div class="row loan-actions goal-actions">
                            <button class="chip" on:click=move |_| { active.set(Some(id.clone())); amt.set(String::new()); }>{tr(l, "หยอด / ถอน", "Add / withdraw")}</button>
                            <button class="chip ghost" on:click=move |_| { let id = id_del.clone(); st.update_discipline(move |d| d.goals.retain(|x| x.id != id)); }>
                                {tr(l, "ลบเป้า (เงินกลับเข้ามือ)", "Delete (money returns)")}
                            </button>
                        </div>
                        <Show when=open.clone()>
                            <div class="row loan-actions goal-actions">
                                <div class="money-input"><span>"฿"</span>
                                    <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" prop:value=move || amt.get() on:input=move |e| amt.set(event_target_value(&e))/>
                                </div>
                                <button class="btn primary" on:click={ let id = id_in.clone(); move |_| move_money(id.clone(), 1.0) }>{tr(l, "หยอด", "Add")}</button>
                                <button class="btn" on:click={ let id = id_out.clone(); move |_| move_money(id.clone(), -1.0) }>{tr(l, "ถอน", "Take out")}</button>
                            </div>
                        </Show>
                    </div>
                }
            }).collect_view().into_any()
        }}

        <div class="card tape pop" style="--i:6">
            <h3 class="hand">{move || tr(st.lang.get(), "ตั้งเป้าใหม่", "New goal")}</h3>
            <label>{move || tr(st.lang.get(), "อยากเก็บเงินไปทำอะไร", "Saving for")}</label>
            <input type="text" maxlength="40" placeholder=move || tr(st.lang.get(), "เช่น iPhone ใหม่, เที่ยวญี่ปุ่น", "e.g. new iPhone")
                prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            <div class="two-col">
                <div>
                    <label>{move || tr(st.lang.get(), "ยอดเป้าหมาย", "Target")}</label>
                    <div class="money-input"><span>"฿"</span>
                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="30000" prop:value=move || target.get() on:input=move |e| target.set(event_target_value(&e))/>
                    </div>
                </div>
                <div>
                    <label>{move || tr(st.lang.get(), "ภายในวันที่", "By")}</label>
                    <input type="date" prop:value=move || deadline.get() on:input=move |e| deadline.set(event_target_value(&e))/>
                </div>
            </div>
            <label>{move || tr(st.lang.get(), "ไอคอน", "Icon")}</label>
            <div class="mini-cats">
                {GOAL_ICONS.iter().map(|ic| {
                    let ic = *ic;
                    view! { <button class="mini-cat" class:on=move || icon.get() == ic on:click=move |_| icon.set(ic.to_string()) inner_html=icons::svg(ic, 30, MINT)></button> }
                }).collect_view()}
            </div>
            <button class="btn primary big" on:click=add_goal>{move || tr(st.lang.get(), "ตั้งเป้า", "Create goal")}</button>
        </div>
    }
}
