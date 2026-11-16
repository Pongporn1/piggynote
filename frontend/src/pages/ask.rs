//! คุยกับแม่หมอเหมียว — แชตถามเรื่องเงินของตัวเองเป็นภาษาคน
//!
//! ขั้นตอนต่อหนึ่งคำถาม:
//! 1. เดาว่าถามเรื่องอะไร (`ask::quick` ในเครื่อง ถ้าไม่ได้ค่อยให้ AI ตีความ)
//! 2. ถ้าเป็นแบบที่คิดเลขได้ → คิดในเครื่องจากรายการจริง (แม่นยำ + มีรายการประกอบให้เปิดดู)
//! 3. ส่ง "สรุปตัวเลข" (ไม่ใช่รายการดิบ) + ผลจากข้อ 2 + บทสนทนาก่อนหน้า ให้ AI เล่าเป็นภาษาคน
//! 4. ถ้า AI ใช้ไม่ได้ → ตอบด้วยตัวเลขจากข้อ 2 ตรงๆ แอปยังใช้ได้
use super::{cat_name, snapshot};
use crate::{api, cast::{sticker, Who}, i18n::{self, tr, Lang}, state::{use_app, AppState}};
use leptos::{prelude::*, task::spawn_local};
use piggy_core::{ask::{self, Answer, Intent}, cash::Schedule, plan::Projection, Kind, Tx};

/// ข้อความหนึ่งฟองในแชต
#[derive(Clone)]
pub struct Msg {
    pub id: usize,
    /// true = ผู้ใช้พิมพ์, false = แม่หมอเหมียวตอบ
    pub me: bool,
    pub text: String,
    /// รายการที่ใช้คิดคำตอบ (กดเปิดดูได้)
    pub evidence: Vec<Tx>,
}

/// สถานะแชต เก็บไว้ระดับแอป (context) → ปิดแผ่นแล้วเปิดใหม่ บทสนทนายังอยู่
#[derive(Clone, Copy)]
pub struct Chat {
    pub msgs: RwSignal<Vec<Msg>>,
    pub busy: RwSignal<bool>,
}
impl Chat {
    pub fn new() -> Self {
        Self { msgs: RwSignal::new(vec![]), busy: RwSignal::new(false) }
    }
    fn push(&self, me: bool, text: String, evidence: Vec<Tx>) {
        self.msgs.try_update(|m| {
            let id = m.last().map(|x| x.id + 1).unwrap_or(0);
            m.push(Msg { id, me, text, evidence });
        });
    }
}

fn projection(l: Lang, p: Projection) -> String {
    match p {
        Projection::Until { until, .. } => i18n::date_long(l, until),
        Projection::Beyond { horizon } => format!("{} {}", tr(l, "เกินช่วงจำลองถึง", "beyond simulation ending"), i18n::date_short(l, horizon)),
        Projection::Broke => tr(l, "เงินใช้ได้หลังกันภาระวันนี้หมดแล้ว", "no spendable cash after today's commitments").into(),
        Projection::NeedData => tr(l, "ข้อมูลยังไม่พอจำลอง", "not enough data").into(),
    }
}

/// คิดคำตอบในเครื่องจากรายการจริง — None ถ้าเป็นคำถามแบบที่คิดเลขตรงๆ ไม่ได้ (ปล่อยให้ AI คุยจากสรุป)
fn local_answer(st: AppState, intent: &Intent, l: Lang) -> Option<Answer> {
    if matches!(intent, Intent::Unsupported) || !intent.valid() {
        return None;
    }
    let today = st.clock.get_untracked().today;
    let mut answer = st.txs.with_untracked(|txs| ask::analyze(intent, txs, today, l == Lang::Th));
    // "ถ้าลดวันละ X บาท": จำลองเงินสดจริง ก่อน/หลังลด
    if let Intent::Scenario { save_per_day: Some(cut) } = intent {
        let snap = snapshot(st);
        if let Some((pace, _)) = snap.pace().filter(|(p, _)| p.is_finite() && *p > 0.0 && *cut > 0.0 && *cut < *p && *cut <= 10000.0) {
            let p = st.profile.get_untracked().unwrap_or_default();
            let schedule = st.txs.with_untracked(|t| Schedule::new(snap.balance, today, today + chrono::Duration::days(365), t, &st.recurring.get_untracked(), &st.loans.get_untracked(), &p.discipline.planned));
            let before = projection(l, schedule.project(Some(pace), snap.spent_today));
            let after = projection(l, schedule.project(Some(pace - cut), snap.spent_today));
            answer = Answer {
                lines: vec![
                    format!("{} {} → {}", tr(l, "สมมติใช้เฉลี่ยต่อวัน", "Assumed daily spending"), i18n::money(pace), i18n::money(pace - cut)),
                    format!("{} {}", tr(l, "ก่อนปรับ คาดว่าพอถึง:", "Before, expected through:"), before),
                    format!("{} {}", tr(l, "หลังลด คาดว่าพอถึง:", "After reduction, expected through:"), after),
                    tr(l, "เป็นการจำลองแบบใช้เฉลี่ยคงที่ รวมบิลและรายรับตามกำหนด ไม่รับรองว่าจะเกิดจริง และยังไม่ได้เปลี่ยนงบ", "Constant daily-spending scenario including scheduled cash flows. Not a guarantee; your budget is unchanged.").into(),
                ],
                evidence: vec![],
            };
        } else {
            answer.lines = vec![tr(l, "ยังไม่มีค่าเฉลี่ยรายจ่าย หรือจำนวนที่ลดมากกว่ารายจ่ายเฉลี่ย จึงยังจำลองไม่ได้", "No spending estimate, or the reduction exceeds estimated spending; cannot simulate.").into()];
        }
    }
    Some(answer)
}

/// สรุปตัวเลขทั้งหมดที่ AI ใช้ตอบได้: จากประวัติ (core) + สถานะตอนนี้ (เงินในมือ พยากรณ์ งบ)
fn build_facts(st: AppState, l: Lang) -> String {
    let today = st.clock.get_untracked().today;
    let mut f = st.txs.with_untracked(|t| ask::facts(t, today));
    let snap = snapshot(st);
    f.push_str(&format!("\nmoney_in_hand_now={:.0}", snap.balance));
    f.push_str(&format!("\nforecast_money_lasts_until: {}", projection(l, snap.projection)));
    if let Some((pace, _)) = snap.pace() {
        f.push_str(&format!("\nestimated_spending_per_day={pace:.0}"));
    }
    if let Some(b) = snap.today_budget {
        f.push_str(&format!("\nbudget_for_today={:.0} ; left_today={:.0}", b, b - snap.spent_today));
    }
    if snap.savings > 0.0 {
        f.push_str(&format!("\nset_aside_in_savings_goals={:.0}", snap.savings));
    }
    let profile = st.profile.get_untracked().unwrap_or_default();
    // ชื่อเล่นที่ผู้ใช้ตั้งเอง — ให้ AI เรียกชื่อจริงแทนคำเรียกกลางๆ อย่าง "น้องๆ"
    if let Some(n) = profile.nickname.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        f.push_str(&format!("\nuser_name={}", n.chars().take(30).collect::<String>()));
    }
    let about = profile.discipline.about;
    if let Some(o) = about.occupation { f.push_str(&format!("\noccupation={o}")); }
    if let Some(v) = about.living { f.push_str(&format!("\nliving={v}")); }
    f
}

/// ฟองข้อความหนึ่งฟอง (+ ปุ่มเปิดดูรายการประกอบ ถ้ามี)
#[component]
fn Bubble(m: Msg) -> impl IntoView {
    let st = use_app();
    let shown = RwSignal::new(0_usize);
    let count = m.evidence.len();
    let evidence = StoredValue::new(m.evidence);
    view! {
        <div class="chat-row" class:me=m.me>
            {(!m.me).then(|| view! { <span class="chat-face">{move || sticker(Who::Cat, st.lang.get(), 40)}</span> })}
            <div class="chat-bubble">
                <p>{m.text}</p>
                {(count > 0).then(|| view! {
                    <button class="chat-more" on:click=move |_| shown.update(|n| *n = if *n == 0 { 30 } else { 0 })>
                        {move || if shown.get() == 0 { format!("{} ({count})", tr(st.lang.get(), "ดูรายการประกอบ", "Supporting entries")) } else { tr(st.lang.get(), "ซ่อนรายการ", "Hide entries").to_string() }}
                    </button>
                })}
                {move || {
                    let l = st.lang.get();
                    let n = shown.get();
                    evidence.with_value(|ev| ev.iter().take(n).map(|t| {
                        let c = piggy_core::category::find_or_other(Kind::Expense, &t.category);
                        view! { <div class="ask-evidence"><span>{format!("{} · {}", i18n::date_short(l, t.date), cat_name(l, c))}<br/>{t.note.clone().unwrap_or_default()}</span><b>{i18n::money(t.amount)}</b></div> }
                    }).collect_view())
                }}
                <Show when=move || { shown.get() > 0 && shown.get() < count }>
                    <button class="chat-more" on:click=move |_| shown.update(|n| *n += 30)>{move || tr(st.lang.get(), "ดูเพิ่ม", "Show more")}</button>
                </Show>
            </div>
        </div>
    }
}

#[component]
pub fn AskPiggy() -> impl IntoView {
    let st = use_app();
    let chat = expect_context::<Chat>();
    let input = RwSignal::new(String::new());
    let thread = NodeRef::<leptos::html::Div>::new();

    // มีข้อความใหม่ / กำลังพิมพ์ → เลื่อนลงล่างสุดเสมอ
    Effect::new(move |_| {
        chat.msgs.with(|m| m.len());
        chat.busy.get();
        set_timeout(move || {
            if let Some(el) = thread.get_untracked() {
                el.set_scroll_top(el.scroll_height());
            }
        }, std::time::Duration::from_millis(40));
    });

    let submit = move |text: String| {
        if chat.busy.get_untracked() {
            return;
        }
        let text: String = text.trim().chars().take(300).collect();
        if text.is_empty() {
            return;
        }
        input.set(String::new());
        let l = st.lang.get_untracked();
        // บทสนทนา 6 ข้อความล่าสุด ให้ AI ตอบต่อเนื่องได้ ("แล้วเดือนก่อนล่ะ?")
        let history: Vec<serde_json::Value> = chat.msgs.with_untracked(|m| {
            m.iter().rev().take(6).rev().map(|m| serde_json::json!({ "role": if m.me { "user" } else { "assistant" }, "text": m.text.chars().take(500).collect::<String>() })).collect()
        });
        chat.push(true, text.clone(), vec![]);
        chat.busy.set(true);
        let owner = st.session.get_untracked().and_then(|s| piggy_core::jwt::claims(&s.access_token).map(|c| c.sub));
        spawn_local(async move {
            // 1) ถามเรื่องอะไร
            let intent = match ask::quick(&text) {
                Some(i) => Some(i),
                None => api::interpret_question(st, &text).await.ok(),
            };
            // 2) คิดเลขในเครื่อง (ถ้าทำได้)
            let local = intent.and_then(|i| local_answer(st, &i, l));
            // 3) ให้ AI เล่า
            let mut facts = build_facts(st, l);
            if let Some(a) = &local {
                facts.push_str("\nCOMPUTED_FOR_THIS_QUESTION:\n");
                facts.push_str(&a.lines.join("\n"));
            }
            // ถามถึงวัน/เดือน/ปีที่ระบุ: ใช้แฟ้มของคุณฮูกคิดยอดของช่วงนั้นให้แม่นๆ
            let today = st.clock.get_untracked().today;
            if let Some(span) = piggy_core::lookup::parse(&text, today) {
                let r = st.txs.with_untracked(|t| piggy_core::lookup::report(t, span, today));
                let tops: Vec<String> = r.top.iter().map(|(c, a)| format!("{}={:.0}", piggy_core::lookup::cat_label(c, l == Lang::Th), a)).collect();
                facts.push_str(&format!(
                    "\nCOMPUTED_FOR_THIS_QUESTION (period {} to {}): spent={:.2} income={:.2} entries={} avg_per_day={:.2} top_categories: {}",
                    r.from, r.to, r.spent, r.income, r.count, r.per_day, tops.join(", ")
                ));
            }
            let reply = api::chat(st, &serde_json::json!({ "question": text, "lang": if l == Lang::Th { "th" } else { "en" }, "facts": facts, "history": history })).await;
            // ระหว่างรอ ถ้าสลับบัญชี/ออกจากระบบ → ทิ้งคำตอบ
            let current = st.session.get_untracked().and_then(|s| piggy_core::jwt::claims(&s.access_token).map(|c| c.sub));
            if owner == current && owner.is_some() {
                let (text, evidence) = match (reply, local) {
                    (Ok(r), a) => (r, a.map(|a| a.evidence).unwrap_or_default()),
                    // 4) AI ใช้ไม่ได้ แต่คิดเลขได้ → ตอบตัวเลขตรงๆ
                    (Err(_), Some(a)) => (a.lines.join("\n"), a.evidence),
                    (Err(_), None) => (tr(l, "ตอนนี้เหมียวติดต่อ AI ไม่ได้ ลองใหม่อีกครั้ง หรือกดคำถามตัวอย่างด้านล่างได้เลย (ใช้ได้แม้ไม่มี AI)", "I can't reach the AI right now. Try again, or tap an example below (those work without AI).").to_string(), vec![]),
                };
                chat.push(false, text, evidence);
            }
            chat.busy.try_set(false);
        });
    };

    let samples = [
        ("เงินจะพอใช้ถึงวันไหน?", "How long will my money last?"),
        ("ทำไมอาทิตย์นี้ใช้เยอะขึ้น?", "Why did spending change this week?"),
        ("เดือนนี้ซื้อกาแฟไปเท่าไหร่?", "How much did I spend on coffee this month?"),
        ("มีรายจ่ายอะไรที่ซื้อซ้ำบ่อย?", "What do I buy repeatedly?"),
        ("ถ้าลดรายจ่ายวันละ 20 บาท เงินจะพอถึงวันไหน?", "What if I spend 20 baht less per day?"),
        ("ช่วยแนะนำวิธีประหยัดที่เหมาะกับเราหน่อย", "Suggest saving tips that fit my habits"),
    ];
    view! {
        <section class="card ask-piggy chat" aria-label=move || tr(st.lang.get(), "คุยกับแม่หมอเหมียว", "Chat with Madam Meow")>
            <div class="chat-head">
                <h3 class="hand">{move || tr(st.lang.get(), "คุยกับแม่หมอเหมียว", "Chat with Madam Meow")}</h3>
                <Show when=move || chat.msgs.with(|m| !m.is_empty())>
                    <button class="link" on:click=move |_| chat.msgs.set(vec![])>{move || tr(st.lang.get(), "เริ่มใหม่", "New chat")}</button>
                </Show>
            </div>
            <div class="chat-thread" node_ref=thread aria-live="polite">
                // ฟองทักทาย (ไม่นับเป็นบทสนทนา)
                <div class="chat-row">
                    <span class="chat-face">{move || sticker(Who::Cat, st.lang.get(), 40)}</span>
                    <div class="chat-bubble"><p>{move || tr(st.lang.get(),
                        "สวัสดีค่ะ เหมียวดูลูกแก้วให้ได้ทุกเรื่องเงินเลยนะ ถามเป็นภาษาพูดได้เลย เช่น ใช้ไปเท่าไหร่ ทำไมเงินหมดไว หรืออยากประหยัดยังไงดี",
                        "Hi! Ask me anything about your money in plain words: where it went, why it runs out fast, or how to save.")}</p></div>
                </div>
                <For each=move || chat.msgs.get() key=|m| m.id children=|m| view! { <Bubble m=m/> }/>
                <Show when=move || chat.busy.get()>
                    <div class="chat-row">
                        <span class="chat-face">{move || sticker(Who::Cat, st.lang.get(), 40)}</span>
                        <div class="chat-bubble typing" aria-label=move || tr(st.lang.get(), "กำลังพิมพ์", "typing")><i></i><i></i><i></i></div>
                    </div>
                </Show>
            </div>
            <div class="chat-chips">{samples.into_iter().map(|(th, en)| view! {
                <button disabled=move || chat.busy.get() on:click=move |_| submit(tr(st.lang.get_untracked(), th, en).into())>{move || tr(st.lang.get(), th, en)}</button>
            }).collect_view()}</div>
            <form class="chat-input" on:submit=move |ev| { ev.prevent_default(); submit(input.get_untracked()); }>
                <textarea rows="1" maxlength="300" enterkeyhint="send"
                    aria-label=move || tr(st.lang.get(), "พิมพ์คำถาม", "Type a question")
                    prop:value=move || input.get()
                    on:input=move |ev| input.set(event_target_value(&ev))
                    // Enter = ส่ง, Shift+Enter = ขึ้นบรรทัดใหม่
                    on:keydown=move |ev| { if ev.key() == "Enter" && !ev.shift_key() { ev.prevent_default(); submit(input.get_untracked()); } }
                    placeholder=move || tr(st.lang.get(), "พิมพ์ถามได้เลย…", "Ask anything…")></textarea>
                <button class="chat-send" type="submit" disabled=move || chat.busy.get() || input.get().trim().is_empty()
                    aria-label=move || tr(st.lang.get(), "ส่ง", "Send")>"➤"</button>
            </form>
        </section>
    }
}
