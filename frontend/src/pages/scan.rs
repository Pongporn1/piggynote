//! สแกนใบเสร็จทีละหลายใบ
//!
//! ขั้นตอน: เลือก/ถ่ายรูป → ย่อรูปในเครื่อง → ส่งให้ AI อ่านทีละใบ → ผู้ใช้ตรวจ/แก้ → บันทึก
//! รูปไม่ถูกเก็บที่ไหนเลย: ส่งไปอ่านแล้วทิ้ง ส่วนรูปย่อที่โชว์ในหน้าจอจะถูกล้างทันทีหลังบันทึกหรือยกเลิก
//! ชื่อผู้รับเงินที่ผู้ใช้พิมพ์ทับเอง ("ป้าแดง") ถูกจำไว้เติมให้อัตโนมัติเมื่อสแกนสลิปของคนเดิมครั้งต่อไป
//! (ดู piggy_core::payee / smart.rs — เก็บในโปรไฟล์ของบัญชี ข้ามเครื่องได้)

use super::{cat_name, fmt_money_input, parse_money, SubHeader};
use crate::api;
use crate::cast::{sticker, Who};
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::{use_app, Modal, Tab};
use chrono::NaiveDate;
use js_sys::Promise;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, BLUE};
use piggy_core::{plan, Kind, LoanDir, NewLoan, NewTx};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, PartialEq)]
enum Status {
    Waiting,
    Reading,
    Done,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveMode {
    Expense,
    Lend,
    Skip,
}

/// ใบเสร็จหนึ่งใบที่กำลังตรวจ — ทุกช่องเป็น signal เพื่อให้พิมพ์แก้ได้โดยหน้าจอไม่กระพริบ
#[derive(Clone)]
struct Item {
    key: u32,
    thumb: String,
    status: RwSignal<Status>,
    mode: RwSignal<SaveMode>,
    merchant: RwSignal<String>,
    /// ชื่อผู้รับ/ร้านต้นฉบับที่อ่านได้จากสลิป (ไว้ผูกความจำ แม้ผู้ใช้จะแก้ชื่อในช่องด้านบน)
    raw_payee: RwSignal<Option<String>>,
    /// เติมชื่ออัตโนมัติจากสลิปเดิม (เก็บชื่อเดิมบนสลิปไว้แสดงเป็นป้ายบอก)
    remembered: RwSignal<Option<String>>,
    person: RwSignal<String>,
    amount: RwSignal<String>,
    category: RwSignal<String>,
    /// ผู้ใช้แตะเลือกหมวด/ไอคอนเองแล้ว (ไม่ให้ระบบเดาทับเมื่อพิมพ์แก้ชื่อต่อ)
    user_picked_cat: RwSignal<bool>,
    date: RwSignal<String>,
    slip_kind: RwSignal<Option<String>>,
    memo: RwSignal<Option<String>>,
    include: RwSignal<bool>,
}

/// โหลดและถอดรหัสรูปครั้งเดียว แล้วคืน `(รูปส่ง AI, รูปย่อแสดงบนการ์ด)` เป็น data URL แบบ JPEG
async fn shrink_pair(file: &web_sys::File, full_side: f64, full_q: f64, thumb_side: f64, thumb_q: f64) -> Result<(String, String), JsValue> {
    let url = web_sys::Url::create_object_url_with_blob(file)?;
    let img = web_sys::HtmlImageElement::new()?;
    let loaded = Promise::new(&mut |resolve, reject| {
        img.set_onload(Some(&resolve));
        img.set_onerror(Some(&reject));
    });
    img.set_src(&url);
    let result = JsFuture::from(loaded).await;
    web_sys::Url::revoke_object_url(&url)?;
    result?;
    let (w, h) = (img.natural_width() as f64, img.natural_height() as f64);
    if w < 1.0 || h < 1.0 {
        return Err("empty image".into());
    }
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    let encode = |side: f64, quality: f64| -> Result<String, JsValue> {
        let scale = (side / w.max(h)).min(1.0);
        let (cw, ch) = ((w * scale).round().max(1.0), (h * scale).round().max(1.0));
        canvas.set_width(cw as u32);
        canvas.set_height(ch as u32);
        let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d")?.dyn_into()?;
        // เติมพื้นขาวก่อนวาด (กันรูป PNG สลิปพื้นโปร่งใสกลายเป็นสีดำตอนแปลงเป็น JPEG)
        ctx.set_fill_style_str("#ffffff");
        ctx.fill_rect(0.0, 0.0, cw, ch);
        ctx.draw_image_with_html_image_element_and_dw_and_dh(&img, 0.0, 0.0, cw, ch)?;
        canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(quality))
    };
    let pair = (encode(full_side, full_q)?, encode(thumb_side, thumb_q)?);
    canvas.set_width(0);
    canvas.set_height(0);
    Ok(pair)
}

#[component]
pub fn ScanPage() -> impl IntoView {
    let st = use_app();
    let items = RwSignal::new(Vec::<Item>::new());
    let pending = RwSignal::new(0usize);
    let gen = RwSignal::new(0u32);
    let saving = RwSignal::new(false);
    let next_key = StoredValue::new(0u32);
    let busy = move || pending.get() > 0;

    // เลือกไฟล์แล้ว: ย่อรูปครั้งเดียว สร้างรายการ แล้วให้ worker สูงสุด 3 ตัวสแกนพร้อมกัน
    let on_files = move |ev: leptos::ev::Event| {
        let Some(input) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(list) = input.files() else { return };
        let files: Vec<web_sys::File> = (0..list.length()).filter_map(|i| list.get(i)).take(20).collect();
        input.set_value(""); // เลือกรูปเดิมซ้ำได้
        if files.is_empty() {
            return;
        }
        let my_gen = gen.get_untracked();
        pending.update(|n| *n += files.len());
        spawn_local(async move {
            let today = i18n::today().format("%Y-%m-%d").to_string();
            let mut queue = VecDeque::new();
            for f in files {
                if gen.try_get_untracked() != Some(my_gen) {
                    return;
                }
                let Ok((full, thumb)) = shrink_pair(&f, 896.0, 0.72, 160.0, 0.6).await else {
                    if gen.try_get_untracked() == Some(my_gen) {
                        pending.try_update(|n| *n = n.saturating_sub(1));
                        st.notify(tr(st.lang.get_untracked(), "เปิดรูปนี้ไม่ได้", "Couldn't open an image"));
                    }
                    continue;
                };
                if gen.try_get_untracked() != Some(my_gen) {
                    return;
                }
                let Some(key) = next_key.try_get_value() else { return };
                next_key.try_set_value(key + 1);
                let it = Item {
                    key,
                    thumb,
                    status: RwSignal::new(Status::Waiting),
                    mode: RwSignal::new(SaveMode::Expense),
                    merchant: RwSignal::new(String::new()),
                    raw_payee: RwSignal::new(None),
                    remembered: RwSignal::new(None),
                    person: RwSignal::new(String::new()),
                    amount: RwSignal::new(String::new()),
                    category: RwSignal::new("other".into()),
                    user_picked_cat: RwSignal::new(false),
                    date: RwSignal::new(today.clone()),
                    slip_kind: RwSignal::new(None),
                    memo: RwSignal::new(None),
                    include: RwSignal::new(true),
                };
                items.try_update(|v| v.push(it.clone()));
                queue.push_back((it, full));
            }
            let workers = queue.len().min(3);
            let queue = Rc::new(RefCell::new(queue));
            for _ in 0..workers {
                let queue = queue.clone();
                spawn_local(async move {
                    loop {
                        if gen.try_get_untracked() != Some(my_gen) {
                            break;
                        }
                        let next = queue.borrow_mut().pop_front();
                        let Some((it, full)) = next else { break };
                        it.status.try_set(Status::Reading);
                        let res = api::scan_receipt(st, full).await;
                        if gen.try_get_untracked() != Some(my_gen) {
                            break;
                        }
                        match res {
                            Ok(g) => {
                                let m_str = g.merchant.clone();
                                let mut used_mem = false;
                                if let Some(m) = &m_str {
                                    it.raw_payee.try_set(Some(m.clone()));
                                    // ผู้รับคนนี้เคยจดแล้ว → เติมชื่อ+หมวดที่ผู้ใช้ใช้จริง ("ป้าแดง") ไม่ใช่ชื่อเต็มบนสลิป
                                    if let Some(pick) = crate::smart::pick_payee(st, m, false, g.total) {
                                        it.merchant.try_set(pick.note);
                                        if category::find(Kind::Expense, &pick.category).is_some() {
                                            it.category.try_set(pick.category);
                                        }
                                        it.remembered.try_set(Some(m.clone()));
                                        used_mem = true;
                                    } else {
                                        it.merchant.try_set(m.clone());
                                    }
                                    let cleaned = plan::clean_person_name(m);
                                    if !cleaned.is_empty() {
                                        it.person.try_set(cleaned);
                                    }
                                }
                                if let Some(t) = g.total {
                                    it.amount.try_set(fmt_money_input(t));
                                }
                                if !used_mem {
                                    let guessed = st.txs.with_untracked(|txs| {
                                        piggy_core::guess::category_for_slip(
                                            m_str.as_deref(),
                                            g.memo.as_deref(),
                                            g.category.as_deref(),
                                            Kind::Expense,
                                            txs,
                                        )
                                    });
                                    it.category.try_set(guessed);
                                }
                                if let Some(d) = g.date {
                                    it.date.try_set(d.format("%Y-%m-%d").to_string());
                                }
                                it.slip_kind.try_set(g.slip_kind.clone());
                                it.memo.try_set(g.memo.clone());

                                let nick = st.profile.with_untracked(|p| p.as_ref().and_then(|p| p.nickname.clone()));
                                let is_self = plan::looks_like_self_transfer(
                                    m_str.as_deref(),
                                    g.memo.as_deref(),
                                    g.slip_kind.as_deref(),
                                    nick.as_deref(),
                                );
                                let parsed_date = g.date.unwrap_or_else(i18n::today);
                                let is_tx_dup = g.total.is_some_and(|amt| {
                                    st.txs.with_untracked(|txs| plan::find_receipt_duplicate(txs, amt, parsed_date, m_str.as_deref()).is_some())
                                });
                                let is_batch_dup = g.total.is_some_and(|amt| {
                                    let my_date = it.date.try_get_untracked();
                                    items
                                        .try_with_untracked(|all| {
                                            all.iter().any(|other| {
                                                other.key < it.key
                                                    && other.mode.try_get_untracked() == Some(SaveMode::Expense)
                                                    && other.include.try_get_untracked() == Some(true)
                                                    && other
                                                        .amount
                                                        .try_get_untracked()
                                                        .and_then(|s| parse_money(&s))
                                                        .is_some_and(|oa| (oa - amt).abs() < 0.5)
                                                    && my_date.is_some()
                                                    && other.date.try_get_untracked() == my_date
                                            })
                                        })
                                        .unwrap_or(false)
                                });

                                if is_self {
                                    it.mode.try_set(SaveMode::Skip);
                                    it.include.try_set(false);
                                } else if is_tx_dup || is_batch_dup {
                                    it.include.try_set(false);
                                } else {
                                    it.include.try_set(g.total.is_some());
                                }
                                it.status.try_set(if g.total.is_some() { Status::Done } else { Status::Failed });
                            }
                            Err(e) => {
                                it.status.try_set(Status::Failed);
                                st.notify(e);
                            }
                        }
                        pending.try_update(|n| *n = n.saturating_sub(1));
                    }
                });
            }
        });
    };

    let clear = move || {
        gen.try_update(|g| *g = g.wrapping_add(1));
        pending.try_set(0);
        items.try_set(Vec::new());
    };

    let save_all = move |_| {
        let l = st.lang.get_untracked();
        let mut txs: Vec<(u32, Option<String>, NewTx)> = Vec::new();
        let mut loans: Vec<(u32, NewLoan)> = Vec::new();
        for it in items.get_untracked() {
            let mode = it.mode.get_untracked();
            if !it.include.get_untracked() || mode == SaveMode::Skip {
                continue;
            }
            let Some(a) = parse_money(&it.amount.get_untracked()).filter(|a| *a > 0.0) else { continue };
            let date = NaiveDate::parse_from_str(&it.date.get_untracked(), "%Y-%m-%d").unwrap_or_else(|_| i18n::today());
            let note: String = it.merchant.get_untracked().trim().chars().take(80).collect();
            match mode {
                SaveMode::Expense => {
                    txs.push((it.key, it.raw_payee.get_untracked(), NewTx {
                        kind: Kind::Expense,
                        amount: a,
                        category: it.category.get_untracked(),
                        note: Some(note).filter(|n| !n.is_empty()),
                        date,
                    }));
                }
                SaveMode::Lend => {
                    let mut who = it.person.get_untracked().trim().chars().take(40).collect::<String>();
                    if who.is_empty() {
                        who = plan::clean_person_name(&note);
                    }
                    if who.is_empty() {
                        st.notify(tr(l, "กรุณาใส่ชื่อเพื่อนในรายการให้ยืม", "Enter friend's name for loan items"));
                        return;
                    }
                    loans.push((it.key, NewLoan {
                        direction: LoanDir::Lend,
                        person: who,
                        amount: a,
                        date,
                        due_date: None,
                        note: Some(note).filter(|n| !n.is_empty()),
                    }));
                }
                SaveMode::Skip => {}
            }
        }
        if txs.is_empty() && loans.is_empty() {
            st.notify(tr(l, "ยังไม่มีใบไหนที่มียอดเงิน", "No receipts with an amount yet"));
            return;
        }
        let was_over = super::snapshot(st).over_today();
        // ใบที่เข้ารอบบันทึกจริง (ถูกเลือก + มียอด) — ใบไหน save ไม่สำเร็จจะถูกคงไว้ให้กดบันทึกซ้ำ ไม่ลบทิ้ง
        let saveable: std::collections::HashSet<u32> =
            txs.iter().map(|(k, _, _)| *k).chain(loans.iter().map(|(k, _)| *k)).collect();
        saving.set(true);
        spawn_local(async move {
            let mut done: std::collections::HashSet<u32> = std::collections::HashSet::new();
            let mut ok_tx = 0usize;
            for (key, raw_payee, tx) in txs {
                // จดแบบเดียวกับหน้า Add — ออฟไลน์เข้าคิวในเครื่อง เน็ตกลับมาค่อยส่ง ไม่ทำให้ข้อมูลที่สแกนมาหาย
                match api::add_tx_with_payee(st, &tx, raw_payee).await {
                    Ok((saved, _)) => {
                        st.txs.update(|v| {
                            v.insert(0, saved);
                            v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                        });
                        done.insert(key);
                        ok_tx += 1;
                    }
                    Err(e) => st.notify(e),
                }
            }
            let mut ok_loan = 0usize;
            for (key, loan) in loans {
                match api::add_loan(st, &loan).await {
                    Ok(saved) => {
                        st.loans.update(|v| v.insert(0, saved));
                        done.insert(key);
                        ok_loan += 1;
                    }
                    Err(e) => st.notify(e),
                }
            }
            st.persist_cache();
            api::sync_payees(st).await;
            saving.try_set(false);
            let leftover = saveable.len() - done.len();
            if leftover == 0 {
                clear(); // ล้างรูปย่อทั้งหมดทิ้ง
                st.tab.set(Tab::Home);
            } else {
                // คงใบที่ยังไม่ได้เก็บไว้บนหน้าสแกน (เช่น ให้ยืมตอนออฟไลน์) — แก้/กดบันทึกซ้ำได้
                items.try_update(|v| v.retain(|it| !done.contains(&it.key)));
            }
            let snap = super::snapshot(st);
            if snap.over_today() && !was_over {
                st.modal.set(Some(Modal::Overspend(snap.advice)));
            } else {
                let lang = st.lang.get_untracked();
                let msg = if leftover > 0 {
                    match lang {
                        Lang::Th => format!("บันทึกแล้ว {} รายการ · เหลือ {} ใบที่ยังไม่ได้เก็บ กดบันทึกซ้ำได้", ok_tx + ok_loan, leftover),
                        Lang::En => format!("Saved {} · {} receipts kept — press save again", ok_tx + ok_loan, leftover),
                    }
                } else {
                    match (lang, ok_tx, ok_loan) {
                        (Lang::Th, t, 0) => format!("จดรายจ่ายจากสลิป {t} รายการ · ลบรูปทิ้งแล้ว"),
                        (Lang::Th, 0, ln) => format!("จดให้เพื่อนยืม {ln} รายการ · ลบรูปทิ้งแล้ว"),
                        (Lang::Th, t, ln) => format!("จดรายจ่าย {t} + ให้ยืม {ln} รายการ · ลบรูปทิ้งแล้ว"),
                        (Lang::En, t, 0) => format!("Saved {t} receipts · photos discarded"),
                        (Lang::En, 0, ln) => format!("Saved {ln} loans · photos discarded"),
                        (Lang::En, t, ln) => format!("Saved {t} expenses + {ln} loans · photos discarded"),
                    }
                };
                st.notify(msg);
            }
        });
    };

    let totals = move || {
        items.with(|v| {
            let mut exp_sum = 0.0;
            let mut lend_sum = 0.0;
            let mut lend_cnt = 0usize;
            let mut any_saved = false;
            for i in v {
                let mode = i.mode.get();
                if !i.include.get() || mode == SaveMode::Skip {
                    continue;
                }
                if let Some(a) = parse_money(&i.amount.get()).filter(|a| *a > 0.0) {
                    any_saved = true;
                    match mode {
                        SaveMode::Expense => exp_sum += a,
                        SaveMode::Lend => {
                            lend_sum += a;
                            lend_cnt += 1;
                        }
                        SaveMode::Skip => {}
                    }
                }
            }
            (exp_sum, lend_sum, lend_cnt, any_saved)
        })
    };

    view! {
        <SubHeader th="สแกนใบเสร็จ" en="Scan receipts" icon="camera" color=BLUE buddy=crate::cast::Who::Raccoon/>
        <label class="card drop pop" style="--i:0">
            <input type="file" accept="image/*" multiple class="hidden-input" on:change=on_files/>
            <span class="bob" inner_html=move || icons::for_pack(st.pack.get(), "camera", 64, BLUE)></span>
            <b class="hand">{move || tr(st.lang.get(), "แตะเพื่อถ่ายรูปหรือเลือกใบเสร็จ", "Tap to snap or pick receipts")}</b>
            <small class="muted">{move || tr(st.lang.get(),
                "เลือกได้ทีละหลายใบ (สูงสุด 20) · AI อ่านยอด เช็กซ้ำ และจำชื่อที่คุณตั้งให้ผู้รับซ้ำได้ · รูปไม่ถูกเก็บไว้",
                "Up to 20 at once · AI reads totals, guards duplicates and remembers names you set for repeat payees · photos are never stored")}</small>
        </label>

        <Show when=move || items.with(|v| !v.is_empty())>
            <div class="row between section-head">
                <h3 class="hand">{move || tr(st.lang.get(), "ตรวจก่อนบันทึก", "Check before saving")}</h3>
                <Show when=busy>
                    <span class="chip">{move || tr(st.lang.get(), "กำลังอ่าน...", "Reading...")}</span>
                </Show>
            </div>
            <For each=move || items.get() key=|it| it.key let:it>
                <ReceiptCard it=it all_items=items/>
            </For>
            <div class="card scan-total">
                <div>
                    <span class="label">{move || tr(st.lang.get(), "รวมรายจ่ายที่จะบันทึก", "Expense total to save")}</span>
                    {move || {
                        let (_, ls, lc, _) = totals();
                        (lc > 0).then(|| view! {
                            <div class="scan-total-sub">
                                {move || match st.lang.get() {
                                    Lang::Th => format!("🦊 ให้เพื่อนยืม {} ({lc} รายการ)", money(ls)),
                                    Lang::En => format!("🦊 Lend to friends {} ({lc})", money(ls)),
                                }}
                            </div>
                        })
                    }}
                </div>
                <b class="mid">{move || money(totals().0)}</b>
            </div>
            <div class="row">
                <button class="btn" on:click=move |_| clear()>{move || tr(st.lang.get(), "ยกเลิกทั้งหมด", "Discard all")}</button>
                <button class="btn primary" disabled=move || busy() || saving.get() || !totals().3 on:click=save_all>
                    {move || tr(st.lang.get(), "บันทึกทั้งหมด", "Save all")}
                </button>
            </div>
        </Show>
    }
}

#[component]
fn ReceiptCard(it: Item, all_items: RwSignal<Vec<Item>>) -> impl IntoView {
    let st = use_app();
    let Item {
        key,
        thumb,
        status,
        mode,
        merchant,
        raw_payee,
        remembered,
        person,
        amount,
        category: cat,
        user_picked_cat,
        date,
        slip_kind,
        memo,
        include,
    } = it;

    let set_mode = move |next: SaveMode| {
        mode.set(next);
        match next {
            SaveMode::Skip => include.set(false),
            SaveMode::Expense | SaveMode::Lend => {
                if next == SaveMode::Lend && person.get_untracked().trim().is_empty() {
                    let cleaned = plan::clean_person_name(&merchant.get_untracked());
                    if !cleaned.is_empty() {
                        person.set(cleaned);
                    }
                }
                include.set(true);
            }
        }
    };

    view! {
        <div class="card receipt pop" class:off=move || !include.get() || mode.get() == SaveMode::Skip>
            <div class="receipt-top">
                <img class="thumb" src=thumb alt=""/>
                <div class="receipt-main">
                    <div class="row between">
                        {move || match status.get() {
                            Status::Waiting => view! { <span class="chip">{tr(st.lang.get(), "รอคิว", "Queued")}</span> }.into_any(),
                            Status::Reading => view! { <span class="chip reading">{tr(st.lang.get(), "AI กำลังอ่าน...", "AI reading...")}</span> }.into_any(),
                            Status::Done => match remembered.get() {
                                Some(raw) => view! {
                                    <span class="chip ok" title=raw>
                                        {tr(st.lang.get(), "✨ จำชื่อจากสลิปเดิม ✓", "✨ Remembered payee ✓")}
                                    </span>
                                }.into_any(),
                                None => view! { <span class="chip ok">{tr(st.lang.get(), "อ่านแล้ว ✓", "Read ✓")}</span> }.into_any(),
                            },
                            Status::Failed => view! { <span class="chip warn">{tr(st.lang.get(), "อ่านยอดไม่ได้ ใส่เองได้", "Couldn't read — type it")}</span> }.into_any(),
                        }}
                    </div>
                    <input type="text" maxlength="60"
                        placeholder=move || if mode.get() == SaveMode::Lend {
                            tr(st.lang.get(), "โน้ต (เช่น หารค่าข้าว)", "Note (e.g. split lunch)")
                        } else {
                            tr(st.lang.get(), "ร้าน / โน้ต", "Shop / note")
                        }
                        prop:value=move || merchant.get() on:input=move |e| {
                            let val = event_target_value(&e);
                            merchant.set(val.clone());
                            remembered.set(None);
                            if !user_picked_cat.get_untracked() && mode.get_untracked() == SaveMode::Expense {
                                if let Some(g) = st.txs.with_untracked(|txs| piggy_core::guess::category_for(&val, Kind::Expense, txs)) {
                                    cat.set(g);
                                }
                            }
                        }/>
                    // ปุ่มเลือกเร็วจากประวัติผู้รับคนนี้ (เช่น เคยโอนให้ทั้งค่าข้าวและค่าหอ หรือ 7-Eleven ซื้อหลายอย่าง)
                    {move || {
                        if mode.get() != SaveMode::Expense {
                            return None;
                        }
                        let raw = raw_payee.get()?;
                        let amt = parse_money(&amount.get());
                        let picks = crate::smart::suggest_payees(st, &raw, false, amt, 3);
                        let cur_note = merchant.get();
                        let cur_cat = cat.get();
                        let useful = picks.len() > 1 || picks.iter().any(|p| p.note != cur_note || p.category != cur_cat);
                        if picks.is_empty() || !useful {
                            return None;
                        }
                        let l = st.lang.get();
                        Some(view! {
                            <div class="payee-chips" role="group" aria-label=tr(l, "เคยจดผู้รับนี้ว่า", "Past labels for this payee")>
                                {picks.into_iter().map(|p| {
                                    let c = category::find_or_other(Kind::Expense, &p.category);
                                    let note_txt = p.note.clone();
                                    let note_click = p.note.clone();
                                    let cat_click = c.id.to_string();
                                    let raw_click = raw.clone();
                                    let active = cur_note == p.note && cur_cat == c.id;
                                    view! {
                                        <button type="button" class="payee-chip" class:on=active on:click=move |_| {
                                            merchant.set(note_click.clone());
                                            cat.set(cat_click.clone());
                                            user_picked_cat.set(true);
                                            remembered.set(Some(raw_click.clone()));
                                        }>
                                            <span class="pc-ico" inner_html=icons::svg(c.icon, 16, c.color)></span>
                                            <span>{note_txt}</span>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        })
                    }}
                    <div class="money-input"><span>"฿"</span>
                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="0"
                            prop:value=move || amount.get() on:input=move |e| {
                                amount.set(event_target_value(&e));
                                if mode.get_untracked() != SaveMode::Skip {
                                    include.set(true);
                                }
                            }/>
                    </div>
                </div>
                <label class="check include">
                    <input type="checkbox" prop:checked=move || include.get() && mode.get() != SaveMode::Skip
                        on:change=move |e| {
                            let checked = event_target_checked(&e);
                            if checked && mode.get_untracked() == SaveMode::Skip {
                                mode.set(SaveMode::Expense);
                            }
                            include.set(checked);
                        }/>
                </label>
            </div>

            // โหมดบันทึก: รายจ่าย / ให้เพื่อนยืม / โอนย้ายบัญชีตัวเอง
            <div class="scan-modes" role="group" aria-label=move || tr(st.lang.get(), "ประเภทสลิป", "Slip mode")>
                <button type="button" class="scan-mode" class:on=move || mode.get() == SaveMode::Expense on:click=move |_| set_mode(SaveMode::Expense)>
                    {move || tr(st.lang.get(), "💸 รายจ่าย", "💸 Expense")}
                </button>
                <button type="button" class="scan-mode" class:on=move || mode.get() == SaveMode::Lend on:click=move |_| set_mode(SaveMode::Lend)>
                    {move || tr(st.lang.get(), "🦊 ให้เพื่อนยืม", "🦊 Lend")}
                </button>
                <button type="button" class="scan-mode" class:on=move || mode.get() == SaveMode::Skip on:click=move |_| set_mode(SaveMode::Skip)>
                    {move || tr(st.lang.get(), "🔄 โอนย้าย/ข้าม", "🔄 Skip")}
                </button>
            </div>

            // เตือนกันจดซ้ำ (เช็กทั้งประวัติจริงและใบก่อนหน้าในชุดเดียวกัน)
            {move || {
                if mode.get() != SaveMode::Expense {
                    return None;
                }
                let l = st.lang.get();
                let amt = parse_money(&amount.get()).filter(|a| *a > 0.0)?;
                let d = NaiveDate::parse_from_str(&date.get(), "%Y-%m-%d").unwrap_or_else(|_| i18n::today());
                let m = merchant.get();
                let tx_dup = st.txs.with(|txs| plan::find_receipt_duplicate(txs, amt, d, Some(&m)).cloned());
                if let Some(dup) = tx_dup {
                    let what = dup.note.filter(|n| !n.is_empty()).unwrap_or_else(|| tr(l, "รายการเดิม", "existing entry").into());
                    let msg = match l {
                        Lang::Th => format!("น่าจะซ้ำกับ \"{what}\" {} ({}) · คุณฮูกเลยเอาติ๊กออกให้ก่อน", money(dup.amount), i18n::date_short(l, dup.date)),
                        Lang::En => format!("Looks like duplicate of \"{what}\" {} ({}) · unchecked", money(dup.amount), i18n::date_short(l, dup.date)),
                    };
                    return Some(view! {
                        <div class="scan-banner dup">
                            {sticker(Who::Owl, l, 26)}
                            <span>{msg}</span>
                        </div>
                    }.into_any());
                }
                let d_str = date.get();
                let batch_dup = all_items.with(|all| {
                    all.iter().any(|o| {
                        o.key < key
                            && o.mode.get() == SaveMode::Expense
                            && o.include.get()
                            && parse_money(&o.amount.get()).is_some_and(|oa| (oa - amt).abs() < 0.5)
                            && o.date.get() == d_str
                    })
                });
                batch_dup.then(|| view! {
                    <div class="scan-banner dup">
                        {sticker(Who::Owl, l, 26)}
                        <span>{tr(l, "ยอดและวันซ้ำกับใบก่อนหน้าในชุดนี้ · เช็กก่อนบันทึกนะ", "Same amount & date as an earlier slip in this batch")}</span>
                    </div>
                }.into_any())
            }}

            // เทียบยอดกับเดือนที่แล้วถ้าเป็นบิลค่าน้ำ-ค่าไฟ
            {move || {
                if mode.get() != SaveMode::Expense {
                    return None;
                }
                let l = st.lang.get();
                let m = merchant.get();
                let c = cat.get();
                let kind = piggy_core::utilities::classify_text(Some(&m), &c)?;
                let today = st.today.get();
                let recs = st.recurring.get();
                let disc = st.profile.with(|p| p.as_ref().map(|p| p.discipline.clone()).unwrap_or_default());
                let ov = st.txs.with(|t| piggy_core::utilities::overview(t, &recs, &disc, today));
                let prev = ov.by_kind(kind).last_month.as_ref()?;
                let cur_amt = parse_money(&amount.get()).filter(|a| *a > 0.0);
                let name = if kind == piggy_core::utilities::UtilityKind::Electricity {
                    tr(l, "ค่าไฟ", "Electricity")
                } else {
                    tr(l, "ค่าน้ำ", "Water")
                };
                let msg = match (l, cur_amt) {
                    (Lang::Th, Some(a)) => {
                        let diff = a - prev.total;
                        let sign = if diff > 0.005 { "+" } else if diff < -0.005 { "−" } else { "" };
                        let diff_txt = if diff.abs() <= 0.005 {
                            "เท่าเดือนก่อน".to_string()
                        } else {
                            format!("ต่าง {sign}{}", money(diff.abs()))
                        };
                        format!("{name}เดือนที่แล้ว {} · {diff_txt}", money(prev.total))
                    }
                    (Lang::En, Some(a)) => {
                        let diff = a - prev.total;
                        let sign = if diff > 0.005 { "+" } else if diff < -0.005 { "−" } else { "" };
                        let diff_txt = if diff.abs() <= 0.005 {
                            "same as last month".to_string()
                        } else {
                            format!("diff {sign}{}", money(diff.abs()))
                        };
                        format!("{name} last month {} · {diff_txt}", money(prev.total))
                    }
                    (Lang::Th, None) => format!("{name}เดือนที่แล้ว {}", money(prev.total)),
                    (Lang::En, None) => format!("{name} last month {}", money(prev.total)),
                };
                Some(view! { <p class="small muted">{msg}</p> })
            }}

            // คุณจิ้งจอกทักเมื่อสลิปดูเหมือนโอนให้บุคคล/หารค่าข้าว
            {move || {
                if mode.get() != SaveMode::Expense {
                    return None;
                }
                let l = st.lang.get();
                let m = merchant.get();
                let memo_v = memo.get();
                let sk = slip_kind.get();
                let nick = st.profile.with(|p| p.as_ref().and_then(|p| p.nickname.clone()));
                let is_self = plan::looks_like_self_transfer(Some(&m), memo_v.as_deref(), sk.as_deref(), nick.as_deref());
                let is_person = !is_self && plan::looks_like_person_transfer(Some(&m), memo_v.as_deref(), sk.as_deref());
                is_person.then(|| view! {
                    <div class="scan-banner fox">
                        {sticker(Who::Fox, l, 26)}
                        <span>{tr(l, "สลิปโอนให้คนอื่น — ออกให้เพื่อนก่อนหรือเปล่า?", "Transfer to a person — lending to a friend?")}</span>
                        <button type="button" class="chip ok" on:click=move |_| set_mode(SaveMode::Lend)>
                            {tr(l, "สลับเป็นให้ยืม", "Switch to Lend")}
                        </button>
                    </div>
                })
            }}

            // ป้ายเมื่อเลือกโอนย้ายบัญชีตัวเอง/ข้าม
            <Show when=move || mode.get() == SaveMode::Skip>
                <div class="scan-banner skip">
                    <span>{move || tr(st.lang.get(), "โอนย้ายบัญชีตัวเอง / ข้าม · จะไม่ถูกบันทึกเป็นรายจ่าย", "Own-account transfer / skipped · won't be logged")}</span>
                </div>
            </Show>

            // ช่องใส่ชื่อเพื่อนเมื่อโหมดให้ยืม หรือหมวดเมื่อโหมดรายจ่าย
            <Show when=move || mode.get() == SaveMode::Lend>
                <div class="scan-lend-row">
                    {move || sticker(Who::Fox, st.lang.get(), 28)}
                    <input type="text" maxlength="40"
                        placeholder=move || tr(st.lang.get(), "ชื่อเพื่อน (เช่น นิว)", "Friend's name")
                        prop:value=move || person.get() on:input=move |e| person.set(event_target_value(&e))/>
                </div>
            </Show>

            <Show when=move || mode.get() == SaveMode::Expense>
                <div class="mini-cats">
                    {move || {
                        let l = st.lang.get();
                        category::list(Kind::Expense).iter().map(|c| {
                            let id = c.id;
                            view! {
                                <button class="mini-cat" class:on=move || cat.get() == id on:click=move |_| {
                                    cat.set(id.to_string());
                                    user_picked_cat.set(true);
                                } title=cat_name(l, c)>
                                    <span inner_html=icons::svg(c.icon, 26, c.color)></span>
                                </button>
                            }
                        }).collect_view()
                    }}
                </div>
            </Show>
            <input type="date" prop:value=move || date.get() on:input=move |e| date.set(event_target_value(&e))/>
        </div>
    }
}
