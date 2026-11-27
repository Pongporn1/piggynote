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
use piggy_core::{budget, category, discipline};
use piggy_core::{Kind, Profile};

#[component]
pub fn SettingsPage() -> impl IntoView {
    let st = use_app();
    let p = st.profile.get_untracked().unwrap_or_default();
    let fmt_num = |v: f64| if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.2}") };

    // ค่าเริ่มต้นของฟอร์ม = ค่าปัจจุบัน
    let loans_now = st.loans.get_untracked();
    let balance = RwSignal::new(fmt_num(
        piggy_core::cash::balance_as_of(&p, &st.txs.get_untracked(), &loans_now, discipline::savings_total(&p.discipline), i18n::today()),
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
            start_balance: piggy_core::cash::start_balance_for(
                b, &st.txs.get_untracked(), &st.loans.get_untracked(), discipline::savings_total(&current.discipline), i18n::today(),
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

    let email = move || st.session.with(|s| s.as_ref().and_then(|s| s.email.clone())).unwrap_or_default();

    view! {
        <ProfileCard/>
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
            // โชว์เฉพาะตัวเลือกของภาษาที่ใช้อยู่: ไทย → ชุดภาษาไทย · EN → ตัวอักษรอังกฤษ
            // (ค่าที่เลือกไว้ของอีกภาษายังใช้อยู่เหมือนเดิม แค่ซ่อนตัวเลือก)
            <Show when=move || st.lang.get() == i18n::Lang::Th
                fallback=move || view! {
                    <h3 class="hand theme-head">"Font"</h3>
                    <EnFontPicker/>
                }>
                <h3 class="hand theme-head">"ตัวอักษร"</h3>
                <FontPicker/>
            </Show>
            <h3 class="hand theme-head">{move || tr(st.lang.get(), "ท้องฟ้าหลังการ์ดเงิน", "Sky behind balance")}</h3>
            <p class="muted small">{move || tr(st.lang.get(), "",
                "Weather follows your money (clear · cloudy · rain), colours follow the time of day")}</p>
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

        <AboutCard/>
        <AutoLogCard/>
        <PayeeMemoryCard/>
        <PushCard/>
        <QuickLinkCard/>

        <div class="card">
            <h3 class="hand">{move || tr(st.lang.get(), "ข้อมูลของฉัน", "My data")}</h3>
            <p class="muted small">{move || format!("{} {}", tr(st.lang.get(), "บัญชี:", "Account:"), email())}</p>
            <button class="btn" on:click=export_json>{move || tr(st.lang.get(), "สำรองข้อมูลทั้งหมด (ไฟล์ JSON)", "Back up everything (JSON file)")}</button>
            <button class="btn" on:click=export>{move || tr(st.lang.get(), "ส่งออกรายการเป็น CSV (เปิดใน Excel ได้)", "Export entries as CSV (opens in Excel)")}</button>
            <p class="muted small">{move || tr(st.lang.get(), "ข้อมูลเก็บบนเซิร์ฟเวอร์อยู่แล้ว ไฟล์ JSON คือสำเนาครบทุกอย่าง (รายการ หนี้ บิลประจำ เป้าออม การตั้งค่า) ไว้กู้คืนเผื่อฉุกเฉิน · CSV มีแค่รายการรับจ่าย ไว้เปิดดูใน Excel · แนะนำสำรองเดือนละครั้ง",
                "Your data already lives on the server. The JSON file is a complete copy (entries, loans, bills, savings goals, settings) for emergency recovery · CSV has entries only, for Excel · Once a month is plenty.")}</p>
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
        key.set(Some(api::push_key(st).await.unwrap_or_default()));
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
                "เลือกเวลาเอง: เตือนทุกวันตอนต้นชั่วโมงนั้น (ยังไม่จด = เตือนให้จด · จดครบแล้ว = สรุปสั้นๆ) · อัตโนมัติ: เตือนตอนที่คุณมักจด (เริ่มต้น 2 ทุ่ม) เฉพาะวันที่ยังไม่ได้จดหรือน่าจะลืมของประจำ",
                "Pick a time: a nudge every day at the start of that hour (nothing logged = reminder · all logged = short recap) · Auto: at the time you usually log (8 pm to start), only if nothing's logged or a regular looks forgotten")}</p>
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
                <p class="muted small">{tr(l, "จดให้ทุกวันหลังเวลาที่คุณมักซื้อ วันไหนไม่ได้ซื้อ แตะลบที่หน้าแรกได้", "Logged daily after your usual time — remove it on the home screen on days you skip")}</p>
                <ul class="miss-list">{rows}</ul>
            </div>
        }.into_any()
    }
}

/// การ์ด "จำชื่อจากสลิป": ผู้รับที่โอนซ้ำและแอปจำชื่อที่ผู้ใช้ชอบตั้งไว้ (โชว์เฉพาะตอนมี) — กดลืมได้ทีละชื่อ
#[component]
fn PayeeMemoryCard() -> impl IntoView {
    let st = use_app();
    move || {
        let l = st.lang.get();
        let links = st.profile.with(|p| p.as_ref().map(|p| p.discipline.payees.clone()).unwrap_or_default());
        if links.is_empty() {
            return ().into_any();
        }
        let items = st.txs.with(|txs| {
            let entries = txs.iter().map(|t| piggy_core::payee::Entry {
                id: &t.id,
                income: t.kind == piggy_core::Kind::Income,
                note: t.note.as_deref().unwrap_or(""),
                category: &t.category,
                date: t.date,
            });
            piggy_core::payee::summary(&links, entries)
        });
        if items.is_empty() {
            return ().into_any();
        }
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
            <div class="card">
                <h3 class="hand">{tr(l, "จำชื่อผู้รับจากสลิป", "Remembered slip payees")}</h3>
                <p class="muted small">{tr(l, "เวลาสแกนหรือส่งสลิปโอนให้ที่เดิม แอปจะเติมชื่อที่คุณใช้บ่อยที่สุดให้อัตโนมัติ (แก้ชื่อในประวัติก็อัปเดตตามเอง)", "When you scan or send a slip to the same payee, the app fills in your most-used name automatically (editing a note in History updates it too)")}</p>
                <ul class="miss-list">{rows}</ul>
            </div>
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
            busy.set(false);
        });
    };
    let remove = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::delete_avatar(st).await {
                Ok(_) => st.notify(tr(st.lang.get_untracked(), "ลบรูปแล้ว", "Picture removed")),
                Err(e) => st.notify(e),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="card profile-card">
            <label class="avatar-pick" class:busy=move || busy.get()>
                <input type="file" accept="image/*" class="hidden-input" disabled=move || busy.get() on:change=pick/>
                <span class="avatar big">
                    {move || match st.avatar.get() {
                        Some(src) => view! { <img src=src alt=""/> }.into_any(),
                        None => view! { <span inner_html=icons::svg("pig-happy", 60, "#ffc2d1")></span> }.into_any(),
                    }}
                </span>
                <span class="avatar-badge" inner_html=icons::svg("camera", 22, "#b5dcf7")></span>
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
    let income = RwSignal::new(about().monthly_income.map(|v| v.to_string()).unwrap_or_default());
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
            match raw.trim().replace(',', "").parse::<f64>() {
                Ok(v) if v > 0.0 && v <= 100_000_000.0 => Some(v),
                _ => { st.notify(tr(l, "จำนวนเงินไม่ถูกต้อง", "Invalid amount")); return; }
            }
        };
        st.update_discipline(move |d| d.about.monthly_income = v);
        st.notify(tr(l, "บันทึกแล้ว", "Saved"));
    };
    view! {
        <div class="card about-card">
            <h3 class="hand">{move || tr(st.lang.get(), "เกี่ยวกับฉัน", "About me")}</h3>
            <p class="muted small">{move || tr(st.lang.get(),
                "ไม่บังคับ — ช่วยให้สมองหมูทำนายได้ดีขึ้นในช่วงแรกที่ข้อมูลยังน้อย และให้คำแนะนำตรงกับชีวิตคุณ",
                "Optional — helps Piggy Brain forecast while data is still thin, and tailor its advice")}</p>
            <label>{move || tr(st.lang.get(), "ตอนนี้ฉัน", "Right now I'm")}</label>
            <div class="chips">{choice(&[("student", "เรียนอยู่", "A student"), ("employee", "ทำงานประจำ", "Employed"), ("freelance", "ฟรีแลนซ์", "Freelance"), ("other", "อื่นๆ", "Other")], true)}</div>
            <label>{move || tr(st.lang.get(), "ที่อยู่", "I live")}</label>
            <div class="chips">{choice(&[("dorm", "หอ / เช่า", "Renting"), ("family", "กับครอบครัว", "With family"), ("own", "บ้านตัวเอง", "My own place")], false)}</div>
            <label>{move || tr(st.lang.get(), "เงินที่ได้ใช้ต่อเดือนโดยประมาณ", "Roughly what I get per month")}</label>
            <div class="row">
                <div class="money-input grow"><span>"฿"</span>
                    <input type="number" inputmode="decimal" placeholder="—" prop:value=move || income.get() on:input=move |e| income.set(event_target_value(&e))/>
                </div>
                <button class="btn inline" on:click=save_income>{move || tr(st.lang.get(), "บันทึก", "Save")}</button>
            </div>
        </div>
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
