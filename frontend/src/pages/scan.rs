//! สแกนใบเสร็จทีละหลายใบ
//!
//! ขั้นตอน: เลือก/ถ่ายรูป → ย่อรูปในเครื่อง → ส่งให้ AI อ่านทีละใบ → ผู้ใช้ตรวจ/แก้ → บันทึก
//! รูปไม่ถูกเก็บที่ไหนเลย: ส่งไปอ่านแล้วทิ้ง ส่วนรูปย่อที่โชว์ในหน้าจอจะถูกล้างทันทีหลังบันทึกหรือยกเลิก

use super::{cat_name, parse_money, SubHeader};
use crate::api;
use crate::i18n::{self, money, tr};
use crate::icons;
use crate::state::{use_app, Modal, Tab};
use chrono::NaiveDate;
use js_sys::Promise;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, BLUE};
use piggy_core::{Kind, NewTx};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, PartialEq)]
enum Status {
    Waiting,
    Reading,
    Done,
    Failed,
}

/// ใบเสร็จหนึ่งใบที่กำลังตรวจ — ทุกช่องเป็น signal เพื่อให้พิมพ์แก้ได้โดยหน้าจอไม่กระพริบ
#[derive(Clone)]
struct Item {
    key: u32,
    thumb: String,
    status: RwSignal<Status>,
    merchant: RwSignal<String>,
    /// ชื่อผู้รับ/ร้านต้นฉบับที่อ่านได้จากสลิป (ไว้ผูกความจำ แม้ผู้ใช้จะแก้ชื่อในช่องด้านบน)
    raw_payee: RwSignal<Option<String>>,
    /// เติมชื่ออัตโนมัติจากสลิปเดิม (เก็บชื่อเดิมบนสลิปไว้แสดงเป็นป้ายบอก)
    remembered: RwSignal<Option<String>>,
    amount: RwSignal<String>,
    category: RwSignal<String>,
    date: RwSignal<String>,
    include: RwSignal<bool>,
}

/// ย่อรูปด้วย canvas แล้วคืนเป็น data URL แบบ JPEG
async fn shrink(file: &web_sys::File, max_side: f64, quality: f64) -> Result<String, JsValue> {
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
    let scale = (max_side / w.max(h)).min(1.0);
    let (cw, ch) = ((w * scale).round().max(1.0), (h * scale).round().max(1.0));
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    canvas.set_width(cw as u32);
    canvas.set_height(ch as u32);
    let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d")?.dyn_into()?;
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&img, 0.0, 0.0, cw, ch)?;
    canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(quality))
}

#[component]
pub fn ScanPage() -> impl IntoView {
    let st = use_app();
    let items = RwSignal::new(Vec::<Item>::new());
    let busy = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let next_key = StoredValue::new(0u32);

    // เลือกไฟล์แล้ว: ย่อรูป สร้างรายการ แล้วส่งให้ AI อ่านทีละใบ
    let on_files = move |ev: leptos::ev::Event| {
        let Some(input) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(list) = input.files() else { return };
        let files: Vec<web_sys::File> = (0..list.length()).filter_map(|i| list.get(i)).take(20).collect();
        input.set_value(""); // เลือกรูปเดิมซ้ำได้
        if files.is_empty() {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let today = i18n::today().format("%Y-%m-%d").to_string();
            let mut queue = Vec::new();
            for f in files {
                let (Ok(full), Ok(thumb)) = (shrink(&f, 1280.0, 0.8).await, shrink(&f, 160.0, 0.6).await) else {
                    st.notify(tr(st.lang.get_untracked(), "เปิดรูปนี้ไม่ได้", "Couldn't open an image"));
                    continue;
                };
                let Some(key) = next_key.try_get_value() else { return };
                next_key.try_set_value(key + 1);
                let it = Item {
                    key,
                    thumb,
                    status: RwSignal::new(Status::Waiting),
                    merchant: RwSignal::new(String::new()),
                    raw_payee: RwSignal::new(None),
                    remembered: RwSignal::new(None),
                    amount: RwSignal::new(String::new()),
                    category: RwSignal::new("food".into()),
                    date: RwSignal::new(today.clone()),
                    include: RwSignal::new(true),
                };
                if items.try_update(|v| v.push(it.clone())).is_none() {
                    return;
                }
                queue.push((it, full));
            }
            for (it, full) in queue {
                if it.status.try_set(Status::Reading).is_none() {
                    return;
                }
                match api::scan_receipt(st, full).await {
                    Ok(g) => {
                        let mut used_mem = false;
                        if let Some(raw) = g.merchant {
                            it.raw_payee.try_set(Some(raw.clone()));
                            if let Some(pick) = crate::smart::pick_payee(st, &raw, false) {
                                it.merchant.try_set(pick.note);
                                if category::find(Kind::Expense, &pick.category).is_some() {
                                    it.category.try_set(pick.category);
                                }
                                it.remembered.try_set(Some(raw));
                                used_mem = true;
                            } else {
                                it.merchant.try_set(raw);
                            }
                        }
                        if let Some(t) = g.total { it.amount.try_set(format!("{t}")); }
                        if !used_mem {
                            if let Some(c) = g.category { it.category.try_set(c); }
                        }
                        if let Some(d) = g.date { it.date.try_set(d.format("%Y-%m-%d").to_string()); }
                        it.include.try_set(g.total.is_some());
                        it.status.try_set(if g.total.is_some() { Status::Done } else { Status::Failed });
                    }
                    Err(e) => {
                        it.status.try_set(Status::Failed);
                        st.notify(e);
                    }
                }
                // `full` (รูปขนาดใหญ่) หมดขอบเขตตรงนี้ → ถูกลบออกจากหน่วยความจำ
            }
            busy.try_set(false);
        });
    };

    let clear = move || { items.try_set(Vec::new()); };

    let save_all = move |_| {
        let l = st.lang.get_untracked();
        let mut txs = Vec::new();
        for it in items.get_untracked() {
            if !it.include.get_untracked() {
                continue;
            }
            let Some(a) = parse_money(&it.amount.get_untracked()).filter(|a| a.is_finite() && *a > 0.0 && *a <= 10_000_000.0) else { continue };
            let date = NaiveDate::parse_from_str(&it.date.get_untracked(), "%Y-%m-%d").unwrap_or_else(|_| i18n::today());
            let note: String = it.merchant.get_untracked().trim().chars().take(80).collect();
            let raw_payee = it.raw_payee.get_untracked();
            txs.push((it.key, raw_payee, NewTx { kind: Kind::Expense, amount: a, category: it.category.get_untracked(), note: Some(note).filter(|n| !n.is_empty()), date }));
        }
        if txs.is_empty() {
            st.notify(tr(l, "ยังไม่มีใบไหนที่มียอดเงิน", "No receipts with an amount yet"));
            return;
        }
        let total_to_save = txs.len();
        let was_over = super::snapshot(st).over_today();
        saving.set(true);
        spawn_local(async move {
            let mut saved_keys = Vec::new();
            let mut remembered_pairs = Vec::new();
            let mut failed = 0usize;
            for (k, raw_payee, tx) in txs {
                match api::add_tx(st, &tx).await {
                    Ok(saved) => {
                        if let Some(payee) = raw_payee {
                            remembered_pairs.push((payee, saved.id.clone()));
                        }
                        st.txs.update(|v| {
                            v.push(saved);
                            v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                        });
                        saved_keys.push(k);
                    }
                    Err(e) => {
                        failed += 1;
                        st.notify(e);
                    }
                }
            }
            let ok = saved_keys.len();
            if ok > 0 {
                st.persist_cache();
                crate::smart::remember_payees(st, remembered_pairs).await;
            }
            saving.try_set(false);
            if failed == 0 && ok == total_to_save {
                clear(); // บันทึกครบแล้ว → ล้างรูปย่อทั้งหมดทิ้ง
                st.tab.set(Tab::Home);
                let snap = super::snapshot(st);
                if snap.over_today() && !was_over {
                    st.modal.set(Some(Modal::Overspend(snap.advice)));
                } else {
                    let msg = match st.lang.get_untracked() {
                        i18n::Lang::Th => format!("จดจากใบเสร็จแล้ว {ok} รายการ · ลบรูปทิ้งแล้ว"),
                        i18n::Lang::En => format!("Saved {ok} receipts · photos discarded"),
                    };
                    st.notify(msg);
                }
            } else if ok > 0 {
                // ลบเฉพาะใบที่บันทึกสำเร็จ เก็บใบที่ล้มเหลวไว้ให้ผู้ใช้ลองใหม่ได้
                items.try_update(|v| v.retain(|it| !saved_keys.contains(&it.key)));
                let msg = match st.lang.get_untracked() {
                    i18n::Lang::Th => format!("บันทึกได้ {ok} รายการ · ค้าง {failed} รายการที่ส่งไม่สำเร็จ ลองกดบันทึกอีกครั้ง"),
                    i18n::Lang::En => format!("Saved {ok} receipts · {failed} failed — please retry"),
                };
                st.notify(msg);
            }
        });
    };

    let total = move || {
        items.with(|v| {
            v.iter()
                .filter(|i| i.include.get())
                .filter_map(|i| parse_money(&i.amount.get()))
                .sum::<f64>()
        })
    };

    view! {
        <SubHeader th="สแกนสลิป / ใบเสร็จ" en="Scan slips & receipts" icon="camera" color=BLUE buddy=crate::cast::Who::Raccoon/>
        <label class="card drop pop" style="--i:0">
            <input type="file" accept="image/*" multiple class="hidden-input" on:change=on_files/>
            <span class="bob" inner_html=icons::svg("camera", 64, BLUE)></span>
            <b class="hand">{move || tr(st.lang.get(), "แตะเพื่อถ่ายรูปหรือเลือกสลิป / ใบเสร็จ", "Tap to snap or pick slips & receipts")}</b>
            <small class="muted">{move || tr(st.lang.get(),
                "เลือกได้ทีละหลายใบ (สูงสุด 20) AI อ่านร้าน ยอดเงิน และจำชื่อที่คุณชอบตั้งให้สลิปโอนซ้ำให้อัตโนมัติ · รูปไม่ถูกเก็บไว้",
                "Pick up to 20 at once. AI reads the shop, total and remembers your usual names for repeat payees · photos are never stored")}</small>
        </label>

        <Show when=move || items.with(|v| !v.is_empty())>
            <div class="row between section-head">
                <h3 class="hand">{move || tr(st.lang.get(), "ตรวจก่อนบันทึก", "Check before saving")}</h3>
                <Show when=move || busy.get()>
                    <span class="chip">{move || tr(st.lang.get(), "กำลังอ่าน...", "Reading...")}</span>
                </Show>
            </div>
            <For each=move || items.get() key=|it| it.key let:it>
                <ReceiptCard it=it/>
            </For>
            <div class="card scan-total">
                <span class="label">{move || tr(st.lang.get(), "รวมที่จะบันทึก", "Total to save")}</span>
                <b class="mid">{move || money(total())}</b>
            </div>
            <div class="row">
                <button class="btn" on:click=move |_| clear()>{move || tr(st.lang.get(), "ยกเลิกทั้งหมด", "Discard all")}</button>
                <button class="btn primary" disabled=move || busy.get() || saving.get() on:click=save_all>
                    {move || tr(st.lang.get(), "บันทึกทั้งหมด", "Save all")}
                </button>
            </div>
        </Show>
    }
}

#[component]
fn ReceiptCard(it: Item) -> impl IntoView {
    let st = use_app();
    let Item { thumb, status, merchant, remembered, amount, category: cat, date, include, .. } = it;
    view! {
        <div class="card receipt pop" class:off=move || !include.get()>
            <div class="receipt-top">
                <img class="thumb" src=thumb alt=""/>
                <div class="receipt-main">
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
                    <input type="text" maxlength="80" placeholder=move || tr(st.lang.get(), "ร้าน / โน้ต", "Shop / note")
                        prop:value=move || merchant.get() on:input=move |e| merchant.set(event_target_value(&e))/>
                    <div class="money-input"><span>"฿"</span>
                        <input type="number" inputmode="decimal" placeholder="0"
                            prop:value=move || amount.get() on:input=move |e| { amount.set(event_target_value(&e)); include.set(true); }/>
                    </div>
                </div>
                <label class="check include">
                    <input type="checkbox" prop:checked=move || include.get() on:change=move |e| include.set(event_target_checked(&e))/>
                </label>
            </div>
            <div class="mini-cats">
                {move || {
                    let l = st.lang.get();
                    category::list(Kind::Expense).iter().map(|c| {
                        let id = c.id;
                        view! {
                            <button class="mini-cat" class:on=move || cat.get() == id on:click=move |_| cat.set(id.to_string()) title=cat_name(l, c)>
                                <span inner_html=icons::svg(c.icon, 26, c.color)></span>
                            </button>
                        }
                    }).collect_view()
                }}
            </div>
            <input type="date" prop:value=move || date.get() on:input=move |e| date.set(event_target_value(&e))/>
        </div>
    }
}
