//! หน้าประวัติ: รายการทั้งหมดจัดกลุ่มตามวัน พร้อมยอดรวมของแต่ละวัน

use super::TxRow;
use crate::i18n::{self, money, tr};
use crate::icons;
use crate::state::use_app;
use chrono::Duration;
use leptos::prelude::*;
use piggy_core::{Kind, Tx};

/// โชว์ทีละกี่วัน (กดดูเพิ่มได้) — กันหน้ายาวเกินจนมือถือช้า
const PAGE_DAYS: usize = 30;

#[component]
pub fn HistoryPage() -> impl IntoView {
    let st = use_app();
    let shown = RwSignal::new(PAGE_DAYS);
    let filter = RwSignal::new(None::<Kind>);

    let seg = move |k: Option<Kind>, th: &'static str, en: &'static str| {
        view! { <button class:on=move || filter.get() == k on:click=move |_| filter.set(k)>{move || tr(st.lang.get(), th, en)}</button> }
    };

    view! {
        <crate::cast::Buddy who=crate::cast::Who::Owl say=("ทุกรายการ ผมเก็บเข้าแฟ้มเรียบร้อยครับ", "Every entry, neatly filed")/>
        // คุณฮูกเตือนรายการแปลกๆ (จดซ้ำ / ยอดแปลก / หมวดพุ่ง / ค่าบริการรายเดือน)
        <super::owl::OwlAlerts/>
        // ถามคุณฮูก: ยอดของวัน/เดือน/ปีไหนก็ได้ (ดู owl.rs)
        <super::owl::OwlLookup/>
        <div class="seg">
            {seg(None, "ทั้งหมด", "All")}
            {seg(Some(Kind::Expense), "รายจ่าย", "Expenses")}
            {seg(Some(Kind::Income), "รายรับ", "Income")}
        </div>
        {move || {
            let l = st.lang.get();
            let today = i18n::today();
            let f = filter.get();
            // จัดกลุ่มตามวัน (รายการเรียงใหม่→เก่าอยู่แล้ว)
            let groups: Vec<(chrono::NaiveDate, Vec<Tx>)> = st.txs.with(|txs| {
                let mut out: Vec<(chrono::NaiveDate, Vec<Tx>)> = Vec::new();
                for t in txs.iter().filter(|t| f.is_none_or(|k| t.kind == k)) {
                    match out.last_mut() {
                        Some((d, v)) if *d == t.date => v.push(t.clone()),
                        _ => out.push((t.date, vec![t.clone()])),
                    }
                }
                out
            });
            if groups.is_empty() {
                return view! {
                    <div class="card empty">
                        <span inner_html=icons::for_pack(st.pack.get(), "nav-list", 56, "#fff")></span>
                        <p>{tr(l, "ยังไม่มีรายการ", "Nothing here yet")}</p>
                    </div>
                }.into_any();
            }
            let total_groups = groups.len();
            let n = shown.get();
            view! {
                {groups.into_iter().take(n).map(|(d, items)| {
                    let label = if d == today { tr(l, "วันนี้", "Today").to_string() }
                        else if d == today - Duration::days(1) { tr(l, "เมื่อวาน", "Yesterday").to_string() }
                        else { i18n::date_long(l, d) };
                    let spent: f64 = items.iter().filter(|t| t.kind == Kind::Expense).map(|t| t.amount).sum();
                    view! {
                        <div class="row between day-head">
                            <h3 class="hand">{label}</h3>
                            {(spent > 0.0).then(|| view! { <span class="muted">{format!("{} {}", tr(l, "ใช้ไป", "spent"), money(spent))}</span> })}
                        </div>
                        <div class="card list">
                            {items.into_iter().map(|t| view! { <TxRow tx=t/> }).collect_view()}
                        </div>
                    }
                }).collect_view()}
                {(total_groups > n).then(|| view! {
                    <button class="btn more" on:click=move |_| shown.update(|s| *s += PAGE_DAYS)>
                        {tr(l, "ดูเพิ่ม", "Show more")}
                    </button>
                })}
            }.into_any()
        }}
    }
}
