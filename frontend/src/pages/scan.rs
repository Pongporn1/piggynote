//! สแกนใบเสร็จทีละหลายใบ
//!
//! ขั้นตอน: เลือก/ถ่ายรูป → ถอด MiniQR + ย่อรูปคมชัดในเครื่อง → ส่งให้ AI อ่านพร้อมรายชื่อผู้รับที่เคยจำ → ผู้ใช้ตรวจ/แก้ → บันทึก
//! รูปไม่ถูกเก็บที่ไหนเลย: ส่งไปอ่านแล้วทิ้ง ส่วนรูปย่อที่โชว์ในหน้าจอจะถูกล้างทันทีหลังบันทึกหรือยกเลิก
//! ชื่อผู้รับเงิน + ลายนิ้วมือเลขบัญชีที่ผู้ใช้ตั้งไว้ ("ร้านน้ำหอ6ชาย มช.") ถูกจำไว้เติมให้อัตโนมัติเมื่อสแกนสลิปเดิมครั้งต่อไป
//! (ดู piggy_core::payee / smart.rs — เก็บในโปรไฟล์ของบัญชี ข้ามเครื่องได้)

use super::{cat_name, fmt_money_input, parse_money, SubHeader};
use crate::api;
use crate::cast::{sticker, Who};
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::state::{use_app, Modal, Tab};
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, BLUE};
use piggy_core::{plan, Kind, LoanDir, NewLoan, NewTx};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use wasm_bindgen::JsCast;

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
    /// รูปเต็มที่ย่อแล้ว — เก็บไว้ชั่วคราวเฉพาะตอนกำลังอ่านหรืออ่านพลาด (ให้กดลองใหม่ได้) แล้วลบทิ้งทันทีที่อ่านสำเร็จหรือยกเลิก
    full_img: RwSignal<Option<String>>,
    status: RwSignal<Status>,
    /// ข้อความสั้นบอกสาเหตุเมื่ออ่านไม่สำเร็จ (เช่น เน็ตช้า / ระบบ AI ยุ่ง)
    error_msg: RwSignal<Option<String>>,
    mode: RwSignal<SaveMode>,
    merchant: RwSignal<String>,
    /// ชื่อผู้รับ/ร้านต้นฉบับที่อ่านได้จากสลิป (ไว้ผูกความจำ แม้ผู้ใช้จะแก้ชื่อในช่องด้านบน)
    raw_payee: RwSignal<Option<String>>,
    /// ลายนิ้วมือเลขบัญชี/พร้อมเพย์ผู้รับ เช่น "kbank:1234" (ไว้จำร้านเดิมแม้ OCR ชื่อไทยเพี้ยน)
    raw_account: RwSignal<Option<String>>,
    /// เลขที่รายการสลิป (MiniQR transRef หรือ OCR ref) ไว้กันจดซ้ำแม่นยำ 100%
    slip_ref: RwSignal<Option<String>>,
    /// ถอดรหัส MiniQR ในเครื่องสำเร็จ (ยืนยันเลขที่รายการระดับบิต)
    qr_verified: RwSignal<bool>,
    /// เติมชื่ออัตโนมัติจากสลิปเดิม (เก็บชื่อเดิมบนสลิปไว้แสดงเป็นป้ายบอก)
    remembered: RwSignal<Option<String>>,
    person: RwSignal<String>,
    amount: RwSignal<String>,
    category: RwSignal<String>,
    /// ผู้ใช้แตะเลือกหมวด/ไอคอนเองแล้ว (ไม่ให้ระบบเดาทับเมื่อพิมพ์แก้ชื่อต่อ)
    user_picked_cat: RwSignal<bool>,
    date: RwSignal<String>,
    /// อ่านวันที่ได้จริงจากสลิปหรือผู้ใช้แก้เอง (false = อ่านวันที่ไม่ได้ ใช้ fallback วันนี้)
    explicit_date: RwSignal<bool>,
    slip_kind: RwSignal<Option<String>>,
    memo: RwSignal<Option<String>>,
    include: RwSignal<bool>,
}

fn friendly_scan_error(e: &str, l: Lang) -> String {
    let lower = e.to_lowercase();
    if lower.contains("offline") || lower.contains("timeout") {
        tr(l, "เน็ตช้าหรือหมดเวลา", "Slow network / timed out").to_string()
    } else if lower.contains("429") || lower.contains("too many") {
        tr(l, "ส่งถี่เกินไป รอสักครู่แล้วกดลองใหม่", "Too many requests — tap Retry in a moment").to_string()
    } else if lower.contains("502") || lower.contains("could not read") {
        tr(l, "AI ยุ่งชั่วคราว กดลองใหม่ได้", "AI busy — tap Retry").to_string()
    } else if lower.contains("413") || lower.contains("2mb") {
        tr(l, "ไฟล์รูปใหญ่เกินไป", "Image too large").to_string()
    } else if lower.contains("401") || lower.contains("session") {
        tr(l, "กรุณาเข้าสู่ระบบใหม่", "Please sign in again").to_string()
    } else {
        e.chars().take(60).collect()
    }
}

fn apply_scan_result(
    st: crate::state::AppState,
    items: RwSignal<Vec<Item>>,
    it: &Item,
    today_date: NaiveDate,
    qr_ref: Option<String>,
    res: Result<piggy_core::model::ReceiptGuess, String>,
) {
    match res {
        Ok(g) => {
            it.error_msg.try_set(None);
            let m_str = g.merchant.clone();
            let acct = g.account.clone();
            let sref = qr_ref.or(g.reference.clone());
            it.raw_account.try_set(acct.clone());
            it.slip_ref.try_set(sref.clone());
            let mut used_mem = false;
            if let Some(m) = &m_str {
                it.raw_payee.try_set(Some(m.clone()));
                let cleaned = plan::clean_person_name(m);
                if !cleaned.is_empty() {
                    it.person.try_set(cleaned);
                }
            }
            let raw_lookup = m_str.as_deref().unwrap_or("");
            if !raw_lookup.is_empty() || acct.is_some() {
                // ผู้รับคนนี้เคยจดแล้ว (เทียบทั้งชื่อ + ลายนิ้วมือเลขบัญชี) → เติมชื่อ+หมวดที่ผู้ใช้ใช้จริง
                if let Some(pick) = crate::smart::pick_payee(st, raw_lookup, acct.as_deref(), false, g.total) {
                    it.merchant.try_set(pick.note);
                    if category::find(Kind::Expense, &pick.category).is_some() {
                        it.category.try_set(pick.category);
                    }
                    let badge = m_str
                        .clone()
                        .or_else(|| acct.as_deref().map(acct_badge))
                        .unwrap_or_default();
                    it.remembered.try_set(Some(badge));
                    used_mem = true;
                } else if let Some(m) = &m_str {
                    it.merchant.try_set(m.clone());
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
                it.explicit_date.try_set(true);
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
            let is_tx_dup = g.total.is_some_and(|amt| {
                let m_cur = it.merchant.try_get_untracked();
                let check_name = m_cur.as_deref().filter(|s| !s.is_empty()).or(m_str.as_deref());
                st.txs.with_untracked(|txs| {
                    plan::find_receipt_duplicate_smart(txs, amt, g.date, today_date, check_name, sref.as_deref()).is_some()
                })
            });
            let is_batch_dup = g.total.is_some_and(|amt| {
                let my_date = it.date.try_get_untracked();
                items
                    .try_with_untracked(|all| {
                        all.iter().any(|other| {
                            if other.key >= it.key
                                || other.mode.try_get_untracked() != Some(SaveMode::Expense)
                                || other.include.try_get_untracked() != Some(true)
                            {
                                return false;
                            }
                            let oref = other.slip_ref.try_get_untracked().flatten();
                            if same_slip_refs(sref.as_deref(), oref.as_deref()) {
                                return true;
                            }
                            if distinct_slip_refs(sref.as_deref(), oref.as_deref()) {
                                return false;
                            }
                            other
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
            if g.total.is_some() {
                it.full_img.try_set(None); // อ่านได้แล้ว ลบรูปเต็มออกจาก RAM ทันที
                it.status.try_set(Status::Done);
            } else {
                it.status.try_set(Status::Failed);
            }
        }
        Err(e) => {
            let reason = friendly_scan_error(&e, st.lang.get_untracked());
            it.include.try_set(false);
            it.error_msg.try_set(Some(reason.clone()));
            it.status.try_set(Status::Failed);
            st.notify(reason);
        }
    }
}

fn acct_badge(acct: &str) -> String {
    let digits = acct.rsplit(':').next().unwrap_or(acct);
    if digits.len() >= 4 {
        format!("••{}", &digits[digits.len() - 4..])
    } else {
        digits.to_string()
    }
}

fn distinct_slip_refs(a: Option<&str>, b: Option<&str>) -> bool {
    match (a.and_then(plan::slip_source_key), b.and_then(plan::slip_source_key)) {
        (Some(ka), Some(kb)) => ka != kb,
        _ => false,
    }
}

fn same_slip_refs(a: Option<&str>, b: Option<&str>) -> bool {
    match (a.and_then(plan::slip_source_key), b.and_then(plan::slip_source_key)) {
        (Some(ka), Some(kb)) => ka == kb,
        _ => false,
    }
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

    // เลือกไฟล์แล้ว: ถอด MiniQR จากภาพเต็ม + ย่อ JPEG 1080px คมชัด แล้วให้ worker สูงสุด 2 ตัวสแกนพร้อมกัน (ลดชน 429)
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
            let today_date = i18n::today();
            let today = today_date.format("%Y-%m-%d").to_string();
            let hints = crate::smart::payee_hints(st, 15);
            let mut queue = VecDeque::new();
            for f in files {
                if gen.try_get_untracked() != Some(my_gen) {
                    return;
                }
                let Ok(prep) = crate::img::prepare_scan(&f, 1080.0, 0.80, 160.0, 0.6).await else {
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
                let qr_ref = prep.qr.as_ref().map(|q| q.trans_ref.clone());
                let full_for_retry = prep.full.clone();
                let it = Item {
                    key,
                    thumb: prep.thumb,
                    full_img: RwSignal::new(Some(full_for_retry)),
                    status: RwSignal::new(Status::Waiting),
                    error_msg: RwSignal::new(None),
                    mode: RwSignal::new(SaveMode::Expense),
                    merchant: RwSignal::new(String::new()),
                    raw_payee: RwSignal::new(None),
                    raw_account: RwSignal::new(None),
                    slip_ref: RwSignal::new(qr_ref.clone()),
                    qr_verified: RwSignal::new(qr_ref.is_some()),
                    remembered: RwSignal::new(None),
                    person: RwSignal::new(String::new()),
                    amount: RwSignal::new(String::new()),
                    category: RwSignal::new("other".into()),
                    user_picked_cat: RwSignal::new(false),
                    date: RwSignal::new(today.clone()),
                    explicit_date: RwSignal::new(false),
                    slip_kind: RwSignal::new(None),
                    memo: RwSignal::new(None),
                    include: RwSignal::new(true),
                };
                items.try_update(|v| v.push(it.clone()));
                queue.push_back((it, prep.full, qr_ref));
            }
            let workers = queue.len().min(2);
            let queue = Rc::new(RefCell::new(queue));
            let hints = Rc::new(hints);
            for _ in 0..workers {
                let queue = queue.clone();
                let hints = hints.clone();
                spawn_local(async move {
                    loop {
                        if gen.try_get_untracked() != Some(my_gen) {
                            break;
                        }
                        let next = queue.borrow_mut().pop_front();
                        let Some((it, full, qr_ref)) = next else { break };
                        it.status.try_set(Status::Reading);
                        let res = api::scan_receipt(st, full, (*hints).clone(), qr_ref.clone()).await;
                        if gen.try_get_untracked() != Some(my_gen) {
                            break;
                        }
                        apply_scan_result(st, items, &it, today_date, qr_ref, res);
                        pending.try_update(|n| *n = n.saturating_sub(1));
                    }
                });
            }
        });
    };

    let clear = move || {
        gen.try_update(|g| *g = g.wrapping_add(1));
        pending.try_set(0);
        for it in items.get_untracked() {
            it.full_img.try_set(None);
        }
        items.try_set(Vec::new());
    };

    let save_all = move |_| {
        let l = st.lang.get_untracked();
        let mut txs: Vec<(u32, Option<api::SlipMeta>, NewTx)> = Vec::new();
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
                    let meta = api::SlipMeta {
                        payee: it.raw_payee.get_untracked(),
                        account: it.raw_account.get_untracked(),
                        reference: it.slip_ref.get_untracked(),
                    };
                    let has_meta = meta.has_payee_info() || meta.reference.is_some();
                    txs.push((it.key, has_meta.then_some(meta), NewTx {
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
            for (key, slip_meta, tx) in txs {
                // จดแบบเดียวกับหน้า Add พร้อมผูกชื่อผู้รับ + ลายนิ้วมือบัญชี + เลขที่สลิปกันเบิ้ล
                match api::add_tx_with_slip(st, &tx, slip_meta).await {
                    Ok((saved, _)) => {
                        st.txs.update(|v| {
                            if !v.iter().any(|x| x.id == saved.id) {
                                v.insert(0, saved);
                                v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                            }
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
                "เลือกได้ทีละหลายใบ (สูงสุด 20) · อ่าน MiniQR + ลายนิ้วมือบัญชี จำร้านเดิมแม่นขึ้น · รูปไม่ถูกเก็บไว้",
                "Up to 20 at once · MiniQR + account fingerprint for repeat shops · photos are never stored")}</small>
        </label>

        <Show when=move || items.with(|v| !v.is_empty())>
            <div class="row between section-head">
                <h3 class="hand">{move || tr(st.lang.get(), "ตรวจก่อนบันทึก", "Check before saving")}</h3>
                <Show when=busy>
                    <span class="chip">{move || tr(st.lang.get(), "กำลังอ่าน...", "Reading...")}</span>
                </Show>
            </div>
            <For each=move || items.get() key=|it| it.key let:it>
                <ReceiptCard it=it all_items=items pending=pending gen=gen/>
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
fn ReceiptCard(
    it: Item,
    all_items: RwSignal<Vec<Item>>,
    pending: RwSignal<usize>,
    gen: RwSignal<u32>,
) -> impl IntoView {
    let st = use_app();
    let item_for_retry = it.clone();
    let Item {
        key,
        thumb,
        full_img,
        status,
        error_msg,
        mode,
        merchant,
        raw_payee,
        raw_account,
        slip_ref,
        qr_verified,
        remembered,
        person,
        amount,
        category: cat,
        user_picked_cat,
        date,
        explicit_date,
        slip_kind,
        memo,
        include,
    } = it;

    let retry = move |_| {
        if status.get_untracked() == Status::Reading {
            return;
        }
        let Some(full) = full_img.get_untracked() else { return };
        let my_gen = gen.get_untracked();
        let today_date = i18n::today();
        let hints = crate::smart::payee_hints(st, 15);
        let qr_ref = if qr_verified.get_untracked() { slip_ref.get_untracked() } else { None };
        let it_retry = item_for_retry.clone();
        error_msg.try_set(None);
        status.try_set(Status::Reading);
        pending.try_update(|n| *n += 1);
        spawn_local(async move {
            let res = api::scan_receipt(st, full, hints, qr_ref.clone()).await;
            if gen.try_get_untracked() != Some(my_gen) {
                return;
            }
            apply_scan_result(st, all_items, &it_retry, today_date, qr_ref, res);
            pending.try_update(|n| *n = n.saturating_sub(1));
        });
    };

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
                        <div class="scan-chips-row">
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
                            {move || qr_verified.get().then(|| view! {
                                <span class="chip mini-tag" title=move || slip_ref.get().unwrap_or_default()>"QR ✓"</span>
                            })}
                            {move || raw_account.get().map(|a| {
                                let label = acct_badge(&a);
                                view! { <span class="chip mini-tag" title=a>{label}</span> }
                            })}
                            {move || (status.get() == Status::Failed && full_img.with(|f| f.is_some())).then(|| view! {
                                <button type="button" class="chip scan-retry-btn" on:click=retry.clone()>
                                    {move || tr(st.lang.get(), "↻ ลองใหม่", "↻ Retry")}
                                </button>
                            })}
                        </div>
                    </div>
                    {move || (status.get() == Status::Failed).then(|| error_msg.get()).flatten().map(|msg| view! {
                        <p class="scan-err-note">{msg}</p>
                    })}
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
                    // ปุ่มเลือกเร็วจากประวัติผู้รับคนนี้ หรือชิปผูกกับร้านเดิมที่เคยจดยอดใกล้เคียงใน 1 แตะ
                    {move || {
                        if mode.get() != SaveMode::Expense || status.get() != Status::Done {
                            return None;
                        }
                        let raw = raw_payee.get().unwrap_or_default();
                        let acct = raw_account.get();
                        let amt = parse_money(&amount.get());
                        let cur_note = merchant.get();
                        let cur_cat = cat.get();
                        let l = st.lang.get();
                        let mem_picks = if !raw.is_empty() || acct.is_some() {
                            crate::smart::suggest_payees(st, &raw, acct.as_deref(), false, amt, 3)
                        } else {
                            Vec::new()
                        };
                        let mem_useful = mem_picks.len() > 1 || mem_picks.iter().any(|p| p.note != cur_note || p.category != cur_cat);
                        let (picks, is_fallback) = if !mem_picks.is_empty() && mem_useful {
                            (mem_picks, false)
                        } else if remembered.get().is_none() {
                            let fb = crate::smart::fallback_shops(st, amt, 3);
                            let fb_useful = fb.iter().any(|p| p.note != cur_note);
                            if fb.is_empty() || !fb_useful {
                                return None;
                            }
                            (fb, true)
                        } else {
                            return None;
                        };
                        let badge_raw = if !raw.is_empty() {
                            raw
                        } else {
                            acct.as_deref().map(acct_badge).unwrap_or_default()
                        };
                        Some(view! {
                            <div>
                                {is_fallback.then(|| view! {
                                    <span class="payee-hint-lbl">{tr(l, "ใช่ร้านเดิมนี้ไหม? แตะเพื่อจำให้รอบหน้า:", "Same shop? Tap to remember next time:")}</span>
                                })}
                                <div class="payee-chips" role="group" aria-label=tr(l, "เคยจดร้านนี้ว่า", "Past shop labels")>
                                    {picks.into_iter().map(|p| {
                                        let c = category::find_or_other(Kind::Expense, &p.category);
                                        let note_txt = p.note.clone();
                                        let note_click = p.note.clone();
                                        let cat_click = c.id.to_string();
                                        let raw_click = badge_raw.clone();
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

            // เตือนกันจดซ้ำ (เช็กทั้งเลขที่รายการเป๊ะ + ประวัติวันเดียวกัน และใบก่อนหน้าในชุดเดียวกัน)
            {move || {
                if mode.get() != SaveMode::Expense {
                    return None;
                }
                let l = st.lang.get();
                let amt = parse_money(&amount.get()).filter(|a| *a > 0.0)?;
                let today = i18n::today();
                let d_parsed = NaiveDate::parse_from_str(&date.get(), "%Y-%m-%d").ok();
                let check_date = if explicit_date.get() { d_parsed } else { None };
                let m = merchant.get();
                let sref = slip_ref.get();
                let tx_dup = st.txs.with(|txs| {
                    plan::find_receipt_duplicate_smart(txs, amt, check_date, today, Some(&m), sref.as_deref())
                        .map(|(tx, exact)| (tx.clone(), exact))
                });
                if let Some((dup, exact_ref)) = tx_dup {
                    let what = dup.note.filter(|n| !n.is_empty()).unwrap_or_else(|| tr(l, "รายการเดิม", "existing entry").into());
                    let msg = match (l, exact_ref) {
                        (Lang::Th, true) => format!("สลิปใบนี้บันทึกไปแล้ว (เลขที่รายการตรงกับ \"{what}\" {}) · คุณฮูกเอาติ๊กออกให้ก่อน", money(dup.amount)),
                        (Lang::En, true) => format!("This slip is already recorded (matching ref with \"{what}\" {}) · unchecked", money(dup.amount)),
                        (Lang::Th, false) => format!("น่าจะซ้ำกับ \"{what}\" {} ({}) · คุณฮูกเลยเอาติ๊กออกให้ก่อน", money(dup.amount), i18n::date_short(l, dup.date)),
                        (Lang::En, false) => format!("Looks like duplicate of \"{what}\" {} ({}) · unchecked", money(dup.amount), i18n::date_short(l, dup.date)),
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
                        if o.key >= key || o.mode.get() != SaveMode::Expense || !o.include.get() {
                            return false;
                        }
                        let oref = o.slip_ref.get();
                        if same_slip_refs(sref.as_deref(), oref.as_deref()) {
                            return true;
                        }
                        if distinct_slip_refs(sref.as_deref(), oref.as_deref()) {
                            return false;
                        }
                        parse_money(&o.amount.get()).is_some_and(|oa| (oa - amt).abs() < 0.5) && o.date.get() == d_str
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

            // คุณจิ้งจอกทักเมื่อสลิปดูเหมือนโอนให้บุคคล/หารค่าข้าว (ซ่อนเมื่อจำได้ว่าเป็นร้านเดิมหรือผู้ใช้เปลี่ยนชื่อเป็นร้านแล้ว)
            {move || {
                if mode.get() != SaveMode::Expense || remembered.get().is_some() {
                    return None;
                }
                let l = st.lang.get();
                let m = merchant.get();
                let raw = raw_payee.get();
                let memo_v = memo.get();
                let sk = slip_kind.get();
                let nick = st.profile.with(|p| p.as_ref().and_then(|p| p.nickname.clone()));
                let is_self = plan::looks_like_self_transfer(Some(&m), memo_v.as_deref(), sk.as_deref(), nick.as_deref());
                // ถ้าผู้ใช้พิมพ์แก้ชื่อเป็นชื่อร้านแล้ว (ไม่ใช่ชื่อบุคคล) ให้ไม่ยึดติด slip_kind เก่าจาก AI
                let renamed_to_shop = raw.as_deref().is_some_and(|r| r.trim() != m.trim())
                    && !m.trim().is_empty()
                    && !piggy_core::guess::is_bare_person_name(&m);
                let eff_sk = if renamed_to_shop { None } else { sk.as_deref() };
                let is_person = !is_self && plan::looks_like_person_transfer(Some(&m), memo_v.as_deref(), eff_sk);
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
            <input type="date" prop:value=move || date.get() on:input=move |e| {
                date.set(event_target_value(&e));
                explicit_date.set(true);
            }/>
        </div>
    }
}
