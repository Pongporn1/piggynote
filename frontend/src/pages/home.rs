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
                tr(l, "ระวัง! ถ้าใช้แบบนี้เงินอาจไม่พอ", "Heads up! Money may not last")
            };
            view! {
                <div class="card alert pop" style="--i:1">
                    <span class="corner shake" inner_html=icons::svg("bell", 40, YELLOW)></span>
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
                tr(l, "ข้อมูลยังน้อย: เป็นค่าคาดการณ์เบื้องต้น ยังไม่แสดงเปอร์เซ็นต์ผลจำลอง", "Early estimate: too little history to show simulation percentages")
            } else if m.recorded_days * 2 < m.learned.days {
                tr(l, "หลายวันไม่มีรายการจด: ยังแยกไม่ได้ว่าไม่ใช้เงินหรือจดไม่ครบ จึงซ่อนเปอร์เซ็นต์ผลจำลอง", "Many days have no entries: zero spending and missing logs cannot be distinguished; simulation percentages are hidden")
            } else {
                tr(l, "เปอร์เซ็นต์เป็นสัดส่วนจากการจำลองตามประวัติ ไม่ใช่การรับรองว่าเงินจะพอ", "Percentages are simulated outcomes based on recorded history, not a guarantee")
            };
            view! { <p class="small muted">{text}</p> }
        });
        let forecast_card = match snap.projection {
            Projection::Broke => view! {
                <div class="big red">{tr(l, "เงินหมดแล้ว", "You're out of money")}</div>
                <p class="muted">{tr(l, "ลองจดรายรับเพิ่ม หรือแก้ยอดเงินในหน้าตั้งค่า", "Add income or update your balance in Settings")}</p>
            }.into_any(),
            Projection::NeedData => view! {
                <p class="muted">{tr(l, "จดรายจ่ายสัก 2-3 วัน แล้วกระปุกจะเดาให้ว่าเงินพอใช้ถึงวันไหน",
                    "Log your spending for 2-3 days and I'll predict how long your money lasts")}</p>
            }.into_any(),
            Projection::Beyond { .. } => {
                // ระยะยาวพอ แต่ช่วงก่อนเงินเข้าอาจตึง → บอกโอกาสที่จะพอถึงวันเป้าหมายด้วย
                let chance = snap.chance().map(|c| {
                    let t = match l {
                        i18n::Lang::Th => format!("ผลจำลองที่เงินพอถึง {}: {:.0}%", i18n::date_short(l, snap.target), c),
                        i18n::Lang::En => format!("Simulations lasting until {}: {:.0}%", i18n::date_short(l, snap.target), c),
                    };
                    view! { <p class="small muted odds">{t}</p> }
                });
                view! {
                    <div class="big">{tr(l, "ตามสมมติฐานนี้ เงินพอเกินช่วงจำลอง 1 ปี", "Under these assumptions, lasts beyond the 1-year simulation")}</div>
                    <p class="small muted">{tr(l, "รวมรายการประจำที่จะเกิดแล้ว", "Including your upcoming recurring entries")}</p>
                    {chance}
                }.into_any()
            }
            Projection::Until { until, days } => {
                let (per_day, learned) = snap.pace().unwrap_or((0.0, 0));
                let basis = match (snap.mind.is_some(), l) {
                    (true, i18n::Lang::Th) => format!("สมองหมูคาดว่าจะใช้วันละ ~{} (เรียนรู้จาก {} วัน)", money(per_day.round()), learned),
                    (true, i18n::Lang::En) => format!("Piggy Brain expects ~{}/day (learned from {} days)", money(per_day.round()), learned),
                    (false, i18n::Lang::Th) => format!("ถ้าใช้แบบที่ผ่านมา (เฉลี่ยวันละ {} จาก {} วัน)", money(per_day), learned),
                    (false, i18n::Lang::En) => format!("At your recent pace ({}/day over {} days)", money(per_day), learned),
                };
                // days == 0 แปลว่าเงินพอใช้ "เต็มวัน" ได้แค่วันนี้ (ไม่ใช่เงินเหลือ 0 วันนี้)
                // → อธิบายเป็นตัวเลข: วันนี้น่าจะใช้อีกเท่าไร แล้วจะเหลือเท่าไรสำหรับพรุ่งนี้
                let tomorrow = today + chrono::Duration::days(1);
                let rest_today = (per_day - snap.spent_today).max(0.0);
                let after_today = (snap.balance - rest_today).max(0.0);
                let left = match l {
                    i18n::Lang::Th => if days == 0 {
                        format!("วันนี้น่าจะใช้อีกราว {} จะเหลือ {} ไม่พอใช้ทั้งวันพรุ่งนี้ ({})",
                            money(rest_today.round()), money(after_today.round()), i18n::date_short(l, tomorrow))
                    } else {
                        format!("อีกประมาณ {days} วัน · เริ่มไม่พอตั้งแต่ {}", i18n::date_short(l, until + chrono::Duration::days(1)))
                    },
                    i18n::Lang::En => if days == 0 {
                        format!("You'll likely spend ~{} more today, leaving {} — not enough for all of tomorrow ({})",
                            money(rest_today.round()), money(after_today.round()), i18n::date_short(l, tomorrow))
                    } else {
                        format!("about {days} more days · runs short from {}", i18n::date_short(l, until + chrono::Duration::days(1)))
                    },
                };
                let until_label = match (days == 0, l) {
                    (true, i18n::Lang::Th) => format!("{} (วันนี้)", i18n::date_long(l, until)),
                    (true, i18n::Lang::En) => format!("{} (today)", i18n::date_long(l, until)),
                    _ => i18n::date_long(l, until),
                };
                // ช่วงที่เป็นไปได้ (ใช้หนักมือ ↔ ประหยัด) + โอกาสที่เงินจะพอถึงวันเป้าหมาย
                let range = snap.mind.as_ref().and_then(|m| m.range).map(|(lo, hi)| match l {
                    i18n::Lang::Th => format!("น่าจะอยู่ในช่วง {} – {}", i18n::date_short(l, lo), i18n::date_short(l, hi)),
                    i18n::Lang::En => format!("Likely between {} and {}", i18n::date_short(l, lo), i18n::date_short(l, hi)),
                });
                let chance = snap.chance().map(|c| match l {
                    i18n::Lang::Th => format!("ผลจำลองที่เงินพอถึง {}: {:.0}%", i18n::date_short(l, snap.target), c),
                    i18n::Lang::En => format!("Simulations lasting until {}: {:.0}%", i18n::date_short(l, snap.target), c),
                });
                let odds = match (range, chance) {
                    (Some(r), Some(c)) => Some(format!("{r} · {c}")),
                    (r, c) => r.or(c),
                }.map(|t| view! { <p class="small muted odds">{t}</p> });
                let goal_note = profile.goal_date.filter(|g| *g >= today).map(|g| goal_compare(l, until, g));
                view! {
                    <div class="label">{basis}</div>
                    <div class="big">{tr(l, "พอใช้ถึง ", "Lasts until ")}<span class="hl">{until_label}</span></div>
                    <div class="sub">{left}</div>
                    {odds}
                    {goal_note}
                }.into_any()
            }
        };
        // รายรับครั้งถัดไป
        let next_income = recs
            .iter()
            .filter(|r| r.active && r.kind == Kind::Income)
            .map(|r| (plan::next_pay_date(r, today), r))
            .min_by_key(|x| x.0)
            .map(|(d, r)| {
                let t = match l {
                    i18n::Lang::Th => format!("เงินเข้าครั้งถัดไป: {} {} ({})", r.name, money(r.amount), i18n::date_short(l, d)),
                    i18n::Lang::En => format!("Next income: {} {} ({})", r.name, money(r.amount), i18n::date_short(l, d)),
                };
                view! { <p class="small next-income"><span inner_html=icons::svg("coin", 22, YELLOW)></span>{t}</p> }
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
                    i18n::Lang::Th => format!("จ่ายประจำครั้งถัดไป: {} {} ({})", r.name, money(r.amount), i18n::date_short(l, d)),
                    i18n::Lang::En => format!("Next bill: {} {} ({})", r.name, money(r.amount), i18n::date_short(l, d)),
                };
                view! { <p class="small next-income"><span inner_html=icons::svg("repeat", 22, "#fff")></span>{t}</p> }
            });

        // รายจ่ายก้อนที่วางแผนไว้ ที่จะถึงใน 14 วัน
        let next_planned = profile.discipline.planned
            .iter()
            .filter(|p| (p.date - today).num_days() <= 14)
            .min_by_key(|p| p.date)
            .map(|p| {
                let t = match l {
                    i18n::Lang::Th => format!("วางแผนจ่าย: {} {} ({}) — หักไว้ในคำทำนายแล้ว", p.name, money(p.amount), i18n::date_short(l, p.date)),
                    i18n::Lang::En => format!("Planned: {} {} ({}) — already in the forecast", p.name, money(p.amount), i18n::date_short(l, p.date)),
                };
                view! { <p class="small next-income"><span inner_html=icons::svg("calendar", 22, "#fff")></span>{t}</p> }
            });

        // วันนี้น่าจะใช้อีกเท่าไหร่ (สมองดูจากเวลาตอนนี้ + เวลาที่ปกติใช้เงิน)
        let today_more = snap.mind.as_ref().map(|m| m.today_more).filter(|v| *v >= 10.0).map(|v| {
            let t = match l {
                i18n::Lang::Th => format!("ดูจากเวลาที่ปกติใช้เงิน วันนี้น่าจะใช้อีกราว {}", money(v.round())),
                i18n::Lang::En => format!("Going by your usual timing, expect about {} more today", money(v.round())),
            };
            view! { <p class="small muted odds">{t}</p> }
        });

        // ต้นเดือน (วันที่ 1-3): ชวนดูสรุปของเดือนที่แล้ว
        let month_recap = (today.day() <= 3)
            .then(|| budget::prev_month(today.year(), today.month()))
            .filter(|(y, m)| st.txs.with(|t| budget::month_summary(t, *y, *m, today).is_some()))
            .map(|(y, m)| {
                let t = match l {
                    i18n::Lang::Th => format!("สรุปเดือน{} พร้อมแล้ว — ดูว่าใช้ไปกับอะไรบ้าง", i18n::month_name(l, y, m)),
                    i18n::Lang::En => format!("Your {} recap is ready — see where it went", i18n::month_name(l, y, m)),
                };
                view! {
                    <button class="recap-btn pop" style="--i:1" on:click=move |_| {
                        st.stats_month.set(Some((y, m)));
                        st.tab.set(Tab::Stats);
                    }>
                        <span inner_html=icons::svg("medal", 30, YELLOW)></span>{t}
                    </button>
                }
            });

        // ── การ์ดวันนี้ ──
        let spent_today = snap.spent_today;
        let today_card = match snap.today_budget {
            Some(b) => {
                let left = b - spent_today;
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
                view! {
                    <div class="row between">
                        <span class="label">{tr(l, "วันนี้ใช้ไป", "Spent today")}</span>
                        <span class="label">{format!("{} {} ({})", tr(l, "งบ", "Budget"), money(b), source)}</span>
                    </div>
                    <div class="mid">{money(spent_today)}</div>
                    <span class="w100" inner_html=sketch::progress(spent_today / b.max(0.01), MINT, "today")></span>
                    <p class:red=over class:green=!over class="small">{msg}</p>
                }.into_any()
            }
            None => view! {
                <div class="label">{tr(l, "วันนี้ใช้ไป", "Spent today")}</div>
                <div class="mid">{money(spent_today)}</div>
                <p class="muted small">{tr(l, "ตั้งวันเป้าหมายหรืองบต่อวันในหน้าตั้งค่า เพื่อดูว่าวันนี้ใช้ได้อีกเท่าไหร่",
                    "Set a goal date or daily budget in Settings to see how much is left today")}</p>
            }.into_any(),
        };

        // ── เป้าหมาย (แถวในการ์ดสรุป) ──
        let goal_row = profile.goal_date.and_then(|g| {
            snap.goal_budget.map(|p| {
                let line = match l {
                    i18n::Lang::Th => format!("เป้าหมาย: ให้พอถึง {} (อีก {} วัน)", i18n::date_short(l, g), p.days),
                    i18n::Lang::En => format!("Goal: last until {} ({} days)", i18n::date_short(l, g), p.days),
                };
                view! {
                    <div class="sum-row">
                        <span inner_html=icons::svg("flag", 30, MINT)></span>
                        <div class="sum-main">
                            <span>{line}</span>
                            <b>{tr(l, "ใช้ได้วันละ ", "You can spend ")}<span class="hl">{money(p.per_day.floor())}</span>{tr(l, "", "/day")}</b>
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
                    <span inner_html=icons::svg("loan", 30, PINK)></span>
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
                (Some(s), i18n::Lang::Th) => format!("อยู่ในงบติดกัน {} วัน", s.current),
                (Some(s), i18n::Lang::En) => format!("{}-day in-budget streak", s.current),
                (None, i18n::Lang::Th) => "ตั้งงบเพื่อเริ่มนับสตรีค".into(),
                (None, i18n::Lang::En) => "Set a budget to start a streak".into(),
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
                    <span inner_html=icons::svg("flame", 26, "#ffb27a")></span>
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
            let t = match l {
                i18n::Lang::Th => format!("+ อยู่ในกระปุกออม {}", money(snap.savings)),
                i18n::Lang::En => format!("+ {} in savings", money(snap.savings)),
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
                <span class="corner" inner_html=icons::svg("calendar", 40, "#fff")></span>
                <div class="sum-block">{forecast_card}{forecast_quality}</div>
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
                    <span inner_html=icons::svg("camera", 34, BLUE)></span><small>{tr(l, "สแกนใบเสร็จ", "Scan receipts")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Loans)>
                    <span inner_html=icons::svg("loan", 34, PINK)></span><small>{tr(l, "ยืม / ให้ยืม", "Loans")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Recurring)>
                    <span inner_html=icons::svg("repeat", 34, "#fff")></span><small>{tr(l, "ประจำ / ล่วงหน้า", "Recurring / planned")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Savings)>
                    <span inner_html=icons::svg("jar", 34, MINT)></span><small>{tr(l, "เป้าออม", "Savings")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Wishlist)>
                    <span inner_html=icons::svg("hourglass", 34, PINK)></span><small>{tr(l, "พักก่อนซื้อ", "Wishlist")}</small>
                </button>
                <button class="quick-btn" on:click=move |_| st.tab.set(Tab::Discipline)>
                    <span inner_html=icons::svg("flame", 34, "#ffb27a")></span><small>{tr(l, "วินัย", "Habits")}</small>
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
                            <span inner_html=icons::svg("sparkle", 48, PINK)></span>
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
fn goal_compare(l: i18n::Lang, until: NaiveDate, goal: NaiveDate) -> AnyView {
    if until >= goal {
        view! {
            <p class="good"><span inner_html=icons::svg("sparkle", 22, YELLOW)></span>
                {tr(l, "ตามแนวโน้มตอนนี้ เงินน่าจะพอถึงเป้าหมาย", "At the current pace, money is expected to last to your goal")}</p>
        }
        .into_any()
    } else {
        let short = (goal - until).num_days();
        let msg = match l {
            i18n::Lang::Th => format!("เงินอาจหมดก่อนเป้าหมาย {short} วัน"),
            i18n::Lang::En => format!("You may run out {short} days before your goal"),
        };
        view! { <p class="bad"><span inner_html=icons::svg("warn", 22, "#ffe59a")></span>{msg}</p> }.into_any()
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
        let Ok(a) = amount.get_untracked().replace(',', "").parse::<f64>() else {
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
            saving.set(false);
        });
    };

    view! {
        <div class="welcome">
            <span class="wiggle" inner_html=icons::svg("piggy", 110, PINK)></span>
            <h2 class="hand">{move || tr(st.lang.get(), "ยินดีต้อนรับ!", "Welcome!")}</h2>
            <div class="card tape">
                <label>{move || tr(st.lang.get(), "ตอนนี้มีเงินอยู่เท่าไหร่?", "How much money do you have now?")}</label>
                <div class="money-input">
                    <span>"฿"</span>
                    <input type="number" inputmode="decimal" placeholder="3000"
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
