//! หน้าสถิติ: สรุปรายเดือน (รวมรายจ่ายประจำ), ใช้เฉลี่ยวันละเท่าไหร่ (เฉพาะใช้จ่ายทั่วไป), กราฟรายวัน, ใช้กับอะไรบ้าง, ซื้ออะไรบ่อย

use super::cat_name;
use crate::cast::{sticker, Who};
use crate::i18n::{self, money, tr, Lang};
use crate::icons;
use crate::sketch;
use crate::state::use_app;
use chrono::Datelike;
use leptos::prelude::*;
use piggy_core::brain::{self, Insight, ModelKind};
use piggy_core::budget::{self, Range};
use piggy_core::category;
use piggy_core::Kind;

#[component]
pub fn StatsPage() -> impl IntoView {
    let st = use_app();
    let range = RwSignal::new(Range::Week);

    let tab = move |r: Range, th: &'static str, en: &'static str| {
        view! { <button class:on=move || range.get() == r on:click=move |_| range.set(r)>{move || tr(st.lang.get(), th, en)}</button> }
    };

    view! {
        <crate::cast::Buddy who=crate::cast::Who::Owl/>
        // ม้วนคัมภีร์ประจำสัปดาห์ (ออกทุกวันเสาร์) — ดู scroll.rs
        <crate::scroll::WeeklyScroll/>
        <BrainCard/>
        <MonthRecap/>
        <super::UtilityBillsCard compact=true/>
        <div class="seg">
            {tab(Range::Week, "7 วัน", "7 days")}
            {tab(Range::Month, "30 วัน", "30 days")}
            {tab(Range::All, "ทั้งหมด", "All")}
        </div>
        {move || {
            let l = st.lang.get();
            let pack = st.pack.get();
            let is_poke = pack.is_pokemon();
            let today = i18n::today();
            let r = range.get();
            let name = move |id: &str| cat_name(l, category::find_or_other(Kind::Expense, id)).to_string();
            let Some(s) = st.txs.with(|t| budget::stats(t, today, r, name)) else {
                return view! {
                    <div class="card empty">
                        <span inner_html=icons::for_pack(pack, "nav-stats", 56, "#fff")></span>
                        <p>{tr(l, "ยังไม่มีรายจ่าย จดสักรายการแล้วสถิติจะโผล่ที่นี่", "No spending yet. Add an expense to see stats here")}</p>
                    </div>
                }.into_any();
            };
            let budget_line = st.profile.with(|p| {
                p.as_ref().and_then(|p| {
                    p.discipline
                        .daily_budget_scope
                        .is_all()
                        .then_some(p.daily_budget)
                        .flatten()
                })
            });
            let days_label = match l {
                Lang::Th => format!("คิดจาก {} วัน · {} รายการ", s.days, s.count),
                Lang::En => format!("over {} days · {} entries", s.days, s.count),
            };
            let chart_title = match (r, l) {
                (Range::Week, Lang::Th) => "7 วันล่าสุด",
                (Range::Week, Lang::En) => "Last 7 days",
                (_, Lang::Th) => "30 วันล่าสุด",
                (_, Lang::En) => "Last 30 days",
            };
            // วันในสัปดาห์ที่ใช้เยอะที่สุด
            let busiest = s.weekday_avg.iter().enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .filter(|(_, v)| **v > 0.0)
                .map(|(i, v)| (i, *v));
            let max_cat = s.by_category.first().map(|c| c.1).unwrap_or(1.0).max(0.01);

            view! {
                <div class="stat-grid">
                    <div class="card tilt-l stat">
                        <div class="label">{tr(l, "เฉลี่ยต่อวัน", "Avg per day")}</div>
                        <div class="mid hl">{money(s.per_day)}</div>
                    </div>
                    <div class="card tilt-r stat">
                        <div class="label">{tr(l, "ใช้ไปทั้งหมด", "Total spent")}</div>
                        <div class="mid">{money(s.total)}</div>
                    </div>
                </div>
                <p class="muted small center">{days_label}</p>

                <div class="card">
                    <h3 class="hand">{chart_title}</h3>
                    <div inner_html=sketch::day_chart_themed(is_poke, l, &s.daily, today, budget_line)></div>
                    <div class="facts">
                        {s.max_day.map(|(d, v)| view! {
                            <p><span inner_html=icons::for_pack(pack, "warn", 22, "#ffe59a")></span>
                                {tr(l, "วันที่ใช้เยอะสุด: ", "Biggest day: ")}<b>{i18n::date_long(l, d)}</b>{format!(" ({})", money(v))}</p>
                        })}
                        {busiest.map(|(i, v)| view! {
                            <p><span inner_html=icons::for_pack(pack, "calendar", 22, "#fff")></span>
                                {tr(l, "ปกติใช้เยอะสุด: ", "You usually spend most on ")}<b>{i18n::weekday_full(l, i)}</b>{format!(" (~{})", money(v))}</p>
                        })}
                    </div>
                </div>

                <div class="card">
                    <h3 class="hand">{tr(l, "ใช้ไปกับอะไรบ้าง", "Where it went")}</h3>
                    {s.by_category.iter().map(|(id, v)| {
                        let c = category::find_or_other(Kind::Expense, id);
                        let pct = if s.total > 0.0 { v / s.total * 100.0 } else { 0.0 };
                        view! {
                            <div class="cat-row">
                                <span inner_html=icons::svg(c.icon, 36, c.color)></span>
                                <div class="cat-row-main">
                                    <div class="row between"><b>{cat_name(l, c)}</b><span>{format!("{} · {:.0}%", money(*v), pct)}</span></div>
                                    <span class="w100" inner_html=sketch::progress_themed(is_poke, v / max_cat, c.color, id, sketch::BarKind::Exp)></span>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>

                <div class="card tilt-r">
                    <h3 class="hand">{tr(l, "ซื้ออะไรบ่อย", "Most bought")}</h3>
                    <ol class="top-list">
                        {s.top_items.iter().map(|t| {
                            let c = category::find_or_other(Kind::Expense, &t.category);
                            let times = match l { Lang::Th => format!("{} ครั้ง", t.count), Lang::En => format!("{}×", t.count) };
                            view! {
                                <li>
                                    <span inner_html=icons::svg(c.icon, 30, c.color)></span>
                                    <b>{t.label.clone()}</b>
                                    <span class="muted">{times}</span>
                                    <span class="amt">{money(t.total)}</span>
                                </li>
                            }
                        }).collect_view()}
                    </ol>
                </div>
            }.into_any()
        }}
    }
}

/// การ์ดสรุปรายเดือน: รับ / จ่าย / เหลือเก็บ / เทียบเดือนก่อน / หมวดที่ใช้มากสุด
#[component]
fn MonthRecap() -> impl IntoView {
    let st = use_app();
    let today = i18n::today();
    // เปิดจากปุ่ม "สรุปเดือน" ในหน้าหลัก → ใช้เดือนนั้น ไม่งั้นใช้เดือนนี้
    let ym = RwSignal::new(st.stats_month.get_untracked().unwrap_or((today.year(), today.month())));
    st.stats_month.set(None);
    let step = move |delta: i32| {
        ym.update(|(y, m)| {
            let idx = *y * 12 + *m as i32 - 1 + delta;
            let (ny, nm) = (idx.div_euclid(12), idx.rem_euclid(12) as u32 + 1);
            // ไม่ให้เลื่อนไปเดือนในอนาคต
            if (ny, nm) <= (today.year(), today.month()) {
                (*y, *m) = (ny, nm);
            }
        })
    };
    let is_now = move || ym.get() == (today.year(), today.month());

    view! {
        <div class="card tape recap">
            <div class="row between recap-head">
                <button class="icon-btn small" aria-label="previous month" on:click=move |_| step(-1) inner_html=icons::svg("back", 20, "#fff")></button>
                <h3 class="hand">{move || { let (y, m) = ym.get(); i18n::month_name(st.lang.get(), y, m) }}</h3>
                <button class="icon-btn small flip" aria-label="next month" disabled=is_now on:click=move |_| step(1) inner_html=icons::svg("back", 20, "#fff")></button>
            </div>
            {move || {
                let l = st.lang.get();
                let (y, m) = ym.get();
                let Some(s) = st.txs.with(|t| budget::month_summary(t, y, m, today)) else {
                    return view! { <p class="muted small center">{tr(l, "เดือนนี้ยังไม่มีรายการ", "No entries this month")}</p> }.into_any();
                };
                let saved = s.saved();
                let ok = saved >= 0.0;
                let change = s.change_pct().map(|p| {
                    let (_, m2) = budget::prev_month(y, m);
                    let prev = i18n::month_short(l, m2);
                    let t = match (l, p >= 0.0) {
                        (Lang::Th, true) => format!("ใช้มากกว่า{prev} {:.0}%", p),
                        (Lang::Th, false) => format!("ใช้น้อยกว่า{prev} {:.0}% เก่งมาก!", -p),
                        (Lang::En, true) => format!("{:.0}% more than {prev}", p),
                        (Lang::En, false) => format!("{:.0}% less than {prev} — nice!", -p),
                    };
                    let (good, bad) = (p < 0.0, p >= 10.0);
                    view! { <p class="small" class:green=good class:red=bad>{t}</p> }
                });
                let fixed = if s.fixed > 0.0 {
                    let t = match l {
                        Lang::Th => format!("รายจ่ายประจำ {} · ทั่วไป {}/วัน", money(s.fixed), money(s.per_day)),
                        Lang::En => format!("Bills {} · everyday {}/day", money(s.fixed), money(s.per_day)),
                    };
                    view! { <p class="small muted">{t}</p> }
                } else {
                    let t = match l {
                        Lang::Th => format!("เฉลี่ย {}/วัน", money(s.per_day)),
                        Lang::En => format!("{}/day avg", money(s.per_day)),
                    };
                    view! { <p class="small muted">{t}</p> }
                };
                let no_spend = (s.no_spend_days > 0).then(|| {
                    let t = match l {
                        Lang::Th => format!("ไม่ใช้เงิน {} / {} วัน", s.no_spend_days, s.days),
                        Lang::En => format!("{} / {} no-spend days", s.no_spend_days, s.days),
                    };
                    view! { <p class="small"><span inner_html=icons::svg("flame", 20, "#ffb27a")></span>{t}</p> }
                });
                let top = s.top.iter().take(3).map(|(id, v)| {
                    let c = category::find_or_other(Kind::Expense, id);
                    let pct = if s.expense > 0.0 { v / s.expense * 100.0 } else { 0.0 };
                    view! {
                        <div class="recap-cat">
                            <span inner_html=icons::svg(c.icon, 30, c.color)></span>
                            <b>{cat_name(l, c)}</b>
                            <span class="muted">{format!("{:.0}%", pct)}</span>
                            <span class="amt">{money(*v)}</span>
                        </div>
                    }
                }).collect_view();
                view! {
                    <div class="recap-nums">
                        <div><small>{tr(l, "รายรับ", "In")}</small><b class="green">{money(s.income)}</b></div>
                        <div><small>{tr(l, "รายจ่าย", "Out")}</small><b>{money(s.expense)}</b></div>
                        <div><small>{if ok { tr(l, "เหลือเก็บ", "Saved") } else { tr(l, "ใช้เกินรับ", "Overspent") }}</small>
                            <b class:green=ok class:red=!ok>{money(saved.abs())}</b></div>
                    </div>
                    {change}
                    {fixed}
                    {no_spend}
                    <div class="recap-top">{top}</div>
                }.into_any()
            }}
            // คุณฮูกเล่าเรื่องเงินของเดือนนี้ (AI) — เปลี่ยนเดือนก็เปลี่ยนเรื่อง
            {move || { let (y, m) = ym.get(); view! { <MonthStory y=y m=m/> } }}
        </div>
    }
}

/// เรื่องเล่าประจำเดือนโดยคุณฮูก: แอปคิดตัวเลข (lookup::month_facts) → AI เล่าเป็นเรื่อง + นิสัยที่เปลี่ยน + เป้าเดือนหน้า
/// เก็บไว้ในเครื่องต่อเดือน (เดือนที่ยังไม่จบ เล่าใหม่ได้วันละครั้ง) → ไม่เปลืองโควต้า
#[component]
fn MonthStory(y: i32, m: u32) -> impl IntoView {
    use gloo_storage::{LocalStorage, Storage};
    const KEY: &str = "piggynote.stories";
    let st = use_app();
    let today = st.clock.get_untracked().today;
    let finished = (y, m) < (today.year(), today.month());
    let key_for = move |l: Lang| {
        format!("{y}-{m:02}|{}|{}", if l == Lang::Th { "th" } else { "en" }, if finished { "final".to_string() } else { today.to_string() })
    };
    let read_cached = move |l: Lang| {
        LocalStorage::get::<std::collections::HashMap<String, String>>(KEY).unwrap_or_default().get(&key_for(l)).cloned()
    };
    let story = RwSignal::new(read_cached(st.lang.get_untracked()));
    let busy = RwSignal::new(false);
    let failed = RwSignal::new(false);
    Effect::new(move |_| {
        let l = st.lang.get();
        story.set(read_cached(l));
        failed.set(false);
    });
    let has_data = st.txs.with_untracked(|t| piggy_core::lookup::month_facts(t, y, m, today, true).is_some());
    let tell = move |_| {
        let l = st.lang.get_untracked();
        let th = l == Lang::Th;
        let Some(mut facts) = st.txs.with_untracked(|t| piggy_core::lookup::month_facts(t, y, m, today, th)) else { return };
        if let Some(n) = st.profile.get_untracked().and_then(|p| p.nickname).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
            facts.push_str(&format!("\nuser_name={}", n.chars().take(30).collect::<String>()));
        }
        busy.set(true);
        failed.set(false);
        let key = key_for(l);
        leptos::task::spawn_local(async move {
            match crate::api::ai_month(st, if th { "th" } else { "en" }, &facts).await {
                Ok(text) => {
                    let mut all = LocalStorage::get::<std::collections::HashMap<String, String>>(KEY).unwrap_or_default();
                    // เก็บแค่ 24 เรื่องล่าสุด
                    if all.len() > 24 {
                        let mut ks: Vec<String> = all.keys().cloned().collect();
                        ks.sort();
                        for k in ks.into_iter().take(all.len() - 24) { all.remove(&k); }
                    }
                    all.insert(key, text.clone());
                    let _ = LocalStorage::set(KEY, &all);
                    if st.lang.get_untracked() == l {
                        story.try_set(Some(text));
                    }
                }
                Err(_) => {
                    if st.lang.get_untracked() == l {
                        failed.try_set(true);
                    }
                }
            }
            busy.try_set(false);
        });
    };
    view! {
        <Show when=move || has_data>
            <div class="month-story">
                {move || match story.get() {
                    Some(t) => view! {
                        <div class="story-page">
                            <div class="story-head">
                                {sticker(Who::Owl, st.lang.get(), 46)}
                                <b class="hand">{tr(st.lang.get(), "บันทึกของคุณฮูก", "Mr. Hoot's journal")}</b>
                            </div>
                            {t.split('\n').map(str::trim).filter(|p| !p.is_empty()).map(|p| view! { <p>{p.to_string()}</p> }).collect_view()}
                            <small class="muted">{tr(st.lang.get(), "เขียนโดย AI จากตัวเลขจริงของเดือนนี้", "Written by AI from this month's real numbers")}</small>
                        </div>
                    }.into_any(),
                    None => view! {
                        <button class="btn story-btn" disabled=move || busy.get() on:click=tell>
                            {sticker(Who::Owl, st.lang.get(), 34)}
                            {move || if busy.get() {
                                tr(st.lang.get(), "คุณฮูกกำลังเขียนบันทึก...", "Mr. Hoot is writing...")
                            } else if finished {
                                tr(st.lang.get(), "ให้คุณฮูกเล่าเรื่องเงินเดือนนี้", "Ask Mr. Hoot for this month's story")
                            } else {
                                tr(st.lang.get(), "ให้คุณฮูกเล่าเรื่องเงินเดือนนี้ (ถึงวันนี้)", "Ask Mr. Hoot for this month's story so far")
                            }}
                        </button>
                        <Show when=move || failed.get()>
                            <p class="small red center">{move || tr(st.lang.get(), "ตอนนี้ติดต่อ AI ไม่ได้ ลองใหม่อีกครั้งนะครับ", "Couldn't reach the AI. Please try again.")}</p>
                        </Show>
                    }.into_any(),
                }}
            </div>
        </Show>
    }
}

/// แปลสิ่งที่สมองสังเกตเห็นเป็นประโยค (ไอคอน, สี, ข้อความ)
fn insight_line(l: Lang, i: &Insight) -> (&'static str, &'static str, String) {
    let cat = |id: &str| category::find_or_other(Kind::Expense, id);
    match i {
        Insight::PeakDay { weekday, pct } => ("calendar", "#fff", match l {
            Lang::Th => format!("{}ใช้มากกว่าวันอื่นราว {:.0}%", i18n::weekday_full(l, *weekday as usize), pct),
            Lang::En => format!("You spend about {:.0}% more on {}s", pct, i18n::weekday_full(l, *weekday as usize)),
        }),
        Insight::Payday { pct } => ("coin", "#ffe59a", match l {
            Lang::Th => format!("3 วันหลังเงินเข้า ใช้มากกว่าปกติ {:.0}%", pct),
            Lang::En => format!("Spending jumps {:.0}% for 3 days after payday", pct),
        }),
        Insight::Trend { category, pct, delta } => {
            let c = cat(category);
            (c.icon, c.color, match (l, *delta > 0.0) {
                (Lang::Th, true) => format!("{} +{:.0}% เทียบ 4 สัปดาห์ก่อน (+{})", cat_name(l, c), pct, money(delta.round())),
                (Lang::Th, false) => format!("{} -{:.0}% เทียบ 4 สัปดาห์ก่อน (ประหยัด {})", cat_name(l, c), -pct, money(-delta.round())),
                (Lang::En, true) => format!("{} +{:.0}% vs prior 4w (+{})", cat_name(l, c), pct, money(delta.round())),
                (Lang::En, false) => format!("{} -{:.0}% vs prior 4w (-{})", cat_name(l, c), -pct, money(-delta.round())),
            })
        }
        Insight::Habit { label, category, times, total, yearly, days } => {
            let c = cat(category);
            (c.icon, c.color, match l {
                Lang::Th => format!("\"{label}\" {times} ครั้ง/{days} วัน ({}) ≈ {}/ปี", money(total.round()), money(yearly.round())),
                Lang::En => format!("\"{label}\" {times}× in {days}d ({}) ≈ {}/yr", money(total.round()), money(yearly.round())),
            })
        }
        Insight::LateNight { pct, times, total } => ("hourglass", "#d9c8f5", match l {
            Lang::Th => format!("ของไม่จำเป็น {:.0}% ซื้อหลัง 3 ทุ่ม ({times} ครั้ง · {})", pct, money(total.round())),
            Lang::En => format!("{:.0}% of non-essentials bought after 9 pm ({times}× · {})", pct, money(total.round())),
        }),
        Insight::IncomeRhythm { label, category, amount, every_days, next } => {
            let c = category::find_or_other(Kind::Income, category);
            let name = if label.is_empty() { cat_name(l, c).to_string() } else { label.clone() };
            (c.icon, c.color, match (l, *every_days == 7) {
                (Lang::Th, true) => format!("\"{name}\" ~{}/สัปดาห์ (ถัดไป {}) · ตั้งเป็นรายรับประจำได้", money(*amount), i18n::date_short(l, *next)),
                (Lang::Th, false) => format!("\"{name}\" ~{}/เดือน (ถัดไป {}) · ตั้งเป็นรายรับประจำได้", money(*amount), i18n::date_short(l, *next)),
                (Lang::En, true) => format!("\"{name}\" ~{}/wk (next {}) · add as recurring", money(*amount), i18n::date_short(l, *next)),
                (Lang::En, false) => format!("\"{name}\" ~{}/mo (next {}) · add as recurring", money(*amount), i18n::date_short(l, *next)),
            })
        }
        Insight::Subscription { label, category, amount, day } => {
            let c = cat(category);
            (c.icon, c.color, match l {
                Lang::Th => format!("\"{label}\" {} ทุกวันที่ {day} · ตั้งเป็นรายการประจำได้", money(*amount)),
                Lang::En => format!("\"{label}\" {} around day {day} · add as recurring", money(*amount)),
            })
        }
    }
}

fn model_name(l: Lang, k: ModelKind) -> &'static str {
    match k {
        ModelKind::Recent => tr(l, "ค่าเฉลี่ย 14 วันล่าสุด", "14-day average"),
        ModelKind::Steady => tr(l, "ค่าเฉลี่ยระยะยาว", "long-run average"),
        ModelKind::Smooth => tr(l, "เน้นพฤติกรรมล่าสุด", "recent-weighted"),
        ModelKind::Weekly => tr(l, "จังหวะรายสัปดาห์", "weekly rhythm"),
        ModelKind::Monthly => tr(l, "จังหวะรายสัปดาห์ + ช่วงของเดือน", "weekly + time-of-month rhythm"),
        ModelKind::WeeklyCalm => tr(l, "จังหวะรายสัปดาห์ (กรองวันจ่ายก้อนใหญ่)", "weekly rhythm (big one-offs filtered)"),
        ModelKind::Blend => tr(l, "ผสมหลายวิธีตามความแม่นของแต่ละวิธี", "a blend of methods, weighted by accuracy"),
    }
}

/// การ์ดสมองหมู: เรียนรู้ถึงไหนแล้ว แม่นแค่ไหน, คาดการณ์ 7 วัน, นิสัยที่จับได้
#[component]
fn BrainCard() -> impl IntoView {
    let st = use_app();
    move || {
        let l = st.lang.get();
        let is_poke = st.pack.get().is_pokemon();
        let today = st.today.get();
        let brain_title = if is_poke {
            tr(l, "พลังจิตพยากรณ์ของเอสเปียน", "Espeon's Psychic Forecast")
        } else {
            tr(l, "ลูกแก้วของแม่หมอเหมียว", "Madam Meow's crystal ball")
        };
        let Some(m) = st.mind.get() else {
            return view! {
                <div class="card tape brain">
                    <h3 class="hand with-buddy">{crate::cast::sticker(crate::cast::Who::Cat, l, 72)}{brain_title}</h3>
                    <p class="muted small">{tr(l, "จดรายจ่ายครบ 3 วัน เพื่อเริ่มวิเคราะห์นิสัยการเงิน",
                        "Log 3 days of spending to unlock habit forecasts")}</p>
                </div>
            }.into_any();
        };
        let n = m.learned.days;
        // ระดับการเรียนรู้: 28 วันเริ่มสอบตัวเองได้, 56 วันเห็นแนวโน้มรายหมวด, 90 วันจับรายจ่ายรายเดือนได้
        let (level, next) = match n {
            0..=13 => (tr(l, "กำลังทำความรู้จัก", "Getting to know you"), Some(14)),
            14..=27 => (tr(l, "เริ่มจับทางได้", "Finding the pattern"), Some(brain::BACKTEST_DAYS)),
            28..=55 => (tr(l, "สอบตัวเองได้แล้ว", "Self-testing"), Some(56)),
            56..=89 => (tr(l, "รู้จักนิสัยคุณดี", "Knows your habits"), Some(90)),
            _ => (tr(l, "มีประวัติระยะยาว", "Longer history"), None),
        };
        let learn_line = match (next, l) {
            (Some(x), Lang::Th) => format!("เรียนรู้ {n} วัน · อีก {} วันเลื่อนขั้น", x - n),
            (Some(x), Lang::En) => format!("{n}d learned · {}d to next level", x - n),
            (None, Lang::Th) => format!("เรียนรู้จาก {n} วันล่าสุด"),
            (None, Lang::En) => format!("From your last {n} days"),
        };
        let accuracy = m.learned.mape.map(|mape| {
            let better = m.learned.baseline_mape.filter(|b| *b > 0.0).map(|b| (1.0 - mape / b) * 100.0).filter(|g| *g >= 1.0);
            let t = match (l, better) {
                (Lang::Th, Some(g)) => format!("คลาดเคลื่อนเฉลี่ย {mape:.0}% (แม่นกว่าค่าเฉลี่ย {g:.0}%)"),
                (Lang::Th, None) => format!("คลาดเคลื่อนเฉลี่ย 1–7 วัน: {mape:.0}%"),
                (Lang::En, Some(g)) => format!("1–7d error: {mape:.0}% ({g:.0}% better than average)"),
                (Lang::En, None) => format!("1–7d forecast error: {mape:.0}%"),
            };
            view! { <p class="small">{t}</p> }
        });
        let method = match l {
            Lang::Th => format!("โมเดล: {}", model_name(l, m.learned.kind)),
            Lang::En => format!("Model: {}", model_name(l, m.learned.kind)),
        };
        // สมองตรวจตัวเอง: คำทาย 7 วันที่เคยบอกไว้ เทียบกับที่ใช้จริง (เก็บในเครื่อง ดู smart.rs)
        let self_check = st.txs.with(|t| crate::smart::forecast_check(t, today)).map(|(miss, n, (p, a))| {
            let t = match l {
                Lang::Th => format!("ตรวจย้อนหลัง {n} รอบ: พลาดเฉลี่ย {miss:.0}% (ล่าสุดทาย {} · จริง {})", money(p.round()), money(a.round())),
                Lang::En => format!("Last {n} 7d checks: {miss:.0}% avg miss (last: {} vs {})", money(p.round()), money(a.round())),
            };
            view! { <p class="small">{t}</p> }
        });
        // สิ่งที่สมองใช้ทายอยู่ตอนนี้
        let mut notes: Vec<String> = vec![];
        if m.payday_cycle {
            notes.push(tr(l, "ปรับตามรอบเงินเข้าของคุณ", "Follows your payday cycle").into());
        }
        if m.lump_per_day >= 1.0 {
            notes.push(match l {
                Lang::Th => format!("แยกรายจ่ายก้อนใหญ่ (~{}/วัน) ออกต่างหาก", money(m.lump_per_day.round())),
                Lang::En => format!("One-off spikes (~{}/day) modelled separately", money(m.lump_per_day.round())),
            });
        }
        if m.recorded_days < m.learned.days {
            notes.push(match l {
                Lang::Th => format!("มีข้อมูล {}/{} วัน · กด \"ไม่ได้ใช้เงิน\" ช่วยให้แม่นขึ้น", m.recorded_days, m.learned.days),
                Lang::En => format!("Logged {}/{} days · mark no-spend days to sharpen", m.recorded_days, m.learned.days),
            });
        }
        let notes = (!notes.is_empty()).then(|| view! { <ul class="brain-notes small muted">{notes.into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul> });

        // คาดการณ์ 7 วันข้างหน้า
        let total7: f64 = m.next7.iter().map(|x| x.1).sum();
        let next_title = match l {
            Lang::Th => format!("7 วันข้างหน้าน่าจะใช้ราว {}", money(total7.round())),
            Lang::En => format!("Next 7 days: about {}", money(total7.round())),
        };
        let budget_line = st.profile.with(|p| p.as_ref().and_then(|p| p.daily_budget));
        let chart = (total7 > 0.0).then(|| view! {
            <div class="brain-next">
                <b>{next_title}</b>
                <div inner_html=sketch::day_chart_themed(is_poke, l, &m.next7, today, budget_line)></div>
            </div>
        });

        let habits = (!m.insights.is_empty()).then(|| {
            let rows = m.insights.iter().map(|i| {
                let (icon, color, text) = insight_line(l, i);
                view! { <li><span inner_html=icons::svg(icon, 28, color)></span><span>{text}</span></li> }
            }).collect_view();
            view! {
                <b>{tr(l, "นิสัยที่สมองจับได้", "Habits it noticed")}</b>
                <ul class="brain-habits">{rows}</ul>
            }
        });

        view! {
            <div class="card tape brain">
                <h3 class="hand with-buddy">{crate::cast::sticker(crate::cast::Who::Cat, l, 72)}{brain_title}<span class="chip">{level}</span></h3>
                <span class="w100" inner_html=sketch::progress_themed(is_poke, n as f64 / 90.0, "#bfe8d2", "brain", sketch::BarKind::Exp)></span>
                <p class="small muted">{learn_line}</p>
                <details class="brain-details">
                    <summary>{tr(l, "ดูรายละเอียดความแม่นยำ", "Forecast accuracy details")}</summary>
                    {accuracy}
                    {self_check}
                    <p class="small muted">{method}</p>
                    {notes}
                    {m.used_prior.then(|| view! { <p class="small muted">{tr(l,
                        "ใช้ข้อมูล \"เกี่ยวกับฉัน\" ช่วยตั้งต้นระหว่างข้อมูลยังน้อย",
                        "Using \"About me\" baseline while history is thin")}</p> })}
                </details>
                {chart}
                {habits}
            </div>
        }.into_any()
    }
}
