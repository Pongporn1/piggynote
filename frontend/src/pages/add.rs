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
    let date = RwSignal::new(pre.as_ref().and_then(|p| p.date).unwrap_or_else(i18n::today).format("%Y-%m-%d").to_string());
    // ผู้ใช้เลือกหมวดเองแล้วหรือยัง (ยังไม่เลือก → พิมพ์โน้ตแล้วเดาหมวดให้)
    let cat_touched = RwSignal::new(pre.is_some());
    // จำนวนเงินที่แอปเติมให้จากราคาประจำ (ผู้ใช้ยังไม่ได้แก้เอง) — พิมพ์โน้ตใหม่แล้วเปลี่ยนตามได้
    let amount_auto = RwSignal::new(false);
    let saving = RwSignal::new(false);

    // เปลี่ยนประเภทแล้วรีเซ็ตหมวดเป็นอันแรกของประเภทนั้น
    let set_kind = move |k: Kind| {
        kind.set(k);
        cat.set(category::list(k)[0].id.to_string());
    };

    // ปุ่มเพิ่มเงินลัด +20 +50 ...
    let bump = move |v: f64| {
        amount_auto.set(false);
        let cur = super::parse_money(&amount.get_untracked()).unwrap_or(0.0);
        amount.set(super::fmt_money_input(cur + v));
    };

    let do_save = move || {
        let l = st.lang.get_untracked();
        let mut a = super::parse_money(&amount.get_untracked()).filter(|v| *v > 0.0 && *v <= 10_000_000.0).unwrap_or(0.0);
        // ไม่ได้ใส่จำนวนเงิน แต่พิมพ์ในโน้ต ("กาแฟ 45") → ใช้จากโน้ต
        let mut note_text = note.get_untracked().trim().to_string();
        if !(a.is_finite() && a > 0.0) {
            if let [(name, v)] = piggy_core::quick::split_items(&note_text).as_slice() {
                a = *v;
                note_text = name.clone();
            }
        }
        if !(a.is_finite() && a > 0.0 && a <= 10_000_000.0) {
            st.notify(tr(l, "ใส่จำนวนเงินที่ถูกต้อง (ไม่เกิน 10,000,000)", "Please enter a valid amount (max 10,000,000)"));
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
            note: Some(note_text).filter(|s| !s.is_empty()),
            date: d,
        };
        saving.set(true);
        spawn_local(async move {
            match api::add_tx_or_queue(st, &tx).await {
                Ok((saved, queued)) => {
                    let (saved_kind, saved_amount, saved_date) = (saved.kind, saved.amount, saved.date);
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
                    // เงินเข้าก้อนใหญ่ → เสนอแบ่งเงิน (หยอดเป้า + งบต่อวันถึงรอบหน้า)
                    let payday = (saved_kind == Kind::Income && saved_date == snap.today).then(|| super::payday_split(st, saved_amount)).flatten();
                    if let Some(split) = payday {
                        st.modal.set(Some(Modal::Payday(split)));
                    } else if snap.over_today() && !was_over {
                        st.modal.set(Some(Modal::Overspend(snap.advice)));
                    } else if let Some(m) = cat_msg {
                        st.notify(m);
                    } else if lost_challenge {
                        st.notify(tr(l, "อุ๊ย ชาเลนจ์สัปดาห์นี้พลาดแล้ว ไม่เป็นไรนะ", "Oops — this week's challenge is lost"));
                    } else if !queued {
                        if st.pack.get_untracked().is_pokemon() {
                            st.notify(tr(l, "Gotcha! บันทึกแล้ว ⚡", "Gotcha! Logged ⚡"));
                        } else {
                            st.notify(tr(l, "จดแล้ว!", "Saved!"));
                        }
                    }
                }
                Err(e) => {
                    saving.try_set(false);
                    st.notify(e);
                }
            }
        });
    };

    let save = move |_| do_save();

    // พิมพ์โน้ต → เดาหมวดจากประวัติ/คำที่รู้จัก (เฉพาะตอนที่ยังไม่ได้เลือกหมวดเอง)
    let set_note = move |text: String| {
        note.set(text.clone());
        let k = kind.get_untracked();
        if !cat_touched.get_untracked() {
            if let Some(c) = st.txs.with_untracked(|t| piggy_core::guess::category_for(&text, k, t)) {
                cat.set(c);
            }
        }
        // จำราคาประจำ: "ข้าวแม่" จ่าย ฿60 ทุกครั้ง → เติม ฿60 ให้ (เฉพาะตอนยังไม่ได้ใส่เงินเอง)
        if amount.get_untracked().is_empty() || amount_auto.get_untracked() {
            match st.txs.with_untracked(|t| piggy_core::quick::usual_amount(&text, k, t)) {
                Some(v) => {
                    amount.set(format!("{v}"));
                    amount_auto.set(true);
                }
                None if amount_auto.get_untracked() => {
                    amount.set(String::new());
                    amount_auto.set(false);
                }
                None => {}
            }
        }
    };

    // พิมพ์หลายรายการในบรรทัดเดียว ("กาแฟ 45 ข้าว 50 วิน 20") → จดทีเดียวครบ
    let items = Memo::new(move |_| piggy_core::quick::split_items(&note.get()));
    let save_many = move |_| {
        let list = items.get_untracked();
        let Ok(d) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else { return };
        let (k, fallback) = (kind.get_untracked(), cat.get_untracked());
        let txs: Vec<NewTx> = list
            .iter()
            .map(|(name, v)| NewTx {
                kind: k,
                amount: *v,
                category: st.txs.with_untracked(|t| piggy_core::guess::category_for(name, k, t)).unwrap_or_else(|| fallback.clone()),
                note: Some(name.clone()),
                date: d,
            })
            .collect();
        saving.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            let mut ok = 0;
            for tx in &txs {
                match api::add_tx_or_queue(st, tx).await {
                    Ok((saved, _)) => {
                        ok += 1;
                        st.txs.update(|v| {
                            v.insert(0, saved);
                            v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                        });
                    }
                    Err(e) => {
                        st.notify(e);
                        break;
                    }
                }
            }
            st.persist_cache();
            saving.try_set(false);
            if ok > 0 {
                st.tab.set(Tab::Home);
                st.notify(match l {
                    i18n::Lang::Th => format!("จดแล้ว {ok} รายการ!"),
                    i18n::Lang::En => format!("Saved {ok} entries!"),
                });
            }
        });
    };

    // เดาใจ: แตะเดียวจด
    let pick = Callback::new(move |g: piggy_core::guess::Guess| {
        kind.set(g.kind);
        cat.set(g.category.clone());
        note.set(g.note.clone());
        amount.set(format!("{}", g.amount));
        date.set(st.clock.get_untracked().today.format("%Y-%m-%d").to_string());
        do_save();
    });

    view! {
        <crate::cast::Buddy who=crate::cast::Who::Rabbit/>
        <crate::smart::GuessChips on_pick=pick/>
        <button class="scan-cta" on:click=move |_| st.tab.set(Tab::Scan)>
            <span inner_html=move || icons::for_pack(st.pack.get(), "camera", 30, "#b5dcf7")></span>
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
            <div class="money-input big" class:amt-auto=move || amount_auto.get()>
                <span>"฿"</span>
                <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="0" autofocus
                    prop:value=move || amount.get() on:input=move |e| { amount_auto.set(false); amount.set(event_target_value(&e)); }/>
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
                            <button class="cat" class:on=move || cat.get() == id on:click=move |_| { cat_touched.set(true); cat.set(id.to_string()); }>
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
                prop:value=move || note.get() on:input=move |e| set_note(event_target_value(&e))/>
            {move || {
                let list = items.get();
                (list.len() >= 2).then(|| {
                    let l = st.lang.get();
                    let total: f64 = list.iter().map(|x| x.1).sum();
                    let names = list.iter().map(|(n, v)| format!("{n} {}", i18n::money(*v))).collect::<Vec<_>>().join(" · ");
                    view! {
                        <div class="multi-hint">
                            <p class="small">{names}</p>
                            <button class="btn small primary" disabled=move || saving.get() on:click=save_many>{match l {
                                i18n::Lang::Th => format!("จดทั้ง {} รายการ ({})", list.len(), i18n::money(total)),
                                i18n::Lang::En => format!("Save all {} ({})", list.len(), i18n::money(total)),
                            }}</button>
                        </div>
                    }
                })
            }}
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
            <span inner_html=move || icons::for_pack(st.pack.get(), "sparkle", 26, "#ffe59a")></span>
            {move || if saving.get() { tr(st.lang.get(), "กำลังบันทึก...", "Saving...") } else { tr(st.lang.get(), "บันทึก", "Save") }}
        </button>
    }
}
