//! หน้าวินัยการใช้เงิน: สตรีค + เหรียญ, ชาเลนจ์ประจำสัปดาห์, งบรายหมวด

use super::{cat_name, category_alert_text, fmt_money_input, parse_money, snapshot, SubHeader};
use chrono::{Datelike, Months};
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::sketch;
use crate::state::{use_app, Tab};
use leptos::prelude::*;
use piggy_core::category::{self, YELLOW};
use piggy_core::discipline::{self as dis, Challenge, ChallengeKind, ChallengeResult, Level};
use piggy_core::Kind;

fn kind_label(l: Lang, k: ChallengeKind, target: f64, cat: Option<&str>) -> String {
    let cat_txt = cat.map(|c| cat_name(l, category::find_or_other(Kind::Expense, c))).unwrap_or("");
    match (k, l) {
        (ChallengeKind::NoSpendDays, Lang::Th) => format!("งดใช้เงิน {} วันในสัปดาห์นี้", target as i64),
        (ChallengeKind::NoSpendDays, Lang::En) => format!("{} no-spend days this week", target as i64),
        (ChallengeKind::CategoryCap, Lang::Th) => format!("{cat_txt} ไม่เกิน {} ทั้งสัปดาห์", i18n::money(target)),
        (ChallengeKind::CategoryCap, Lang::En) => format!("{cat_txt} under {} this week", i18n::money(target)),
        (ChallengeKind::NoShopping, Lang::Th) => "ไม่ช้อปปิ้งเลยทั้งสัปดาห์".into(),
        (ChallengeKind::NoShopping, Lang::En) => "No shopping all week".into(),
        (ChallengeKind::StayInBudget, Lang::Th) => "ใช้ไม่เกินงบทุกวัน 7 วัน".into(),
        (ChallengeKind::StayInBudget, Lang::En) => "Stay in budget all 7 days".into(),
    }
}

#[component]
pub fn DisciplinePage() -> impl IntoView {
    let st = use_app();
    // ฟอร์มเริ่มชาเลนจ์
    let ch_kind = RwSignal::new(ChallengeKind::NoSpendDays);
    let ch_days = RwSignal::new("2".to_string());
    let ch_cat = RwSignal::new("drink".to_string());
    let ch_amount = RwSignal::new("200".to_string());
    // ฟอร์มงบรายหมวด
    let lim_cat = RwSignal::new("drink".to_string());
    let lim_amount = RwSignal::new(String::new());

    // ชาเลนจ์ที่จบสัปดาห์แล้ว → ย้ายไปประวัติ (ทำครั้งเดียวตอนเปิดหน้า)
    {
        let snap = snapshot(st);
        if let Some((c, p)) = snap.challenge {
            if p.finished {
                st.update_discipline(move |d| {
                    d.history.push(ChallengeResult { kind: c.kind, week: c.week, won: p.won == Some(true) });
                    if d.history.len() > 200 {
                        let drop_n = d.history.len() - 200;
                        d.history.drain(..drop_n);
                    }
                    d.challenge = None;
                });
            }
        }
    }

    let start_challenge = move |_| {
        let l = st.lang.get_untracked();
        let k = ch_kind.get_untracked();
        let (target, cat) = match k {
            ChallengeKind::NoSpendDays => (ch_days.get_untracked().parse::<f64>().unwrap_or(2.0).clamp(1.0, 7.0), None),
            ChallengeKind::CategoryCap => {
                let Some(a) = parse_money(&ch_amount.get_untracked()).filter(|a| *a >= 0.0) else {
                    st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
                    return;
                };
                (a, Some(ch_cat.get_untracked()))
            }
            _ => (0.0, None),
        };
        if k == ChallengeKind::StayInBudget && snapshot(st).today_budget.is_none() {
            st.notify(tr(l, "ตั้งงบต่อวันหรือวันเป้าหมายในหน้าตั้งค่าก่อนนะ", "Set a daily budget or goal date first"));
            return;
        }
        let week = dis::week_start(i18n::today());
        st.update_discipline(move |d| d.challenge = Some(Challenge { kind: k, week, target, category: cat }));
        st.notify(tr(l, "เริ่มชาเลนจ์แล้ว สู้ๆ!", "Challenge started — you got this!"));
    };

    let set_limit = move |_| {
        let l = st.lang.get_untracked();
        let Some(a) = parse_money(&lim_amount.get_untracked()).filter(|a| *a > 0.0) else {
            st.notify(tr(l, "ใส่งบต่อเดือนก่อนนะ", "Enter a monthly amount"));
            return;
        };
        let c = lim_cat.get_untracked();
        st.update_discipline(move |d| {
            d.category_limits.insert(c, a);
        });
        lim_amount.set(String::new());
        st.notify(tr(l, "ตั้งงบรายหมวดแล้ว", "Category budget set"));
    };

    view! {
        <SubHeader th="วินัยการเงิน" en="Money habits" icon="flame" color="#ffb27a" buddy=crate::cast::Who::Shiba/>
        <MonthlyBudget/>

        // ── สตรีค + หมู + เหรียญ ──
        {move || {
            let l = st.lang.get();
            let pack = st.pack.get();
            let is_poke = pack.is_pokemon();
            let snap = snapshot(st);
            let Some(s) = snap.streak else {
                return view! {
                    <div class="card pop" style="--i:0">
                        <p>{tr(l, "ตั้งงบหรือวันเป้าเพื่อเริ่มนับสตรีค",
                            "Set a budget or goal to start a streak")}</p>
                        <button class="btn primary" on:click=move |_| st.tab.set(Tab::Settings)>{tr(l, "ไปตั้งค่า", "Go to Settings")}</button>
                    </div>
                }.into_any();
            };
            let next = dis::next_badge(s.current).map(|n| match (l, is_poke) {
                (Lang::Th, true) => format!("อีก {} วันปลดล็อกเข็มกลัดยิม {n} วัน", n - s.current),
                (Lang::En, true) => format!("{} more days to the {n}-day Gym Badge", n - s.current),
                (Lang::Th, false) => format!("อีก {} วันได้เหรียญ {} วัน", n - s.current, n),
                (Lang::En, false) => format!("{} more days to the {}-day medal", n - s.current, n),
            });
            let mood_txt = if is_poke {
                match (snap.mood, l) {
                    (dis::Mood::Happy, Lang::Th) => "พิคาชูพลังเต็มเปี่ยม! รักษาวินัยสุดยอดไปเลยเทรนเนอร์",
                    (dis::Mood::Happy, Lang::En) => "Pikachu is super charged — awesome discipline, Trainer!",
                    (dis::Mood::Okay, Lang::Th) => "คู่หูพร้อมลุย ไปต่อกันเลย!",
                    (dis::Mood::Okay, Lang::En) => "Your partner is ready — keep it going!",
                    (dis::Mood::Worried, Lang::Th) => "แถบ HP เริ่มลดแล้ว ระวังงบหน่อยนะเทรนเนอร์",
                    (dis::Mood::Worried, Lang::En) => "HP is dipping — watch your pace, Trainer",
                    (dis::Mood::Sad, Lang::Th) => "วันนี้ใช้เกินงบแล้ว แวะพักที่ Poké Center ก่อนนะ",
                    (dis::Mood::Sad, Lang::En) => "Over budget today — time to rest at the Poké Center",
                }
            } else {
                match (snap.mood, l) {
                    (dis::Mood::Happy, Lang::Th) => "หมูอารมณ์ดีมาก! ใช้เงินเก่งสุดๆ",
                    (dis::Mood::Happy, Lang::En) => "Piggy is thrilled — great job!",
                    (dis::Mood::Okay, Lang::Th) => "หมูสบายดี ไปต่อกันเลย",
                    (dis::Mood::Okay, Lang::En) => "Piggy is doing fine",
                    (dis::Mood::Worried, Lang::Th) => "หมูเริ่มกังวลแล้ว ระวังหน่อยนะ",
                    (dis::Mood::Worried, Lang::En) => "Piggy is getting worried",
                    (dis::Mood::Sad, Lang::Th) => "หมูเศร้า วันนี้ใช้เกินงบแล้ว",
                    (dis::Mood::Sad, Lang::En) => "Piggy is sad — over budget today",
                }
            };
            let earned = dis::badges_earned(s.best);
            let medals = dis::BADGES.iter().enumerate().map(|(i, b)| {
                let got = i < earned;
                if is_poke {
                    view! {
                        <div class="medal poke-gym-badge" class:locked=!got>
                            <span class="badge-slot" inner_html=crate::pack::gym_badge_svg(i, got, 44)></span>
                            <small>{format!("{b}d")}</small>
                        </div>
                    }
                    .into_any()
                } else {
                    view! {
                        <div class="medal" class:locked=!got>
                            <span inner_html=icons::svg("medal", 40, if got { YELLOW } else { "#eeeeee" })></span>
                            <small>{format!("{b}")}</small>
                        </div>
                    }
                    .into_any()
                }
            }).collect_view();
            let mood_visual = if is_poke {
                view! { <span class="mood-big poke-mood-stage">{crate::cast::sticker(crate::cast::Who::Pig, l, 92)}</span> }.into_any()
            } else {
                view! { <span class="mood-big" inner_html=icons::svg(snap.mood_icon(), 84, "#ffc2d1")></span> }.into_any()
            };
            view! {
                <div class="card streak-card pop" class:poke-gym-card=is_poke style="--i:0">
                    <div class="streak-top">
                        {mood_visual}
                        <div>
                            <div class="streak-num"><span inner_html=icons::for_pack(pack, "flame", 34, "#ffb27a")></span>{s.current}</div>
                            <small>{tr(l, "วันติดที่อยู่ในงบ", "days in budget")}</small>
                        </div>
                    </div>
                    <p class="hand mood-txt">{mood_txt}</p>
                    {(!snap.daily_scope.is_all()).then(|| {
                        let scope_txt = match l {
                            Lang::Th => format!("นับเฉพาะ: {}", super::daily_scope_label(l, &snap.daily_scope)),
                            Lang::En => format!("Tracking: {}", super::daily_scope_label(l, &snap.daily_scope)),
                        };
                        view! { <p class="small muted">{scope_txt}</p> }
                    })}
                    <p class="small muted">{match l {
                        Lang::Th => format!("สถิติดีสุด {} วัน · งดใช้เงิน {} วันใน 30 วัน", s.best, s.no_spend_30),
                        Lang::En => format!("Best {} days · {} no-spend days in the last 30", s.best, s.no_spend_30),
                    }}</p>
                    {is_poke.then(|| view! {
                        <div class="poke-case-label">{tr(l, "กล่องเข็มกลัดยิม (GYM BADGE CASE)", "GYM BADGE CASE")}</div>
                    })}
                    <div class="medals" class:poke-badge-case=is_poke>{medals}</div>
                    {next.map(|t| view! { <p class="small">{t}</p> })}
                </div>
            }.into_any()
        }}

        // ── ชาเลนจ์ ──
        {move || {
            let l = st.lang.get();
            let pack = st.pack.get();
            let is_poke = pack.is_pokemon();
            let snap = snapshot(st);
            let wins = st.profile.with(|p| p.as_ref().map(|p| p.discipline.history.iter().filter(|h| h.won).count()).unwrap_or(0));
            let head = view! {
                <div class="row between">
                    <h3 class="hand">{tr(l, "ชาเลนจ์สัปดาห์นี้", "This week's challenge")}</h3>
                    <span class="chip"><span inner_html=icons::for_pack(pack, "trophy", 20, YELLOW)></span>{format!(" {wins}")}</span>
                </div>
            };
            match snap.challenge {
                Some((c, p)) => {
                    let label = kind_label(l, c.kind, c.target, c.category.as_deref());
                    let (status, cls) = match p.won {
                        Some(true) => (tr(l, "สำเร็จแล้ว! เก่งมาก", "Done — well played!").to_string(), "green"),
                        Some(false) => (tr(l, "พลาดแล้ว ไม่เป็นไร สัปดาห์หน้าลองใหม่", "Missed it — try again next week").to_string(), "red"),
                        None => (match l {
                            Lang::Th => format!("เหลืออีก {} วัน", p.days_left),
                            Lang::En => format!("{} days left", p.days_left),
                        }, ""),
                    };
                    let value = match c.kind {
                        ChallengeKind::NoSpendDays | ChallengeKind::StayInBudget => format!("{} / {}", p.value as i64, p.target as i64),
                        _ => format!("{} / {}", money(p.value), money(p.target)),
                    };
                    let pct = match c.kind {
                        ChallengeKind::NoSpendDays | ChallengeKind::StayInBudget => p.value / p.target.max(1.0),
                        _ => if p.target > 0.0 { p.value / p.target } else if p.value > 0.0 { 2.0 } else { 0.0 },
                    };
                    view! {
                        <div class="card tilt-r pop" style="--i:1">
                            {head}
                            <p><b>{label}</b></p>
                            <span class="w100" inner_html=sketch::progress_themed(is_poke, pct, "#ffd3b0", "challenge", sketch::BarKind::Exp)></span>
                            <div class="row between small"><span>{value}</span><span class=cls>{status}</span></div>
                            <button class="link" on:click=move |_| st.update_discipline(|d| d.challenge = None)>
                                {tr(l, "ยกเลิกชาเลนจ์", "Cancel challenge")}
                            </button>
                        </div>
                    }.into_any()
                }
                None => view! {
                    <div class="card tilt-r pop" style="--i:1">
                        {head}
                        <div class="challenge-pick">
                            {[ChallengeKind::NoSpendDays, ChallengeKind::CategoryCap, ChallengeKind::NoShopping, ChallengeKind::StayInBudget]
                                .into_iter()
                                .map(|k| {
                                    let label = match (k, l) {
                                        (ChallengeKind::NoSpendDays, Lang::Th) => "งดใช้เงิน N วัน",
                                        (ChallengeKind::NoSpendDays, Lang::En) => "No-spend days",
                                        (ChallengeKind::CategoryCap, Lang::Th) => "คุมงบหมวดเดียว",
                                        (ChallengeKind::CategoryCap, Lang::En) => "Cap one category",
                                        (ChallengeKind::NoShopping, Lang::Th) => "ไม่ช้อปปิ้ง",
                                        (ChallengeKind::NoShopping, Lang::En) => "No shopping",
                                        (ChallengeKind::StayInBudget, Lang::Th) => "อยู่ในงบทุกวัน",
                                        (ChallengeKind::StayInBudget, Lang::En) => "In budget daily",
                                    };
                                    view! { <button class="chip" class:on=move || ch_kind.get() == k on:click=move |_| ch_kind.set(k)>{label}</button> }
                                })
                                .collect_view()}
                        </div>
                        <Show when=move || ch_kind.get() == ChallengeKind::NoSpendDays>
                            <label>{move || tr(st.lang.get(), "จำนวนวันที่จะไม่ใช้เงินเลย", "How many no-spend days")}</label>
                            <input type="number" min="1" max="7" prop:value=move || ch_days.get() on:input=move |e| ch_days.set(event_target_value(&e))/>
                        </Show>
                        <Show when=move || ch_kind.get() == ChallengeKind::CategoryCap>
                            <div class="two-col">
                                <div>
                                    <label>{move || tr(st.lang.get(), "หมวด", "Category")}</label>
                                    <select on:change=move |e| ch_cat.set(event_target_value(&e))>
                                        {move || category::list(Kind::Expense).iter().map(|c| {
                                            let l = st.lang.get();
                                            view! { <option value=c.id selected=move || ch_cat.get() == c.id>{cat_name(l, c)}</option> }
                                        }).collect_view()}
                                    </select>
                                </div>
                                <div>
                                    <label>{move || tr(st.lang.get(), "ไม่เกิน (บาท)", "Max (฿)")}</label>
                                    <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" prop:value=move || ch_amount.get() on:input=move |e| ch_amount.set(event_target_value(&e))/>
                                </div>
                            </div>
                        </Show>
                        <button class="btn primary" on:click=start_challenge>{tr(l, "เริ่มชาเลนจ์", "Start challenge")}</button>
                    </div>
                }.into_any(),
            }
        }}

        // ── งบรายหมวด ──
        <div class="card pop" style="--i:2">
            <h3 class="hand">{move || tr(st.lang.get(), "งบรายหมวด (ต่อเดือน)", "Category budgets (monthly)")}</h3>
            {move || {
                let l = st.lang.get();
                let is_poke = st.pack.get().is_pokemon();
                let snap = snapshot(st);
                if snap.categories.is_empty() {
                    return view! { <p class="muted small">{tr(l, "ตั้งงบหมวดที่คุมยาก เช่น เครื่องดื่ม ขนม",
                        "Cap categories like drinks or snacks")}</p> }.into_any();
                }
                snap.categories.iter().map(|c| {
                    let cat = category::find_or_other(Kind::Expense, &c.category);
                    let id = c.category.clone();
                    let color = match c.level { Level::Ok => cat.color, Level::Near => "#ffd3b0", Level::Over => "#f2788f" };
                    let warn = (c.level != Level::Ok).then(|| view! { <small class:red=c.level == Level::Over>{category_alert_text(l, c)}</small> });
                    view! {
                        <div class="cat-row">
                            <span inner_html=icons::svg(cat.icon, 36, cat.color)></span>
                            <div class="cat-row-main">
                                <div class="row between"><b>{cat_name(l, cat)}</b>
                                    <span>{format!("{} / {}", money(c.spent), money(c.limit))}</span></div>
                                <span class="w100" inner_html=sketch::progress_themed(is_poke, c.spent / c.limit, color, &c.category, sketch::BarKind::Hp)></span>
                                {warn}
                            </div>
                            <button class="icon-btn small" on:click=move |_| { let id = id.clone(); st.update_discipline(move |d| { d.category_limits.remove(&id); }); }
                                inner_html=icons::svg("close", 18, "#fff")></button>
                        </div>
                    }
                }).collect_view().into_any()
            }}
            <div class="two-col limit-form">
                <select on:change=move |e| lim_cat.set(event_target_value(&e))>
                    {move || category::list(Kind::Expense).iter().map(|c| {
                        let l = st.lang.get();
                        view! { <option value=c.id selected=move || lim_cat.get() == c.id>{cat_name(l, c)}</option> }
                    }).collect_view()}
                </select>
                <div class="money-input"><span>"฿"</span>
                    <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder=move || tr(st.lang.get(), "ต่อเดือน", "per month")
                        prop:value=move || lim_amount.get() on:input=move |e| lim_amount.set(event_target_value(&e))/>
                </div>
            </div>
            <button class="btn" on:click=set_limit>{move || tr(st.lang.get(), "ตั้งงบหมวดนี้", "Set budget")}</button>
        </div>
    }
}

#[component]
fn MonthlyBudget() -> impl IntoView {
    let st = use_app();
    let selected = RwSignal::new(dis::month_start(st.clock.get_untracked().today));
    let draft = RwSignal::new(None::<String>);
    let limit = Memo::new(move |_| st.profile.with(|p| p.as_ref().and_then(|p| p.discipline.monthly_budgets.get(&selected.get()).copied())));
    let spent = Memo::new(move |_| st.txs.with(|txs| dis::monthly_spent(txs, selected.get(), st.today.get())));
    let amount_text = move || draft.get().unwrap_or_else(|| limit.get().map(fmt_money_input).unwrap_or_default());
    let shift = move |next: bool| {
        let current = selected.get_untracked();
        let next = if next { current.checked_add_months(Months::new(1)) } else { current.checked_sub_months(Months::new(1)) };
        if let Some(month) = next {
            draft.set(None);
            selected.set(month);
        }
    };
    let save = move |amount: Option<f64>| {
        let month = selected.get_untracked();
        leptos::task::spawn_local(async move {
            let result = st.save_preferences(move |d| {
                if let Some(amount) = amount {
                    d.monthly_budgets.insert(month, amount);
                } else {
                    d.monthly_budgets.remove(&month);
                }
            }).await;
            match result {
                Ok(()) => {
                    draft.try_set(None);
                    st.notify(tr(st.lang.get_untracked(), "อัปเดตงบเดือนนี้แล้ว", "Monthly budget updated"));
                }
                Err(e) => st.notify(e),
            }
        });
    };

    view! {
        <section class="card monthly-budget pop" aria-labelledby="monthly-budget-title">
            <div class="monthly-budget-heading">
                <span aria-hidden="true" inner_html=move || icons::for_pack(st.pack.get(), "flag", 34, category::MINT)></span>
                <h3 id="monthly-budget-title" class="hand">{move || tr(st.lang.get(), "งบค่าใช้จ่ายรายเดือน", "Monthly spending budget")}</h3>
            </div>
            <div class="monthly-budget-month">
                <button type="button" class="btn" disabled=move || st.preferences_saving.get() on:click=move |_| shift(false)
                    aria-label=move || tr(st.lang.get(), "เดือนก่อน", "Previous month")>"‹"</button>
                <b aria-live="polite">{move || { let d = selected.get(); i18n::month_name(st.lang.get(), d.year(), d.month()) }}</b>
                <button type="button" class="btn" disabled=move || st.preferences_saving.get() on:click=move |_| shift(true)
                    aria-label=move || tr(st.lang.get(), "เดือนถัดไป", "Next month")>"›"</button>
            </div>
            {move || {
                let l = st.lang.get();
                let is_poke = st.pack.get().is_pokemon();
                let spent = spent.get();
                let limit = limit.get();
                let delta = limit.map(|a| a - spent);
                let over = delta.is_some_and(|a| a < -0.005);
                view! {
                    <div class="monthly-budget-totals" aria-live="polite">
                        <div><small>{tr(l, "จ่ายไปแล้ว", "Spent")}</small><b>{money(spent)}</b></div>
                        {delta.map(|left| view! {
                            <div class:red=over><small>{if over { tr(l, "เกินงบ", "Over budget") } else { tr(l, "เหลือในงบ", "Left in budget") }}</small><b>{money(if over { -left } else { left.max(0.0) })}</b></div>
                        })}
                    </div>
                    {limit.map(|a| view! {
                        <span class="w100" aria-hidden="true" inner_html=sketch::progress_themed(is_poke, spent / a, if over { "#f2788f" } else { category::MINT }, "monthly-overall", sketch::BarKind::Hp)></span>
                    })}
                }
            }}
            <form class="monthly-budget-form" on:submit=move |ev| {
                ev.prevent_default();
                let l = st.lang.get_untracked();
                if let Some(a) = parse_money(&amount_text()).filter(|a| dis::valid_monthly_budget(*a)) {
                    save(Some((a * 100.0).round() / 100.0));
                } else {
                    st.notify(tr(l, "กรอกงบตั้งแต่ 0.01 ถึง 10,000,000 บาท", "Enter a budget between ฿0.01 and ฿10,000,000"));
                }
            }>
                <label class="monthly-budget-amount">
                    <span>{move || tr(st.lang.get(), "งบรวม (บาท)", "Total budget (฿)")}</span>
                    <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" required
                        prop:value=amount_text disabled=move || st.preferences_saving.get()
                        on:input=move |ev| draft.set(Some(event_target_value(&ev)))/>
                </label>
                <button type="submit" class="btn primary" disabled=move || st.preferences_saving.get()>
                    {move || tr(st.lang.get(), "บันทึกงบ", "Save budget")}
                </button>
            </form>
            <Show when=move || limit.get().is_some()>
                <button type="button" class="link small" disabled=move || st.preferences_saving.get() on:click=move |_| save(None)>
                    {move || tr(st.lang.get(), "ล้างงบเดือนนี้", "Remove this month’s budget")}
                </button>
            </Show>
        </section>
    }
}
