//! หน้ารายการประจำ: ตั้งได้ทั้งรายรับ (เงินเดือน ค่าขนม) และรายจ่าย (ค่าหอ ค่าเน็ต ค่าสมาชิก)
//! แต่ละรายการเลือกวันที่ในเดือนเอง ถึงวันแล้วแอปจะลงให้อัตโนมัติตอนเปิดแอป
//! และนับล่วงหน้าตอนพยากรณ์ว่าเงินพอถึงวันไหน
//!
//! + รายจ่าย "ครั้งเดียว" ที่รู้ล่วงหน้า (ทริป ของขวัญ ค่าเทอม): ใส่วันที่ไว้ สมองหมูจะหักในคำทำนายให้
//!   ถึงวันจริงกด "จ่ายแล้ว" แอปจดเป็นรายจ่ายให้และเอาออกจากรายการ

use super::{cat_name, parse_money, SubHeader};
use crate::api;
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::use_app;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, MINT};
use piggy_core::discipline::Planned;
use piggy_core::{plan, Kind, NewRecurring, NewTx};

#[component]
pub fn RecurringPage() -> impl IntoView {
    let st = use_app();
    let kind = RwSignal::new(Kind::Income);
    let name = RwSignal::new(String::new());
    let amount = RwSignal::new(String::new());
    let day = RwSignal::new("25".to_string());
    let cat = RwSignal::new("salary".to_string());
    let saving = RwSignal::new(false);
    // โหมด "ครั้งเดียว": รายจ่ายก้อนที่รู้ล่วงหน้า (ใช้วันที่เต็ม แทนวันที่ของทุกเดือน)
    let once = RwSignal::new(false);
    let date = RwSignal::new((i18n::today() + chrono::Duration::days(7)).to_string());

    // สลับ รายรับ/รายจ่าย → ตั้งหมวดและวันที่ที่พบบ่อยให้
    let set_kind = move |k: Kind| {
        once.set(false);
        kind.set(k);
        if k == Kind::Income {
            cat.set("salary".into());
            day.set("25".into());
        } else {
            cat.set("housing".into());
            day.set("1".into());
        }
    };

    let add = move |_| {
        let l = st.lang.get_untracked();
        let Some(a) = parse_money(&amount.get_untracked()).filter(|a| *a > 0.0) else {
            st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
            return;
        };
        if once.get_untracked() {
            let Ok(when) = chrono::NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
                st.notify(tr(l, "เลือกวันที่ก่อนนะ", "Please pick a date"));
                return;
            };
            if when <= i18n::today() {
                st.notify(tr(l, "ต้องเป็นวันในอนาคต (ถ้าจ่ายไปแล้วให้จดในหน้าจดเลย)", "Pick a future date (already paid? just log it)"));
                return;
            }
            let c = cat.get_untracked();
            let mut n = name.get_untracked().trim().to_string();
            if n.is_empty() {
                n = cat_name(l, category::find_or_other(Kind::Expense, &c)).to_string();
            }
            let item = Planned { id: super::new_id(), name: n, amount: a, date: when, category: c };
            st.update_discipline(move |d| {
                d.planned.push(item);
                d.planned.sort_by_key(|p| p.date);
            });
            name.set(String::new());
            amount.set(String::new());
            st.notify(tr(l, "เพิ่มแล้ว สมองหมูหักไว้ในคำทำนายให้แล้ว", "Added — the forecast now accounts for it"));
            return;
        }
        let d: u32 = day.get_untracked().parse().unwrap_or(0);
        if !(1..=31).contains(&d) {
            st.notify(tr(l, "วันที่ต้องอยู่ระหว่าง 1-31", "Day must be 1-31"));
            return;
        }
        let c = cat.get_untracked();
        let k = kind.get_untracked();
        let mut n = name.get_untracked().trim().to_string();
        if n.is_empty() {
            n = cat_name(l, category::find_or_other(k, &c)).to_string();
        }
        let dup = st.recurring.with_untracked(|v| {
            v.iter().any(|r| r.active && r.kind == k && r.name.trim().to_lowercase() == n.to_lowercase() && (r.amount - a).abs() < 0.01 && r.day == d)
        });
        if dup {
            st.notify(tr(l, "มีรายการประจำนี้อยู่แล้ว (ลบของเดิมหรือแก้ยอดก่อนนะ)", "This recurring item already exists"));
            return;
        }
        let r = NewRecurring { kind: k, name: n, amount: a, day: d, category: c, start_date: i18n::today() };
        saving.set(true);
        spawn_local(async move {
            match api::add_recurring(st, &r).await {
                Ok(saved) => {
                    st.recurring.update(|v| {
                        v.push(saved);
                        v.sort_by_key(|r| (r.kind == Kind::Expense, r.day));
                    });
                    st.persist_cache();
                    name.try_set(String::new());
                    amount.try_set(String::new());
                    // ถ้าวันนี้ตรงกับวันเงินเข้าพอดี ลงให้เลย
                    if api::sync_recurring(st).await.unwrap_or(0) > 0 {
                        api::reload(st).await;
                    }
                    st.notify(tr(st.lang.get_untracked(), "ตั้งรายการประจำแล้ว", "Recurring entry added"));
                }
                Err(e) => st.notify(e),
            }
            saving.try_set(false);
        });
    };

    let remove = move |id: String| {
        spawn_local(async move {
            match api::delete_recurring(st, &id).await {
                Ok(_) => {
                    st.recurring.update(|v| v.retain(|r| r.id != id));
                    st.persist_cache();
                    st.notify(tr(st.lang.get_untracked(), "ลบแล้ว (รายการที่ลงไปแล้วยังอยู่)", "Removed (past entries are kept)"));
                }
                Err(e) => st.notify(e),
            }
        });
    };

    // รายจ่ายล่วงหน้า: "จ่ายแล้ว" = จดเป็นรายจ่ายวันนี้ + เอาออกจากรายการ
    let paid = move |p: Planned| {
        spawn_local(async move {
            let l = st.lang.get_untracked();
            let tx = NewTx { kind: Kind::Expense, amount: p.amount, category: p.category.clone(), note: Some(p.name.clone()), date: i18n::today() };
            match api::add_tx_or_queue(st, &tx).await {
                Ok((saved, _)) => {
                    st.txs.update(|v| {
                        v.insert(0, saved);
                        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                    });
                    st.persist_cache();
                    let id = p.id.clone();
                    st.update_discipline(move |d| d.planned.retain(|x| x.id != id));
                    st.notify(tr(l, "จดเป็นรายจ่ายวันนี้ให้แล้ว", "Logged as today's expense"));
                }
                Err(e) => st.notify(e),
            }
        });
    };
    let drop_planned = move |id: String| {
        st.update_discipline(move |d| d.planned.retain(|x| x.id != id));
    };

    view! {
        <SubHeader th="ประจำ / ล่วงหน้า" en="Recurring / planned" icon="repeat" color=MINT buddy=crate::cast::Who::Turtle/>
        <p class="muted small">{move || tr(st.lang.get(),
            "จดให้อัตโนมัติเมื่อถึงวัน และนับในคำทำนาย",
            "Auto-logged on due dates & counted in forecasts")}</p>
        {move || {
            let fixed = plan::monthly_fixed_cost(&st.recurring.get());
            (fixed > 0.0).then(|| {
                let l = st.lang.get();
                view! { <p class="small fixed-cost"><b>{tr(l, "ค่าใช้จ่ายคงที่ ", "Fixed costs ")}</b>{format!("{} {}", money(fixed), tr(l, "/ เดือน", "/ month"))}</p> }
            })
        }}

        <super::UtilityBillsCard/>

        <div class="card list pop" style="--i:0">
            {move || {
                let l = st.lang.get();
                let today = i18n::today();
                let recs = st.recurring.get();
                if recs.is_empty() {
                    return view! { <div class="empty"><p>{tr(l, "ยังไม่มีรายการประจำ เพิ่มด้านล่างได้เลย", "None yet — add one below")}</p></div> }.into_any();
                }
                recs.into_iter().map(|r| {
                    let c = category::find_or_other(r.kind, &r.category);
                    let income = r.kind == Kind::Income;
                    let signed = format!("{}{}", if income { "+" } else { "−" }, money(r.amount));
                    let next = plan::next_pay_date(&r, today);
                    let sub = match l {
                        Lang::Th => format!("วันที่ {} · ถัดไป {}", r.day, i18n::date_short(l, next)),
                        Lang::En => format!("Day {} · next {}", r.day, i18n::date_short(l, next)),
                    };
                    let id = r.id.clone();
                    view! {
                        <div class="tx">
                            <span class="tx-ic" inner_html=icons::svg(c.icon, 38, c.color)></span>
                            <span class="tx-main"><b>{r.name.clone()}</b><small>{sub}</small></span>
                            <span class="amt" class:income=income>{signed}</span>
                            <button class="icon-btn small" on:click=move |_| remove(id.clone()) inner_html=icons::svg("trash", 20, "#fff")></button>
                        </div>
                    }
                }).collect_view().into_any()
            }}
        </div>

        // รายจ่ายก้อนที่รู้ล่วงหน้า (โชว์เมื่อมี)
        {move || {
            let l = st.lang.get();
            let today = i18n::today();
            let items = st.profile.with(|p| p.as_ref().map(|p| p.discipline.planned.clone()).unwrap_or_default());
            (!items.is_empty()).then(|| {
                let rows = items.into_iter().map(|p| {
                    let c = category::find_or_other(Kind::Expense, &p.category);
                    let left = (p.date - today).num_days();
                    let sub = match (l, left) {
                        (Lang::Th, n) if n > 0 => format!("{} · อีก {n} วัน", i18n::date_short(l, p.date)),
                        (Lang::En, n) if n > 0 => format!("{} · in {n} days", i18n::date_short(l, p.date)),
                        (Lang::Th, _) => format!("{} · ถึงกำหนดแล้ว จ่ายหรือยัง?", i18n::date_short(l, p.date)),
                        (Lang::En, _) => format!("{} · due — paid yet?", i18n::date_short(l, p.date)),
                    };
                    let (id, item) = (p.id.clone(), p.clone());
                    view! {
                        <div class="tx planned" class:due=left <= 0>
                            <span class="tx-ic" inner_html=icons::svg(c.icon, 38, c.color)></span>
                            <span class="tx-main"><b>{p.name.clone()}</b><small>{sub}</small></span>
                            <span class="amt">{format!("−{}", money(p.amount))}</span>
                            <button class="chip ok" on:click=move |_| paid(item.clone())>{tr(l, "จ่ายแล้ว", "Paid")}</button>
                            <button class="icon-btn small" on:click=move |_| drop_planned(id.clone()) inner_html=icons::svg("trash", 20, "#fff")></button>
                        </div>
                    }
                }).collect_view();
                view! {
                    <div class="card list">
                        <h3 class="hand">{tr(l, "รายจ่ายที่รู้ล่วงหน้า", "Planned one-off expenses")}</h3>
                        {rows}
                    </div>
                }
            })
        }}

        <div class="card tape pop" style="--i:1">
            <h3 class="hand">{move || if once.get() { tr(st.lang.get(), "เพิ่มรายจ่ายที่รู้ล่วงหน้า", "Add a planned expense") } else { tr(st.lang.get(), "เพิ่มรายการประจำ", "Add a recurring entry") }}</h3>
            <div class="seg">
                <button class:on=move || { !once.get() && kind.get() == Kind::Income } class="inc" on:click=move |_| set_kind(Kind::Income)>
                    {move || tr(st.lang.get(), "รับทุกเดือน", "Income")}
                </button>
                <button class:on=move || { !once.get() && kind.get() == Kind::Expense } on:click=move |_| set_kind(Kind::Expense)>
                    {move || tr(st.lang.get(), "จ่ายทุกเดือน", "Bill")}
                </button>
                <button class:on=move || once.get() on:click=move |_| { kind.set(Kind::Expense); cat.set("fun".into()); once.set(true); }>
                    {move || tr(st.lang.get(), "จ่ายครั้งเดียว", "One-off")}
                </button>
            </div>
            <label>{move || tr(st.lang.get(), "ชื่อ", "Name")}</label>
            <input type="text" maxlength="40" placeholder=move || if once.get() {
                    tr(st.lang.get(), "เช่น ทริปเชียงใหม่, ของขวัญวันเกิดแม่, ค่าเทอม", "e.g. Trip, Mum's birthday gift, Tuition")
                } else if kind.get() == Kind::Income {
                    tr(st.lang.get(), "เช่น เงินเดือน, ค่าขนมจากแม่", "e.g. Salary")
                } else {
                    tr(st.lang.get(), "เช่น ค่าหอ, ค่าเน็ต, Netflix", "e.g. Rent, Phone, Netflix")
                }
                prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            <div class="two-col">
                <div>
                    <label>{move || tr(st.lang.get(), "จำนวนเงิน", "Amount")}</label>
                    <div class="money-input"><span>"฿"</span>
                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="15000"
                            prop:value=move || amount.get() on:input=move |e| amount.set(event_target_value(&e))/>
                    </div>
                </div>
                <div>
                    <label>{move || if once.get() { tr(st.lang.get(), "จ่ายวันที่", "On date") } else if kind.get() == Kind::Income { tr(st.lang.get(), "เข้าทุกวันที่", "Day of month") } else { tr(st.lang.get(), "จ่ายทุกวันที่", "Due on day") }}</label>
                    <Show when=move || once.get() fallback=move || view! {
                        <input type="number" inputmode="numeric" min="1" max="31"
                            prop:value=move || day.get() on:input=move |e| day.set(event_target_value(&e))/>
                    }>
                        <input type="date" prop:value=move || date.get() on:input=move |e| date.set(event_target_value(&e))/>
                    </Show>
                </div>
            </div>
            <p class="muted small">{move || if once.get() {
                tr(st.lang.get(), "ถึงวันกด \"จ่ายแล้ว\" เพื่อจดรายจ่าย",
                    "Tap \"Paid\" on the day to log it")
            } else {
                tr(st.lang.get(), "วันที่ 31 = วันสิ้นเดือนในเดือนที่สั้นกว่า", "Day 31 uses month-end in shorter months")
            }}</p>
            <label>{move || tr(st.lang.get(), "หมวด", "Category")}</label>
            <div class="cat-grid">
                {move || {
                    let l = st.lang.get();
                    category::list(kind.get()).iter().map(|c| {
                        let id = c.id;
                        view! {
                            <button class="cat" class:on=move || cat.get() == id on:click=move |_| cat.set(id.to_string())>
                                <span inner_html=icons::svg(c.icon, 40, c.color)></span>
                                <small>{cat_name(l, c)}</small>
                            </button>
                        }
                    }).collect_view()
                }}
            </div>
            <button class="btn primary big" disabled=move || saving.get() on:click=add>
                {move || tr(st.lang.get(), "เพิ่ม", "Add")}
            </button>
        </div>
    }
}
