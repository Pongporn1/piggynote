//! หน้าตั้งค่า: แก้ยอดเงิน, วันเป้าหมาย, งบต่อวัน, ชื่อเล่น, ภาษา, ส่งออก CSV, ออกจากระบบ, ลบข้อมูล

use super::cat_name;
use crate::api;
use crate::bridge::{self, PushStatus};
use crate::app::LangSwitch;
use crate::i18n::{self, tr};
use crate::icons;
use crate::state::{use_app, Modal, Theme};
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::{budget, category, discipline, plan};
use piggy_core::{Kind, Profile};

#[component]
pub fn SettingsPage() -> impl IntoView {
    let st = use_app();
    let p = st.profile.get_untracked().unwrap_or_default();
    let fmt_num = |v: f64| if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.2}") };

    // ค่าเริ่มต้นของฟอร์ม = ค่าปัจจุบัน
    let loans_now = st.loans.get_untracked();
    let balance = RwSignal::new(fmt_num(
        budget::balance(&p, &st.txs.get_untracked()) + plan::loans_cash_effect(&loans_now) - discipline::savings_total(&p.discipline),
    ));
    let reminders = RwSignal::new(p.email_reminders.unwrap_or(true));
    let goal = RwSignal::new(p.goal_date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default());
    let daily = RwSignal::new(p.daily_budget.map(fmt_num).unwrap_or_default());
    let nick = RwSignal::new(p.nickname.clone().unwrap_or_default());
    let saving = RwSignal::new(false);

    let save = move |_| {
        let l = st.lang.get_untracked();
        let Ok(b) = balance.get_untracked().replace(',', "").parse::<f64>() else {
            st.notify(tr(l, "ยอดเงินไม่ถูกต้อง", "Invalid balance"));
            return;
        };
        let daily_v = daily.get_untracked().trim().to_string();
        let daily_budget = if daily_v.is_empty() {
            None
        } else {
            match daily_v.parse::<f64>() {
                Ok(v) if v > 0.0 => Some(v),
                _ => {
                    st.notify(tr(l, "งบต่อวันไม่ถูกต้อง", "Invalid daily budget"));
                    return;
                }
            }
        };
        // ใช้ข้อมูลวินัยล่าสุด (อาจเปลี่ยนไปหลังเปิดหน้านี้)
        let current = st.profile.get_untracked().unwrap_or_default();
        let p = Profile {
            // เงินในมือ = ยอดตั้งต้น + รายรับ − รายจ่าย + ผลของยืม/ให้ยืม → ย้อนหายอดตั้งต้น
            start_balance: budget::start_balance_for(
                b - plan::loans_cash_effect(&st.loans.get_untracked()) + discipline::savings_total(&current.discipline),
                &st.txs.get_untracked(),
            ),
            goal_date: NaiveDate::parse_from_str(&goal.get_untracked(), "%Y-%m-%d").ok(),
            daily_budget,
            nickname: Some(nick.get_untracked().trim().to_string()).filter(|s| !s.is_empty()),
            lang: Some(l.code().to_string()),
            email_reminders: Some(reminders.get_untracked()),
            discipline: current.discipline.clone(),
        };
        saving.set(true);
        spawn_local(async move {
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    st.notify(tr(st.lang.get_untracked(), "บันทึกแล้ว", "Saved"));
                }
                Err(e) => st.notify(e),
            }
            saving.set(false);
        });
    };

    // เปลี่ยนภาษาแล้วบันทึกลงบัญชีด้วย (เครื่องอื่นจะเป็นภาษาเดียวกัน)
    Effect::new(move |prev: Option<i18n::Lang>| {
        let l = st.lang.get();
        if prev.is_some() && prev != Some(l) {
            if let Some(mut p) = st.profile.get_untracked() {
                p.lang = Some(l.code().to_string());
                spawn_local(async move {
                    if let Ok(saved) = api::save_profile(st, &p).await {
                        st.profile.set(Some(saved));
                        st.persist_cache();
                    }
                });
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

    let email = move || st.session.with(|s| s.as_ref().and_then(|s| s.email.clone())).unwrap_or_default();

    view! {
        <div class="card tape">
            <h3 class="hand">{move || tr(st.lang.get(), "เงินและเป้าหมาย", "Money & goal")}</h3>
            <label>{move || tr(st.lang.get(), "ตอนนี้มีเงินเท่าไหร่", "Current balance")}</label>
            <div class="money-input">
                <span>"฿"</span>
                <input type="number" inputmode="decimal" prop:value=move || balance.get() on:input=move |e| balance.set(event_target_value(&e))/>
            </div>
            <p class="muted small">{move || tr(st.lang.get(), "แก้ตรงนี้ได้ถ้าเงินจริงไม่ตรงกับในแอป ประวัติเดิมยังอยู่ครบ",
                "Fix this if it doesn't match your real money. History is kept.")}</p>

            <label>{move || tr(st.lang.get(), "อยากให้เงินพอใช้ถึงวันที่", "Make my money last until")}</label>
            <div class="row">
                <input type="date" prop:value=move || goal.get() on:input=move |e| goal.set(event_target_value(&e))/>
                <button class="icon-btn" on:click=move |_| goal.set(String::new()) inner_html=icons::svg("close", 20, "#fff")></button>
            </div>

            <label>{move || tr(st.lang.get(), "งบต่อวัน (ไม่ใส่ = คิดจากวันเป้าหมาย)", "Daily budget (empty = from goal date)")}</label>
            <div class="money-input">
                <span>"฿"</span>
                <input type="number" inputmode="decimal" placeholder="—" prop:value=move || daily.get() on:input=move |e| daily.set(event_target_value(&e))/>
            </div>

            <label class="check">
                <input type="checkbox" prop:checked=move || reminders.get() on:change=move |e| reminders.set(event_target_checked(&e))/>
                {move || tr(st.lang.get(), "ส่งอีเมลเตือนเมื่อใกล้ถึงวันนัดคืนเงิน", "Email me when a loan is due soon")}
            </label>

            <label>{move || tr(st.lang.get(), "ชื่อเล่น", "Nickname")}</label>
            <input type="text" maxlength="30" prop:value=move || nick.get() on:input=move |e| nick.set(event_target_value(&e))/>

            <button class="btn primary big" disabled=move || saving.get() on:click=save>
                {move || tr(st.lang.get(), "บันทึก", "Save")}
            </button>
        </div>

        <div class="card">
            <h3 class="hand">{move || tr(st.lang.get(), "ภาษา", "Language")}</h3>
            <LangSwitch/>
            <h3 class="hand theme-head">{move || tr(st.lang.get(), "ธีม", "Theme")}</h3>
            <div class="seg">
                {[(Theme::Auto, "ตามเครื่อง", "System"), (Theme::Light, "สว่าง", "Light"), (Theme::Dark, "มืด", "Dark")]
                    .into_iter()
                    .map(|(t, th, en)| view! {
                        <button class:on=move || st.theme.get() == t on:click=move |_| st.set_theme(t)>
                            {move || tr(st.lang.get(), th, en)}
                        </button>
                    })
                    .collect_view()}
            </div>
        </div>

        <PushCard/>
        <QuickLinkCard/>

        <div class="card">
            <h3 class="hand">{move || tr(st.lang.get(), "ข้อมูลของฉัน", "My data")}</h3>
            <p class="muted small">{move || format!("{} {}", tr(st.lang.get(), "บัญชี:", "Account:"), email())}</p>
            <button class="btn" on:click=export>{move || tr(st.lang.get(), "สำรองข้อมูล / ส่งออก CSV (เปิดใน Excel ได้)", "Back up / export CSV (opens in Excel)")}</button>
            <p class="muted small">{move || tr(st.lang.get(), "ข้อมูลเก็บบนเซิร์ฟเวอร์อยู่แล้ว ปุ่มนี้ไว้เก็บสำเนาเองเผื่อไว้ แนะนำเดือนละครั้ง",
                "Your data already lives on the server — this keeps your own copy. Once a month is plenty.")}</p>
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
        status.set(Some(bridge::push_status().await));
        key.set(Some(api::push_key().await.unwrap_or_default()));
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
                        status.set(Some(PushStatus::On));
                        // ส่งทดสอบทันที ให้เห็นว่าใช้ได้จริง
                        if api::push_test(st).await.unwrap_or(0) == 0 {
                            st.notify(tr(l, "เปิดแล้ว แต่ส่งทดสอบไม่ถึง ลองกด 'ทดสอบ' อีกครั้ง", "On, but the test didn't arrive — try 'Test' again"));
                        }
                    }
                    Err(e) => st.notify(e),
                },
                Err(e) if e == "denied" => status.set(Some(PushStatus::Denied)),
                Err(e) if e == "dismissed" => {}
                Err(e) => st.notify(e),
            }
            busy.set(false);
        });
    };
    let disable = move |_| {
        busy.set(true);
        spawn_local(async move {
            if let Some(ep) = bridge::push_disable().await {
                let _ = api::push_unsubscribe(st, &ep).await;
            }
            status.set(Some(PushStatus::Off));
            busy.set(false);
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
            busy.set(false);
        });
    };

    view! {
        <div class="card">
            <h3 class="hand"><span inner_html=icons::svg("bell", 30, "#ffe59a")></span>{move || tr(st.lang.get(), " แจ้งเตือนให้จด", " Daily reminder")}</h3>
            <p class="muted small">{move || tr(st.lang.get(),
                "ทุก 2 ทุ่ม ถ้าวันนั้นยังไม่ได้จดอะไรเลย หมูจะเด้งเตือนหนึ่งครั้ง (ถ้าจดแล้วจะไม่กวน)",
                "At 8 pm, if you haven't logged anything that day, Piggy sends one gentle nudge")}</p>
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

/// การ์ดลิงก์จดด่วน: เลือกหมวด + จำนวน → ได้ลิงก์ไปใส่ "คำสั่งลัด" หรือบุ๊กมาร์ก
#[component]
fn QuickLinkCard() -> impl IntoView {
    let st = use_app();
    let cat = RwSignal::new("drink".to_string());
    let amt = RwSignal::new(String::new());
    let link = move || {
        let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
        let a = amt.get().trim().replace(',', "");
        let a = a.parse::<f64>().ok().filter(|v| *v > 0.0).map(|v| format!("&amt={v}")).unwrap_or_default();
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
                "ใส่จำนวนเงิน → เปิดลิงก์แล้วจดให้ทันที | ไม่ใส่ → เปิดหน้าจดพร้อมเลือกหมวดไว้ให้",
                "With an amount it saves instantly; without, it opens the Add page with the category picked")}</p>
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
                        <input type="number" inputmode="decimal" placeholder="—" prop:value=move || amt.get() on:input=move |e| amt.set(event_target_value(&e))/>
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
