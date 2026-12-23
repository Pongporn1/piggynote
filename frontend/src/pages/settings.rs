//! หน้าตั้งค่า: แก้ยอดเงิน, วันเป้าหมาย, งบต่อวัน, ชื่อเล่น, ภาษา, ส่งออก CSV, ออกจากระบบ, ลบข้อมูล

use super::{cat_name, fmt_money_input, parse_money};
use crate::api;
use crate::bridge::{self, PushStatus};
use crate::app::LangSwitch;
use crate::i18n::{self, tr};
use crate::icons;
use crate::state::{use_app, Modal, Theme, UiScale};
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::model::{self, LoanUpdate};
use piggy_core::{budget, cash, category, discipline};
use piggy_core::{Kind, Loan, LoanDir, NewLoan, NewRecurring, NewTx, Profile, Recurring, Tx};
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

#[component]
pub fn SettingsPage() -> impl IntoView {
    let st = use_app();
    let p = st.profile.get_untracked().unwrap_or_default();
    // ค่าเริ่มต้นของฟอร์ม = ค่าปัจจุบัน
    let loans_now = st.loans.get_untracked();
    let balance = RwSignal::new(fmt_money_input(
        piggy_core::cash::balance_as_of(&p, &st.txs.get_untracked(), &loans_now, discipline::savings_total(&p.discipline), i18n::today()),
    ));
    let reminders = RwSignal::new(p.email_reminders.unwrap_or(true));
    let goal = RwSignal::new(p.goal_date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default());
    let daily = RwSignal::new(p.daily_budget.map(fmt_money_input).unwrap_or_default());
    let daily_scope = RwSignal::new(p.discipline.daily_budget_scope.clone());
    let nick = RwSignal::new(p.nickname.clone().unwrap_or_default());
    let saving = RwSignal::new(false);

    let save = move |_| {
        let l = st.lang.get_untracked();
        let Some(b) = parse_money(&balance.get_untracked()).filter(|v| v.abs() <= 1_000_000_000.0) else {
            st.notify(tr(l, "ยอดเงินไม่ถูกต้อง", "Invalid balance"));
            return;
        };
        let daily_v = daily.get_untracked();
        let daily_budget = if daily_v.trim().is_empty() {
            None
        } else {
            match parse_money(&daily_v).filter(|v| *v > 0.0 && *v <= 10_000_000.0) {
                Some(v) => Some(v),
                None => {
                    st.notify(tr(l, "งบต่อวันไม่ถูกต้อง", "Invalid daily budget"));
                    return;
                }
            }
        };
        // ใช้ข้อมูลวินัยและ updated_at ล่าสุด (อาจเปลี่ยนไปหลังเปิดหน้านี้)
        let cur = st.profile.get_untracked().unwrap_or_default();
        let mut disc = cur.discipline;
        disc.daily_budget_scope = daily_scope.get_untracked();
        let p = Profile {
            // เงินในมือ = ยอดตั้งต้น + รายรับ − รายจ่าย + ผลของยืม/ให้ยืม → ย้อนหายอดตั้งต้น
            start_balance: piggy_core::cash::start_balance_for(
                b, &st.txs.get_untracked(), &st.loans.get_untracked(), discipline::savings_total(&disc), i18n::today(),
            ),
            goal_date: NaiveDate::parse_from_str(&goal.get_untracked(), "%Y-%m-%d").ok(),
            daily_budget,
            nickname: Some(nick.get_untracked().trim().to_string()).filter(|s| !s.is_empty()),
            lang: Some(l.code().to_string()),
            email_reminders: Some(reminders.get_untracked()),
            discipline: disc,
            updated_at: cur.updated_at,
        };
        saving.set(true);
        spawn_local(async move {
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    balance.try_set(fmt_money_input(b));
                    daily.try_set(saved.daily_budget.map(fmt_money_input).unwrap_or_default());
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    st.notify(tr(st.lang.get_untracked(), "บันทึกแล้ว", "Saved"));
                }
                Err(e) => st.notify(e),
            }
            saving.try_set(false);
        });
    };

    // เปลี่ยนภาษาแล้วบันทึกลงบัญชีด้วย (เครื่องอื่นจะเป็นภาษาเดียวกัน)
    Effect::new(move |prev: Option<i18n::Lang>| {
        let l = st.lang.get();
        if prev.is_some() && prev != Some(l) {
            if let Some(p) = st.profile.get_untracked() {
                if p.lang.as_deref() != Some(l.code()) {
                    let code = l.code().to_string();
                    let gen = api::session_gen();
                    spawn_local(async move {
                        if let Ok((_, saved)) = api::save_profile_merged(st, |prof| {
                            prof.lang = Some(code.clone());
                        })
                        .await
                        {
                            if api::session_gen() == gen && st.session.get_untracked().is_some() {
                                st.profile.set(Some(saved));
                                st.persist_cache();
                            }
                        }
                    });
                }
            }
        }
        l
    });

    // ส่งออกทุกรายการเป็น CSV — บน iPhone จะเปิดเมนูแชร์ (บันทึกลง "ไฟล์" หรือส่งเข้า LINE/อีเมลได้)
    let export = move |_| {
        let l = st.lang.get_untracked();
        // \u{feff} = BOM ทำให้ Excel อ่านภาษาไทยถูก
        let csv = format!(
            "\u{feff}{}",
            st.txs.with_untracked(|txs| budget::to_csv(txs, |k, id| cat_name(l, category::find_or_other(k, id)).to_string()))
        );
        let name = format!("piggynote-{}.csv", i18n::today());
        spawn_local(async move {
            if let Err(e) = bridge::save_file(&name, &csv, "text/csv").await {
                st.notify(e);
            }
        });
    };

    // สำรองทุกอย่างเป็น JSON (ครบกว่า CSV): โปรไฟล์ + การตั้งค่า/เป้าออม/พักก่อนซื้อ, ทุกรายการ, รายการประจำ, หนี้, สรุปรายสัปดาห์
    // ไฟล์นี้ใช้กู้ข้อมูลคืนได้ทั้งหมดถ้าบัญชีมีปัญหาหรือเผลอกดลบ
    let export_json = move |_| {
        let backup = serde_json::json!({
            "app": "piggynote",
            "format": 1,
            "exported_at": js_sys::Date::new_0().to_iso_string().as_string(),
            "account": st.session.with_untracked(|s| s.as_ref().and_then(|s| s.email.clone())),
            "profile": st.profile.get_untracked(),
            "transactions": st.txs.get_untracked(),
            "recurring": st.recurring.get_untracked(),
            "loans": st.loans.get_untracked(),
            "weekly_summaries": st.weeks.get_untracked(),
        });
        let Ok(text) = serde_json::to_string_pretty(&backup) else { return };
        let name = format!("piggynote-backup-{}.json", i18n::today());
        spawn_local(async move {
            if let Err(e) = bridge::save_file(&name, &text, "application/json").await {
                st.notify(e);
            }
        });
    };

    let restore_plan = RwSignal::new(None::<RestorePlan>);
    let restoring = RwSignal::new(false);

    let on_backup_file = move |ev: leptos::ev::Event| {
        let l = st.lang.get_untracked();
        let Some(input) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(file) = input.files().and_then(|fs| fs.get(0)) else { return };
        input.set_value("");
        if file.size() > 10_000_000.0 {
            st.notify(tr(l, "ไฟล์สำรองใหญ่เกินไป (จำกัด 10 MB)", "Backup file is too large (max 10 MB)"));
            return;
        }
        let existing_txs = st.txs.get_untracked();
        let existing_recs = st.recurring.get_untracked();
        let existing_loans = st.loans.get_untracked();
        spawn_local(async move {
            let l = st.lang.get_untracked();
            let Ok(val) = JsFuture::from(file.text()).await else {
                st.notify(tr(l, "อ่านไฟล์นี้ไม่ได้", "Could not read this file"));
                return;
            };
            let Some(text) = val.as_string() else {
                st.notify(tr(l, "อ่านไฟล์นี้ไม่ได้", "Could not read this file"));
                return;
            };
            match parse_and_plan_restore(&text, &existing_txs, &existing_recs, &existing_loans) {
                Ok(plan) => {
                    if plan.is_empty() {
                        st.notify(tr(l, "ไม่มีข้อมูลใหม่ให้นำเข้า (ทุกอย่างมีอยู่แล้ว)", "Nothing new to restore — everything is already here"));
                    } else {
                        restore_plan.try_set(Some(plan));
                    }
                }
                Err(_) => st.notify(tr(l, "ไฟล์สำรองไม่ถูกต้องหรือไม่รองรับ", "Invalid or unsupported backup file")),
            }
        });
    };

    let confirm_restore = move |_| {
        if restoring.get_untracked() {
            return;
        }
        let Some(plan) = restore_plan.get_untracked() else { return };
        restoring.set(true);
        spawn_local(async move {
            let mut added = 0usize;
            let mut failed = 0usize;
            if let Some(mut p) = plan.profile {
                p.updated_at = st.profile.get_untracked().and_then(|c| c.updated_at);
                match api::save_profile(st, &p).await {
                    Ok(saved) => {
                        st.profile.set(Some(saved));
                        added += 1;
                    }
                    Err(e) if e == "session expired" => {
                        restoring.try_set(false);
                        st.notify(e);
                        return;
                    }
                    Err(_) => failed += 1,
                }
            }
            for tx in plan.txs {
                match api::add_tx(st, &tx).await {
                    Ok(_) => added += 1,
                    Err(e) if e == "session expired" => {
                        restoring.try_set(false);
                        st.notify(e);
                        return;
                    }
                    Err(_) => failed += 1,
                }
            }
            for rec in plan.recurring {
                match api::add_recurring(st, &rec).await {
                    Ok(_) => added += 1,
                    Err(e) if e == "session expired" => {
                        restoring.try_set(false);
                        st.notify(e);
                        return;
                    }
                    Err(_) => failed += 1,
                }
            }
            for (loan, upd) in plan.loans {
                match api::add_loan(st, &loan).await {
                    Ok(saved) => {
                        added += 1;
                        if let Some(u) = upd {
                            if api::update_loan(st, &saved.id, &u).await.is_err() {
                                failed += 1;
                            }
                        }
                    }
                    Err(e) if e == "session expired" => {
                        restoring.try_set(false);
                        st.notify(e);
                        return;
                    }
                    Err(_) => failed += 1,
                }
            }
            api::reload(st).await;
            restoring.try_set(false);
            let l = st.lang.get_untracked();
            if failed == 0 {
                restore_plan.try_set(None);
                st.notify(match l {
                    i18n::Lang::Th => format!("กู้คืนข้อมูลแล้ว {added} รายการ"),
                    i18n::Lang::En => format!("Restored {added} items"),
                });
            } else {
                restore_plan.try_set(None);
                st.notify(match l {
                    i18n::Lang::Th => format!("นำเข้าสำเร็จ {added} รายการ · ไม่สำเร็จ {failed} รายการ"),
                    i18n::Lang::En => format!("Restored {added} items · {failed} failed"),
                });
            }
        });
    };

    let email = move || st.session.with(|s| s.as_ref().and_then(|s| s.email.clone())).unwrap_or_default();

    view! {
        <ProfileCard/>
        <div class="card">
            <h3 class="hand">{move || tr(st.lang.get(), "ขนาด UI", "UI Size")}</h3>
            <div class="seg scale-seg" role="radiogroup" aria-label=move || tr(st.lang.get(), "ระดับขนาด UI", "UI scale")>
                {[
                    (UiScale::S20, "20 · เล็ก", "20 · Compact"),
                    (UiScale::S50, "50 · พอดี", "50 · Balanced"),
                    (UiScale::S80, "80 · ใหญ่", "80 · Large"),
                ]
                    .into_iter()
                    .map(|(sc, th, en)| view! {
                        <button type="button" role="radio"
                            class:on=move || st.ui_scale.get() == sc
                            aria-checked=move || (st.ui_scale.get() == sc).to_string()
                            on:click=move |_| st.set_ui_scale(sc)>
                            {move || tr(st.lang.get(), th, en)}
                        </button>
                    })
                    .collect_view()}
            </div>
            <p class="muted small">{move || {
                let l = st.lang.get();
                match st.ui_scale.get() {
                    UiScale::S20 => tr(l, "ระดับ 20: กระทัดรัด เห็นข้อมูลได้เยอะในหน้าเดียว", "Level 20: compact layout to fit more on screen"),
                    UiScale::S50 => tr(l, "ระดับ 50: สมดุล (แนะนำ) พอดีทั้งมือถือและเว็บ", "Level 50: balanced (recommended) for mobile & web"),
                    UiScale::S80 => tr(l, "ระดับ 80: ใหญ่เต็มตา อ่านง่ายกดสบาย", "Level 80: larger text & buttons for effortless reading"),
                }
            }}</p>

            <h3 class="hand theme-head">{move || tr(st.lang.get(), "ภาษา & ธีม", "Language & Theme")}</h3>
            <LangSwitch/>
            <div class="seg" style="margin-top:8px">
                {[(Theme::Auto, "ตามเครื่อง", "System"), (Theme::Light, "สว่าง", "Light"), (Theme::Dark, "มืด", "Dark")]
                    .into_iter()
                    .map(|(t, th, en)| view! {
                        <button class:on=move || st.theme.get() == t on:click=move |_| st.set_theme(t)>
                            {move || tr(st.lang.get(), th, en)}
                        </button>
                    })
                    .collect_view()}
            </div>

            <div class="settings-shop-row" style="margin-top:12px">
                <div class="settings-shop-info">
                    <b>{move || st.pack.get().name(st.lang.get())}</b>
                    <small class="muted">{move || tr(st.lang.get(), "ร้านค้า & คลังธีม", "Theme Shop & Inventory")}</small>
                </div>
                <button type="button" class="btn small primary" on:click=move |_| st.tab.set(crate::state::Tab::Shop)>
                    {move || tr(st.lang.get(), "เปลี่ยนธีม", "Themes")}
                </button>
            </div>
            <Show when=move || st.pack.get().is_pokemon()>
                <div class="settings-poke-bar">
                    <div class="seg shop-mode-seg">
                        <button type="button" class:on=move || st.poke_style.get() == crate::pack::PokeStyle::Live3D
                            on:click=move |_| st.set_poke_style(crate::pack::PokeStyle::Live3D)>
                            "3D Live ✨"
                        </button>
                        <button type="button" class:on=move || st.poke_style.get() == crate::pack::PokeStyle::ActionPmd
                            on:click=move |_| st.set_poke_style(crate::pack::PokeStyle::ActionPmd)>
                            {move || tr(st.lang.get(), "5 ท่า 🕹️", "5-Act 🕹️")}
                        </button>
                        <button type="button" class:on=move || st.poke_style.get() == crate::pack::PokeStyle::Art
                            on:click=move |_| st.set_poke_style(crate::pack::PokeStyle::Art)>
                            "Artwork"
                        </button>
                    </div>
                    <button type="button" class="btn small" on:click=move |_| st.reroll_wild_pokemon()>
                        "🎲 "
                        {move || tr(st.lang.get(), "สุ่มโปเกม่อนใหม่", "New Pokémon")}
                    </button>
                </div>
            </Show>

            <details class="sub-fold">
                <summary>{move || tr(st.lang.get(), "ตัวอักษร & ท้องฟ้าหลังการ์ด", "Fonts & balance sky")}</summary>
                <div class="sub-fold-body">
                    <Show when=move || st.lang.get() == i18n::Lang::Th
                        fallback=move || view! {
                            <label>"Font"</label>
                            <EnFontPicker/>
                        }>
                        <label>"ตัวอักษร"</label>
                        <FontPicker/>
                    </Show>
                    <label>{move || tr(st.lang.get(), "ท้องฟ้าหลังการ์ดเงิน", "Sky behind balance")}</label>
                    <div class="seg">
                        {[(true, "เปิด", "On"), (false, "ปิด", "Off")]
                            .into_iter()
                            .map(|(v, th, en)| view! {
                                <button class:on=move || st.sky.get() == v on:click=move |_| st.set_sky(v)>
                                    {move || tr(st.lang.get(), th, en)}
                                </button>
                            })
                            .collect_view()}
                    </div>
                </div>
            </details>
        </div>

        <div class="card tape">
            <h3 class="hand">{move || tr(st.lang.get(), "เงินและเป้าหมาย", "Money & goal")}</h3>
            <label>{move || tr(st.lang.get(), "ตอนนี้มีเงินเท่าไหร่", "Current balance")}</label>
            <div class="money-input">
                <span>"฿"</span>
                <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="0.00"
                    prop:value=move || balance.get() on:input=move |e| balance.set(event_target_value(&e))/>
            </div>
            <p class="muted small">{move || tr(st.lang.get(), "แก้ให้ตรงเงินจริงได้ ประวัติไม่หาย",
                "Adjust to match real cash; history stays")}</p>

            <label>{move || tr(st.lang.get(), "อยากให้เงินพอใช้ถึงวันที่", "Make my money last until")}</label>
            <div class="row">
                <input type="date" prop:value=move || goal.get() on:input=move |e| goal.set(event_target_value(&e))/>
                <button class="icon-btn" on:click=move |_| goal.set(String::new()) inner_html=icons::svg("close", 20, "#fff")></button>
            </div>

            <label>{move || tr(st.lang.get(), "งบต่อวัน (ว่าง = คิดจากเป้า)", "Daily budget (blank = from goal)")}</label>
            <div class="money-input">
                <span>"฿"</span>
                <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="—"
                    prop:value=move || daily.get() on:input=move |e| daily.set(event_target_value(&e))/>
            </div>

            <details class="sub-fold scope-box">
                <summary>{move || tr(st.lang.get(), "งบรายวันนับหมวดไหนบ้าง", "Daily budget categories")}</summary>
                <div class="sub-fold-body">
                    <div class="scope-presets">
                        <button type="button" class="chip"
                            class:on=move || daily_scope.get() == discipline::DailyBudgetScope::FoodDrinkSnack
                            on:click=move |_| daily_scope.set(discipline::DailyBudgetScope::FoodDrinkSnack)>
                            {move || tr(st.lang.get(), "อาหาร+น้ำ+ขนม", "Food+Drink+Snack")}
                        </button>
                        <button type="button" class="chip"
                            class:on=move || daily_scope.get() == discipline::DailyBudgetScope::FoodOnly
                            on:click=move |_| daily_scope.set(discipline::DailyBudgetScope::FoodOnly)>
                            {move || tr(st.lang.get(), "อาหารอย่างเดียว", "Food only")}
                        </button>
                        <button type="button" class="chip"
                            class:on=move || daily_scope.get() == discipline::DailyBudgetScope::All
                            on:click=move |_| daily_scope.set(discipline::DailyBudgetScope::All)>
                            {move || tr(st.lang.get(), "ทุกหมวด", "All categories")}
                        </button>
                    </div>
                    <details class="scope-custom">
                        <summary>{move || tr(st.lang.get(), "เลือกหมวดเอง", "Pick categories")}</summary>
                        <div class="scope-grid">
                            {move || {
                                let l = st.lang.get();
                                let cur = daily_scope.get();
                                category::EXPENSE.iter().map(|c| {
                                    let id = c.id;
                                    let active = cur.includes(id);
                                    view! {
                                        <button type="button" class="chip" class:on=active on:click=move |_| {
                                            let mut list: Vec<String> = daily_scope
                                                .get_untracked()
                                                .selected_categories()
                                                .into_iter()
                                                .map(str::to_string)
                                                .collect();
                                            if let Some(pos) = list.iter().position(|x| x == id) {
                                                if list.len() > 1 {
                                                    list.remove(pos);
                                                }
                                            } else {
                                                list.push(id.to_string());
                                            }
                                            daily_scope.set(discipline::DailyBudgetScope::from_categories(list));
                                        }>{cat_name(l, c)}</button>
                                    }
                                }).collect_view()
                            }}
                        </div>
                    </details>
                    <p class="muted small">{move || tr(st.lang.get(),
                        "หมวดอื่นยังหักจากเงินคงเหลือและคำทำนายตามจริง แต่ไม่ทำให้งบค่ากินหรือสตรีคพัง",
                        "Other categories still count toward balance & forecasts without breaking daily food budget or streaks")}</p>
                </div>
            </details>

            <label class="check">
                <input type="checkbox" prop:checked=move || reminders.get() on:change=move |e| reminders.set(event_target_checked(&e))/>
                {move || tr(st.lang.get(), "อีเมลเตือนก่อนวันนัดคืนเงิน", "Email loan due reminders")}
            </label>

            <label>{move || tr(st.lang.get(), "ชื่อเล่น", "Nickname")}</label>
            <input type="text" maxlength="30" prop:value=move || nick.get() on:input=move |e| nick.set(event_target_value(&e))/>

            <button class="btn primary big" disabled=move || saving.get() on:click=save>
                {move || tr(st.lang.get(), "บันทึก", "Save")}
            </button>
        </div>

        <AboutCard/>
        <AutoLogCard/>
        <PayeeMemoryCard/>
        <AgentSettingsCard/>
        <PushCard/>
        <QuickLinkCard/>

        <div class="card">
            <h3 class="hand">{move || tr(st.lang.get(), "ข้อมูลของฉัน", "My data")}</h3>
            <p class="muted small">{move || format!("{} {}", tr(st.lang.get(), "บัญชี:", "Account:"), email())}</p>
            <button class="btn" on:click=export_json>{move || tr(st.lang.get(), "สำรองข้อมูลทั้งหมด (JSON)", "Full backup (JSON)")}</button>
            <label class="btn" style="display:flex;cursor:pointer;margin:10px 0 0">
                <input type="file" accept=".json,application/json" class="hidden-input"
                    disabled=move || restoring.get() on:change=on_backup_file/>
                <span>{move || tr(st.lang.get(), "นำเข้าข้อมูลสำรอง (JSON)", "Restore backup (JSON)")}</span>
            </label>
            <Show when=move || restore_plan.with(|p| p.is_some())>
                {move || restore_plan.get().map(|plan| {
                    let l = st.lang.get();
                    let summary = match l {
                        i18n::Lang::Th => format!(
                            "พร้อมกู้คืน: {}โปรไฟล์ · {} รายการ · {} รายการประจำ · {} หนี้ (ข้าม {} ซ้ำ, {} ไม่สมบูรณ์)",
                            if plan.profile.is_some() { "ตั้งค่า" } else { "ไม่แก้" },
                            plan.txs.len(),
                            plan.recurring.len(),
                            plan.loans.len(),
                            plan.skipped_dups,
                            plan.skipped_invalid,
                        ),
                        i18n::Lang::En => format!(
                            "Ready to restore: {} · {} entries · {} recurring · {} loans (skipped {} duplicates, {} invalid)",
                            if plan.profile.is_some() { "profile settings" } else { "keep profile" },
                            plan.txs.len(),
                            plan.recurring.len(),
                            plan.loans.len(),
                            plan.skipped_dups,
                            plan.skipped_invalid,
                        ),
                    };
                    view! {
                        <div class="card" style="margin-top:10px">
                            <p class="small">{summary}</p>
                            <div class="row">
                                <button type="button" class="btn primary" disabled=move || restoring.get() on:click=confirm_restore>
                                    {if restoring.get() {
                                        tr(l, "กำลังนำเข้า…", "Restoring…")
                                    } else {
                                        tr(l, "ยืนยันนำเข้า", "Confirm restore")
                                    }}
                                </button>
                                <button type="button" class="btn" disabled=move || restoring.get() on:click=move |_| restore_plan.set(None)>
                                    {tr(l, "ยกเลิก", "Cancel")}
                                </button>
                            </div>
                        </div>
                    }
                })}
            </Show>
            <button class="btn" on:click=export>{move || tr(st.lang.get(), "ส่งออกรายการ (CSV / Excel)", "Export entries (CSV)")}</button>
            <p class="muted small">{move || tr(st.lang.get(), "JSON = สำรองครบทุกอย่าง (สำรอง/กู้คืน) · CSV = รายการสำหรับ Excel",
                "JSON = full backup (export/restore) · CSV = entries for Excel")}</p>
            <button class="btn" on:click=move |_| spawn_local(api::logout(st))>{move || tr(st.lang.get(), "ออกจากระบบ", "Sign out")}</button>
            <button class="btn danger" on:click=move |_| st.modal.set(Some(Modal::ConfirmWipe))>{move || tr(st.lang.get(), "ลบข้อมูลทั้งหมด", "Delete all data")}</button>
        </div>
    }
}

/// การ์ดแจ้งเตือน: เปิด/ปิด แจ้งเตือนตอน 2 ทุ่มถ้าวันนั้นยังไม่ได้จด
#[component]
fn PushCard() -> impl IntoView {
    let st = use_app();
    let status = RwSignal::new(None::<PushStatus>);
    // public key จากเซิร์ฟเวอร์: None = กำลังโหลด, Some("") = เซิร์ฟเวอร์ยังไม่พร้อม
    // โหลดไว้ก่อนเลย เพราะตอนกดปุ่มต้องขอสิทธิ์ทันที (iPhone ไม่ยอมให้รอเน็ตก่อน)
    let key = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    spawn_local(async move {
        status.try_set(Some(bridge::push_status().await));
        key.try_set(Some(api::push_key(st).await.unwrap_or_default()));
    });

    let enable = move |_| {
        let l = st.lang.get_untracked();
        let k = key.get_untracked().unwrap_or_default();
        if k.is_empty() {
            st.notify(tr(l, "ฝั่งเซิร์ฟเวอร์ยังไม่ได้ตั้งค่าแจ้งเตือน", "Notifications aren't set up on the server yet"));
            return;
        }
        let p = bridge::push_enable_start(&k); // ขอสิทธิ์ทันทีตอนกด
        busy.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match bridge::push_enable_finish(p).await {
                Ok(sub) => match api::push_subscribe(st, sub).await {
                    Ok(_) => {
                        status.try_set(Some(PushStatus::On));
                        // ส่งทดสอบทันที ให้เห็นว่าใช้ได้จริง
                        if api::push_test(st).await.unwrap_or(0) == 0 {
                            st.notify(tr(l, "เปิดแล้ว แต่ส่งทดสอบไม่ถึง ลองกด 'ทดสอบ' อีกครั้ง", "On, but the test didn't arrive — try 'Test' again"));
                        }
                    }
                    Err(e) if e.contains("owned by another account") || e.contains("403") => {
                        let _ = bridge::push_disable().await;
                        status.try_set(Some(PushStatus::Off));
                        st.notify(tr(
                            l,
                            "ล้างสิทธิ์แจ้งเตือนของบัญชีเดิมบนเครื่องนี้แล้ว กรุณากดเปิดอีกครั้ง",
                            "Cleared prior account's push link on this browser — tap Enable once more",
                        ));
                    }
                    Err(e) => st.notify(e),
                },
                Err(e) if e == "denied" => { status.try_set(Some(PushStatus::Denied)); }
                Err(e) if e == "dismissed" => {}
                Err(e) => st.notify(e),
            }
            busy.try_set(false);
        });
    };
    let disable = move |_| {
        busy.set(true);
        spawn_local(async move {
            if let Some(ep) = bridge::push_disable().await {
                let _ = api::push_unsubscribe(st, &ep).await;
            }
            status.try_set(Some(PushStatus::Off));
            busy.try_set(false);
        });
    };
    let test = move |_| {
        busy.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match api::push_test(st).await {
                Ok(0) => st.notify(tr(l, "ไม่พบเครื่องที่เปิดแจ้งเตือนไว้ ลองปิดแล้วเปิดใหม่", "No device found — turn it off and on again")),
                Ok(_) => st.notify(tr(l, "ส่งแล้ว รอเด้งสักครู่", "Sent — it should pop up shortly")),
                Err(e) => st.notify(e),
            }
            busy.try_set(false);
        });
    };

    view! {
        <div class="card">
            <h3 class="hand"><span inner_html=move || icons::for_pack(st.pack.get(), "bell", 30, "#ffe59a")></span>{move || tr(st.lang.get(), " แจ้งเตือนให้จด", " Daily reminder")}</h3>
            <p class="muted small">{move || tr(st.lang.get(),
                "เตือนให้จดทุกวัน (เลือกเวลา หรืออัตโนมัติ)",
                "Daily logging reminder (pick a time or auto)")}</p>
            <RemindTime/>
            {move || {
                let l = st.lang.get();
                match status.get() {
                    None => view! { <p class="muted small">"…"</p> }.into_any(),
                    Some(PushStatus::On) => view! {
                        <p class="green"><b>{tr(l, "เปิดอยู่ ✓", "On ✓")}</b></p>
                        <div class="row">
                            <button class="btn" disabled=move || busy.get() on:click=test>{tr(l, "ทดสอบ", "Test")}</button>
                            <button class="btn" disabled=move || busy.get() on:click=disable>{tr(l, "ปิดแจ้งเตือน", "Turn off")}</button>
                        </div>
                    }.into_any(),
                    Some(PushStatus::Off) => view! {
                        <button class="btn primary" disabled=move || busy.get() || key.get().is_none() on:click=enable>
                            {tr(l, "เปิดแจ้งเตือน", "Turn on")}
                        </button>
                        <Show when=move || key.get().is_some_and(|k| k.is_empty())>
                            <p class="muted small">{tr(l, "เซิร์ฟเวอร์ยังไม่พร้อม (ต้องตั้งคีย์ Supabase ก่อน)", "Server isn't ready yet (Supabase key needed)")}</p>
                        </Show>
                    }.into_any(),
                    Some(PushStatus::Denied) => view! {
                        <p class="small">{tr(l, "ปิดสิทธิ์แจ้งเตือนไว้ — เปิดได้ที่ ตั้งค่า iPhone → การแจ้งเตือน → กระปุกจด",
                            "Notifications are blocked — allow them in iPhone Settings → Notifications → PiggyNote")}</p>
                    }.into_any(),
                    Some(PushStatus::Install) => view! {
                        <p class="small">{tr(l, "บน iPhone ต้องเปิดแอปจากไอคอนบนหน้าจอโฮมก่อน (Safari → ปุ่มแชร์ → เพิ่มไปยังหน้าจอโฮม)",
                            "On iPhone, open the app from its Home Screen icon first (Safari → Share → Add to Home Screen)")}</p>
                    }.into_any(),
                    Some(PushStatus::Unsupported) => view! {
                        <p class="muted small">{tr(l, "เบราว์เซอร์นี้ยังไม่รองรับแจ้งเตือน", "This browser doesn't support notifications")}</p>
                    }.into_any(),
                }
            }}
        </div>
    }
}

/// เลือกเวลาแจ้งเตือนให้จด: "อัตโนมัติ" (เรียนรู้เอง) หรือชั่วโมงที่ต้องการ (เวลาไทย, ส่งตอนต้นชั่วโมง)
#[component]
fn RemindTime() -> impl IntoView {
    let st = use_app();
    let current = move || st.profile.with(|p| p.as_ref().and_then(|p| p.discipline.remind_hour));
    let on_change = move |e: leptos::ev::Event| {
        let v = event_target_value(&e);
        let hour = v.parse::<u8>().ok().filter(|h| discipline::REMIND_HOURS.contains(h));
        if hour == current() {
            return;
        }
        crate::smart::save_profile_change(st, move |p| p.discipline.remind_hour = hour, "ตั้งเวลาแจ้งเตือนแล้ว", "Reminder time saved");
    };
    view! {
        <label class="remind-time">
            <span>{move || tr(st.lang.get(), "เวลาแจ้งเตือน", "Reminder time")}</span>
            <select prop:value=move || current().map(|h| h.to_string()).unwrap_or_default() on:change=on_change>
                <option value="">{move || tr(st.lang.get(), "อัตโนมัติ (ตามเวลาที่มักจด)", "Auto (when you usually log)")}</option>
                {discipline::REMIND_HOURS.map(|h| view! {
                    <option value=h.to_string() selected=move || current() == Some(h)>{format!("{h:02}:00")}</option>
                }).collect_view()}
            </select>
        </label>
    }
}

/// การ์ด "จดให้เอง": ของประจำที่อนุญาตให้จดอัตโนมัติ (โชว์เฉพาะตอนมี) — แตะเลิกได้ทีละรายการ
#[component]
fn AutoLogCard() -> impl IntoView {
    let st = use_app();
    move || {
        let l = st.lang.get();
        let autos = st.profile.with(|p| p.as_ref().map(|p| p.discipline.auto_log.clone()).unwrap_or_default());
        if autos.is_empty() {
            return ().into_any();
        }
        let rows = autos.into_iter().map(|a| {
            let when = if a.weekend { tr(l, "วันหยุด", "days off") } else { tr(l, "วันทำงาน", "workdays") };
            let label = format!("{} {} · {when}", a.note, crate::i18n::money(a.amount));
            let key = a.key.clone();
            let stop = move |_| {
                let Some(mut p) = st.profile.get_untracked() else { return };
                p.discipline.auto_log.retain(|x| x.key != key);
                if !p.discipline.auto_no.contains(&key) {
                    p.discipline.auto_no.push(key.clone());
                }
                spawn_local(async move {
                    match api::save_profile(st, &p).await {
                        Ok(saved) => {
                            st.profile.set(Some(saved));
                            st.persist_cache();
                            st.notify(tr(st.lang.get_untracked(), "เลิกจดให้แล้ว", "Stopped"));
                        }
                        Err(e) => st.notify(e),
                    }
                });
            };
            view! {
                <li class="miss-row">
                    <span class="miss-name">{label}</span>
                    <button class="link small" on:click=stop>{tr(l, "เลิก", "Stop")}</button>
                </li>
            }
        }).collect_view();
        view! {
            <div class="card">
                <h3 class="hand">{tr(l, "น้องต่ายจดให้เอง", "Auto-logged regulars")}</h3>
                <p class="muted small">{tr(l, "จดอัตโนมัติตามเวลาประจำ · ลบได้ในหน้าแรก", "Auto-logged daily · delete on Home if skipped")}</p>
                <ul class="miss-list">{rows}</ul>
            </div>
        }.into_any()
    }
}

/// การ์ด "จำชื่อจากสลิป": ดูชื่อที่แอปจำไว้และกดลืมได้ทีละชื่อ
#[component]
fn PayeeMemoryCard() -> impl IntoView {
    let st = use_app();
    move || {
        let l = st.lang.get();
        let links = st.profile.with(|p| p.as_ref().map(|p| p.discipline.payees.clone()).unwrap_or_default());
        let items = st.txs.with(|txs| {
            let entries = txs.iter().map(|t| piggy_core::payee::Entry {
                id: &t.id,
                income: t.kind == piggy_core::Kind::Income,
                note: t.note.as_deref().unwrap_or(""),
                category: &t.category,
                date: t.date,
                amount: t.amount,
            });
            piggy_core::payee::summary(&links, entries)
        });
        let count = items.len();
        let empty = count == 0;
        let rows = items.into_iter().map(|m| {
            let label = match l {
                i18n::Lang::Th => format!("{} → {} ({} ครั้ง)", m.raw, m.note, m.times),
                i18n::Lang::En => format!("{} → {} ({}×)", m.raw, m.note, m.times),
            };
            let key = m.key;
            let forget = move |_| {
                let k = key.clone();
                crate::smart::save_profile_change(
                    st,
                    move |p| piggy_core::payee::forget(&mut p.discipline.payees, &k),
                    "ลืมชื่อนี้แล้ว",
                    "Forgotten",
                );
            };
            view! {
                <li class="miss-row">
                    <span class="miss-name">{label}</span>
                    <button class="link small" on:click=forget>{tr(l, "ลืม", "Forget")}</button>
                </li>
            }
        }).collect_view();
        view! {
            <details class="card fold-card">
                <summary class="fold-sum">
                    <span class="fold-title hand">{tr(l, "จำชื่อผู้รับจากสลิป", "Remembered slip payees")}</span>
                    {(count > 0).then(|| view! { <span class="chip">{count}</span> })}
                    <span class="fold-chev" aria-hidden="true">"▾"</span>
                </summary>
                <div class="fold-body">
                {if empty {
                    view! {
                        <p class="muted small">{tr(l, "ยังไม่มีชื่อที่จำไว้ ลองสแกนสลิป เปลี่ยนชื่อรายการ แล้วกดบันทึก ครั้งถัดไปแอปจะเติมชื่อและหมวดให้เมื่ออ่านเจอผู้รับเดิม", "No remembered names yet. Scan a slip, rename the entry, then save it. Next time the app recognises the payee, it fills in the name and category.")}</p>
                    }.into_any()
                } else {
                    view! {
                        <p class="muted small">{tr(l, "เวลาสแกนหรือส่งสลิปโอนให้ที่เดิม แอปจะเติมชื่อที่คุณใช้บ่อยที่สุดให้อัตโนมัติ (แก้ชื่อในประวัติก็อัปเดตตามเอง)", "When you scan or send a slip to the same payee, the app fills in your most-used name automatically (editing a note in History updates it too)")}</p>
                        <ul class="miss-list">{rows}</ul>
                    }.into_any()
                }}
                </div>
            </details>
        }.into_any()
    }
}

/// การ์ดลิงก์จดด่วน: เลือกหมวด + จำนวน → ได้ลิงก์ไปใส่ "คำสั่งลัด" หรือบุ๊กมาร์ก
#[component]
fn QuickLinkCard() -> impl IntoView {
    let st = use_app();
    let cat = RwSignal::new("drink".to_string());
    let amt = RwSignal::new(String::new());
    let link = move || {
        let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
        let a = parse_money(&amt.get()).filter(|v| *v > 0.0).map(|v| format!("&amt={v}")).unwrap_or_default();
        format!("{origin}/?add={}{a}", cat.get())
    };
    let copy = move |_| {
        let text = link();
        if let Some(w) = web_sys::window() {
            let _ = w.navigator().clipboard().write_text(&text);
        }
        st.notify(tr(st.lang.get_untracked(), "คัดลอกลิงก์แล้ว", "Link copied"));
    };
    view! {
        <details class="card quick-link">
            <summary class="hand">{move || tr(st.lang.get(), "ลิงก์จดด่วน (สำหรับคำสั่งลัด iPhone)", "Quick-add link (for iPhone Shortcuts)")}</summary>
            <p class="muted small">{move || tr(st.lang.get(),
                "เปิดลิงก์แล้วเติมหมวด (และจำนวนเงินถ้าใส่ไว้) ให้บนหน้าจด พร้อมแตะบันทึกทีเดียว",
                "Opening the link prefills the Add page (category and optional amount) for one-tap saving")}</p>
            <div class="two-col">
                <div>
                    <label>{move || tr(st.lang.get(), "หมวด", "Category")}</label>
                    <select on:change=move |e| cat.set(event_target_value(&e)) prop:value=move || cat.get()>
                        {move || {
                            let l = st.lang.get();
                            category::list(Kind::Expense).iter().map(|c| view! { <option value=c.id>{cat_name(l, c)}</option> }).collect_view()
                        }}
                    </select>
                </div>
                <div>
                    <label>{move || tr(st.lang.get(), "จำนวน (ไม่ใส่ก็ได้)", "Amount (optional)")}</label>
                    <div class="money-input"><span>"฿"</span>
                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="—"
                            prop:value=move || amt.get() on:input=move |e| amt.set(event_target_value(&e))/>
                    </div>
                </div>
            </div>
            <code class="link-box">{link}</code>
            <button class="btn" on:click=copy>{move || tr(st.lang.get(), "คัดลอกลิงก์", "Copy link")}</button>
            <ol class="small muted steps">
                <li>{move || tr(st.lang.get(), "เปิดแอป \"คำสั่งลัด\" → + → เพิ่มการกระทำ \"เปิด URL\" → วางลิงก์", "Open Shortcuts → + → add \"Open URLs\" → paste the link")}</li>
                <li>{move || tr(st.lang.get(), "ตั้งชื่อ เช่น \"กาแฟ 45\" แล้วเพิ่มไปยังหน้าจอโฮม หรือผูกกับ แตะด้านหลัง (ตั้งค่า → การช่วยการเข้าถึง → การสัมผัส)", "Name it (e.g. \"Coffee 45\") and add it to your Home Screen, or bind it to Back Tap")}</li>
                <li>{move || tr(st.lang.get(), "คำสั่งลัดจะเปิดใน Safari — ล็อกอินใน Safari ไว้ครั้งเดียวก็พอ", "Shortcuts open Safari — sign in there once")}</li>
            </ol>
        </details>
    }
}

/// การ์ดโปรไฟล์: รูป + ชื่อ — แตะรูปเพื่อเลือกรูปใหม่ (ย่อในเครื่องก่อน แล้วอัปโหลดไปเก็บบน Cloudflare)
#[component]
fn ProfileCard() -> impl IntoView {
    use wasm_bindgen::JsCast;
    let st = use_app();
    let busy = RwSignal::new(false);
    let pick = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let file = input.files().and_then(|f| f.get(0));
        input.set_value(""); // ล้างค่า จะได้เลือกไฟล์เดิมซ้ำได้
        let Some(file) = file else { return };
        busy.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            // ตัดจัตุรัสตรงกลาง ย่อเหลือ 320 พิกเซล (คมพอสำหรับจอมือถือ ไฟล์ราว 30 KB)
            match crate::img::square_jpeg(&file, 320.0, 0.85).await {
                Ok(image) => match api::upload_avatar(st, image).await {
                    Ok(_) => st.notify(tr(l, "เปลี่ยนรูปโปรไฟล์แล้ว", "Profile picture updated")),
                    Err(e) if e == "offline" => st.notify(tr(l, "ไม่มีเน็ต ลองใหม่อีกครั้งเมื่อออนไลน์", "You're offline — try again later")),
                    Err(e) => st.notify(e),
                },
                Err(_) => st.notify(tr(l, "เปิดรูปนี้ไม่ได้ ลองรูปอื่น", "Couldn't open that image — try another")),
            }
            busy.try_set(false);
        });
    };
    let remove = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::delete_avatar(st).await {
                Ok(_) => st.notify(tr(st.lang.get_untracked(), "ลบรูปแล้ว", "Picture removed")),
                Err(e) => st.notify(e),
            }
            busy.try_set(false);
        });
    };
    view! {
        <div class="card profile-card">
            <label class="avatar-pick" class:busy=move || busy.get()>
                <input type="file" accept="image/*" class="hidden-input" disabled=move || busy.get() on:change=pick/>
                <span class="avatar big">
                    {move || match st.avatar.get() {
                        Some(src) => view! { <img src=src alt=""/> }.into_any(),
                        None => if st.pack.get().is_pokemon() {
                            view! { <span inner_html=crate::pack::pokeball_svg(56)></span> }.into_any()
                        } else {
                            view! { <span inner_html=icons::svg("pig-happy", 60, "#ffc2d1")></span> }.into_any()
                        },
                    }}
                </span>
                <span class="avatar-badge" inner_html=move || icons::for_pack(st.pack.get(), "camera", 22, "#b5dcf7")></span>
            </label>
            <div class="profile-text">
                <b class="hand">{move || {
                    let l = st.lang.get();
                    st.profile.with(|p| p.as_ref().and_then(|p| p.nickname.clone())).unwrap_or_else(|| tr(l, "โปรไฟล์ของฉัน", "My profile").to_string())
                }}</b>
                <small class="muted">{move || if busy.get() {
                    tr(st.lang.get(), "กำลังบันทึก…", "Saving…")
                } else {
                    tr(st.lang.get(), "แตะรูปเพื่อเปลี่ยนรูปโปรไฟล์", "Tap the picture to change it")
                }}</small>
                <Show when=move || st.avatar.with(|a| a.is_some())>
                    <button class="link-btn" disabled=move || busy.get() on:click=remove>{move || tr(st.lang.get(), "ลบรูป", "Remove picture")}</button>
                </Show>
            </div>
        </div>
    }
}

/// การ์ด "เกี่ยวกับฉัน": ข้อมูลสั้นๆ ที่ช่วยให้สมองหมูทำนายได้ตั้งแต่วันแรกๆ — ทุกช่องไม่บังคับ บันทึกทันทีที่เลือก
#[component]
fn AboutCard() -> impl IntoView {
    let st = use_app();
    let about = move || st.profile.with(|p| p.as_ref().map(|p| p.discipline.about.clone()).unwrap_or_default());
    let income = RwSignal::new(about().monthly_income.map(fmt_money_input).unwrap_or_default());
    // ปุ่มตัวเลือกหนึ่งแถว: กดซ้ำที่อันเดิม = ยกเลิกการเลือก
    let choice = move |options: &'static [(&'static str, &'static str, &'static str)], is_job: bool| {
        options.iter().map(|(id, th, en)| {
            let id = *id;
            let on = move || { let a = about(); (if is_job { a.occupation } else { a.living }).as_deref() == Some(id) };
            view! {
                <button class="chip" class:on=on on:click=move |_| {
                    let was = on();
                    st.update_discipline(move |d| {
                        let slot = if is_job { &mut d.about.occupation } else { &mut d.about.living };
                        *slot = (!was).then(|| id.to_string());
                    });
                }>{move || tr(st.lang.get(), th, en)}</button>
            }
        }).collect_view()
    };
    let save_income = move |_| {
        let l = st.lang.get_untracked();
        let raw = income.get_untracked();
        let v = if raw.trim().is_empty() { None } else {
            match parse_money(&raw).filter(|v| *v > 0.0 && *v <= 100_000_000.0) {
                Some(v) => Some(v),
                None => { st.notify(tr(l, "จำนวนเงินไม่ถูกต้อง", "Invalid amount")); return; }
            }
        };
        st.update_discipline(move |d| d.about.monthly_income = v);
        st.notify(tr(l, "บันทึกแล้ว", "Saved"));
    };
    view! {
        <details class="card about-card fold-card">
            <summary class="fold-sum">
                <span class="fold-title hand">{move || tr(st.lang.get(), "เกี่ยวกับฉัน", "About me")}</span>
                <span class="fold-chev" aria-hidden="true">"▾"</span>
            </summary>
            <div class="fold-body">
            <p class="muted small">{move || tr(st.lang.get(),
                "ไม่บังคับ · ช่วยให้คำทำนายแม่นขึ้น",
                "Optional · improves early forecasts")}</p>
            <label>{move || tr(st.lang.get(), "ตอนนี้ฉัน", "Right now I'm")}</label>
            <div class="chips">{choice(&[("student", "เรียนอยู่", "A student"), ("employee", "ทำงานประจำ", "Employed"), ("freelance", "ฟรีแลนซ์", "Freelance"), ("other", "อื่นๆ", "Other")], true)}</div>
            <label>{move || tr(st.lang.get(), "ที่อยู่", "I live")}</label>
            <div class="chips">{choice(&[("dorm", "หอ / เช่า", "Renting"), ("family", "กับครอบครัว", "With family"), ("own", "บ้านตัวเอง", "My own place")], false)}</div>
            <label>{move || tr(st.lang.get(), "รายรับต่อเดือนโดยประมาณ", "Approx. monthly income")}</label>
            <div class="row">
                <div class="money-input grow"><span>"฿"</span>
                    <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="—"
                        prop:value=move || income.get() on:input=move |e| income.set(event_target_value(&e))/>
                </div>
                <button class="btn inline" on:click=save_income>{move || tr(st.lang.get(), "บันทึก", "Save")}</button>
            </div>
            </div>
        </details>
    }
}

/// เลือกชุดตัวอักษร: แต่ละปุ่มโชว์ตัวอย่างด้วยฟอนต์ของชุดนั้นจริง (กดแล้วเปลี่ยนทั้งแอปทันที)
#[component]
fn FontPicker() -> impl IntoView {
    let st = use_app();
    crate::fonts::load_previews();
    view! {
        <div class="font-list" role="radiogroup">
            {crate::fonts::SETS
                .iter()
                .map(|f| {
                    let key = f.key;
                    view! {
                        <button type="button" role="radio" class=format!("font-opt fo-{key}")
                            class:on=move || st.font.get() == key aria-checked=move || (st.font.get() == key).to_string()
                            on:click=move |_| st.set_font(key)>
                            <span class="fo-name">{move || tr(st.lang.get(), f.th, f.en)}</span>
                            <span class="fo-sample">{crate::fonts::SAMPLE_WORD}" "<span class="fo-amt">{crate::fonts::SAMPLE_AMT}</span></span>
                            <span class="fo-note">{move || tr(st.lang.get(), f.note_th, f.note_en)}</span>
                            <span class="fo-check" aria-hidden="true">"✓"</span>
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// เลือกตัวอักษรภาษาอังกฤษ (แยกจากชุดภาษาไทย): ตัวอย่างโชว์ด้วยฟอนต์นั้นจริง
#[component]
fn EnFontPicker() -> impl IntoView {
    let st = use_app();
    crate::fonts::load_en_previews();
    view! {
        <div class="font-list" role="radiogroup">
            {crate::fonts::EN_SETS
                .iter()
                .map(|f| {
                    let key = f.key;
                    view! {
                        <button type="button" role="radio" class=format!("font-opt fe-{key}")
                            class:on=move || st.font_en.get() == key aria-checked=move || (st.font_en.get() == key).to_string()
                            on:click=move |_| st.set_font_en(key)>
                            <span class="fo-name">{move || tr(st.lang.get(), f.th, f.en)}</span>
                            <span class="fo-sample">{crate::fonts::EN_SAMPLE_WORD}" "<span class="fo-amt">{crate::fonts::EN_SAMPLE_AMT}</span></span>
                            <span class="fo-note">{move || tr(st.lang.get(), f.note_th, f.note_en)}</span>
                            <span class="fo-check" aria-hidden="true">"✓"</span>
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// ตั้งค่าผู้ช่วย AI Agent: ระดับความอัตโนมัติ (opt-in), ความจำกฎการเงินระยะยาว, และประวัติพร้อมปุ่มย้อนกลับ
#[component]
fn AgentSettingsCard() -> impl IntoView {
    let st = use_app();
    let initial_cap = st.profile.with_untracked(|p| {
        p.as_ref()
            .map(|x| fmt_money_input(x.discipline.agent.auto_max_baht))
            .unwrap_or_else(|| fmt_money_input(discipline::DEFAULT_AUTO_MAX_BAHT))
    });
    let cap_txt = RwSignal::new(initial_cap);
    let new_rule = RwSignal::new(String::new());
    let new_kind = RwSignal::new("preference".to_string());
    let undoing_id = RwSignal::new(Option::<String>::None);

    let save_cap = move |_| {
        let l = st.lang.get_untracked();
        let Some(val) = parse_money(&cap_txt.get_untracked())
            .filter(|v| (discipline::MIN_AUTO_MAX_BAHT..=discipline::MAX_AUTO_MAX_BAHT).contains(v))
        else {
            st.notify(tr(l, "เพดานต้องอยู่ระหว่าง ฿10 – ฿5,000", "Cap must be between ฿10 and ฿5,000"));
            return;
        };
        let rounded = cash::baht(cash::satang(val));
        cap_txt.set(fmt_money_input(rounded));
        st.update_discipline(move |d| d.agent.auto_max_baht = rounded);
        st.notify(tr(l, "บันทึกเพดานอัตโนมัติแล้ว", "Auto-log cap saved"));
    };

    let add_memory = move |_| {
        let l = st.lang.get_untracked();
        let text: String = new_rule.get_untracked().trim().chars().filter(|c| !c.is_control()).take(discipline::MAX_MEMORY_LEN).collect();
        if text.is_empty() {
            return;
        }
        let kind = match new_kind.get_untracked().as_str() {
            "constraint" => discipline::MemoryKind::Constraint,
            "goal" => discipline::MemoryKind::Goal,
            _ => discipline::MemoryKind::Preference,
        };
        let today = st.today.get_untracked();
        let norm = text.to_lowercase();
        st.update_discipline(move |d| {
            d.memories.retain(|m| m.text.trim().to_lowercase() != norm);
            d.memories.push(discipline::MemoryRule {
                id: super::new_id(),
                text,
                kind,
                created: Some(today),
            });
            let extra = d.memories.len().saturating_sub(discipline::MAX_MEMORIES);
            if extra > 0 {
                d.memories.drain(..extra);
            }
        });
        new_rule.set(String::new());
        st.notify(tr(l, "จำกฎการเงินนี้ไว้ให้แล้ว", "Financial rule saved"));
    };

    view! {
        <details class="card fold-card">
            <summary class="fold-sum">
                <span class="fold-title hand">{move || tr(st.lang.get(), "ผู้ช่วย AI Agent", "AI Financial Agent")}</span>
                <span class="fold-chev" aria-hidden="true">"▾"</span>
            </summary>
            <div class="fold-body">
            <p class="muted small">{move || tr(st.lang.get(),
                "ควบคุมว่าให้ผู้ช่วยเตือนเชิงรุก จดอัตโนมัติแค่ไหน จำกฎอะไรบ้าง และย้อนกลับสิ่งที่ AI ทำได้ทุกเมื่อ",
                "Control proactive alerts, opt-in auto-logging, long-term memory rules, and undo any agent action"
            )}</p>

            // 1) การ์ดเตือนเชิงรุก (Proactive Triggers)
            <label class="check">
                <input type="checkbox"
                    prop:checked=move || st.profile.with(|p| p.as_ref().map(|x| x.discipline.agent.proactive).unwrap_or(true))
                    on:change=move |e| {
                        let on = event_target_checked(&e);
                        st.update_discipline(move |d| d.agent.proactive = on);
                    }/>
                {move || tr(st.lang.get(), "การ์ดเตือนเชิงรุกบนหน้าแรก (บิลใกล้ขาดมือ / วันเงินออก / รายการซ้ำ)", "Proactive Home cards (Cash-Cliff / Payday / Watchdog)")}
            </label>

            // 1b) Living AI — ความมีชีวิตชีวาของทีม AI เบื้องหลัง
            <label>{move || tr(st.lang.get(), "ความมีชีวิตชีวาของทีม AI เบื้องหลัง", "Background AI liveliness")}</label>
            <div class="seg">
                {[
                    (discipline::LivingLevel::Quiet, "เงียบ", "Quiet"),
                    (discipline::LivingLevel::Balanced, "พอดี (แนะนำ)", "Balanced"),
                    (discipline::LivingLevel::Bestie, "เพื่อนซี้ ✨", "Bestie ✨"),
                ].into_iter().map(|(lvl, th, en)| {
                    view! {
                        <button type="button"
                            class:on=move || st.profile.with(|p| p.as_ref().map(|x| x.discipline.agent.living).unwrap_or_default()) == lvl
                            on:click=move |_| {
                                st.update_discipline(move |d| d.agent.living = lvl);
                                if lvl != discipline::LivingLevel::Quiet {
                                    spawn_local(api::sync_living_pulse(st));
                                }
                            }>
                            {move || tr(st.lang.get(), th, en)}
                        </button>
                    }
                }).collect_view()}
            </div>
            <p class="muted small">{move || {
                let l = st.lang.get();
                match st.profile.with(|p| p.as_ref().map(|x| x.discipline.agent.living).unwrap_or_default()) {
                    discipline::LivingLevel::Quiet => tr(l,
                        "เงียบ: ซ่อนการ์ดทักทายประจำวันและทักหลังจด เหลือไว้เฉพาะเตือนเรื่องด่วน (บิล/นัดคืน/เงินขาดมือ)",
                        "Quiet: hides daily check-ins & reactions; keeps only urgent bill/loan/cash-cliff alerts"
                    ),
                    discipline::LivingLevel::Balanced => tr(l,
                        "พอดี: ทักเช้า-ค่ำ + ทักทันทีหลังจดเมื่อมีจังหวะสำคัญ + เรียนรู้ความจำอัตโนมัติ (หยุดรบกวน 00:00–06:00)",
                        "Balanced: morning & evening check-ins, instant reactions on key entries, weekly auto-memory (quiet 00:00–06:00)"
                    ),
                    discipline::LivingLevel::Bestie => tr(l,
                        "เพื่อนซี้: ทักเช้า-บ่าย-ค่ำ + ขัดเกลาคำพูดด้วย AI ให้มีชีวิตชีวา + ส่งแจ้งเตือนทันทีเมื่อเกินงบหรือเงินก้อนใหญ่เข้า",
                        "Bestie: morning/afternoon/evening check-ins, AI-polished voice, and instant push on budget crosses or paydays"
                    ),
                }
            }}</p>

            // 2) Autonomy Tier (opt-in)
            <label>{move || tr(st.lang.get(), "ระดับความอัตโนมัติ", "Autonomy level")}</label>
            <div class="seg">
                {[
                    (discipline::AutonomyTier::ConfirmAll, "ยืนยันทุกครั้ง (แนะนำ)", "Confirm all (default)"),
                    (discipline::AutonomyTier::AutoSafe, "⚡ จดอัตโนมัติยอดเล็ก", "⚡ Auto-safe (opt-in)"),
                ].into_iter().map(|(tier, th, en)| {
                    view! {
                        <button type="button"
                            class:on=move || st.profile.with(|p| p.as_ref().map(|x| x.discipline.agent.tier).unwrap_or_default()) == tier
                            on:click=move |_| st.update_discipline(move |d| d.agent.tier = tier)>
                            {move || tr(st.lang.get(), th, en)}
                        </button>
                    }
                }).collect_view()}
            </div>
            <Show when=move || st.profile.with(|p| p.as_ref().map(|x| x.discipline.agent.tier).unwrap_or_default()) == discipline::AutonomyTier::AutoSafe>
                <div class="row" style="margin-top:8px">
                    <div class="money-input" style="flex:1">
                        <span>"฿"</span>
                        <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="100"
                            prop:value=move || cap_txt.get()
                            on:input=move |e| cap_txt.set(event_target_value(&e))/>
                    </div>
                    <button type="button" class="btn small" on:click=save_cap>
                        {move || tr(st.lang.get(), "ตั้งเพดาน", "Save cap")}
                    </button>
                </div>
                <p class="muted small">{move || tr(st.lang.get(),
                    "เฉพาะสลิปผู้รับเดิมหรือกิจวัตรประจำที่ไม่ซ้ำ ยอดไม่เกินเพดานนี้ (฿10–฿5,000) · งานลบ/แก้/ยืม/ปรับยอดยังต้องกดยืนยันทุกครั้ง และกดย้อนกลับได้ใน 1 แตะ",
                    "Applies only to high-confidence repeat slips & routines up to this cap (฿10–฿5,000). Deletes, edits, loans & balance overrides always require confirmation, and every action can be undone."
                )}</p>
            </Show>

            // 3) Structured Financial Memory
            <h4 class="hand" style="margin-top:16px">{move || tr(st.lang.get(), "🧠 ความจำกฎการเงินระยะยาว", "🧠 Long-term financial memory")}</h4>
            <p class="muted small">{move || tr(st.lang.get(),
                "แม่หมอเหมียวจะจำกฎเหล่านี้ไว้ทุกครั้งที่คุย (เพิ่มผ่านแชตหรือตรงนี้ได้ สูงสุด 20 ข้อ)",
                "Madam Meow respects these rules in every chat (add via chat or here, up to 20)"
            )}</p>
            {move || {
                let l = st.lang.get();
                let mems = st.profile.with(|p| p.as_ref().map(|x| x.discipline.memories.clone()).unwrap_or_default());
                if mems.is_empty() {
                    view! { <p class="muted small">{tr(l, "ยังไม่มีกฎที่บันทึกไว้ เช่น \"ห้ามแตะเงินฉุกเฉิน 5,000\"", "No saved rules yet — e.g. \"Never touch ฿5,000 emergency fund\"")}</p> }.into_any()
                } else {
                    view! {
                        <div class="memory-list">
                            {mems.into_iter().map(|m| {
                                let id = m.id.clone();
                                let badge = match m.kind {
                                    discipline::MemoryKind::Constraint => tr(l, "ข้อห้าม", "Rule"),
                                    discipline::MemoryKind::Goal => tr(l, "เป้าหมาย", "Goal"),
                                    discipline::MemoryKind::Preference => tr(l, "ความชอบ", "Pref"),
                                };
                                view! {
                                    <div class="memory-item">
                                        <span class="chip">{badge}</span>
                                        <span class="memory-text">{m.text}</span>
                                        <button type="button" class="link small" on:click=move |_| {
                                            let del_id = id.clone();
                                            st.update_discipline(move |d| d.memories.retain(|x| x.id != del_id));
                                        }>{tr(l, "ลบ", "Remove")}</button>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }
            }}
            <div class="memory-add">
                <select prop:value=move || new_kind.get() on:change=move |e| new_kind.set(event_target_value(&e))>
                    <option value="preference">{move || tr(st.lang.get(), "ความชอบ", "Preference")}</option>
                    <option value="constraint">{move || tr(st.lang.get(), "ข้อห้าม", "Constraint")}</option>
                    <option value="goal">{move || tr(st.lang.get(), "เป้าหมาย", "Goal")}</option>
                </select>
                <input type="text" maxlength="120"
                    placeholder=move || tr(st.lang.get(), "เช่น ห้ามแตะเงินฉุกเฉิน 5,000", "e.g. Never touch emergency fund")
                    prop:value=move || new_rule.get()
                    on:input=move |e| new_rule.set(event_target_value(&e))/>
                <button type="button" class="btn small" on:click=add_memory>
                    {move || tr(st.lang.get(), "เพิ่ม", "Add")}
                </button>
            </div>

            // 4) Agent Activity & Undo Log
            <h4 class="hand" style="margin-top:16px">{move || tr(st.lang.get(), "📜 ประวัติการทำงานของ AI (ย้อนกลับได้)", "📜 Agent activity & undo log")}</h4>
            {move || {
                crate::agent_log::track_version();
                let l = st.lang.get();
                let uid = crate::agent_log::account_id(st);
                let entries: Vec<_> = crate::agent_log::list_log(&uid).into_iter().take(12).collect();
                if entries.is_empty() {
                    view! { <p class="muted small">{tr(l, "ยังไม่มีประวัติงานที่ AI ทำให้บนเครื่องนี้", "No agent activity recorded on this device yet")}</p> }.into_any()
                } else {
                    view! {
                        <div class="agent-log-list">
                            {entries.into_iter().map(|e| {
                                let src = match e.source {
                                    crate::agent_log::AgentSource::Chat => tr(l, "💬 แชต", "💬 Chat"),
                                    crate::agent_log::AgentSource::Proactive => tr(l, "🔔 เชิงรุก", "🔔 Alert"),
                                    crate::agent_log::AgentSource::Autopilot => tr(l, "⚡ อัตโนมัติ", "⚡ Auto"),
                                };
                                let can_undo = !e.undone && e.undo.is_some();
                                let eid = e.id.clone();
                                let eid_check = e.id.clone();
                                view! {
                                    <div class="agent-log-item" class:undone=e.undone>
                                        <span class="chip">{src}</span>
                                        <span class="al-text">{e.summary}</span>
                                        {if e.undone {
                                            view! { <span class="muted small">{tr(l, "ย้อนกลับแล้ว", "Undone")}</span> }.into_any()
                                        } else if can_undo {
                                            view! {
                                                <button type="button" class="link small"
                                                    disabled=move || undoing_id.get().as_deref() == Some(eid_check.as_str())
                                                    on:click=move |_| {
                                                        let id = eid.clone();
                                                        undoing_id.set(Some(id.clone()));
                                                        spawn_local(async move {
                                                            match crate::agent_log::undo_entry(st, &id).await {
                                                                Ok(m) => st.notify(m),
                                                                Err(err) => st.notify(err),
                                                            }
                                                            undoing_id.try_set(None);
                                                        });
                                                    }>
                                                    {tr(l, "↩ ย้อนกลับ", "↩ Undo")}
                                                </button>
                                            }.into_any()
                                        } else {
                                            view! { <span class="muted small">"✓"</span> }.into_any()
                                        }}
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }
            }}
            </div>
        </details>
    }
}

#[derive(serde::Deserialize)]
struct BackupFile {
    app: String,
    format: u32,
    #[serde(default)]
    profile: Option<Profile>,
    #[serde(default)]
    transactions: Vec<Tx>,
    #[serde(default)]
    recurring: Vec<Recurring>,
    #[serde(default)]
    loans: Vec<Loan>,
}

#[derive(Clone, Debug, PartialEq)]
struct RestorePlan {
    profile: Option<Profile>,
    txs: Vec<NewTx>,
    recurring: Vec<NewRecurring>,
    loans: Vec<(NewLoan, Option<LoanUpdate>)>,
    skipped_dups: usize,
    skipped_invalid: usize,
}

impl RestorePlan {
    fn is_empty(&self) -> bool {
        self.profile.is_none() && self.txs.is_empty() && self.recurring.is_empty() && self.loans.is_empty()
    }
}

fn norm_note(n: Option<&str>) -> String {
    n.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("").to_string()
}

fn parse_and_plan_restore(
    json: &str,
    existing_txs: &[Tx],
    existing_recs: &[Recurring],
    existing_loans: &[Loan],
) -> Result<RestorePlan, &'static str> {
    let backup: BackupFile = serde_json::from_str(json).map_err(|_| "invalid json")?;
    if backup.app != "piggynote" || backup.format != 1 {
        return Err("unsupported format");
    }
    if backup.transactions.len() > 10_000 || backup.recurring.len() > 200 || backup.loans.len() > 500 {
        return Err("too many items");
    }
    let profile = match backup.profile {
        Some(p) => {
            model::validate_profile(&p)?;
            Some(p)
        }
        None => None,
    };

    let mut avail_tx: HashMap<(Kind, i64, String, NaiveDate, String), usize> = HashMap::new();
    for t in existing_txs {
        let key = (t.kind, cash::satang(t.amount), t.category.clone(), t.date, norm_note(t.note.as_deref()));
        *avail_tx.entry(key).or_default() += 1;
    }
    let mut avail_rec: HashMap<(Kind, String, i64, u32), usize> = HashMap::new();
    for r in existing_recs {
        let key = (r.kind, r.name.trim().to_lowercase(), cash::satang(r.amount), r.day);
        *avail_rec.entry(key).or_default() += 1;
    }
    let mut avail_loan: HashMap<(bool, String, i64, NaiveDate), usize> = HashMap::new();
    for l in existing_loans {
        let key = (l.direction == LoanDir::Borrow, l.person.trim().to_lowercase(), cash::satang(l.amount), l.date);
        *avail_loan.entry(key).or_default() += 1;
    }

    let mut txs = Vec::new();
    let mut recurring = Vec::new();
    let mut loans = Vec::new();
    let mut skipped_dups = 0usize;
    let mut skipped_invalid = 0usize;

    for t in backup.transactions {
        let amt = (t.amount * 100.0).round() / 100.0;
        let note = t.note.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let new_tx = NewTx { kind: t.kind, amount: amt, category: t.category, note, date: t.date };
        if model::validate_new_tx(&new_tx).is_err() {
            skipped_invalid += 1;
            continue;
        }
        let key = (new_tx.kind, cash::satang(new_tx.amount), new_tx.category.clone(), new_tx.date, norm_note(new_tx.note.as_deref()));
        if let Some(cnt) = avail_tx.get_mut(&key).filter(|c| **c > 0) {
            *cnt -= 1;
            skipped_dups += 1;
            continue;
        }
        txs.push(new_tx);
    }

    for r in backup.recurring {
        let amt = (r.amount * 100.0).round() / 100.0;
        let new_rec = NewRecurring { kind: r.kind, name: r.name.trim().to_string(), amount: amt, day: r.day, category: r.category, start_date: r.start_date };
        if model::validate_recurring(&new_rec).is_err() {
            skipped_invalid += 1;
            continue;
        }
        let key = (new_rec.kind, new_rec.name.to_lowercase(), cash::satang(new_rec.amount), new_rec.day);
        if let Some(cnt) = avail_rec.get_mut(&key).filter(|c| **c > 0) {
            *cnt -= 1;
            skipped_dups += 1;
            continue;
        }
        recurring.push(new_rec);
    }

    for l in backup.loans {
        let amt = (l.amount * 100.0).round() / 100.0;
        let note = l.note.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let new_loan = NewLoan { direction: l.direction, person: l.person.trim().to_string(), amount: amt, date: l.date, due_date: l.due_date, note };
        if model::validate_loan(&new_loan).is_err() {
            skipped_invalid += 1;
            continue;
        }
        let key = (new_loan.direction == LoanDir::Borrow, new_loan.person.to_lowercase(), cash::satang(new_loan.amount), new_loan.date);
        if let Some(cnt) = avail_loan.get_mut(&key).filter(|c| **c > 0) {
            *cnt -= 1;
            skipped_dups += 1;
            continue;
        }
        let paid = if l.paid.is_finite() { ((l.paid * 100.0).round() / 100.0).clamp(0.0, new_loan.amount) } else { 0.0 };
        let settled = l.settled || paid >= new_loan.amount - 0.005;
        let upd = (paid > 0.0 || settled).then_some(LoanUpdate { paid: if settled { new_loan.amount } else { paid }, settled });
        loans.push((new_loan, upd));
    }

    Ok(RestorePlan { profile, txs, recurring, loans, skipped_dups, skipped_invalid })
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn rejects_wrong_app_or_version() {
        assert!(parse_and_plan_restore(r#"{"app":"other","format":1}"#, &[], &[], &[]).is_err());
        assert!(parse_and_plan_restore(r#"{"app":"piggynote","format":2}"#, &[], &[], &[]).is_err());
        assert!(parse_and_plan_restore("{bad", &[], &[], &[]).is_err());
    }

    #[test]
    fn plans_restore_with_multicount_dedup_and_validation() {
        let existing_txs = vec![Tx {
            id: "e1".into(),
            kind: Kind::Expense,
            amount: 50.0,
            category: "drink".into(),
            note: Some("กาแฟ".into()),
            date: d("2026-11-10"),
            created_at: None,
            source_key: None,
        }];
        let backup = serde_json::json!({
            "app": "piggynote",
            "format": 1,
            "profile": { "start_balance": 1200.0, "lang": "th" },
            "transactions": [
                { "id": "1", "kind": "expense", "amount": 50.0, "category": "drink", "note": " กาแฟ ", "date": "2026-11-10" },
                { "id": "2", "kind": "expense", "amount": 50.0, "category": "drink", "note": "กาแฟ", "date": "2026-11-10" },
                { "id": "3", "kind": "expense", "amount": -5.0, "category": "food", "date": "2026-11-10" }
            ],
            "recurring": [
                { "id": "r1", "kind": "income", "name": "เงินเดือน", "amount": 20000.0, "day": 25, "category": "salary", "start_date": "2026-11-01", "active": true }
            ],
            "loans": [
                { "id": "l1", "direction": "lend", "person": "บอน", "amount": 300.0, "paid": 100.0, "date": "2026-11-05", "settled": false }
            ]
        })
        .to_string();
        let plan = parse_and_plan_restore(&backup, &existing_txs, &[], &[]).unwrap();
        assert!(plan.profile.is_some());
        assert_eq!(plan.txs.len(), 1); // first coffee deduped, second identical coffee kept!
        assert_eq!(plan.recurring.len(), 1);
        assert_eq!(plan.loans.len(), 1);
        assert_eq!(plan.loans[0].1, Some(LoanUpdate { paid: 100.0, settled: false }));
        assert_eq!(plan.skipped_dups, 1);
        assert_eq!(plan.skipped_invalid, 1);
    }
}
