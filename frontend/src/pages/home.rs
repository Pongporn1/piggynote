//! หน้าหลัก: เงินคงเหลือ, เงินจะพอใช้ถึงวันไหน, งบวันนี้, รายการล่าสุด
//! ถ้ายังไม่เคยตั้งค่า จะแสดงหน้าต้อนรับให้กรอกเงินที่มีก่อน

use super::{advice_view, category_alert_text, projection_line, snapshot, TxRow};
use crate::api;
use crate::i18n::{self, money, tr};
use crate::icons;
use crate::sketch;
use crate::state::{use_app, Tab};
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::budget;
use piggy_core::category::{BLUE, MINT, PINK, YELLOW};
use piggy_core::plan::{self, Projection};
use chrono::Datelike;
use piggy_core::{Kind, LoanDir, Profile};

#[component]
pub fn HomePage() -> impl IntoView {
    let st = use_app();
    move || {
        if st.profile.with(|p| p.is_none()) {
            return view! { <Welcome/> }.into_any();
        }
        view! { <Dashboard/> }.into_any()
    }
}

#[component]
fn Dashboard() -> impl IntoView {
    let st = use_app();
    move || {
        let l = st.lang.get();
        let pack = st.pack.get();
        let is_poke = pack.is_pokemon();
        let snap = snapshot(st);
        let profile = st.profile.get().unwrap_or_default();
        let recs = st.recurring.get();
        let loans = st.loans.get();
        let today = snap.today;
        let bal = snap.balance;

        // ── การ์ดเตือน (ใช้เกินงบ / แนวโน้มไม่พอ) ──
        let cat_alerts: Vec<String> = snap.category_alerts().iter().map(|c| category_alert_text(l, c)).collect();
        let alert = (snap.warn() || !cat_alerts.is_empty()).then(|| {
            let cat_lines = cat_alerts.iter().map(|t| view! { <p class="small cat-warn">{t.clone()}</p> }).collect_view();
            let title = if snap.over_today() {
                tr(l, "วันนี้ใช้เกินงบแล้ว!", "You're over today's budget!")
            } else if !snap.warn() {
                tr(l, "งบบางหมวดใกล้เต็มแล้ว", "Some category budgets are nearly used up")
            } else {
                tr(l, "ระวัง เงินอาจไม่พอ", "Money may run short")
            };
            view! {
                <div class="card alert pop" style="--i:1">
                    <b class="hand alert-title">{title}</b>
                    {snap.warn().then(|| view! { <p class="small">{projection_line(l, snap.projection)}</p> })}
                    {snap.advice.as_ref().map(|a| advice_view(st, l, a))}
                    {cat_lines}
                </div>
            }
        });

        // ── การ์ดพยากรณ์ ──
        let forecast_quality = snap.mind.as_ref().map(|m| {
            let text = if m.learned.mape.is_none() {
                tr(l, "คาดการณ์เบื้องต้น (ข้อมูลยังน้อย)", "Early estimate (thin data)")
            } else if m.recorded_days * 2 < m.learned.days {
                tr(l, "บันทึกยังไม่ครบหลายวัน · ซ่อน %", "Many blank days · % hidden")
            } else {
                tr(l, "*คำนวณจากประวัติเดิม ไม่ใช่การรับรอง", "*Based on past logs, not a guarantee")
            };
            view! { <p class="forecast-note">{text}</p> }
        });
                let reliable_forecast = snap.mind.as_ref().is_some_and(|m| m.has_forecast_history());
        let forecast_card = match snap.cash_projection {
            Projection::Broke => view! {
                <div class="big red">{tr(l, "เงินที่ใช้ได้หมดแล้ว", "No spendable cash left")}</div>
                <p class="muted">{tr(l, "จดรายรับเพิ่ม หรือแก้ยอดในตั้งค่า", "Add income or update balance in Settings")}</p>
            }.into_any(),
            Projection::NeedData => view! {
                <div class="label">{tr(l, "จากเงินที่มีตอนนี้", "Based on cash in hand")}</div>
                <p class="muted">{tr(l, "ข้อมูลรายจ่ายยังไม่พอคาดว่าเงินจะอยู่ได้ถึงเมื่อไร",
                    "There isn't enough spending history to tell how long your cash will last")}</p>
            }.into_any(),
            Projection::Beyond { .. } if !reliable_forecast => view! {
                <div class="label">{tr(l, "จากเงินที่มีตอนนี้", "Based on cash in hand")}</div>
                <p class="muted">{tr(l, "ข้อมูลรายจ่ายยังไม่พอประเมินระยะยาว", "Spending history is too limited for a long-term estimate")}</p>
            }.into_any(),
            Projection::Beyond { horizon } => view! {
                <div class="label">{tr(l, "จากเงินที่มีตอนนี้", "Based on cash in hand")}</div>
                <div class="big">{tr(l, "คาดว่าพออย่างน้อยถึง ", "Estimated to cover through ")}<span class="hl">{i18n::date_long(l, horizon)}</span></div>
            }.into_any(),
            Projection::Until { until, days } => {
                let short_from = match l {
                    i18n::Lang::Th if days == 0 => "เงินที่มีอาจเริ่มไม่พอภายในพรุ่งนี้".to_string(),
                    i18n::Lang::En if days == 0 => "Cash may start running short by tomorrow".to_string(),
                    i18n::Lang::Th => format!("คาดว่าจะเริ่มไม่พอ {}", i18n::date_short(l, until + chrono::Duration::days(1))),
                    i18n::Lang::En => format!("May run short from {}", i18n::date_short(l, until + chrono::Duration::days(1))),
                };
                let until_label = if days == 0 { tr(l, "วันนี้", "today").to_string() } else { i18n::date_long(l, until) };
                view! {
                    <div class="label">{tr(l, "จากเงินที่มีตอนนี้", "Based on cash in hand")}</div>
                    <div class="big">{tr(l, "คาดว่าพอใช้ถึง ", "Estimated to last until ")}<span class="hl">{until_label}</span></div>
                    <div class="sub">{short_from}</div>
                }.into_any()
            }
        };
        let planned_forecast = (snap.forecast_has_inflows && snap.projection != snap.cash_projection).then(|| {
            let text = match (snap.projection, l) {
                (Projection::Until { until, .. }, i18n::Lang::Th) => format!("ถ้าเงินเข้าตามกำหนด คาดว่าพอถึง {}", i18n::date_long(l, until)),
                (Projection::Until { until, .. }, i18n::Lang::En) => format!("If income arrives as scheduled, estimated to last until {}", i18n::date_long(l, until)),
                (Projection::Beyond { horizon }, i18n::Lang::Th) if reliable_forecast => format!("ถ้าเงินเข้าตามกำหนด คาดว่าพอถึงอย่างน้อย {}", i18n::date_long(l, horizon)),
                (Projection::Beyond { horizon }, i18n::Lang::En) if reliable_forecast => format!("If income arrives as scheduled, estimated to cover through {}", i18n::date_long(l, horizon)),
                _ => tr(l, "มีเงินรอเข้าตามกำหนด · ข้อมูลยังไม่พอประเมินระยะยาว",
                    "Income is scheduled · spending history is too limited for a long-term estimate").to_string(),
            };
            view! { <p class="small muted">{text}</p> }
        });
        let odds = if reliable_forecast {
            let range = snap.mind.as_ref().and_then(|m| m.range).map(|(lo, hi)| {
                format!("{} {}–{}", tr(l, "ช่วงที่คาด", "Estimated range"), i18n::date_short(l, lo), i18n::date_short(l, hi))
            });
            let chance = snap.chance().map(|c| match l {
                i18n::Lang::Th => format!("พอถึง {} {:.0}%", i18n::date_short(l, snap.target), c),
                i18n::Lang::En => format!("{:.0}% to {}", c, i18n::date_short(l, snap.target)),
            });
            range.into_iter().chain(chance).reduce(|a, b| format!("{a} · {b}")).map(|text| {
                let condition = snap.forecast_has_inflows.then(|| tr(l, "ถ้าเงินเข้าตามกำหนด · ", "If income arrives as scheduled · "));
                view! { <p class="small muted odds">{condition}{text}</p> }
            })
        } else {
            None
        };
        let goal_note = match (snap.projection, profile.goal_date.filter(|g| *g >= today)) {
            (Projection::Until { until, .. }, Some(goal)) => Some(goal_compare(pack, l, until, goal)),
            _ => None,
        };

        // รายรับครั้งถัดไป
        let next_income = recs
            .iter()
            .filter(|r| r.active && r.kind == Kind::Income)
            .map(|r| (plan::next_pay_date(r, today), r))
            .min_by_key(|x| x.0)
            .map(|(d, r)| {
                let t = match l {
                    i18n::Lang::Th => format!("เข้าถัดไป: {} {} · {}", r.name, money(r.amount), i18n::date_short(l, d)),
                    i18n::Lang::En => format!("Next in: {} {} · {}", r.name, money(r.amount), i18n::date_short(l, d)),
                };
                view! { <p class="small next-income"><span inner_html=icons::for_pack(pack, "coin", 22, YELLOW)></span>{t}</p> }
            });

        // รายจ่ายประจำที่จะถึงใน 7 วัน (เช่น ค่าหอ) — เตือนให้เผื่อเงินไว้
        let next_bill = recs
            .iter()
            .filter(|r| r.active && r.kind == Kind::Expense)
            .map(|r| (plan::next_pay_date(r, today), r))
            .filter(|(d, _)| (*d - today).num_days() <= 7)
            .min_by_key(|x| x.0)
            .map(|(d, r)| {
                let t = match l {
                    i18n::Lang::Th => format!("บิลถัดไป: {} {} · {}", r.name, money(r.amount), i18n::date_short(l, d)),
                    i18n::Lang::En => format!("Next bill: {} {} · {}", r.name, money(r.amount), i18n::date_short(l, d)),
                };
                view! { <p class="small next-income"><span inner_html=icons::for_pack(pack, "repeat", 22, "#fff")></span>{t}</p> }
            });

        // รายจ่ายก้อนที่วางแผนไว้ ที่จะถึงใน 14 วัน
        let next_planned = profile.discipline.planned
            .iter()
            .filter(|p| (p.date - today).num_days() <= 14)
            .min_by_key(|p| p.date)
            .map(|p| {
                let t = match l {
                    i18n::Lang::Th => format!("แผนจ่าย: {} {} · {}", p.name, money(p.amount), i18n::date_short(l, p.date)),
                    i18n::Lang::En => format!("Planned: {} {} · {}", p.name, money(p.amount), i18n::date_short(l, p.date)),
                };
                view! { <p class="small next-income"><span inner_html=icons::for_pack(pack, "calendar", 22, "#fff")></span>{t}</p> }
            });

        // วันนี้น่าจะใช้อีกเท่าไหร่ (สมองดูจากเวลาตอนนี้ + เวลาที่ปกติใช้เงิน — รวมทุกหมวด)
        let all_scope = snap.daily_scope.is_all();
        let today_more = snap.mind.as_ref().map(|m| m.today_more).filter(|v| *v >= 10.0).map(|v| {
            let t = match (l, all_scope) {
                (i18n::Lang::Th, true) => format!("วันนี้น่าจะใช้อีก ~{}", money(v.round())),
                (i18n::Lang::En, true) => format!("~{} more expected today", money(v.round())),
                (i18n::Lang::Th, false) => format!("วันนี้น่าจะใช้อีก ~{} (ทุกหมวด)", money(v.round())),
                (i18n::Lang::En, false) => format!("~{} more expected today (all categories)", money(v.round())),
            };
            view! { <p class="small muted odds">{t}</p> }
        });

        // วันเป้าหมายครบวันนี้ (หรือเลยมาแล้ว) → ปุ่มเด้งขึ้นมาเตือนให้ตั้งวันใหม่
        let goal_due_btn = profile.goal_date.filter(|g| *g <= today).map(|g| {
            let title = match (g == today, l) {
                (true, i18n::Lang::Th) => format!("ครบเป้าหมายวันนี้แล้ว ({})", i18n::date_short(l, g)),
                (true, i18n::Lang::En) => format!("Goal date reached today ({})", i18n::date_short(l, g)),
                (false, i18n::Lang::Th) => format!("เลยวันเป้าหมาย ({}) แล้ว", i18n::date_short(l, g)),
                (false, i18n::Lang::En) => format!("Goal date ({}) has passed", i18n::date_short(l, g)),
            };
            let sub = tr(l, "ต้องตั้งวันเป้าหมายใหม่ · แตะเพื่อตั้งค่า", "Set a new goal date · tap to update");
            view! {
                <button class="recap-btn goal-due-btn pop" style="--i:1" on:click=move |_| st.modal.set(Some(crate::state::Modal::GoalReached(g)))>
                    <span inner_html=icons::for_pack(pack, "flag", 30, MINT)></span>
                    <span class="goal-due-text">
                        <b>{title}</b>
                        <small>{sub}</small>
                    </span>
                </button>
            }
        });

        // ต้นเดือน (วันที่ 1-3): ชวนดูสรุปของเดือนที่แล้ว
        let month_recap = (today.day() <= 3)
            .then(|| budget::prev_month(today.year(), today.month()))
            .filter(|(y, m)| st.txs.with(|t| budget::month_summary(t, *y, *m, today).is_some()))
            .map(|(y, m)| {
                let t = match l {
                    i18n::Lang::Th => format!("สรุปเดือน{} พร้อมแล้ว", i18n::month_name(l, y, m)),
                    i18n::Lang::En => format!("{} recap ready", i18n::month_name(l, y, m)),
                };
                view! {
                    <button class="recap-btn pop" style="--i:1" on:click=move |_| {
                        st.stats_month.set(Some((y, m)));
                        st.tab.set(Tab::Stats);
                    }>
                        <span inner_html=icons::for_pack(pack, "medal", 30, YELLOW)></span>{t}
                    </button>
                }
            });

        // ── การ์ดวันนี้ ──
        let budget_spent = snap.budget_spent_today;
        let today_card = match snap.today_budget {
            Some(b) => {
                let left = piggy_core::cash::baht(piggy_core::cash::satang(b) - piggy_core::cash::satang(budget_spent));
                let (msg, over) = if left >= 0.0 {
                    (format!("{} {}", tr(l, "ใช้ได้อีก", "You can still spend"), money(left)), false)
                } else {
                    (format!("{} {}", tr(l, "เกินงบไปแล้ว", "Over budget by"), money(-left)), true)
                };
                let source = if profile.daily_budget.is_some() {
                    tr(l, "งบที่ตั้งไว้", "your daily budget").to_string()
                } else {
                    let g = profile.goal_date.unwrap_or(today);
                    match l {
                        i18n::Lang::Th => format!("ให้พอถึง {}", i18n::date_short(l, g)),
                        i18n::Lang::En => format!("to last until {}", i18n::date_short(l, g)),
                    }
                };
                let spent_lbl = if snap.daily_scope.is_all() {
                    tr(l, "วันนี้ใช้ไป", "Spent today").to_string()
                } else {
                    format!("{} ({})", tr(l, "วันนี้ใช้ไป", "Spent today"), super::daily_scope_label(l, &snap.daily_scope))
                };
                let other_line = (!snap.daily_scope.is_all() && snap.other_spent_today > 0.005).then(|| {
                    let t = match l {
                        i18n::Lang::Th => format!("หมวดอื่นวันนี้ {} · รวมจ่ายจริง {}", money(snap.other_spent_today), money(snap.spent_today)),
                        i18n::Lang::En => format!("Other today {} · Total spent {}", money(snap.other_spent_today), money(snap.spent_today)),
                    };
                    view! { <p class="small muted">{t}</p> }
                });
                view! {
                    <div class="row between">
                        <span class="label">{spent_lbl}</span>
                        <span class="label">{format!("{} {} ({})", tr(l, "งบ", "Budget"), money(b), source)}</span>
                    </div>
                    <div class="mid">{money(budget_spent)}</div>
                    <span class="w100" inner_html=sketch::progress_themed(is_poke, budget_spent / b.max(0.01), MINT, "today", sketch::BarKind::Hp)></span>
                    <p class:red=over class:green=!over class="small">{msg}</p>
                    {other_line}
                }.into_any()
            }
            None => view! {
                <div class="label">{tr(l, "วันนี้ใช้ไป", "Spent today")}</div>
                <div class="mid">{money(snap.spent_today)}</div>
                <p class="muted small">{tr(l, "ตั้งงบหรือวันเป้าในตั้งค่า เพื่อดูงบวันนี้",
                    "Set a budget or goal in Settings")}</p>
            }.into_any(),
        };

        // ── เป้าหมาย (แถวในการ์ดสรุป) ──
        let goal_row = profile.goal_date.and_then(|g| {
            snap.goal_budget.map(|p| {
                let line = match (p.days == 1, l) {
                    (true, i18n::Lang::Th) => format!("เป้า {} (วันนี้)", i18n::date_short(l, g)),
                    (true, i18n::Lang::En) => format!("Goal {} (today)", i18n::date_short(l, g)),
                    (false, i18n::Lang::Th) => format!("เป้า {} ({} วัน)", i18n::date_short(l, g), p.days),
                    (false, i18n::Lang::En) => format!("Goal {} ({}d)", i18n::date_short(l, g), p.days),
                };
                let amount = if p.days == 1 {
                    if p.left_today >= 0.0 {
                        view! {
                            <b>{tr(l, "วันนี้เหลือใช้ได้ ", "")}<span class="hl">{money(p.left_today)}</span>{tr(l, "", " left for today")}</b>
                        }.into_any()
                    } else {
                        view! {
                            <b class="red">{tr(l, "วันนี้ใช้เกินเป้าแล้ว ", "Over today's goal by ")}<span>{money(-p.left_today)}</span></b>
                        }.into_any()
                    }
                } else {
                    view! {
                        <b>{tr(l, "กรอบใช้จ่ายวันละ ", "Daily allowance ")}<span class="hl">{money(p.per_day.floor())}</span></b>
                    }.into_any()
                };
                view! {
                    <div class="sum-row">
                        <span inner_html=icons::for_pack(pack, "flag", 30, MINT)></span>
                        <div class="sum-main">
                            <span>{line}</span>
                            {amount}
                            {(p.days > 1).then(|| view! {
                                <small class="muted">{if snap.goal_depends_on_income {
                                    tr(l, "รวมที่จ่ายไปแล้ววันนี้ · ใช้ได้ถ้าเงินเข้าตามกำหนด", "Includes today's spending and assumes income arrives as scheduled")
                                } else {
                                    tr(l, "รวมที่จ่ายไปแล้ววันนี้", "Includes today's spending")
                                }}</small>
                            })}
                        </div>
                    </div>
                }
            })
        });

        // ── หนี้ใกล้ถึงวันนัด ──
        let due = plan::loans_due_soon(&loans, today, 3);
        let due_row = (!due.is_empty()).then(|| {
            let rows = due.iter().map(|ln| {
                let d = ln.due_date.unwrap_or(today);
                let days = (d - today).num_days();
                let when = match l {
                    i18n::Lang::Th => if days < 0 { format!("เลยกำหนด {} วัน", -days) } else if days == 0 { "วันนี้".into() } else { format!("อีก {days} วัน") },
                    i18n::Lang::En => if days < 0 { format!("{} days overdue", -days) } else if days == 0 { "today".into() } else { format!("in {days} days") },
                };
                let what = match (ln.direction, l) {
                    (LoanDir::Borrow, i18n::Lang::Th) => format!("คืน {}", ln.person),
                    (LoanDir::Borrow, i18n::Lang::En) => format!("Pay back {}", ln.person),
                    (LoanDir::Lend, i18n::Lang::Th) => format!("{} นัดคืน", ln.person),
                    (LoanDir::Lend, i18n::Lang::En) => format!("{} pays you", ln.person),
                };
                view! { <p class="due-row"><b>{what}</b>" "{money(ln.outstanding())}" · "<span class:red=days <= 0>{when}</span></p> }
            }).collect_view();
            view! {
                <button class="sum-row sum-btn" on:click=move |_| st.tab.set(Tab::Loans)>
                    <span inner_html=icons::for_pack(pack, "loan", 30, PINK)></span>
                    <div class="sum-main">
                        <span>{tr(l, "ใกล้ถึงวันนัดคืนเงิน", "Loans due soon")}</span>
                        {rows}
                    </div>
                </button>
            }
        });

        // ── สตรีค + ชาเลนจ์ (แถวล่างของการ์ดเงินคงเหลือ) ──
        let habit_row = {
            let streak_txt = match (snap.streak, l) {
                (Some(s), i18n::Lang::Th) => format!("ในงบติดกัน {} วัน", s.current),
                (Some(s), i18n::Lang::En) => format!("{}-day streak", s.current),
                (None, i18n::Lang::Th) => "ตั้งงบเริ่มนับสตรีค".into(),
                (None, i18n::Lang::En) => "Set budget for streak".into(),
            };
            let ch_txt = snap.challenge.as_ref().map(|(_, p)| match (p.won, l) {
                (Some(true), i18n::Lang::Th) => "ชาเลนจ์: สำเร็จ!".to_string(),
                (Some(true), i18n::Lang::En) => "Challenge: done!".to_string(),
                (Some(false), i18n::Lang::Th) => "ชาเลนจ์: พลาดแล้ว".to_string(),
                (Some(false), i18n::Lang::En) => "Challenge: missed".to_string(),
                (None, i18n::Lang::Th) => format!("ชาเลนจ์: เหลือ {} วัน", p.days_left),
                (None, i18n::Lang::En) => format!("Challenge: {} days left", p.days_left),
            });
            view! {
                <button class="habit-row" on:click=move |_| st.tab.set(Tab::Discipline)>
                    <span inner_html=icons::for_pack(pack, "flame", 26, "#ffb27a")></span>
                    <b class="hand">{streak_txt}</b>
                    {ch_txt.map(|t| view! { <small>{t}</small> })}
                </button>
            }
        };

        let (owe, owed) = plan::loan_totals(&loans);
        let loan_line = (owe > 0.0 || owed > 0.0).then(|| {
            let t = match l {
                i18n::Lang::Th => format!("ติดเขา {} · เขาติดเรา {}", money(owe), money(owed)),
                i18n::Lang::En => format!("You owe {} · Owed to you {}", money(owe), money(owed)),
            };
            view! { <p class="small muted">{t}</p> }
        });
        let savings_line = (snap.savings > 0.0).then(|| {
            let t = match (l, is_poke) {
                (i18n::Lang::Th, true) => format!("+ อยู่ในคลังออม (Coin Case) {}", money(snap.savings)),
                (i18n::Lang::En, true) => format!("+ {} in Coin Case", money(snap.savings)),
                (i18n::Lang::Th, false) => format!("+ อยู่ในกระปุกออม {}", money(snap.savings)),
                (i18n::Lang::En, false) => format!("+ {} in savings", money(snap.savings)),
            };
            view! { <p class="small green">{t}</p> }
        });

        let mut recent = txs_recent(st);
        recent.truncate(5);
        let has_recent = !recent.is_empty();

        // จอกว้าง (iPad / PC) แบ่งเป็น 2 คอลัมน์ด้วย .home-col (บนมือถือ .home-col เป็น display: contents
        // เลยเรียงต่อกันเป็นแถวเดียวเหมือนเดิม) ลำดับการ์ดยังเหมือนเดิมทุกแบบ แค่เลือกจุดตัดให้สองฝั่งสูงใกล้กัน:
        //   มีการ์ดเตือน (สูงมาก) → ซ้าย: ยอดเงิน + เตือน · ขวา: สรุป + ปุ่มลัด + รายการล่าสุด
        //   ไม่มีการ์ดเตือน      → ซ้าย: ยอดเงิน + สรุป  · ขวา: ปุ่มลัด + รายการล่าสุด
        // (เดิมใช้ CSS columns ซึ่ง Safari บน iPad วาดการ์ดในคอลัมน์ที่สองหายไปบางใบ)
        let has_alert = alert.is_some();
        let summary = view! {
            // ③ สรุป: พอใช้ถึง + เป้าหมาย + วันนี้ + เงินเข้า + นัดคืนเงิน
            <div class="card summary pop" style="--i:2">
                <div class="sum-block">{forecast_card}{forecast_quality}{planned_forecast}{odds}{goal_note}</div>
                {goal_row}
                <div class="sum-block today-block">{today_card}{today_more}</div>
                {next_income}
                {next_bill}
                {next_planned}
                {due_row}
            </div>
        };
        // ปุ่มลัด: วางไว้ใต้การ์ดเงินคงเหลือทันที (กดถึงง่ายโดยไม่ต้องเลื่อน)
        let quick = view! {
            <div class="quick pop" style="--i:1">
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Scan)>
                    <span inner_html=icons::for_pack(pack, "camera", 26, BLUE)></span><small>{tr(l, "สแกนใบเสร็จ", "Scan receipts")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Loans)>
                    <span inner_html=icons::for_pack(pack, "loan", 26, PINK)></span><small>{tr(l, "ยืม / ให้ยืม", "Loans")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Recurring)>
                    <span inner_html=icons::for_pack(pack, "repeat", 26, "#fff")></span><small>{tr(l, "ประจำ / ล่วงหน้า", "Recurring / planned")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Savings)>
                    <span inner_html=icons::for_pack(pack, "jar", 26, MINT)></span><small>{tr(l, "เป้าออม", "Savings")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Wishlist)>
                    <span inner_html=icons::for_pack(pack, "hourglass", 26, PINK)></span><small>{tr(l, "พักก่อนซื้อ", "Wishlist")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Discipline)>
                    <span inner_html=icons::for_pack(pack, "flame", 26, "#ffb27a")></span><small>{tr(l, "วินัย", "Habits")}</small>
                </button>
                <button class="quick-btn quick-shop" on:click=move |_| st.tab.set(Tab::Shop)>
                    <span class="quick-shop-ic" inner_html=if is_poke {
                        crate::pack::pokeball_svg(24)
                    } else {
                        icons::svg("sparkle", 24, "#ffe59a")
                    }></span>
                    <span class="quick-shop-txt">
                        <b>{tr(l, "ร้านค้า & คลังธีม", "Theme Shop & Inventory")}</b>
                        <small>{if is_poke {
                            tr(l, "กำลังใช้: Pokémon Pokédex ⚡", "Active: Pokémon Pokédex ⚡")
                        } else if piggy_core::discipline::POKEMON_FREE_ACCESS {
                            tr(l, "ธีมโปเกม่อนใช้ฟรีทุกคน ✨ · แตะเพื่อเปลี่ยน", "Free Pokémon theme ✨ · tap to switch")
                        } else if st.owns_pack(crate::pack::ThemePack::Pokemon) {
                            tr(l, "มีธีมโปเกม่อนในคลังแล้ว · แตะเพื่อสลับ", "Pokémon theme owned · tap to switch")
                        } else {
                            tr(l, "ปลดล็อกธีมโปเกม่อนด้วยโค้ด 🔑", "Unlock Pokémon theme by code 🔑")
                        }}</small>
                    </span>
                    <span class="quick-shop-go" aria-hidden="true">"›"</span>
                </button>
            </div>
        };
        let rest = view! {
            {month_recap}
            <div class="row between section-head pop" style="--i:4">
                <h3 class="hand">{tr(l, "รายการล่าสุด", "Recent")}</h3>
                <Show when=move || has_recent>
                    <button class="link" on:click=move |_| st.tab.set(Tab::History)>{tr(l, "ดูทั้งหมด", "See all")}</button>
                </Show>
            </div>
            <div class="card list pop" style="--i:5">
                {if has_recent {
                    recent.into_iter().map(|t| view! { <TxRow tx=t show_date=true/> }).collect_view().into_any()
                } else {
                    view! {
                        <div class="empty">
                            <span inner_html=icons::for_pack(pack, "sparkle", 48, PINK)></span>
                            <p>{tr(l, "ยังไม่มีรายการ กดปุ่ม + ด้านล่างเพื่อจดรายการแรก", "No entries yet. Tap + below to add your first one")}</p>
                        </div>
                    }.into_any()
                }}
            </div>
        };
        let (summary_a, summary_b) = if has_alert { (None, Some(summary)) } else { (Some(summary), None) };
        view! {
            <div class="home-grid">
            <div class="home-col">
            // ① เงินคงเหลือ + อารมณ์หมู + สตรีค
            <div class="card tape balance-card pop" style="--i:0">
                // ท้องฟ้าหลังการ์ด: อากาศ = สภาพเงิน, สี = เวลาจริง (ดู sky.rs)
                <Show when=move || st.sky.get()><crate::sky::Sky/></Show>
                {is_poke.then(|| view! {
                    <div class="poke-card-bar">
                        <span class="poke-leds" aria-hidden="true"><i></i><i></i><i></i><i></i></span>
                        <span class="poke-card-code">{move || {
                            let l = st.lang.get();
                            match st.poke_style.get() {
                                crate::pack::PokeStyle::ActionPmd => {
                                    let pw = st.active_pmd_who(crate::cast::Who::Pig);
                                    format!("{} · {}", crate::pack::poke_dex(pw), crate::pack::poke_name(pw, l))
                                }
                                _ => {
                                    let id = st.active_poke_id(crate::cast::Who::Pig);
                                    format!("{} · {}", crate::pokedex::dex_code(id), crate::pokedex::display_name(id, l))
                                }
                            }
                        }}</span>
                        <button type="button" class="poke-roll-btn"
                            title=move || tr(st.lang.get(), "สุ่มเจอโปเกม่อนตัวใหม่ (#001–#1025)", "Encounter another wild Pokémon (#001–#1025)")
                            on:click=move |_| st.reroll_wild_pokemon()>
                            "🎲 "
                            {move || tr(st.lang.get(), "สุ่มตัวใหม่", "New")}
                        </button>
                    </div>
                })}
                // แถวบน: "เงินคงเหลือ" + ตัวเลขตัวโตทางซ้าย · รูปโปรไฟล์ทางขวา (แตะเพื่อไปหน้าตั้งค่า)
                // ตัวเลขปรับขนาดเองให้เต็มช่องพอดี: --n = จำนวนตัวอักษร (ดู .bal-main .huge ใน style.css)
                <div class="bal-top">
                    <div class="bal-main">
                        <div class="label">{tr(l, "เงินคงเหลือ", "Balance")}</div>
                        // ตัวเลขวิ่งจากยอดเก่าไปยอดใหม่ (ดู fx.rs)
                        <div class="huge" id="bal" class:red=bal < 0.0 style=format!("--n:{:.2}", i18n::money_big(bal).1.max(4.0)) inner_html=i18n::money_big(crate::fx::count_up("bal", bal)).0></div>
                    </div>
                    {move || st.avatar.get().map(|src| view! {
                        <button class="avatar bal-avatar" aria-label=move || tr(st.lang.get(), "โปรไฟล์", "Profile")
                            on:click=move |_| st.tab.set(Tab::Settings)>
                            <img src=src alt=""/>
                        </button>
                    })}
                </div>
                // แถวล่าง: ข้อความสรุปทางซ้าย + น้องหมู (สกินตามสภาพเงิน ดู skin.rs) ทางขวา
                <div class="bal-foot">
                    <div class="bal-notes">
                        {savings_line}
                        {loan_line}
                        {habit_row}
                    </div>
                    <crate::skin::HomePig/>
                </div>
            </div>
            {quick}
            // ถามวันที่ว่าง: ไม่ได้ใช้เงินจริง หรือลืมจด (ช่วยให้สมองทายแม่นขึ้น)
            <crate::smart::BlankDayPrompt/>
            // บันทึกสดจากทีม Living AI ที่คอยดูแลอยู่เบื้องหลัง (ทักเช้า/ค่ำ, ทักทันทีหลังจด, ความจำที่เรียนรู้เอง)
            <crate::living::LivingFeed/>
            // การ์ดเตือนเชิงรุกจาก AI Agent (Cash-Cliff / Payday Autopilot / Watchdog)
            <crate::proactive::ProactiveCards/>
            // เตือนเมื่อครบวันเป้าหมาย (ให้ตั้งวันใหม่)
            {goal_due_btn}
            // ② เตือน (ขึ้นเฉพาะตอนมีเรื่องต้องระวัง)
            {alert}
            {summary_a}
            </div>
            <div class="home-col">
            {summary_b}
            {rest}
            </div>
            </div>
        }
        .into_any()
    }
}

fn txs_recent(st: crate::state::AppState) -> Vec<piggy_core::Tx> {
    st.txs.with(|t| t.iter().take(5).cloned().collect())
}

/// ข้อความเทียบ "วันที่เงินหมด" กับ "วันเป้าหมาย"
fn goal_compare(pack: crate::pack::ThemePack, l: i18n::Lang, until: NaiveDate, goal: NaiveDate) -> AnyView {
    if until >= goal {
        view! {
            <p class="good"><span inner_html=icons::for_pack(pack, "sparkle", 22, YELLOW)></span>
                {tr(l, "น่าจะพอถึงเป้าหมาย", "On track for goal")}</p>
        }
        .into_any()
    } else {
        let short = (goal - until).num_days();
        let msg = match l {
            i18n::Lang::Th => format!("อาจไม่พอก่อนเป้า {short} วัน"),
            i18n::Lang::En => format!("Short of goal by {short}d"),
        };
        view! { <p class="bad"><span inner_html=icons::for_pack(pack, "warn", 22, "#ffe59a")></span>{msg}</p> }.into_any()
    }
}

/// หน้าต้อนรับ: ถามว่าตอนนี้มีเงินเท่าไหร่ + วันเป้าหมาย (ไม่บังคับ)
#[component]
fn Welcome() -> impl IntoView {
    let st = use_app();
    let amount = RwSignal::new(String::new());
    let goal = RwSignal::new(String::new());
    let nick = RwSignal::new(String::new());
    let saving = RwSignal::new(false);

    let start = move |_| {
        let l = st.lang.get_untracked();
        let Some(a) = super::parse_money(&amount.get_untracked()).filter(|v| v.abs() <= 1_000_000_000.0) else {
            st.notify(tr(l, "ใส่จำนวนเงินก่อนนะ", "Please enter an amount"));
            return;
        };
        let p = Profile {
            start_balance: piggy_core::cash::start_balance_for(a, &st.txs.get_untracked(), &st.loans.get_untracked(), 0.0, i18n::today()),
            goal_date: NaiveDate::parse_from_str(&goal.get_untracked(), "%Y-%m-%d").ok(),
            daily_budget: None,
            email_reminders: None,
            discipline: Default::default(),
            nickname: Some(nick.get_untracked().trim().to_string()).filter(|s| !s.is_empty()),
            lang: Some(l.code().to_string()),
            updated_at: None,
        };
        saving.set(true);
        spawn_local(async move {
            match api::save_profile(st, &p).await {
                Ok(saved) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                }
                Err(e) => st.notify(e),
            }
            saving.try_set(false);
        });
    };

    view! {
        <div class="welcome">
            {move || if st.pack.get().is_pokemon() {
                crate::cast::sticker_anim(crate::cast::Who::Pig, st.lang.get(), 110, Some(crate::pack::PokeAnim::Hop)).into_any()
            } else {
                view! { <span class="wiggle" inner_html=icons::svg("piggy", 110, PINK)></span> }.into_any()
            }}
            <h2 class="hand">{move || tr(st.lang.get(), "ยินดีต้อนรับ!", "Welcome!")}</h2>
            <div class="card tape">
                <label>{move || tr(st.lang.get(), "ตอนนี้มีเงินอยู่เท่าไหร่?", "How much money do you have now?")}</label>
                <div class="money-input">
                    <span>"฿"</span>
                    <input type="text" inputmode="decimal" autocomplete="off" spellcheck="false" placeholder="3000"
                        prop:value=move || amount.get() on:input=move |e| amount.set(event_target_value(&e))/>
                </div>
                <label>{move || tr(st.lang.get(), "อยากให้เงินพอใช้ถึงวันที่ (ไม่ใส่ก็ได้)", "Make it last until (optional)")}</label>
                <input type="date" prop:value=move || goal.get() on:input=move |e| goal.set(event_target_value(&e))/>
                <label>{move || tr(st.lang.get(), "ชื่อเล่น (ไม่ใส่ก็ได้)", "Nickname (optional)")}</label>
                <input type="text" maxlength="30" prop:value=move || nick.get() on:input=move |e| nick.set(event_target_value(&e))/>
                <button class="btn primary big" disabled=move || saving.get() on:click=start>
                    {move || tr(st.lang.get(), "เริ่มเลย!", "Let's go!")}
                </button>
            </div>
        </div>
    }
}
