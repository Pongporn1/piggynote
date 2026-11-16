//! หน้าจดรายการ: เลือก รายจ่าย/รายรับ → ใส่เงิน → เลือกหมวด → โน้ต → วันที่ → บันทึก

use super::cat_name;
use crate::api;
use crate::i18n::{self, tr};
use crate::icons;
use crate::state::{use_app, Modal, Tab};
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::budget;
use piggy_core::discipline as dis;
use piggy_core::category;
use piggy_core::{Kind, NewTx};

#[component]
pub fn AddPage() -> impl IntoView {
    let st = use_app();
    // เปิดจากลิงก์ด่วน/แจ้งเตือน → เติมค่าที่ส่งมาไว้ให้ (ใช้ครั้งเดียวแล้วล้าง)
    let pre = st.prefill.get_untracked();
    st.prefill.set(None);
    let kind = RwSignal::new(pre.as_ref().map(|p| p.kind).unwrap_or(Kind::Expense));
    let amount = RwSignal::new(pre.as_ref().and_then(|p| p.amount).map(|a| a.to_string()).unwrap_or_default());
    let cat = RwSignal::new(pre.as_ref().map(|p| p.category.clone()).unwrap_or_else(|| "food".to_string()));
    let note = RwSignal::new(pre.as_ref().and_then(|p| p.note.clone()).unwrap_or_default());
    let date = RwSignal::new(i18n::today().format("%Y-%m-%d").to_string());
    let saving = RwSignal::new(false);

    // เปลี่ยนประเภทแล้วรีเซ็ตหมวดเป็นอันแรกของประเภทนั้น
    let set_kind = move |k: Kind| {
        kind.set(k);
        cat.set(category::list(k)[0].id.to_string());
    };

    // ปุ่มเพิ่มเงินลัด +20 +50 ...
    let bump = move |v: f64| {
        let cur = amount.get_untracked().parse::<f64>().unwrap_or(0.0);
        amount.set(format!("{}", cur + v));
    };

    let save = move |_| {
        let l = st.lang.get_untracked();
        let a = amount.get_untracked().replace(',', "").parse::<f64>().unwrap_or(0.0);
        if a <= 0.0 {
            st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
            return;
        }
        let Ok(d) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
            st.notify(tr(l, "วันที่ไม่ถูกต้อง", "Invalid date"));
            return;
        };
        let before = super::snapshot(st);
        let was_over = before.over_today();
        let cats_before = before.categories.clone();
        let challenge_before = before.challenge.as_ref().and_then(|(_, p)| p.won);
        let tx = NewTx {
            kind: kind.get_untracked(),
            amount: a,
            category: cat.get_untracked(),
            note: Some(note.get_untracked().trim().to_string()).filter(|s| !s.is_empty()),
            date: d,
        };
        saving.set(true);
        spawn_local(async move {
            match api::add_tx_or_queue(st, &tx).await {
                Ok((saved, queued)) => {
                    // ใส่ไว้บนสุด แล้วเรียงตามวันที่ใหม่ → เก่า
                    st.txs.update(|v| {
                        v.insert(0, saved);
                        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                    });
                    st.persist_cache();
                    st.tab.set(Tab::Home);
                    // รายจ่ายนี้ทำให้เกินงบวันนี้ → เด้งเตือนพร้อมคำแนะนำ
                    let snap = super::snapshot(st);
                    let l = st.lang.get_untracked();
                    // งบรายหมวดเพิ่งข้าม 80% / 100% ไหม
                    let cat_msg = snap.categories.iter().find_map(|c| {
                        let prev = cats_before.iter().find(|b| b.category == c.category).map(|b| b.spent).unwrap_or(0.0);
                        dis::crossed(c.limit, prev, c.spent).map(|_| super::category_alert_text(l, c))
                    });
                    let lost_challenge = challenge_before.is_none()
                        && snap.challenge.as_ref().is_some_and(|(_, p)| p.won == Some(false));
                    if queued {
                        st.notify(tr(l, "ไม่มีเน็ต — เก็บไว้ในเครื่องก่อน จะส่งให้เองเมื่อมีเน็ต",
                            "Offline — saved on this phone, will sync automatically"));
                    }
                    if snap.over_today() && !was_over {
                        st.modal.set(Some(Modal::Overspend(snap.advice)));
                    } else if let Some(m) = cat_msg {
                        st.notify(m);
                    } else if lost_challenge {
                        st.notify(tr(l, "อุ๊ย ชาเลนจ์สัปดาห์นี้พลาดแล้ว ไม่เป็นไรนะ", "Oops — this week's challenge is lost"));
                    } else if !queued {
                        st.notify(tr(l, "จดแล้ว!", "Saved!"));
                    }
                }
                Err(e) => {
                    saving.set(false);
                    st.notify(e);
                }
            }
        });
    };

    view! {
        <crate::cast::Buddy who=crate::cast::Who::Rabbit/>
        <button class="scan-cta" on:click=move |_| st.tab.set(Tab::Scan)>
            <span inner_html=icons::svg("camera", 30, "#b5dcf7")></span>
            {move || tr(st.lang.get(), "มีใบเสร็จ? ถ่ายรูปให้แอปจดให้", "Got receipts? Snap them instead")}
        </button>
        <div class="seg">
            <button class:on=move || kind.get() == Kind::Expense on:click=move |_| set_kind(Kind::Expense)>
                {move || tr(st.lang.get(), "รายจ่าย", "Expense")}
            </button>
            <button class:on=move || kind.get() == Kind::Income class="inc" on:click=move |_| set_kind(Kind::Income)>
                {move || tr(st.lang.get(), "รายรับ", "Income")}
            </button>
        </div>

        <div class="card tape">
            <label>{move || tr(st.lang.get(), "จำนวนเงิน", "Amount")}</label>
            <div class="money-input big">
                <span>"฿"</span>
                <input type="number" inputmode="decimal" placeholder="0" autofocus
                    prop:value=move || amount.get() on:input=move |e| amount.set(event_target_value(&e))/>
            </div>
            <div class="chips">
                {[20.0, 50.0, 100.0, 500.0].into_iter().map(|v| view! {
                    <button class="chip" on:click=move |_| bump(v)>{format!("+{v}")}</button>
                }).collect_view()}
                <button class="chip ghost" on:click=move |_| amount.set(String::new())>"C"</button>
            </div>
        </div>

        <div class="card">
            <label>{move || tr(st.lang.get(), "หมวดหมู่", "Category")}</label>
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
        </div>

        <div class="card">
            <label>{move || tr(st.lang.get(), "ซื้ออะไร / โน้ต", "What for? (note)")}</label>
            <input type="text" maxlength="80"
                placeholder=move || tr(st.lang.get(), "เช่น ข้าวมันไก่", "e.g. chicken rice")
                prop:value=move || note.get() on:input=move |e| note.set(event_target_value(&e))/>
            // ปุ่มลัดจากโน้ตที่ใช้บ่อยในหมวดนี้
            <div class="chips">
                {move || st.txs.with(|txs| budget::frequent_notes(txs, kind.get(), &cat.get(), 6))
                    .into_iter()
                    .map(|n| { let n2 = n.clone(); view! { <button class="chip" on:click=move |_| note.set(n2.clone())>{n}</button> } })
                    .collect_view()}
            </div>
            <label>{move || tr(st.lang.get(), "วันที่", "Date")}</label>
            <input type="date" prop:value=move || date.get() on:input=move |e| date.set(event_target_value(&e))/>
        </div>

        <button class="btn primary big save" disabled=move || saving.get() on:click=save>
            <span inner_html=icons::svg("sparkle", 26, "#ffe59a")></span>
            {move || if saving.get() { tr(st.lang.get(), "กำลังบันทึก...", "Saving...") } else { tr(st.lang.get(), "บันทึก", "Save") }}
        </button>
    }
}
