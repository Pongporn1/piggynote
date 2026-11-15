//! หน้ารายการประจำ: ตั้งได้ทั้งรายรับ (เงินเดือน ค่าขนม) และรายจ่าย (ค่าหอ ค่าเน็ต ค่าสมาชิก)
//! แต่ละรายการเลือกวันที่ในเดือนเอง ถึงวันแล้วแอปจะลงให้อัตโนมัติตอนเปิดแอป
//! และนับล่วงหน้าตอนพยากรณ์ว่าเงินพอถึงวันไหน

use super::{cat_name, parse_money, SubHeader};
use crate::api;
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::use_app;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, MINT};
use piggy_core::{plan, Kind, NewRecurring};

#[component]
pub fn RecurringPage() -> impl IntoView {
    let st = use_app();
    let kind = RwSignal::new(Kind::Income);
    let name = RwSignal::new(String::new());
    let amount = RwSignal::new(String::new());
    let day = RwSignal::new("25".to_string());
    let cat = RwSignal::new("salary".to_string());
    let saving = RwSignal::new(false);

    // สลับ รายรับ/รายจ่าย → ตั้งหมวดและวันที่ที่พบบ่อยให้
    let set_kind = move |k: Kind| {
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
                    name.set(String::new());
                    amount.set(String::new());
                    // ถ้าวันนี้ตรงกับวันเงินเข้าพอดี ลงให้เลย
                    if api::sync_recurring(st).await.unwrap_or(0) > 0 {
                        api::reload(st).await;
                    }
                    st.notify(tr(st.lang.get_untracked(), "ตั้งรายการประจำแล้ว", "Recurring entry added"));
                }
                Err(e) => st.notify(e),
            }
            saving.set(false);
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

    view! {
        <SubHeader th="รายการประจำ" en="Recurring" icon="repeat" color=MINT/>
        <p class="muted small">{move || tr(st.lang.get(),
            "ถึงวันแล้ว แอปจะจดให้อัตโนมัติ และนับล่วงหน้าตอนพยากรณ์ว่าเงินพอถึงวันไหน (รายจ่ายประจำไม่นับเป็นการใช้เกินงบรายวัน)",
            "The app records these on the day and counts them ahead when forecasting (bills don't count against your daily budget)")}</p>
        {move || {
            let fixed = plan::monthly_fixed_cost(&st.recurring.get());
            (fixed > 0.0).then(|| {
                let l = st.lang.get();
                view! { <p class="small fixed-cost"><b>{tr(l, "ค่าใช้จ่ายคงที่ ", "Fixed costs ")}</b>{format!("{} {}", money(fixed), tr(l, "/ เดือน", "/ month"))}</p> }
            })
        }}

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
                        Lang::Th => format!("ทุกวันที่ {} · ครั้งถัดไป {}", r.day, i18n::date_short(l, next)),
                        Lang::En => format!("Every month on day {} · next {}", r.day, i18n::date_short(l, next)),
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

        <div class="card tape pop" style="--i:1">
            <h3 class="hand">{move || tr(st.lang.get(), "เพิ่มรายการประจำ", "Add a recurring entry")}</h3>
            <div class="seg">
                <button class:on=move || kind.get() == Kind::Income class="inc" on:click=move |_| set_kind(Kind::Income)>
                    {move || tr(st.lang.get(), "รายรับ", "Income")}
                </button>
                <button class:on=move || kind.get() == Kind::Expense on:click=move |_| set_kind(Kind::Expense)>
                    {move || tr(st.lang.get(), "รายจ่าย", "Bill")}
                </button>
            </div>
            <label>{move || tr(st.lang.get(), "ชื่อ", "Name")}</label>
            <input type="text" maxlength="40" placeholder=move || if kind.get() == Kind::Income {
                    tr(st.lang.get(), "เช่น เงินเดือน, ค่าขนมจากแม่", "e.g. Salary")
                } else {
                    tr(st.lang.get(), "เช่น ค่าหอ, ค่าเน็ต, Netflix", "e.g. Rent, Phone, Netflix")
                }
                prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            <div class="two-col">
                <div>
                    <label>{move || tr(st.lang.get(), "จำนวนเงิน", "Amount")}</label>
                    <div class="money-input"><span>"฿"</span>
                        <input type="number" inputmode="decimal" placeholder="15000"
                            prop:value=move || amount.get() on:input=move |e| amount.set(event_target_value(&e))/>
                    </div>
                </div>
                <div>
                    <label>{move || if kind.get() == Kind::Income { tr(st.lang.get(), "เข้าทุกวันที่", "Day of month") } else { tr(st.lang.get(), "จ่ายทุกวันที่", "Due on day") }}</label>
                    <input type="number" inputmode="numeric" min="1" max="31"
                        prop:value=move || day.get() on:input=move |e| day.set(event_target_value(&e))/>
                </div>
            </div>
            <p class="muted small">{move || tr(st.lang.get(), "ถ้าเลือก 31 แต่เดือนนั้นมีแค่ 30 วัน จะลงวันสุดท้ายของเดือน",
                "Day 31 falls on the last day in shorter months")}</p>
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
