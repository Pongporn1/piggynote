//! หน้ายืม / ให้ยืม
//! - ยืมเขามา: เงินในมือเพิ่ม แต่ต้องคืน (และนับในการพยากรณ์ตามวันนัด)
//! - ให้เขายืม: เงินในมือลด แต่จะได้คืน
//!
//! คืนทีละส่วนได้ คืนครบแล้วรายการจะปิดเอง

use super::{parse_money, SubHeader};
use crate::api;
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::use_app;
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::PINK;
use piggy_core::model::LoanUpdate;
use piggy_core::{plan, Loan, LoanDir, NewLoan};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Borrow,
    Lend,
    Closed,
}

#[component]
pub fn LoansPage() -> impl IntoView {
    let st = use_app();
    let view_sel = RwSignal::new(View::Borrow);
    // ฟอร์มเพิ่ม
    let dir = RwSignal::new(LoanDir::Borrow);
    let person = RwSignal::new(String::new());
    let amount = RwSignal::new(String::new());
    let due = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    // ยืมแบบไหน: false = ได้เป็นเงินสด/โอนเข้า · true = เขาจ่ายค่าของให้แทน (ต้องจดเป็นรายจ่ายคู่ ไม่งั้นยอดเงินเพิ่มเอง)
    let paid_for = RwSignal::new(false);
    let what = RwSignal::new(String::new());
    let saving = RwSignal::new(false);
    // ลบรายการที่ยังไม่ปิด: แตะ "ลบ" ครั้งแรก = ถามยืนยัน
    let confirm_del = RwSignal::new(None::<String>);
    // กำลังบันทึกการคืนของรายการไหน
    let repay_id = RwSignal::new(None::<String>);
    let repay_amt = RwSignal::new(String::new());

    let add = move |_| {
        let l = st.lang.get_untracked();
        let p = person.get_untracked().trim().to_string();
        if p.is_empty() {
            st.notify(tr(l, "ใส่ชื่อคนก่อนนะ", "Please enter a name"));
            return;
        }
        let Some(a) = parse_money(&amount.get_untracked()).filter(|a| *a > 0.0) else {
            st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
            return;
        };
        let what_txt = what.get_untracked().trim().to_string();
        let for_item = dir.get_untracked() == LoanDir::Borrow && paid_for.get_untracked();
        if for_item && what_txt.is_empty() {
            st.notify(tr(l, "เขาจ่ายค่าอะไรให้? ใส่ก่อนนะ เช่น ตัดผม", "What did they pay for? e.g. haircut"));
            return;
        }
        let loan = NewLoan {
            direction: dir.get_untracked(),
            person: p,
            amount: a,
            date: i18n::today(),
            due_date: NaiveDate::parse_from_str(&due.get_untracked(), "%Y-%m-%d").ok(),
            note: Some(note.get_untracked().trim().to_string()).filter(|s| !s.is_empty()).or_else(|| for_item.then(|| what_txt.clone())),
        };
        saving.set(true);
        spawn_local(async move {
            let dir_saved = loan.direction;
            match api::add_loan_full(st, &loan, for_item.then_some(what_txt.as_str())).await {
                Ok(logged) => {
                    view_sel.try_set(if dir_saved == LoanDir::Borrow { View::Borrow } else { View::Lend });
                    person.try_set(String::new());
                    amount.try_set(String::new());
                    due.try_set(String::new());
                    note.try_set(String::new());
                    what.try_set(String::new());
                    let l = st.lang.get_untracked();
                    st.notify(if logged {
                        tr(l, "จดแล้ว — จดเป็นรายจ่ายให้ด้วย ยอดเงินจะลดตอนคืนเขา", "Saved — also logged as spending; balance drops when you repay")
                    } else if dir_saved == LoanDir::Borrow {
                        tr(l, "จดแล้ว — ได้เงินมา ยอดเงินเพิ่มให้แล้ว", "Saved — cash received, balance updated")
                    } else {
                        tr(l, "จดแล้ว — เงินออกไป ยอดเงินลดให้แล้ว", "Saved — money out, balance updated")
                    });
                }
                Err(e) => st.notify(e),
            }
            saving.try_set(false);
        });
    };

    // บันทึกยอดคืนรวม (paid) — คืนครบแล้วปิดรายการ
    let save_paid = move |loan: Loan, paid: f64| {
        let paid = piggy_core::cash::baht(piggy_core::cash::satang(paid.clamp(0.0, loan.amount)));
        let settled = paid >= loan.amount - 0.005;
        let u = LoanUpdate { paid: if settled { loan.amount } else { paid }, settled };
        spawn_local(async move {
            match api::update_loan(st, &loan.id, &u).await {
                Ok(saved) => {
                    let closed = saved.settled;
                    st.loans.update(|v| {
                        if let Some(x) = v.iter_mut().find(|x| x.id == saved.id) {
                            *x = saved;
                        }
                    });
                    st.persist_cache();
                    repay_id.try_set(None);
                    repay_amt.try_set(String::new());
                    let l = st.lang.get_untracked();
                    st.notify(if closed { tr(l, "คืนครบแล้ว ปิดรายการ", "Fully repaid — closed") } else { tr(l, "บันทึกการคืนแล้ว", "Repayment saved") });
                }
                Err(e) => st.notify(e),
            }
        });
    };

    let remove = move |id: String| {
        spawn_local(async move {
            match api::delete_loan(st, &id).await {
                Ok(_) => {
                    st.loans.update(|v| v.retain(|x| x.id != id));
                    st.persist_cache();
                    st.notify(tr(st.lang.get_untracked(), "ลบแล้ว", "Deleted"));
                }
                Err(e) => st.notify(e),
            }
        });
    };

    let seg = move |v: View, th: &'static str, en: &'static str| {
        view! { <button class:on=move || view_sel.get() == v on:click=move |_| view_sel.set(v)>{move || tr(st.lang.get(), th, en)}</button> }
    };

    view! {
        <SubHeader th="ยืม / ให้ยืม" en="Borrow / Lend" icon="loan" color=PINK buddy=crate::cast::Who::Fox/>

        {move || {
            let l = st.lang.get();
            let (owe, owed) = st.loans.with(|v| plan::loan_totals(v));
            view! {
                <div class="stat-grid pop" style="--i:0">
                    <div class="card tilt-l stat">
                        <div class="label">{tr(l, "เราติดเขา", "You owe")}</div>
                        <div class="mid red">{money(owe)}</div>
                    </div>
                    <div class="card tilt-r stat">
                        <div class="label">{tr(l, "เขาติดเรา", "Owed to you")}</div>
                        <div class="mid green">{money(owed)}</div>
                    </div>
                </div>
            }
        }}

        <div class="seg">
            {seg(View::Borrow, "ยืมเขามา", "Borrowed")}
            {seg(View::Lend, "ให้เขายืม", "Lent")}
            {seg(View::Closed, "ปิดแล้ว", "Closed")}
        </div>

        <div class="card list pop" style="--i:1">
            {move || {
                let l = st.lang.get();
                let today = i18n::today();
                let v = view_sel.get();
                let items: Vec<Loan> = st.loans.with(|ls| ls.iter().filter(|x| match v {
                    View::Borrow => !x.settled && x.direction == LoanDir::Borrow,
                    View::Lend => !x.settled && x.direction == LoanDir::Lend,
                    View::Closed => x.settled,
                }).cloned().collect());
                if items.is_empty() {
                    return view! { <div class="empty"><p>{tr(l, "ไม่มีรายการ", "Nothing here")}</p></div> }.into_any();
                }
                items.into_iter().map(|ln| {
                    let due_txt = ln.due_date.map(|d| {
                        let days = (d - today).num_days();
                        let late = days < 0 && !ln.settled;
                        let t = match l {
                            Lang::Th => format!("นัดคืน {}{}", i18n::date_short(l, d), if late { " · เลยกำหนดแล้ว" } else { "" }),
                            Lang::En => format!("due {}{}", i18n::date_short(l, d), if late { " · overdue" } else { "" }),
                        };
                        view! { <small class:red=late>{t}</small> }
                    });
                    let paid_txt = (ln.paid > 0.0 && !ln.settled).then(|| {
                        let t = match l {
                            Lang::Th => format!("คืนแล้ว {} จาก {}", money(ln.paid), money(ln.amount)),
                            Lang::En => format!("repaid {} of {}", money(ln.paid), money(ln.amount)),
                        };
                        view! { <small>{t}</small> }
                    });
                    let note = ln.note.clone().map(|n| view! { <small>{n}</small> });
                    let id = ln.id.clone();
                    let id2 = ln.id.clone();
                    let ln_full = ln.clone();
                    let ln_part = ln.clone();
                    let open = !ln.settled;
                    let editing = { let id = ln.id.clone(); move || repay_id.get().as_deref() == Some(id.as_str()) };
                    let editing2 = editing.clone();
                    view! {
                        <div class="loan">
                            <div class="tx">
                                <span class="tx-ic" inner_html=icons::for_pack(st.pack.get(), "loan", 38, if ln.direction == LoanDir::Borrow { "#ffc2d1" } else { "#bdebd3" })></span>
                                <span class="tx-main"><b>{ln.person.clone()}</b>{due_txt}{paid_txt}{note}</span>
                                <span class="amt" class:income=ln.direction == LoanDir::Lend>{money(if open { ln.outstanding() } else { ln.amount })}</span>
                            </div>
                            <Show when=move || open>
                                <div class="row loan-actions">
                                    <button class="chip" on:click={ let id = id.clone(); move |_| { repay_id.set(Some(id.clone())); repay_amt.set(String::new()); } }>
                                        {tr(l, "คืนบางส่วน", "Partial")}
                                    </button>
                                    <button class="chip" on:click={ let ln = ln_full.clone(); move |_| save_paid(ln.clone(), ln.amount) }>
                                        {tr(l, "คืนครบแล้ว", "Fully repaid")}
                                    </button>
                                    // จดผิด → ลบทิ้งเหมือนไม่เคยจด (ยอดเงินปรับกลับ) · แตะสองครั้งกันพลาด
                                    {
                                        let idc = ln.id.clone();
                                        let asking = { let idc = idc.clone(); move || confirm_del.get().as_deref() == Some(idc.as_str()) };
                                        let asking2 = asking.clone();
                                        let asking3 = asking.clone();
                                        view! {
                                            <button class="chip ghost" class:red=asking3 on:click=move |_| {
                                                if asking2() { confirm_del.set(None); remove(idc.clone()); } else { confirm_del.set(Some(idc.clone())); }
                                            }>
                                                {move || if asking() { tr(st.lang.get(), "แตะอีกทีเพื่อลบ", "Tap again to delete") } else { tr(st.lang.get(), "จดผิด? ลบ", "Wrong? Delete") }}
                                            </button>
                                        }
                                    }
                                </div>
                            </Show>
                            <Show when=editing.clone()>
                                <div class="row loan-actions">
                                    <div class="money-input"><span>"฿"</span>
                                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder=tr(l, "คืนครั้งนี้", "This payment")
                                            prop:value=move || repay_amt.get() on:input=move |e| repay_amt.set(event_target_value(&e))/>
                                    </div>
                                    <button class="btn primary" on:click={ let ln = ln_part.clone(); move |_| {
                                        if let Some(a) = parse_money(&repay_amt.get_untracked()).filter(|a| *a > 0.0) {
                                            save_paid(ln.clone(), ln.paid + a);
                                        }
                                    } }>{tr(l, "บันทึก", "Save")}</button>
                                </div>
                            </Show>
                            <Show when=move || !open && !editing2()>
                                <div class="row loan-actions">
                                    <button class="chip ghost" on:click={ let id = id2.clone(); move |_| remove(id.clone()) }>{tr(l, "ลบ", "Delete")}</button>
                                </div>
                            </Show>
                        </div>
                    }
                }).collect_view().into_any()
            }}
        </div>

        <div class="card tape pop" style="--i:2">
            <h3 class="hand">{move || tr(st.lang.get(), "จดรายการใหม่", "New entry")}</h3>
            <div class="seg">
                <button class:on=move || dir.get() == LoanDir::Borrow on:click=move |_| dir.set(LoanDir::Borrow)>
                    {move || tr(st.lang.get(), "ฉันยืมเขา", "I borrowed")}
                </button>
                <button class:on=move || dir.get() == LoanDir::Lend class="inc" on:click=move |_| dir.set(LoanDir::Lend)>
                    {move || tr(st.lang.get(), "ฉันให้เขายืม", "I lent")}
                </button>
            </div>
            <Show when=move || dir.get() == LoanDir::Borrow>
                <div class="seg loan-kind">
                    <button class:on=move || !paid_for.get() on:click=move |_| paid_for.set(false)>
                        {move || tr(st.lang.get(), "💵 ได้เงินมา", "💵 Got cash")}
                    </button>
                    <button class:on=move || paid_for.get() on:click=move |_| paid_for.set(true)>
                        {move || tr(st.lang.get(), "🧾 เขาจ่ายค่าของให้", "🧾 They paid for me")}
                    </button>
                </div>
                <p class="muted small">{move || if paid_for.get() {
                    tr(st.lang.get(), "จดเป็นรายจ่ายให้ด้วย ยอดเงินไม่เพิ่ม", "Logged as spending; balance unchanged")
                } else {
                    tr(st.lang.get(), "ยอดเงินในมือจะเพิ่มตามจริง", "Balance increases by this amount")
                }}</p>
            </Show>
            <label>{move || tr(st.lang.get(), "ชื่อ", "Who")}</label>
            <input type="text" maxlength="40" placeholder=move || tr(st.lang.get(), "ใคร เช่น พี่เอ", "Who, e.g. Alex")
                prop:value=move || person.get() on:input=move |e| person.set(event_target_value(&e))/>
            <Show when=move || dir.get() == LoanDir::Borrow && paid_for.get()>
                <label>{move || tr(st.lang.get(), "เขาจ่ายค่าอะไรให้", "What did they pay for")}</label>
                <input type="text" maxlength="40" placeholder=move || tr(st.lang.get(), "เช่น ตัดผม", "e.g. haircut")
                    prop:value=move || what.get() on:input=move |e| what.set(event_target_value(&e))/>
            </Show>
            <label>{move || tr(st.lang.get(), "จำนวนเงิน", "Amount")}</label>
            <div class="money-input"><span>"฿"</span>
                <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="500"
                    prop:value=move || amount.get() on:input=move |e| amount.set(event_target_value(&e))/>
            </div>
            <label>{move || tr(st.lang.get(), "นัดคืนวันที่ (ไม่ใส่ก็ได้)", "Due date (optional)")}</label>
            <input type="date" prop:value=move || due.get() on:input=move |e| due.set(event_target_value(&e))/>
            <label>{move || tr(st.lang.get(), "โน้ต", "Note")}</label>
            <input type="text" maxlength="80" prop:value=move || note.get() on:input=move |e| note.set(event_target_value(&e))/>
            <p class="muted small">{move || tr(st.lang.get(), "ใส่วันนัดเพื่อรับอีเมลเตือนล่วงหน้า 2 วัน", "Add due date for a 2-day email reminder")}</p>
            <button class="btn primary big" disabled=move || saving.get() on:click=add>
                {move || tr(st.lang.get(), "บันทึก", "Save")}
            </button>
        </div>
    }
}
