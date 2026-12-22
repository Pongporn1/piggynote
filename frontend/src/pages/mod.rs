//! หน้าต่างๆ ของแอป + ชิ้นส่วนที่ใช้ซ้ำหลายหน้า

pub mod ask;
pub mod add;
pub mod discipline;
pub mod history;
pub mod home;
pub mod loans;
pub mod owl;
pub mod recurring;
pub mod savings;
pub mod scan;
pub mod settings;
pub mod shop;
pub mod stats;
pub mod wishlist;

use crate::api;
use crate::i18n::{self, tr, Lang};
use crate::icons;
use crate::state::{use_app, AppState, Modal, Tab};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::category::{self, Category};
use chrono::{Datelike, NaiveDate};
use piggy_core::brain::Mind;
use piggy_core::budget::{self, DailyAverage};
use piggy_core::discipline::{self as dis, CategoryStatus, Challenge, Mood, Progress, Streak};
use piggy_core::coach::{self, Effort, Plan as Advice, Rescue, Step};
use piggy_core::plan::{self, Projection};
use piggy_core::utilities::{self, UtilityKind, UtilityStatus};
use piggy_core::{Kind, NewTx, Tx};

pub fn cat_of(tx: &Tx) -> &'static Category {
    category::find_or_other(tx.kind, &tx.category)
}

pub fn cat_name(l: Lang, c: &Category) -> &'static str {
    match l {
        Lang::Th => c.th,
        Lang::En => c.en,
    }
}

/// ชื่อที่โชว์ของรายการ: โน้ต ถ้าไม่มีใช้ชื่อหมวด
pub fn tx_title(l: Lang, tx: &Tx) -> String {
    tx.note.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| cat_name(l, cat_of(tx)).to_string())
}

fn signed_money(tx: &Tx) -> String {
    let sign = if tx.kind == Kind::Expense { "-" } else { "+" };
    format!("{sign}{}", i18n::money(tx.amount))
}

/// หนึ่งแถวรายการ กดแล้วเปิดรายละเอียด
#[component]
pub fn TxRow(tx: Tx, #[prop(optional)] show_date: bool) -> impl IntoView {
    let st = use_app();
    let c = cat_of(&tx);
    let income = tx.kind == Kind::Income;
    let tx2 = tx.clone();
    view! {
        <button class="tx" on:click=move |_| st.modal.set(Some(Modal::TxDetail(tx2.clone())))>
            <span class="tx-ic" inner_html=icons::svg(c.icon, 34, c.color)></span>
            <span class="tx-main">
                <b>{ let tx = tx.clone(); move || tx_title(st.lang.get(), &tx) }</b>
                <small>{ let d = tx.date; move || {
                    let l = st.lang.get();
                    if show_date { format!("{} · {}", cat_name(l, c), i18n::date_short(l, d)) } else { cat_name(l, c).to_string() }
                }}</small>
            </span>
            <span class="amt" class:income=income>{move || signed_money(&tx)}</span>
        </button>
    }
}

/// เนื้อหาป๊อปอัปรายละเอียดรายการ + ปุ่มลบ
pub fn tx_detail(st: AppState, l: Lang, tx: Tx) -> impl IntoView {
    let c = cat_of(&tx);
    let id = tx.id.clone();
    let deleting = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let del = move |_| {
        let id = id.clone();
        deleting.set(true);
        spawn_local(async move {
            match api::delete_tx(st, &id).await {
                Ok(_) => {
                    st.txs.update(|v| v.retain(|t| t.id != id));
                    st.persist_cache();
                    st.modal.set(None);
                    st.notify(tr(st.lang.get_untracked(), "ลบแล้ว", "Deleted"));
                }
                Err(e) => {
                    deleting.try_set(false);
                    st.notify(e);
                }
            }
        });
    };
    let tx_edit = tx.clone();
    view! {
        <Show when=move || !editing.get() fallback=move || view! { <TxEdit tx=tx_edit.clone() on_done=move || editing.set(false)/> }>
            <span inner_html=icons::svg(c.icon, 72, c.color)></span>
            <h3>{tx_title(l, &tx)}</h3>
            <p class="big-amt" class:income=tx.kind == Kind::Income>{signed_money(&tx)}</p>
            <p class="muted">{format!("{} · {}", cat_name(l, c), i18n::date_long(l, tx.date))}</p>
            <div class="row">
                <button class="btn" on:click=move |_| editing.set(true)>
                    <span inner_html=icons::svg("pencil", 22, "#fff")></span>
                    {tr(l, "แก้ไข", "Edit")}
                </button>
                <button class="btn danger" disabled=move || deleting.get() on:click=del.clone()>
                    <span inner_html=icons::svg("trash", 22, "#fff")></span>
                    {tr(l, "ลบรายการนี้", "Delete")}
                </button>
            </div>
        </Show>
    }
}

/// ฟอร์มแก้ไขรายการ (ในป๊อปอัปรายละเอียด) — แก้จำนวนเงิน รับ/จ่าย หมวด โน้ต วันที่
#[component]
fn TxEdit(tx: Tx, on_done: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let st = use_app();
    let id = tx.id.clone();
    let kind = RwSignal::new(tx.kind);
    let amount = RwSignal::new(fmt_money_input(tx.amount));
    let cat = RwSignal::new(tx.category.clone());
    let note = RwSignal::new(tx.note.clone().unwrap_or_default());
    let date = RwSignal::new(tx.date.format("%Y-%m-%d").to_string());
    let saving = RwSignal::new(false);
    // เปลี่ยนรับ ↔ จ่าย: หมวดเดิมใช้ไม่ได้ → เลือกหมวดแรกของฝั่งใหม่ให้
    let set_kind = move |k: Kind| {
        if kind.get_untracked() != k {
            kind.set(k);
            if category::find(k, &cat.get_untracked()).is_none() {
                cat.set(category::list(k)[0].id.to_string());
            }
        }
    };
    let save = move |_| {
        let l = st.lang.get_untracked();
        let Some(amt) = parse_money(&amount.get_untracked()).filter(|v| *v > 0.0 && *v <= 10_000_000.0) else {
            st.notify(tr(l, "ใส่จำนวนเงินให้ถูกต้อง (มากกว่า 0)", "Enter a valid amount (more than 0)"));
            return;
        };
        let Ok(d) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
            st.notify(tr(l, "เลือกวันที่ให้ถูกต้อง", "Pick a valid date"));
            return;
        };
        let new = NewTx {
            kind: kind.get_untracked(),
            amount: amt,
            category: cat.get_untracked(),
            note: Some(note.get_untracked().trim().to_string()).filter(|n| !n.is_empty()),
            date: d,
        };
        let id = id.clone();
        saving.set(true);
        spawn_local(async move {
            match api::update_tx(st, &id, &new).await {
                Ok(t) => {
                    st.txs.update(|v| {
                        if let Some(x) = v.iter_mut().find(|x| x.id == id) {
                            *x = t;
                        }
                        // วันที่อาจเปลี่ยน → เรียงใหม่ (ใหม่ → เก่า) ให้หน้าประวัติจัดกลุ่มถูก
                        v.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.created_at.cmp(&a.created_at)));
                    });
                    st.persist_cache();
                    st.modal.set(None);
                    st.notify(tr(st.lang.get_untracked(), "แก้ไขแล้ว", "Saved"));
                }
                Err(e) => {
                    saving.try_set(false);
                    st.notify(e);
                }
            }
        });
    };
    view! {
        <h3>{move || tr(st.lang.get(), "แก้ไขรายการ", "Edit entry")}</h3>
        <div class="tx-edit">
            <div class="seg">
                <button class:on=move || kind.get() == Kind::Expense on:click=move |_| set_kind(Kind::Expense)>{move || tr(st.lang.get(), "รายจ่าย", "Expense")}</button>
                <button class:on=move || kind.get() == Kind::Income class="inc" on:click=move |_| set_kind(Kind::Income)>{move || tr(st.lang.get(), "รายรับ", "Income")}</button>
            </div>
            <label>{move || tr(st.lang.get(), "จำนวนเงิน", "Amount")}</label>
            <div class="money-input big">
                <span>"฿"</span>
                <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false"
                    prop:value=move || amount.get() on:input=move |e| amount.set(event_target_value(&e))/>
            </div>
            <label>{move || tr(st.lang.get(), "หมวดหมู่", "Category")}</label>
            <div class="cat-grid">
                {move || {
                    let l = st.lang.get();
                    category::list(kind.get()).iter().map(|c| {
                        let id = c.id;
                        view! {
                            <button class="cat" class:on=move || { cat.get() == id } on:click=move |_| cat.set(id.to_string())>
                                <span inner_html=icons::svg(c.icon, 34, c.color)></span>
                                <small>{cat_name(l, c)}</small>
                            </button>
                        }
                    }).collect_view()
                }}
            </div>
            <label>{move || tr(st.lang.get(), "ซื้ออะไร / โน้ต", "What for? (note)")}</label>
            <input type="text" maxlength="80" prop:value=move || note.get() on:input=move |e| note.set(event_target_value(&e))/>
            <label>{move || tr(st.lang.get(), "วันที่", "Date")}</label>
            <input type="date" prop:value=move || date.get() on:input=move |e| date.set(event_target_value(&e))/>
        </div>
        <div class="row">
            <button class="btn" disabled=move || saving.get() on:click=move |_| on_done()>{move || tr(st.lang.get(), "ยกเลิก", "Cancel")}</button>
            <button class="btn primary" disabled=move || saving.get() on:click=save>
                {move || if saving.get() { tr(st.lang.get(), "กำลังบันทึก...", "Saving...") } else { tr(st.lang.get(), "บันทึก", "Save") }}
            </button>
        </div>
    }
}

// ───────────────────────── ภาพรวมเงิน (ใช้หลายหน้า) ─────────────────────────

/// ค่าที่คำนวณจากข้อมูลทั้งหมด ณ ตอนนี้ — เรียกใน closure ของ view แล้วจะอัปเดตเองเมื่อข้อมูลเปลี่ยน
pub struct Snapshot {
    pub today: NaiveDate,
    /// เงินในมือตอนนี้ (รวมผลของยืม/ให้ยืมแล้ว)
    pub balance: f64,
    /// รายจ่ายที่จดเองทั้งหมดวันนี้ (ไม่นับรายจ่ายประจำอัตโนมัติ)
    pub spent_today: f64,
    /// รายจ่ายวันนี้ที่ไม่รวมค่าน้ำ/ค่าไฟที่กันสำรองแยกไว้ใน Schedule แล้ว
    pub spent_today_sched: f64,
    /// รายจ่ายวันนี้ที่นับรวมในงบรายวัน (ตามขอบเขตที่ตั้งไว้ เช่น เฉพาะค่ากิน)
    pub budget_spent_today: f64,
    /// รายจ่ายวันนี้นอกขอบเขตงบรายวัน
    pub other_spent_today: f64,
    pub daily_scope: dis::DailyBudgetScope,
    pub avg: Option<DailyAverage>,
    pub projection: Projection,
    pub cash_projection: Projection,
    pub forecast_has_inflows: bool,
    /// งบวันนี้ (ตั้งเอง หรือคิดจากวันเป้าหมาย)
    pub today_budget: Option<f64>,
    pub goal_budget: Option<budget::GoalPlan>,
    pub goal_depends_on_income: bool,
    /// คำแนะนำถ้าแนวโน้มจะไม่พอ
    pub advice: Option<Advice>,
    /// เงินที่แบ่งไว้ในกระปุกออม
    pub savings: f64,
    /// สตรีค (ต้องมีงบต่อวันก่อนถึงจะนับได้)
    pub streak: Option<Streak>,
    pub mood: Mood,
    /// งบรายหมวดเดือนนี้
    pub categories: Vec<CategoryStatus>,
    pub challenge: Option<(Challenge, Progress)>,
    /// สมองหมู (None = ข้อมูลยังน้อย ใช้ค่าเฉลี่ยธรรมดาไปก่อน)
    pub mind: Option<Mind>,
    /// วันที่อยากให้เงินพอถึง: วันเป้าหมาย / วันก่อนเงินเข้า / สิ้นเดือน
    pub target: NaiveDate,
}

impl Snapshot {
    /// คาดว่าใช้วันละเท่าไหร่ และรู้จากกี่วัน — จากสมองถ้ามี ไม่งั้นค่าเฉลี่ย 14 วัน
    pub fn pace(&self) -> Option<(f64, i64)> {
        match &self.mind {
            Some(m) => Some((m.per_day, m.learned.days as i64)),
            None => self.avg.map(|a| (a.per_day, a.days)),
        }
    }
    /// โอกาส (%) ที่เงินจะพอถึงวันเป้าหมาย
    pub fn chance(&self) -> Option<f64> {
        self.mind.as_ref().and_then(|m| m.chance_until(self.today, self.target))
    }

    pub fn mood_icon(&self) -> &'static str {
        match self.mood {
            Mood::Happy => "pig-happy",
            Mood::Okay => "pig-okay",
            Mood::Worried => "pig-worried",
            Mood::Sad => "pig-sad",
        }
    }

    pub fn over_today(&self) -> bool {
        self.today_budget.is_some_and(|b| self.budget_spent_today > b + 0.005)
    }
    /// ควรเตือนไหม: ใช้เกินงบวันนี้ หรือแนวโน้มเงินจะหมดก่อนวันเป้าหมาย
    pub fn warn(&self) -> bool {
        self.over_today() || self.advice.is_some()
    }

    /// หมวดที่ใช้ไป ≥ 80% ของงบเดือนนี้
    pub fn category_alerts(&self) -> Vec<&CategoryStatus> {
        self.categories.iter().filter(|c| c.level != dis::Level::Ok).collect()
    }
}

pub fn snapshot(st: AppState) -> Snapshot {
    let today = st.today.get();
    let profile = st.profile.get().unwrap_or_default();
    let recs = st.recurring.get();
    let loans = st.loans.get();
    st.txs.with(|txs| {
        let savings = dis::savings_total(&profile.discipline);
        // เงินในมือ = ยอดตั้งต้น + รับ − จ่าย + ผลของยืม/ให้ยืม − เงินที่แบ่งไปออม
        let balance = piggy_core::cash::balance_as_of(&profile, txs, &loans, savings, today);
        let daily_scope = dis::effective_daily_scope(&profile);
        let spent_today = budget::spent_on(txs, today);
        let budget_spent_today = budget::spent_on_scope(txs, today, &daily_scope);
        let other_spent_today = piggy_core::cash::baht(
            (piggy_core::cash::satang(spent_today) - piggy_core::cash::satang(budget_spent_today)).max(0),
        );
        let reserved = utilities::reserved_kinds(txs, &recs, &profile.discipline, today);
        let spent_today_sched = budget::spent_on_excluding_utilities(txs, today, &reserved);
        let avg = budget::daily_average_excluding_utilities(txs, today, budget::FORECAST_WINDOW_DAYS, &reserved);
        // ถ้าสมองเรียนรู้แล้ว ใช้คำทำนายของสมอง (รู้จังหวะรายวัน + นิสัยล่าสุด) แทนค่าเฉลี่ยคงที่
        let mind = st.mind.get();
        let (projection, cash_projection, forecast_has_inflows) = match &mind {
            Some(m) => (m.projection, m.cash_projection, m.has_future_inflows),
            None => {
                let horizon_end = today + chrono::Duration::days(365);
                let planned_h = utilities::effective_planned(txs, &recs, &profile.discipline, today, horizon_end);
                let forecast = piggy_core::cash::Schedule::new(balance, today, horizon_end, txs, &recs, &loans, &planned_h);
                let pace = avg.map(|a| a.per_day);
                let has_inflows = forecast.has_future_inflows();
                let with_income = forecast.project(pace, spent_today_sched);
                let cash_only = if has_inflows {
                    forecast.without_future_income().project(pace, spent_today_sched)
                } else {
                    with_income
                };
                (with_income, cash_only, has_inflows)
            }
        };
        // วันที่อยากให้เงินพอ: เป้าหมาย / วันก่อนเงินเข้า / สิ้นเดือน
        let target = plan::target_date(profile.goal_date, &recs, today);
        let planned_t = utilities::effective_planned(txs, &recs, &profile.discipline, today, target);
        let schedule = piggy_core::cash::Schedule::new(balance, today, target, txs, &recs, &loans, &planned_t);
        let goal_budget = profile.goal_date.filter(|g| *g >= today).map(|_| schedule.allowance(spent_today_sched));
        let goal_depends_on_income = schedule.has_future_inflows() && goal_budget.is_some_and(|p| {
            p.per_day > 0.0
                && schedule
                    .clone()
                    .without_future_income()
                    .assess(p.per_day.floor(), spent_today_sched)
                    .first_gap
                    .is_some()
        });
        // งบจากวันเป้าหมาย: หลายวันปัดลงเป็นบาทเต็ม (ปลอดภัยกว่า), วันสุดท้ายใช้ยอดจริงถึงสตางค์ให้ตรงกับแถวเป้าหมาย
        let today_budget = profile
            .daily_budget
            .or_else(|| goal_budget.map(|p| if p.days <= 1 { p.per_day } else { p.per_day.floor() }));
        // โค้ชหมู: ถ้าแนวโน้มจะไม่พอ วางแผนเป็นขั้นๆ ว่าควรทำอะไร (ใช้จังหวะการใช้เงินจากสมองถ้ามี)
        let owed_to_me: f64 = loans
            .iter()
            .filter(|l| !l.settled && l.direction == piggy_core::LoanDir::Lend)
            .map(|l| l.outstanding())
            .sum();
        // ลำดับขั้นของแผน: ลองแบบที่ผู้ใช้เคยทำได้จริงก่อน (ดู smart.rs)
        let order = crate::smart::coach_order(txs, today);
        let ctx = coach::Context { expected_per_day: mind.as_ref().map(|m| m.per_day), savings, owed_to_me, order };
        let forecast_txs = utilities::txs_for_forecast(txs, &reserved, today);
        let advice = coach::scheduled(&forecast_txs, &schedule, spent_today_sched, ctx);
        let streak = today_budget.map(|b| dis::streak_in_scope(txs, today, b, &daily_scope));
        let mood = dis::mood(budget_spent_today, today_budget, advice.is_some(), streak.map(|s| s.current).unwrap_or(0));
        let categories = dis::category_status(&profile.discipline.category_limits, txs, today);
        let challenge = profile.discipline.challenge.clone().map(|c| {
            let p = dis::challenge_progress_in_scope(&c, txs, today, today_budget.unwrap_or(f64::MAX), &daily_scope);
            (c, p)
        });
        Snapshot {
            today,
            balance,
            spent_today,
            spent_today_sched,
            budget_spent_today,
            other_spent_today,
            daily_scope,
            avg,
            projection,
            cash_projection,
            forecast_has_inflows,
            today_budget,
            goal_budget,
            goal_depends_on_income,
            advice,
            savings,
            streak,
            mood,
            categories,
            challenge,
            mind,
            target,
        }
    })
}

/// แปลหนึ่งขั้นของแผนเป็น (ไอคอน, สี, ข้อความ)
fn step_line(l: Lang, s: &Step) -> (&'static str, &'static str, String) {
    let m = |v: f64| i18n::money(v.round());
    match s {
        Step::Fewer { label, category, price, from_week, to_week, .. } => {
            let c = category::find_or_other(Kind::Expense, category);
            (c.icon, c.color, match l {
                Lang::Th => format!("\"{label}\" จากสัปดาห์ละ {from_week} ครั้ง เหลือ {to_week} ครั้ง (ครั้งละ ~{})", m(*price)),
                Lang::En => format!("\"{label}\": {from_week} → {to_week} times a week (~{} each)", m(*price)),
            })
        }
        Step::Trim { category, now_per_day, save_per_day } => {
            let c = category::find_or_other(Kind::Expense, category);
            (c.icon, c.color, match l {
                Lang::Th => format!("{} จากวันละ {} เหลือ {}", cat_name(l, c), m(*now_per_day), m(now_per_day - save_per_day)),
                Lang::En => format!("{}: {} → {} a day", cat_name(l, c), m(*now_per_day), m(now_per_day - save_per_day)),
            })
        }
        Step::Cheaper { category, from, to, .. } => {
            let c = category::find_or_other(Kind::Expense, category);
            (c.icon, c.color, match l {
                Lang::Th => format!("{} ตั้งเป้าครั้งละไม่เกิน {} (ตอนนี้เฉลี่ย {})", cat_name(l, c), m(*to), m(*from)),
                Lang::En => format!("{}: aim for {} or less each time (now ~{})", cat_name(l, c), m(*to), m(*from)),
            })
        }
    }
}

/// แผนของโค้ชหมู: ขาดเท่าไหร่ → ทำอะไรบ้าง (แต่ละขั้นประหยัดได้เท่าไหร่) → ถ้ายังไม่พอมีทางไหนอีก → ปุ่มตั้งงบ
/// ใช้ทั้งในการ์ดเตือนหน้าหลักและป๊อปอัปเกินงบ
pub fn advice_view(st: AppState, l: Lang, a: &Advice) -> impl IntoView {
    let m = |v: f64| i18n::money(v.round());
    let head = match l {
        Lang::Th => format!("อาจขาด ~{} ก่อน {}", m(a.shortfall), i18n::date_short(l, a.target)),
        Lang::En => format!("~{} short before {}", m(a.shortfall), i18n::date_short(l, a.target)),
    };
    let (cur_budget, daily_scope) = st.profile.with_untracked(|p| {
        let cur = p.as_ref().and_then(|p| p.daily_budget);
        let sc = p.as_ref().map(dis::effective_daily_scope).unwrap_or(dis::DailyBudgetScope::All);
        (cur, sc)
    });
    let pace = if daily_scope.is_all() {
        match l {
            Lang::Th => format!("ควรใช้ ≤ {}/วัน (ตอนนี้ ~{})", i18n::money(a.allowed_per_day.floor()), m(a.current_per_day)),
            Lang::En => format!("Aim ≤ {}/day (now ~{})", i18n::money(a.allowed_per_day.floor()), m(a.current_per_day)),
        }
    } else {
        let scope_lbl = daily_scope_label(l, &daily_scope);
        let cur_note = cur_budget
            .map(|b| match l {
                Lang::Th => format!(" · งบ{scope_lbl}ตั้งไว้ {}", i18n::money(b)),
                Lang::En => format!(" · {scope_lbl} budget {}", i18n::money(b)),
            })
            .unwrap_or_default();
        match l {
            Lang::Th => format!("ควรใช้รวมทุกหมวด ≤ {}/วัน (ตอนนี้ ~{}{cur_note})", i18n::money(a.allowed_per_day.floor()), m(a.current_per_day)),
            Lang::En => format!("Aim ≤ {}/day total (now ~{}{cur_note})", i18n::money(a.allowed_per_day.floor()), m(a.current_per_day)),
        }
    };
    let (effort, effort_cls) = match a.effort {
        Effort::Easy => (tr(l, "ปรับนิดเดียวก็พอ", "A small tweak does it"), "chip ok"),
        Effort::Medium => (tr(l, "ต้องตั้งใจหน่อย", "Takes some effort"), "chip"),
        Effort::Hard => (tr(l, "หนักหน่อย แต่ทำได้", "Tough but doable"), "chip warn"),
        Effort::NotEnough => (tr(l, "ลดอย่างเดียวไม่พอ", "Cutting alone won't cover it"), "chip warn"),
    };
    let steps = a.steps.iter().map(|s| {
        let (icon, color, text) = step_line(l, s);
        let save = format!("+{}", m(s.save_per_day()));
        view! {
            <li>
                <span inner_html=icons::svg(icon, 28, color)></span>
                <span class="step-text">{text}</span>
                <span class="step-save">{save}<small>{tr(l, "/วัน", "/day")}</small></span>
            </li>
        }
    }).collect_view();
    let has_steps = !a.steps.is_empty();
    // ยอดรวมที่โชว์ = ผลรวมของตัวเลขแต่ละขั้นที่ปัดแล้ว (+฿14 +฿14 +฿12 = ฿40) ไม่งั้นจะเห็นผลรวมไม่ตรง (฿39)
    let covered_shown = if has_steps { a.steps.iter().map(|s| s.save_per_day().round()).sum::<f64>() } else { a.covered };
    let covered_line = match (a.still_short > 1.0, l) {
        (false, Lang::Th) => format!("ทำครบประหยัด {}/วัน → พอถึง {}", m(covered_shown), i18n::date_short(l, a.target)),
        (false, Lang::En) => format!("Done = save {}/day → reaches {}", m(covered_shown), i18n::date_short(l, a.target)),
        (true, Lang::Th) => format!("ทำครบได้ {}/วัน → ถึง ~{} (ยังขาด {})",
            m(covered_shown), i18n::date_short(l, a.reach), m(a.still_short * a.days as f64)),
        (true, Lang::En) => format!("Done saves {}/day → until ~{} ({} short)",
            m(covered_shown), i18n::date_short(l, a.reach), m(a.still_short * a.days as f64)),
    };
    let pack = st.pack.get_untracked();
    let is_poke = pack.is_pokemon();
    let rescue = (!a.rescue.is_empty()).then(|| {
        let rows = a.rescue.iter().map(|r| {
            let (icon, color, text) = match r {
                Rescue::UseSavings { amount } => ("jar", category::MINT, match (l, is_poke) {
                    (Lang::Th, true) => format!("ดึงจากคลังออม (Coin Case) {}", m(*amount)),
                    (Lang::En, true) => format!("Take {} from your Coin Case", m(*amount)),
                    (Lang::Th, false) => format!("ดึงจากกระปุกออม {}", m(*amount)),
                    (Lang::En, false) => format!("Take {} from your savings jar", m(*amount)),
                }),
                Rescue::CollectLoans { amount } => ("loan", category::PINK, match l {
                    Lang::Th => format!("ทวงเงินที่ให้ยืมไว้ {}", m(*amount)),
                    Lang::En => format!("Collect the {} you're owed", m(*amount)),
                }),
                Rescue::ExtraIncome { amount } => ("coin", category::YELLOW, match l {
                    Lang::Th => format!("หารายได้/ขอเงินเพิ่มอีก {}", m(*amount)),
                    Lang::En => format!("Find {} of extra income", m(*amount)),
                }),
            };
            view! { <li><span inner_html=icons::for_pack(pack, icon, 26, color)></span><span class="step-text">{text}</span></li> }
        }).collect_view();
        view! {
            <b class="plan-sub">{tr(l, "ส่วนที่ยังขาด ปิดได้ด้วย", "To cover the rest")}</b>
            <ul class="plan-steps">{rows}</ul>
        }
    });
    // ปุ่มตั้งงบต่อวันตามแผน — ใช้เฉพาะเมื่อนับงบทุกหมวด และงบตามแผน "ลดลง" จากที่ตั้งไว้จริง (ห้ามเสนอให้เพิ่มงบจาก ฿150 → ฿328)
    let budget = a.allowed_per_day.floor();
    crate::smart::remember_plan(st.clock.get_untracked().today, &a.steps);
    let should_offer_budget = daily_scope.is_all()
        && budget >= 1.0
        && cur_budget.is_none_or(|b| budget <= b - 1.0);
    let saving = RwSignal::new(false);
    let set_budget = move |_| {
        let Some(mut p) = st.profile.get_untracked() else { return };
        p.daily_budget = Some(budget);
        saving.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    st.notify(match (l, st.pack.get_untracked().is_pokemon()) {
                        (Lang::Th, true) => format!("ตั้งงบวันละ {} แล้ว พิคาชูจะช่วยนับให้ทุกวัน ⚡", i18n::money(budget)),
                        (Lang::En, true) => format!("Daily budget set to {} — Pikachu will keep count ⚡", i18n::money(budget)),
                        (Lang::Th, false) => format!("ตั้งงบวันละ {} แล้ว หมูจะช่วยนับให้ทุกวัน", i18n::money(budget)),
                        (Lang::En, false) => format!("Daily budget set to {} — Piggy will keep count", i18n::money(budget)),
                    });
                }
                Err(e) => st.notify(e),
            }
            saving.try_set(false);
        });
    };
    let budget_btn = should_offer_budget.then(|| {
        let label = match l {
            Lang::Th => format!("ตั้งงบวันละ {} ตามแผนนี้", i18n::money(budget)),
            Lang::En => format!("Set my daily budget to {}", i18n::money(budget)),
        };
        view! { <button class="btn primary plan-btn" disabled=move || saving.get() on:click=set_budget>{label}</button> }
    });
    let coach_heading = {
        let name = crate::cast::Who::Shiba.display_name(st, l);
        match l {
            Lang::Th => format!("แผนของ{name}"),
            Lang::En => format!("{name}'s plan"),
        }
    };
    view! {
        <div class="plan">
            <p class="plan-head"><b>{head}</b></p>
            <p class="small">{pace}<span class=effort_cls>{effort}</span></p>
            {has_steps.then(|| view! {
                <b class="plan-sub with-buddy">{crate::cast::sticker(crate::cast::Who::Shiba, l, 58)}{coach_heading}</b>
                <ul class="plan-steps">{steps}</ul>
                <span class="w100" inner_html=crate::sketch::progress_themed(st.pack.get_untracked().is_pokemon(), a.coverage(), "#bfe8d2", "plan", crate::sketch::BarKind::Exp)></span>
            })}
            <p class="small muted">{covered_line}</p>
            {rescue}
            {budget_btn}
        </div>
    }
}

/// ข้อความ "ถ้ายังใช้แบบนี้ต่อ เงินจะหมดวันไหน"
pub fn projection_line(l: Lang, p: Projection) -> String {
    match (p, l) {
        // until = "วันสุดท้ายที่เงินยังพอใช้ทั้งวัน" (ไม่ใช่วันที่เงินเหลือ 0) → บอกให้ชัดว่าเริ่มไม่พอวันถัดไป
        (Projection::Until { until, .. }, Lang::Th) => format!(
            "พอใช้ถึง {} (เริ่มไม่พอ {})",
            i18n::date_long(l, until),
            i18n::date_long(l, until + chrono::Duration::days(1))
        ),
        (Projection::Until { until, .. }, Lang::En) => format!(
            "Lasts through {} (short from {})",
            i18n::date_long(l, until),
            i18n::date_long(l, until + chrono::Duration::days(1))
        ),
        (Projection::Broke, Lang::Th) => "เงินหมดแล้ว".into(),
        (Projection::Broke, Lang::En) => "You're out of money".into(),
        _ => String::new(),
    }
}

/// ป๊อปอัปเตือนใช้เกินงบ (เด้งหลังจดรายจ่ายที่ทำให้เกิน)
pub fn overspend_modal(st: AppState, l: Lang, advice: Option<Advice>) -> impl IntoView {
    let snap = snapshot(st);
    let over = snap.today_budget.map(|b| snap.budget_spent_today - b).filter(|v| *v > 0.0);
    let scope_note = (!snap.daily_scope.is_all()).then(|| match l {
        Lang::Th => format!("หมวด: {}", daily_scope_label(l, &snap.daily_scope)),
        Lang::En => format!("Scope: {}", daily_scope_label(l, &snap.daily_scope)),
    });
    view! {
        <span class="shake" inner_html=icons::for_pack(st.pack.get_untracked(), "warn", 64, "#ffe59a")></span>
        <h3>{tr(l, "เกินงบแล้วนะ!", "Over budget!")}</h3>
        {scope_note.map(|s| view! { <p class="small muted">{s}</p> })}
        {over.map(|o| view! { <p class="big-amt">{format!("+{}", i18n::money(o))}</p> })}
        <p class="muted">{projection_line(l, snap.projection)}</p>
        {advice.map(|a| view! { <div class="advice-box">{advice_view(st, l, &a)}</div> })}
        <div class="row">
            <button class="btn" on:click=move |_| st.modal.set(None)>{tr(l, "รับทราบ", "Got it")}</button>
            <button class="btn primary" on:click=move |_| { st.modal.set(None); st.tab.set(Tab::Stats); }>
                {tr(l, "ดูสถิติ", "See stats")}
            </button>
        </div>
    }
}

/// วันเงินเข้า: คิดแผนแบ่งเงิน (None = เงินก้อนเล็ก ไม่ต้องเสนอ)
/// ช่วงที่คิด = วันนี้ถึงวันก่อนเงินรอบหน้า (ไม่มีรายรับประจำ = สิ้นเดือน)
pub fn payday_split(st: AppState, income: f64) -> Option<piggy_core::payday::Split> {
    let snap = snapshot(st);
    if !piggy_core::payday::worth_splitting(income, snap.pace().map(|p| p.0)) {
        return None;
    }
    let today = snap.today;
    let profile = st.profile.get_untracked().unwrap_or_default();
    let recs = st.recurring.get_untracked();
    let loans = st.loans.get_untracked();
    let until = plan::target_date(None, &recs, today);
    let planned_u = st.txs.with_untracked(|t| utilities::effective_planned(t, &recs, &profile.discipline, today, until));
    let mut bills: Vec<piggy_core::payday::Bill> = vec![];
    for r in recs.iter().filter(|r| r.active && r.kind == Kind::Expense) {
        let mut d = plan::next_pay_date(r, today);
        while d <= until {
            bills.push(piggy_core::payday::Bill { name: r.name.clone(), amount: r.amount, date: d });
            d = plan::next_pay_date(r, d);
        }
    }
    for p in &planned_u {
        if p.date <= until {
            bills.push(piggy_core::payday::Bill { name: p.name.clone(), amount: p.amount, date: p.date.max(today) });
        }
    }
    let schedule = st.txs.with_untracked(|t| piggy_core::cash::Schedule::new(snap.balance, today, until, t, &recs, &loans, &planned_u));
    Some(piggy_core::payday::plan(income, &schedule, bills, &profile.discipline.goals, snap.pace().map(|p| p.0), snap.spent_today_sched))
}

/// ป๊อปอัปวันเงินเข้า: แผนเดียว ยืนยันทีเดียว (หยอดเป้า + ตั้งงบต่อวัน)
pub fn payday_modal(st: AppState, l: Lang, s: piggy_core::payday::Split) -> impl IntoView {
    let m = |v: f64| i18n::money(v);
    let pack = st.pack.get_untracked();
    let is_poke = pack.is_pokemon();
    let bills = s.bills.iter().take(3).map(|b| view! {
        <li>
            <span inner_html=icons::for_pack(pack, "calendar", 26, category::YELLOW)></span>
            <span>{match l {
                Lang::Th => format!("กันไว้จ่าย{} ({})", b.name, i18n::date_short(l, b.date)),
                Lang::En => format!("Keep for {} ({})", b.name, i18n::date_short(l, b.date)),
            }}</span>
            <b>{m(b.amount)}</b>
        </li>
    }).collect_view();
    let save = s.save.clone().map(|(_, name, amount)| view! {
        <li>
            <span inner_html=icons::for_pack(pack, "jar", 26, category::MINT)></span>
            <span>{match l { Lang::Th => format!("หยอดเป้า \"{name}\""), Lang::En => format!("Add to \"{name}\"") }}</span>
            <b>{m(amount)}</b>
        </li>
    });
    let budget = s.per_day;
    let saving = RwSignal::new(false);
    let split = s.clone();
    let apply = move |_| {
        let Some(mut p) = st.profile.get_untracked() else { return };
        if let Some((id, _, amount)) = &split.save {
            if let Some(g) = p.discipline.goals.iter_mut().find(|g| &g.id == id) {
                g.saved = ((g.saved + amount) * 100.0).round() / 100.0;
            }
        }
        if budget >= 1.0 {
            p.daily_budget = Some(budget);
        }
        saving.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    st.modal.set(None);
                    st.notify(match l {
                        Lang::Th => format!("แบ่งเงินแล้ว! ใช้ได้วันละ {}", i18n::money(budget)),
                        Lang::En => format!("Done! {}/day to spend", i18n::money(budget)),
                    });
                }
                Err(e) => {
                    saving.try_set(false);
                    st.notify(e);
                }
            }
        });
    };
    let has_bills = !s.bills.is_empty();
    view! {
        <span class="wiggle">{crate::cast::sticker(crate::cast::Who::Pig, l, 76)}</span>
        <h3>{match l { Lang::Th => format!("เงินเข้า {} แล้ว!", m(s.income)), Lang::En => format!("{} came in!", m(s.income)) }}</h3>
        <p class="muted">{if is_poke {
            tr(l, "พิคาชูแบ่งให้แบบนี้ดีไหม? ⚡", "Pikachu split it like this — looks good? ⚡")
        } else {
            tr(l, "น้องหมูแบ่งให้แบบนี้ดีไหม?", "How about splitting it like this?")
        }}</p>
        <ul class="pay-list">
            {bills}
            {save}
            <li>
                <span inner_html=icons::for_pack(pack, "coin", 26, category::PINK)></span>
                <span>{match l {
                    Lang::Th => format!("ใช้ได้วันละ (ถึง {})", i18n::date_short(l, s.until)),
                    Lang::En => format!("Daily budget (to {})", i18n::date_short(l, s.until)),
                }}</span>
                <b class="pay-day">{m(budget)}</b>
            </li>
        </ul>
        {has_bills.then(|| view! { <p class="small muted">{tr(l, "บิลหักไว้ในงบต่อวันแล้ว ไม่ต้องย้ายเงินเอง", "Bills are already counted in the daily budget")}</p> })}
        <div class="row">
            <button class="btn" on:click=move |_| st.modal.set(None)>{tr(l, "ไม่ต้อง", "Not now")}</button>
            <button class="btn primary" disabled=move || saving.get() on:click=apply>{tr(l, "แบ่งตามนี้", "Split it")}</button>
        </div>
    }
}

/// ป๊อปอัปเมื่อครบวันเป้าหมาย (หรือเลยมาแล้ว): ชวนตั้งวันเป้าหมายรอบใหม่ทันที
pub fn goal_reached_modal(st: AppState, l: Lang, reached: NaiveDate) -> impl IntoView {
    let today = st.clock.get_untracked().today;
    let tomorrow = today + chrono::Duration::days(1);
    let recs = st.recurring.get_untracked();
    let mut suggested = plan::target_date(None, &recs, today);
    if suggested <= today {
        let (ny, nm) = if today.month() == 12 { (today.year() + 1, 1) } else { (today.year(), today.month() + 1) };
        suggested = plan::pay_date(ny, nm, 31);
    }
    let date = RwSignal::new(suggested.format("%Y-%m-%d").to_string());
    let saving = RwSignal::new(false);

    let save_new = move |_| {
        let l = st.lang.get_untracked();
        let Ok(d) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
            st.notify(tr(l, "เลือกวันเป้าหมายใหม่ก่อนนะ", "Please pick a new goal date"));
            return;
        };
        if d <= today {
            st.notify(tr(l, "กรุณาเลือกวันที่ถัดจากวันนี้", "Please pick a date after today"));
            return;
        }
        let Some(mut p) = st.profile.get_untracked() else { return };
        p.goal_date = Some(d);
        saving.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    st.modal.set(None);
                    st.notify(match l {
                        Lang::Th => format!("ตั้งเป้าหมายใหม่ถึง {} แล้ว", i18n::date_short(l, d)),
                        Lang::En => format!("New goal set until {}", i18n::date_short(l, d)),
                    });
                }
                Err(e) => {
                    saving.try_set(false);
                    st.notify(e);
                }
            }
        });
    };

    let clear_goal = move |_| {
        let Some(mut p) = st.profile.get_untracked() else { return };
        p.goal_date = None;
        saving.set(true);
        spawn_local(async move {
            let l = st.lang.get_untracked();
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    st.modal.set(None);
                    st.notify(tr(l, "ล้างวันเป้าหมายแล้ว", "Goal date cleared"));
                }
                Err(e) => {
                    saving.try_set(false);
                    st.notify(e);
                }
            }
        });
    };

    let title = match (reached == today, l) {
        (true, Lang::Th) => "ครบวันเป้าหมายวันนี้แล้ว!".to_string(),
        (true, Lang::En) => "Goal date reached today!".to_string(),
        (false, Lang::Th) => format!("เลยวันเป้าหมาย ({}) แล้ว", i18n::date_short(l, reached)),
        (false, Lang::En) => format!("Goal date ({}) has passed", i18n::date_short(l, reached)),
    };
    let min_date = tomorrow.format("%Y-%m-%d").to_string();

    view! {
        <span inner_html=icons::for_pack(st.pack.get_untracked(), "flag", 58, category::MINT)></span>
        <h3>{title}</h3>
        <p class="muted">{tr(l, "ตั้งวันเป้าหมายรอบใหม่เพื่อคำนวณงบต่อวัน", "Set a new goal date to keep planning your daily budget.")}</p>
        <div class="goal-modal-field">
            <label>{tr(l, "อยากให้เงินพอใช้ถึงวันที่", "Make my money last until")}</label>
            <input type="date" min=min_date prop:value=move || date.get() on:input=move |e| date.set(event_target_value(&e))/>
        </div>
        <div class="row">
            <button class="btn" disabled=move || saving.get() on:click=clear_goal>{tr(l, "ล้างเป้าหมาย", "Clear goal")}</button>
            <button class="btn primary" disabled=move || saving.get() on:click=save_new>{tr(l, "บันทึกวันใหม่", "Save new date")}</button>
        </div>
    }
}

/// แถบหัวของหน้าย่อย พร้อมปุ่มย้อนกลับ + ตัวละครประจำหน้า (ถ้าระบุ)
#[component]
pub fn SubHeader(
    th: &'static str,
    en: &'static str,
    icon: &'static str,
    color: &'static str,
    #[prop(optional)] buddy: Option<crate::cast::Who>,
) -> impl IntoView {
    let st = use_app();
    view! {
        <div class="sub-head">
            <button class="icon-btn" on:click=move |_| st.tab.set(Tab::Home) inner_html=move || icons::for_pack(st.pack.get(), "back", 22, "#fff")></button>
            <span inner_html=move || icons::for_pack(st.pack.get(), icon, 36, color)></span>
            <h2 class="hand">{move || tr(st.lang.get(), th, en)}</h2>
        </div>
        {buddy.map(|who| view! { <crate::cast::Buddy who=who/> })}
    }
}

/// แปลงข้อความเป็นตัวเลขเงิน ("1,200" → 1200, "๑๒๓.๕๐" → 123.5)
pub fn parse_money(s: &str) -> Option<f64> {
    let normalized: String = s
        .chars()
        .filter_map(|c| match c {
            '\u{0E50}'..='\u{0E59}' => char::from_u32('0' as u32 + (c as u32 - '\u{0E50}' as u32)),
            '−' | '–' | '—' | '\u{2011}' => Some('-'),
            '．' => Some('.'),
            ',' | '฿' => None,
            _ if c.is_whitespace() => None,
            _ => Some(c),
        })
        .collect();
    if normalized.is_empty() {
        return None;
    }
    let v = normalized.parse::<f64>().ok().filter(|v| v.is_finite())?;
    let r = (v * 100.0).round() / 100.0;
    Some(if r == 0.0 { 0.0 } else { r })
}

/// จัดรูปแบบตัวเลขสำหรับช่องกรอกเงิน (แสดงทศนิยม 2 ตำแหน่งเฉพาะเมื่อไม่ลงตัวเป็นบาทเต็ม)
pub fn fmt_money_input(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let cents = (v * 100.0).round() as i64;
    if cents == 0 {
        return "0".into();
    }
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let (whole, frac) = (abs / 100, abs % 100);
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{frac:02}")
    }
}

/// ข้อความเตือนงบรายหมวด เช่น "เครื่องดื่ม ใช้ไป 85% ของงบเดือนนี้"
pub fn category_alert_text(l: Lang, c: &CategoryStatus) -> String {
    let cat = category::find_or_other(Kind::Expense, &c.category);
    let pct = (c.spent / c.limit * 100.0).round();
    match (c.level, l) {
        (dis::Level::Over, Lang::Th) => format!("{} เกินงบเดือนนี้แล้ว ({} / {})", cat_name(l, cat), i18n::money(c.spent), i18n::money(c.limit)),
        (dis::Level::Over, Lang::En) => format!("{} is over this month's budget ({} / {})", cat_name(l, cat), i18n::money(c.spent), i18n::money(c.limit)),
        (_, Lang::Th) => format!("{} ใช้ไป {pct}% ของงบเดือนนี้แล้ว", cat_name(l, cat)),
        (_, Lang::En) => format!("{} has used {pct}% of this month's budget", cat_name(l, cat)),
    }
}

pub fn daily_scope_label(l: Lang, scope: &dis::DailyBudgetScope) -> String {
    match scope {
        dis::DailyBudgetScope::FoodDrinkSnack => tr(l, "ค่ากิน-ดื่ม", "Food & drinks").into(),
        dis::DailyBudgetScope::FoodOnly => tr(l, "ค่าอาหาร", "Food only").into(),
        dis::DailyBudgetScope::All => tr(l, "ทุกหมวด", "All expenses").into(),
        dis::DailyBudgetScope::Custom { categories } => {
            let names: Vec<&'static str> = categories
                .iter()
                .map(|id| cat_name(l, category::find_or_other(Kind::Expense, id)))
                .collect();
            if names.len() <= 2 {
                names.join("+")
            } else {
                match l {
                    Lang::Th => format!("{} + อีก {} หมวด", names[0], names.len() - 1),
                    Lang::En => format!("{} + {} more", names[0], names.len() - 1),
                }
            }
        }
    }
}

/// การ์ดจำค่าน้ำ-ค่าไฟ (เดือนนี้ vs เดือนที่แล้ว + ส่วนต่าง + จดไว + กันสำรองล่วงหน้าในคำทำนาย)
#[component]
pub fn UtilityBillsCard(#[prop(optional)] compact: bool) -> impl IntoView {
    let st = use_app();
    let elec_open = RwSignal::new(false);
    let elec_amt = RwSignal::new(String::new());
    let elec_date = RwSignal::new(i18n::today().format("%Y-%m-%d").to_string());
    let elec_saving = RwSignal::new(false);

    let water_open = RwSignal::new(false);
    let water_amt = RwSignal::new(String::new());
    let water_date = RwSignal::new(i18n::today().format("%Y-%m-%d").to_string());
    let water_saving = RwSignal::new(false);

    let submit_bill = move |kind: UtilityKind,
                            open: RwSignal<bool>,
                            amt_sig: RwSignal<String>,
                            date_sig: RwSignal<String>,
                            saving_sig: RwSignal<bool>| {
        let l = st.lang.get_untracked();
        let Some(a) = parse_money(&amt_sig.get_untracked()).filter(|v| *v > 0.0 && *v <= 10_000_000.0) else {
            st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
            return;
        };
        let Ok(d) = NaiveDate::parse_from_str(&date_sig.get_untracked(), "%Y-%m-%d") else {
            st.notify(tr(l, "วันที่ไม่ถูกต้อง", "Invalid date"));
            return;
        };
        let tx = NewTx {
            kind: Kind::Expense,
            amount: a,
            category: "bills".into(),
            note: Some(kind.default_note_th().into()),
            date: d,
        };
        saving_sig.set(true);
        spawn_local(async move {
            match api::add_tx_or_queue(st, &tx).await {
                Ok((saved, queued)) => {
                    st.txs.update(|v| {
                        v.insert(0, saved);
                        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
                    });
                    st.persist_cache();
                    amt_sig.try_set(String::new());
                    open.try_set(false);
                    let l = st.lang.get_untracked();
                    st.notify(if queued {
                        tr(l, "เก็บไว้ในเครื่องแล้ว จะซิงก์เมื่อมีเน็ต", "Saved offline — will sync when online")
                    } else {
                        tr(l, "จดบิลแล้ว!", "Bill logged!")
                    });
                }
                Err(e) => st.notify(e),
            }
            saving_sig.try_set(false);
        });
    };

    let render_tile = move |l: Lang,
                            u: UtilityStatus,
                            open: RwSignal<bool>,
                            amt_sig: RwSignal<String>,
                            date_sig: RwSignal<String>,
                            saving_sig: RwSignal<bool>| {
        let is_elec = u.kind == UtilityKind::Electricity;
        let title = if is_elec { tr(l, "ค่าไฟ", "Electricity") } else { tr(l, "ค่าน้ำ", "Water") };
        let icon = if is_elec { "bolt" } else { "drop" };
        let color = if is_elec { category::YELLOW } else { category::BLUE };

        let badge = match &u.this_month {
            Some(m) => view! {
                <span class="chip ok">{match l {
                    Lang::Th => format!("จ่ายแล้ว {}", i18n::date_short(l, m.latest_date)),
                    Lang::En => format!("Paid {}", i18n::date_short(l, m.latest_date)),
                }}</span>
            }.into_any(),
            None => view! {
                <span class="chip">{tr(l, "ยังไม่จ่ายเดือนนี้", "Unpaid")}</span>
            }.into_any(),
        };

        let cur_val = u.this_month.as_ref().map(|m| i18n::money(m.total)).unwrap_or_else(|| "—".into());
        let (prev_lbl, prev_val, hint_amt) = if let Some(prev) = &u.last_month {
            (tr(l, "เดือนที่แล้ว", "Last month").to_string(), i18n::money(prev.total), Some(prev.total))
        } else if let Some(prior) = &u.latest_prior {
            let lbl = match l {
                Lang::Th => format!("ล่าสุด ({})", i18n::month_short(l, prior.month)),
                Lang::En => format!("Latest ({})", i18n::month_short(l, prior.month)),
            };
            (lbl, i18n::money(prior.total), Some(prior.total))
        } else {
            (tr(l, "เดือนที่แล้ว", "Last month").to_string(), tr(l, "ยังไม่มีข้อมูล", "No history").into(), None)
        };

        let diff_view = u.diff.map(|d| {
            let pct = u.diff_pct.map(|p| format!(" ({:+.0}%)", p)).unwrap_or_default();
            if d > 0.005 {
                let txt = match l {
                    Lang::Th => format!("แพงขึ้น +{}{} เทียบเดือนก่อน", i18n::money(d), pct),
                    Lang::En => format!("+{}{} vs last mo", i18n::money(d), pct),
                };
                view! { <div class="util-diff up">{txt}</div> }.into_any()
            } else if d < -0.005 {
                let txt = match l {
                    Lang::Th => format!("ลดลง −{}{} เทียบเดือนก่อน", i18n::money(-d), pct),
                    Lang::En => format!("−{}{} vs last mo", i18n::money(-d), pct),
                };
                view! { <div class="util-diff down">{txt}</div> }.into_any()
            } else {
                view! { <div class="util-diff same">{tr(l, "เท่าเดือนก่อน", "Same as last month")}</div> }.into_any()
            }
        });

        let reserve_line = u.pending_reserve.map(|(due, amt)| {
            let txt = match l {
                Lang::Th => format!("กันสำรองในคำทำนาย {} (~{})", i18n::money(amt), i18n::date_short(l, due)),
                Lang::En => format!("Reserved in forecast: {} (~{})", i18n::money(amt), i18n::date_short(l, due)),
            };
            view! { <p class="small muted util-res">{txt}</p> }
        });

        let hist_strip = (u.recent_months.len() >= 2).then(|| {
            let chips = u.recent_months.iter().map(|m| {
                view! {
                    <span class="util-m">{format!("{} {}", i18n::month_short(l, m.month), i18n::money(m.total))}</span>
                }
            }).collect_view();
            view! { <div class="util-hist">{chips}</div> }
        });

        let toggle_lbl = if u.this_month.is_some() {
            tr(l, "+ จดเพิ่ม", "+ Log more")
        } else {
            tr(l, "จดยอดเดือนนี้", "Log this month")
        };
        let ph = hint_amt.map(fmt_money_input).unwrap_or_else(|| "0".into());
        let kind = u.kind;

        view! {
            <div class="util-tile">
                <div class="util-head">
                    <span class="util-title">
                        <span inner_html=icons::svg(icon, 26, color)></span>
                        <b>{title}</b>
                    </span>
                    {badge}
                </div>
                <div class="util-nums">
                    <div>
                        <small>{tr(l, "เดือนนี้", "This month")}</small>
                        <b class="mid">{cur_val}</b>
                    </div>
                    <div>
                        <small>{prev_lbl}</small>
                        <b>{prev_val}</b>
                    </div>
                </div>
                {diff_view}
                {reserve_line}
                {hist_strip}
                <button type="button" class="link util-add-btn" on:click=move |_| open.update(|v| *v = !*v)>
                    {move || if open.get() { tr(st.lang.get(), "ปิด", "Close") } else { toggle_lbl }}
                </button>
                <Show when=move || open.get()>
                    <div class="util-form">
                        <div class="money-input">
                            <span>"฿"</span>
                            <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false"
                                placeholder=ph.clone()
                                prop:value=move || amt_sig.get()
                                on:input=move |e| amt_sig.set(event_target_value(&e))/>
                        </div>
                        {hint_amt.map(|ha| {
                            let val_str = fmt_money_input(ha);
                            let txt = match l {
                                Lang::Th => format!("ใช้ยอดเดิม {}", i18n::money(ha)),
                                Lang::En => format!("Use {}", i18n::money(ha)),
                            };
                            view! {
                                <button type="button" class="chip" on:click=move |_| amt_sig.set(val_str.clone())>{txt}</button>
                            }
                        })}
                        <input type="date" prop:value=move || date_sig.get() on:input=move |e| date_sig.set(event_target_value(&e))/>
                        <button type="button" class="btn primary small" disabled=move || saving_sig.get()
                            on:click=move |_| submit_bill(kind, open, amt_sig, date_sig, saving_sig)>
                            {move || if saving_sig.get() { tr(st.lang.get(), "กำลังบันทึก...", "Saving...") } else { tr(st.lang.get(), "บันทึก", "Save") }}
                        </button>
                    </div>
                </Show>
            </div>
        }
    };

    view! {
        <div class="card util-card pop" style="--i:0">
            <div class="row between">
                <h3 class="hand">{move || tr(st.lang.get(), "ค่าน้ำ · ค่าไฟ", "Water & Electricity")}</h3>
                <span class="small muted">{move || tr(st.lang.get(), "เดือนนี้เทียบเดือนที่แล้ว", "This month vs last")}</span>
            </div>
            {move || {
                let l = st.lang.get();
                let today = st.today.get();
                let profile = st.profile.get().unwrap_or_default();
                let recs = st.recurring.get();
                let ov = st.txs.with(|t| utilities::overview(t, &recs, &profile.discipline, today));
                let total_res_c: i64 = [ov.electricity.pending_reserve, ov.water.pending_reserve]
                    .into_iter()
                    .flatten()
                    .map(|(_, a)| piggy_core::cash::satang(a))
                    .sum();
                let reserve_on = profile.discipline.utilities.reserve_in_forecast;
                view! {
                    <div class="util-grid">
                        {render_tile(l, ov.electricity, elec_open, elec_amt, elec_date, elec_saving)}
                        {render_tile(l, ov.water, water_open, water_amt, water_date, water_saving)}
                    </div>
                    {(!compact).then(|| view! {
                        <label class="check util-toggle">
                            <input type="checkbox" prop:checked=reserve_on on:change=move |e| {
                                let v = event_target_checked(&e);
                                st.update_discipline(|d| d.utilities.reserve_in_forecast = v);
                            }/>
                            <span>{tr(l, "กันเงินสำรองค่าน้ำค่าไฟล่วงหน้าในคำทำนาย (อิงยอดเดือนที่แล้ว)", "Reserve unpaid water/electricity bills in forecast (from last month)")}</span>
                        </label>
                    })}
                    {(reserve_on && total_res_c > 0).then(|| {
                        let tot = piggy_core::cash::baht(total_res_c);
                        let msg = match l {
                            Lang::Th => format!("กันสำรองค่าน้ำค่าไฟเดือนนี้ไว้แล้ว {} ในคำทำนาย", i18n::money(tot)),
                            Lang::En => format!("{} reserved for unpaid utility bills in forecast", i18n::money(tot)),
                        };
                        view! { <p class="small muted">{msg}</p> }
                    })}
                }
            }}
        </div>
    }
}

/// สร้าง id สั้นๆ สำหรับรายการในก้อน JSON (เป้าออม / อยากได้)
pub fn new_id() -> String {
    format!("{:x}{:x}", js_sys::Date::now() as u64, (js_sys::Math::random() * 1e9) as u64)
}

#[cfg(test)]
mod money_input_tests {
    use super::{fmt_money_input, parse_money};

    #[test]
    fn parses_decimal_thai_digits_and_formatted_money() {
        assert_eq!(parse_money("1234.56"), Some(1234.56));
        assert_eq!(parse_money("0.75"), Some(0.75));
        assert_eq!(parse_money(".5"), Some(0.5));
        assert_eq!(parse_money("-42.50"), Some(-42.5));
        assert_eq!(parse_money("1,234.50"), Some(1234.5));
        assert_eq!(parse_money("฿ 1,234.50"), Some(1234.5));
        assert_eq!(parse_money("๑,๒๓๔.๕๐"), Some(1234.5));
        assert_eq!(parse_money("−10.25"), Some(-10.25));
        assert_eq!(parse_money("12.345"), Some(12.35));
        assert_eq!(parse_money("-0.001"), Some(0.0));
        assert_eq!(parse_money(""), None);
        assert_eq!(parse_money("   "), None);
        assert_eq!(parse_money("abc"), None);
        assert_eq!(parse_money("NaN"), None);
        assert_eq!(parse_money("inf"), None);
    }

    #[test]
    fn formats_money_inputs_cleanly() {
        assert_eq!(fmt_money_input(1234.0), "1234");
        assert_eq!(fmt_money_input(1234.5), "1234.50");
        assert_eq!(fmt_money_input(-12.3), "-12.30");
        assert_eq!(fmt_money_input(-0.001), "0");
        assert_eq!(fmt_money_input(f64::NAN), "0");
    }
}
