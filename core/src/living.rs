//! ระบบ Living AI (Layer 1 — Deterministic 0-Token Brain)
//!
//! เฝ้าดูการเงินตลอด 24 ชม. ด้วยคณิตศาสตร์ระดับสตางค์ใน Rust (0 tokens):
//! 1. **Pulse Briefing**: สรุปช่วงเช้า / บ่าย (โหมดเพื่อนซี้) / ค่ำ ให้ผู้ใช้รู้สึกว่าทีม AI ตื่นดูแลอยู่เสมอ
//! 2. **Tx Reaction**: ทักทายทันทีหลังจดเมื่อเกิดจังหวะสำคัญ (เงินก้อนเข้า, ข้ามเส้นงบ 80%/100%,
//!    หมวดข้ามงบ, แวะร้านเดิมติดกัน >= 3 วันในสัปดาห์, หรือรายจ่ายก้อนใหญ่ผิดปกติ)
//! 3. **Auto Memory Discovery**: เรียนรู้นิสัยการเงินที่ชัดเจนจากข้อมูลย้อนหลัง 30 วันแล้วเสนอจำไว้ระยะยาว
//!    (ไม่แตะมื้ออาหารจำเป็น — Life & Wellbeing First, เว้นช่องให้ผู้ใช้เสมอ, สูงสุด 1 ข้อ/สัปดาห์)
//!
//! ฝั่ง Worker สามารถนำ `PulseContext` + `FeedItem` ไปให้ AI ขัดเกลาภาษาให้มีชีวิตชีวาขึ้น
//! พร้อมตรวจตัวเลขผ่าน `verify::Pool` (ถ้า AI ล่มหรือตัวเลขเพี้ยน จะใช้ข้อความ deterministic จากไฟล์นี้ทันที)

use crate::discipline::{self, Level, LivingLevel, MemoryKind, MemoryRule, MAX_MEMORIES, MAX_MEMORY_LEN};
use crate::{budget, cash, category, plan, proactive, utilities, Kind, Loan, LoanDir, Profile, Recurring, Tx};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// หนึ่งรายการในฟีด Living AI (ตรงกับตาราง `public.agent_feed`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedItem {
    #[serde(default)]
    pub id: String,
    /// "briefing" | "reaction" | "memory" | "alert"
    pub kind: String,
    /// คีย์ตัวละคร: "pig" | "cat" | "owl" | "shiba" | "rabbit" | "squirrel" | "sloth" | "fox" | "turtle" | "raccoon"
    pub who: String,
    /// "happy" | "warm" | "alert" | "proud" | "sleepy"
    pub mood: String,
    pub title: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_tab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedup_key: Option<String>,
    #[serde(default)]
    pub read: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

/// ภาพรวมข้อเท็จจริง ณ เวลานี้ (คำนวณใน Rust 100% — ใช้เป็นแหล่งความจริงให้ AI เขียนต่อ)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PulseContext {
    pub today: NaiveDate,
    pub balance: f64,
    pub spent_today: f64,
    pub entries_today: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_budget: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_left_today: Option<f64>,
    pub streak_days: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_per_day: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days_to_goal: Option<i64>,
    /// (ชื่อบิล, จำนวนเงิน, อีกกี่วันถึงกำหนด 0=วันนี้ 1=พรุ่งนี้)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_bill: Option<(String, f64, i64)>,
    /// (ชื่อคู่กรณี, ยอดค้าง, เรายืมเขาอยู่ไหม, อีกกี่วันครบกำหนด)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_loan: Option<(String, f64, bool, i64)>,
    /// (ยอดที่อาจขาดมือ, อีกกี่วัน)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_cliff_shortfall: Option<(f64, i64)>,
    /// รายจ่ายก้อนใหญ่สุดของวันนี้ (ชื่อ, บาท)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_today: Option<(String, f64)>,
}

/// ฟอร์แมตจำนวนเงินบาทแบบไม่มีเศษเพี้ยน (ใช้หน่วยสตางค์)
pub fn baht(v: f64) -> String {
    if !v.is_finite() {
        return "฿0".into();
    }
    let total_c = cash::satang(v.abs());
    let whole = total_c / 100;
    let frac = total_c % 100;
    let s = whole.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    let sign = if v < 0.0 && total_c > 0 { "-" } else { "" };
    format!("฿{sign}{out}{}", if frac > 0 { format!(".{frac:02}") } else { String::new() })
}

fn clip_chars(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn clean_note(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn call_name(nickname: &str, th: bool) -> String {
    let clean = clean_note(nickname);
    if clean.is_empty() {
        String::new()
    } else if th {
        format!("คุณ{} ", clip_chars(&clean, 16))
    } else {
        format!("{}, ", clip_chars(&clean, 16))
    }
}

/// เลือกช่วงเวลาที่ทีม AI ควรทักทาย (เวลาไทย 0..=23) — เคารพเวลาหลับ 00:00–05:59 เสมอ
pub fn slot_for_hour(hour_th: u32, level: LivingLevel) -> Option<&'static str> {
    match level {
        LivingLevel::Quiet => None,
        LivingLevel::Balanced => match hour_th {
            6..=11 => Some("morning"),
            18..=23 => Some("evening"),
            _ => None,
        },
        LivingLevel::Bestie => match hour_th {
            6..=11 => Some("morning"),
            12..=17 => Some("afternoon"),
            18..=23 => Some("evening"),
            _ => None,
        },
    }
}

/// คำนวณภาพรวมข้อเท็จจริงสำหรับการทักทายประจำช่วงเวลา
pub fn build_pulse_context(
    profile: &Profile,
    txs: &[Tx],
    recs: &[Recurring],
    loans: &[Loan],
    today: NaiveDate,
) -> PulseContext {
    let savings = discipline::savings_total(&profile.discipline);
    let balance = cash::balance_as_of(profile, txs, loans, savings, today);
    let scope = discipline::effective_daily_scope(profile);
    let spent_today = budget::spent_on_scope(txs, today, &scope);
    let entries_today = txs.iter().filter(|t| t.date == today && !t.is_auto()).count();
    let daily_budget = profile.daily_budget.filter(|b| b.is_finite() && *b > 0.0);
    let budget_left_today = daily_budget.map(|b| cash::baht(cash::satang(b) - cash::satang(spent_today)));
    let streak_days = daily_budget
        .map(|b| discipline::streak_in_scope(txs, today, b, &scope).current)
        .unwrap_or(0);

    let target = plan::target_date(profile.goal_date, recs, today);
    let days_to_goal = profile.goal_date.map(|g| (g - today).num_days().max(0));
    let planned_target = utilities::effective_planned(txs, recs, &profile.discipline, today, target);
    let reserved = utilities::reserved_kinds(txs, recs, &profile.discipline, today);
    let spent_today_all = budget::spent_on_excluding_utilities(txs, today, &reserved);
    let sched = cash::Schedule::new(balance, today, target, txs, recs, loans, &planned_target);
    let allow = sched.allowance(spent_today_all).per_day;
    let safe_per_day = (allow.is_finite() && allow > 0.0).then(|| allow.floor());

    // บิลประจำ / รายจ่ายที่วางไว้ภายใน 0..=3 วัน
    let mut next_bill: Option<(String, f64, i64)> = None;
    for r in recs.iter().filter(|r| r.active && r.kind == Kind::Expense) {
        let d = plan::next_pay_date(r, today);
        let da = (d - today).num_days();
        if (0..=3).contains(&da)
            && next_bill
                .as_ref()
                .is_none_or(|(_, amt, cur_d)| da < *cur_d || (da == *cur_d && r.amount > *amt))
        {
            next_bill = Some((clean_note(&r.name), r.amount, da));
        }
    }
    for pl in &profile.discipline.planned {
        let da = (pl.date - today).num_days();
        if (0..=3).contains(&da)
            && next_bill
                .as_ref()
                .is_none_or(|(_, amt, cur_d)| da < *cur_d || (da == *cur_d && pl.amount > *amt))
        {
            next_bill = Some((clean_note(&pl.name), pl.amount, da));
        }
    }

    // นัดคืนเงินภายใน 0..=2 วัน
    let due_loan = loans
        .iter()
        .filter(|l| !l.settled && l.outstanding() > 0.0)
        .filter_map(|l| l.due_date.map(|d| (l, (d - today).num_days())))
        .filter(|(_, da)| (0..=2).contains(da))
        .min_by(|(a, da), (b, db)| da.cmp(db).then(b.outstanding().total_cmp(&a.outstanding())))
        .map(|(l, da)| (clean_note(&l.person), l.outstanding(), l.direction == LoanDir::Borrow, da));

    // เช็ก Cash-Cliff 7 วันข้างหน้า (อ้างอิง logic เดียวกับ proactive::scan)
    let cash_cliff_shortfall = {
        let triggers = proactive::scan(profile, txs, recs, loans, today, None);
        if triggers
            .iter()
            .any(|tr| tr.kind == proactive::TriggerKind::CashCliff && tr.urgency == proactive::Urgency::High)
        {
            let h7 = today + Duration::days(7);
            let pl7 = utilities::effective_planned(txs, recs, &profile.discipline, today, h7);
            let s7 = cash::Schedule::new(balance, today, h7, txs, recs, loans, &pl7);
            let avg = budget::daily_average_excluding_utilities(txs, today, budget::FORECAST_WINDOW_DAYS, &reserved)
                .map(|a| a.per_day);
            let pace = if scope.is_all() {
                daily_budget.or(avg).unwrap_or(0.0)
            } else {
                avg.or(daily_budget).unwrap_or(0.0)
            };
            let assess = s7.assess(pace, spent_today_all);
            assess
                .first_gap
                .filter(|_| assess.shortfall >= 10.0)
                .map(|g| (cash::baht(cash::satang(assess.shortfall)), (g - today).num_days().max(0)))
        } else {
            None
        }
    };

    // รายจ่ายก้อนใหญ่สุดของวันนี้
    let top_today = txs
        .iter()
        .filter(|t| t.kind == Kind::Expense && t.date == today && !t.is_auto())
        .max_by(|a, b| a.amount.total_cmp(&b.amount))
        .map(|t| {
            let label = t
                .note
                .as_deref()
                .map(clean_note)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| category::find_or_other(Kind::Expense, &t.category).th.to_string());
            (clip_chars(&label, 28), t.amount)
        });

    PulseContext {
        today,
        balance,
        spent_today,
        entries_today,
        daily_budget,
        budget_left_today,
        streak_days,
        safe_per_day,
        days_to_goal,
        next_bill,
        due_loan,
        cash_cliff_shortfall,
        top_today,
    }
}

/// สร้างการ์ดทักทายประจำช่วงเวลาแบบ deterministic (0 tokens, ตัวเลขตรง 100%)
pub fn fallback_briefing(
    ctx: &PulseContext,
    slot: &str,
    nickname: &str,
    th: bool,
    pokemon: bool,
) -> FeedItem {
    let hi = call_name(nickname, th);
    let dedup = Some(format!("brief:{}:{slot}", ctx.today));

    // 1) Cash-Cliff เร่งด่วนสุด
    if let Some((short, days)) = ctx.cash_cliff_shortfall {
        let when_th = match days {
            0 => "วันนี้".into(),
            1 => "พรุ่งนี้".into(),
            d => format!("อีก {d} วัน"),
        };
        let when_en = match days {
            0 => "today".into(),
            1 => "tomorrow".into(),
            d => format!("in {d} days"),
        };
        let (title, body, prompt) = if th {
            (
                if pokemon {
                    format!("⚡ ระวังพลังเงินตก{when_th}!")
                } else {
                    format!("เตือนล่วงหน้า: อาจเงินตึง{when_th}")
                },
                format!(
                    "{hi}มีบิลรอตัดทำให้มีโอกาสขาดมือราว {} (ตอนนี้เหลือ {}) ลองเช็กบิลและปรับงบวันนี้ไว้ก่อนนะ",
                    baht(short),
                    baht(ctx.balance)
                ),
                format!("อีก {days} วันอาจเงินขาดมือราว {} ช่วยวางแผนปรับงบหน่อย", baht(short)),
            )
        } else {
            (
                format!("Heads up: tight cash {when_en}"),
                format!(
                    "{hi}upcoming bills may create a {} shortfall (balance {}). Let's review bills and tune today's pace.",
                    baht(short),
                    baht(ctx.balance)
                ),
                format!("I may be short by {} {when_en}. How should I adjust my budget?", baht(short)),
            )
        };
        return FeedItem {
            id: format!("local:brief:{}:{slot}", ctx.today),
            kind: "alert".into(),
            who: "cat".into(),
            mood: "alert".into(),
            title: clip_chars(&title, 110),
            body: clip_chars(&body, 360),
            ask_prompt: Some(clip_chars(&prompt, 180)),
            target_tab: Some("recurring".into()),
            dedup_key: dedup,
            read: false,
            created_at: None,
        };
    }

    // 2) บิลครบกำหนดวันนี้/พรุ่งนี้
    if let Some((name, amt, da)) = ctx.next_bill.as_ref().filter(|(_, _, d)| *d <= 1) {
        let (title, body, prompt) = if th {
            let when = if *da == 0 { "วันนี้" } else { "พรุ่งนี้" };
            let keeper = if pokemon { "คู่หู" } else { "ลุงเต่า" };
            (
                format!("{when}มีบิล {} {}", clip_chars(name, 24), baht(*amt)),
                format!(
                    "{hi}{keeper}กันยอดไว้ให้แล้ว ตอนนี้เงินในมือเหลือ {} — เตรียมโอนสบายๆ ได้เลย",
                    baht(ctx.balance)
                ),
                format!("บิล {name} {} ที่กำลังจะตัด เงินในมือตอนนี้พอสบายไหม", baht(*amt)),
            )
        } else {
            let when = if *da == 0 { "today" } else { "tomorrow" };
            (
                format!("Bill due {when}: {} {}", clip_chars(name, 24), baht(*amt)),
                format!(
                    "{hi}this is already reserved in your forecast. Current balance is {}.",
                    baht(ctx.balance)
                ),
                format!("Is my balance comfortable for the {} {} bill due {when}?", baht(*amt), name),
            )
        };
        return FeedItem {
            id: format!("local:brief:{}:{slot}", ctx.today),
            kind: "briefing".into(),
            who: "turtle".into(),
            mood: "warm".into(),
            title: clip_chars(&title, 110),
            body: clip_chars(&body, 360),
            ask_prompt: Some(clip_chars(&prompt, 180)),
            target_tab: Some("recurring".into()),
            dedup_key: dedup,
            read: false,
            created_at: None,
        };
    }

    // 3) นัดคืนหนี้วันนี้/พรุ่งนี้
    if let Some((person, amt, borrow, da)) = ctx.due_loan.as_ref().filter(|(_, _, _, d)| *d <= 1) {
        let (title, body, prompt) = if th {
            let when = if *da == 0 { "วันนี้" } else { "พรุ่งนี้" };
            if *borrow {
                (
                    format!("{when}นัดคืนเงิน {} {}", clip_chars(person, 22), baht(*amt)),
                    format!("{hi}ตอนนี้มีเงินในมือ {} โอนคืนเสร็จแล้วมากดปิดรายการได้เลยนะ", baht(ctx.balance)),
                    format!("ถ้าคืนเงิน {person} {} ตอนนี้ เงินจะเหลือพอใช้ถึงเป้าไหม", baht(*amt)),
                )
            } else {
                (
                    format!("{when} {} นัดคืนเงิน {}", clip_chars(person, 22), baht(*amt)),
                    format!("{hi}ถ้าได้รับเงินคืนแล้ว กดบันทึกในหน้ายืม-คืนให้ยอดอัปเดตได้เลยนะ"),
                    "ช่วยสรุปรายการยืม-คืนที่ค้างอยู่ตอนนี้ให้หน่อย".to_string(),
                )
            }
        } else {
            let when = if *da == 0 { "today" } else { "tomorrow" };
            if *borrow {
                (
                    format!("Repay {} {} {when}", clip_chars(person, 22), baht(*amt)),
                    format!("{hi}current balance is {}. Tap Loans once repaid to update your cash.", baht(ctx.balance)),
                    format!("If I repay {} {} {when}, will my balance stay on track?", person, baht(*amt)),
                )
            } else {
                (
                    format!("{} owes {} {when}", clip_chars(person, 22), baht(*amt)),
                    format!("{hi}remember to log it in Loans once they pay you back."),
                    "Summarize my open loans right now.".into(),
                )
            }
        };
        return FeedItem {
            id: format!("local:brief:{}:{slot}", ctx.today),
            kind: "briefing".into(),
            who: "fox".into(),
            mood: "warm".into(),
            title: clip_chars(&title, 110),
            body: clip_chars(&body, 360),
            ask_prompt: Some(clip_chars(&prompt, 180)),
            target_tab: Some("loans".into()),
            dedup_key: dedup,
            read: false,
            created_at: None,
        };
    }

    // 4) ทักทายตามช่วงเวลา เช้า / บ่าย / ค่ำ
    match slot {
        "morning" => {
            let (title, body, prompt) = if th {
                let t = if pokemon {
                    "อรุณสวัสดิ์เทรนเนอร์! ⚡ พร้อมลุยวันนี้"
                } else {
                    "อรุณสวัสดิ์! ทีมกระปุกพร้อมดูแลวันนี้"
                };
                let b = match (ctx.daily_budget, ctx.safe_per_day) {
                    (Some(bud), _) => {
                        let streak_note = if ctx.streak_days >= 3 {
                            format!(" · สตรีค {} วันกำลังสวยเลย!", ctx.streak_days)
                        } else {
                            String::new()
                        };
                        format!(
                            "{hi}เงินในมือ {} · งบวันนี้ {} {streak_note}",
                            baht(ctx.balance),
                            baht(bud)
                        )
                    }
                    (None, Some(safe)) => format!(
                        "{hi}เงินในมือ {} · ใช้ไม่เกินวันละราว {} จะผ่านเป้าหมายสบายๆ",
                        baht(ctx.balance),
                        baht(safe)
                    ),
                    _ => format!("{hi}เงินในมือตอนนี้อยู่ที่ {} — วันนี้ใช้จ่ายสบายใจ ค่อยๆ จดไปด้วยกันนะ", baht(ctx.balance)),
                };
                (t.to_string(), b, "วันนี้วางแผนใช้เงินยังไงให้สบายกระเป๋าดี".to_string())
            } else {
                let t = if pokemon {
                    "Morning Trainer! ⚡ Ready for today"
                } else {
                    "Good morning! Ready to watch your budget"
                };
                let b = match (ctx.daily_budget, ctx.safe_per_day) {
                    (Some(bud), _) => format!(
                        "{hi}balance is {} with a {} daily budget today.",
                        baht(ctx.balance),
                        baht(bud)
                    ),
                    (None, Some(safe)) => format!(
                        "{hi}balance is {} — staying around {}/day keeps you on track.",
                        baht(ctx.balance),
                        baht(safe)
                    ),
                    _ => format!("{hi}your current balance is {}. Have a calm, mindful day!", baht(ctx.balance)),
                };
                (t.to_string(), b, "How should I pace my spending today?".to_string())
            };
            FeedItem {
                id: format!("local:brief:{}:{slot}", ctx.today),
                kind: "briefing".into(),
                who: "pig".into(),
                mood: "happy".into(),
                title: clip_chars(&title, 110),
                body: clip_chars(&body, 360),
                ask_prompt: Some(prompt),
                target_tab: None,
                dedup_key: dedup,
                read: false,
                created_at: None,
            }
        }
        "afternoon" => {
            let (title, body, prompt) = if th {
                if ctx.entries_today == 0 {
                    (
                        "แวะทักช่วงบ่าย ☀️".into(),
                        format!("{hi}วันนี้ยังไม่เห็นรายการเลย — ถ้ามีสลิปมื้อเที่ยงหรือน้ำ ถ่ายส่งมาให้ช่วยจดได้นะ"),
                        "วันนี้ยังไม่ได้จดอะไรเลย ช่วยดูงบที่เหลือวันนี้ให้หน่อย".into(),
                    )
                } else if let Some(left) = ctx.budget_left_today {
                    if left >= 0.0 {
                        (
                            format!("เช็กจังหวะบ่ายนี้ — เหลืองบ {}", baht(left)),
                            format!("{hi}วันนี้จดไปแล้ว {} รายการ ({}) เย็นนี้ยังใช้ได้อีก {} สบายๆ", ctx.entries_today, baht(ctx.spent_today), baht(left)),
                            "มื้อเย็นนี้ยังเหลืองบเท่าไหร่ ใช้ได้ประมาณไหนดี".into(),
                        )
                    } else {
                        (
                            format!("บ่ายนี้ใช้ไปแล้ว {}", baht(ctx.spent_today)),
                            format!("{hi}วันนี้เกินงบมานิดหน่อย ({}) ช่วงเย็นค่อยๆ เบาของจุกจิกลงนะ", baht(-left)),
                            "วันนี้ใช้เกินงบนิดหน่อย พรุ่งนี้ปรับยังไงดี".into(),
                        )
                    }
                } else {
                    (
                        format!("เช็กยอดบ่ายนี้ ({} รายการ)", ctx.entries_today),
                        format!("{hi}วันนี้ใช้ไปแล้ว {} เงินในมือคงเหลือ {}", baht(ctx.spent_today), baht(ctx.balance)),
                        "เช็กภาพรวมการใช้เงินวันนี้ให้หน่อย".into(),
                    )
                }
            } else if ctx.entries_today == 0 {
                (
                    "Midday check-in ☀️".into(),
                    format!("{hi}no entries logged yet today — drop a slip anytime if you grabbed lunch or a drink."),
                    "How much room do I have to spend today?".into(),
                )
            } else if let Some(left) = ctx.budget_left_today.filter(|l| *l >= 0.0) {
                (
                    format!("Midday pace — {} left today", baht(left)),
                    format!("{hi}{} entries so far ({} spent). Plenty of room for tonight.", ctx.entries_today, baht(ctx.spent_today)),
                    "How's my budget looking for dinner tonight?".into(),
                )
            } else {
                (
                    format!("Midday check ({} entries)", ctx.entries_today),
                    format!("{hi}spent {} today, balance at {}.", baht(ctx.spent_today), baht(ctx.balance)),
                    "Give me a quick check on today's spending.".into(),
                )
            };
            FeedItem {
                id: format!("local:brief:{}:{slot}", ctx.today),
                kind: "briefing".into(),
                who: "cat".into(),
                mood: "warm".into(),
                title: clip_chars(&title, 110),
                body: clip_chars(&body, 360),
                ask_prompt: Some(prompt),
                target_tab: None,
                dedup_key: dedup,
                read: false,
                created_at: None,
            }
        }
        _ => {
            // evening wrap-up
            let under_budget = ctx.budget_left_today.is_some_and(|left| left >= -0.005) && ctx.entries_today > 0;
            let (who, mood) = if under_budget {
                ("shiba", "proud")
            } else if ctx.entries_today == 0 {
                ("rabbit", "sleepy")
            } else {
                ("cat", "warm")
            };
            let (title, body, prompt) = if th {
                if ctx.entries_today == 0 {
                    (
                        "ค่ำแล้ว — วันนี้ไม่ได้ใช้เงินหรือลืมจดเอ่ย? 🌙".into(),
                        format!("{hi}ตอนนี้เงินในมือ {} ถ้าวันนี้ไม่ใช้เงินเลยกดยืนยันไว้ได้ หรือส่งสลิปมาให้จดก่อนนอนนะ", baht(ctx.balance)),
                        "วันนี้ยังไม่ได้จดรายการเลย ช่วยทวนให้หน่อยว่ามีอะไรประจำไหม".into(),
                    )
                } else if let (Some(bud), Some(left)) = (ctx.daily_budget, ctx.budget_left_today) {
                    if left >= -0.005 {
                        (
                            if ctx.streak_days >= 2 {
                                format!("ปิดวันสวยๆ อยู่ในงบ {} วันติด! ✨", ctx.streak_days)
                            } else {
                                "ปิดวันสวยๆ วันนี้อยู่ในงบ! ✨".into()
                            },
                            format!(
                                "{hi}วันนี้จด {} รายการ ใช้ไป {} / {} (เหลืองบ {}) พักผ่อนให้เต็มที่นะ",
                                ctx.entries_today,
                                baht(ctx.spent_today),
                                baht(bud),
                                baht(left.max(0.0))
                            ),
                            "สรุปวันนี้ให้หน่อย พรุ่งนี้มีเรื่องต้องระวังไหม".into(),
                        )
                    } else {
                        (
                            format!("สรุปค่ำนี้ ({} รายการ) 🌙", ctx.entries_today),
                            format!(
                                "{hi}วันนี้ใช้ไป {} เกินงบมา {} ไม่เป็นไรนะ พรุ่งนี้เริ่มงบใหม่กัน — เงินในมือเหลือ {}",
                                baht(ctx.spent_today),
                                baht(-left),
                                baht(ctx.balance)
                            ),
                            "วันนี้ใช้เกินงบไปหน่อย พรุ่งนี้วางแผนยังไงให้กลับเข้าลู่ดี".into(),
                        )
                    }
                } else {
                    (
                        format!("สรุปค่ำนี้ — {} รายการ 🌙", ctx.entries_today),
                        format!("{hi}วันนี้ใช้ไปทั้งหมด {} เงินคงเหลือในมือ {}", baht(ctx.spent_today), baht(ctx.balance)),
                        "สรุปการใช้เงินวันนี้กับสัปดาห์นี้ให้หน่อย".into(),
                    )
                }
            } else if ctx.entries_today == 0 {
                (
                    "Evening check-in 🌙".into(),
                    format!("{hi}nothing logged today (balance {}). Mark it as a no-spend day or drop any slips before bed!", baht(ctx.balance)),
                    "Did I miss any usual expenses today?".into(),
                )
            } else if let (Some(bud), Some(left)) = (ctx.daily_budget, ctx.budget_left_today) {
                if left >= -0.005 {
                    (
                        "Nice finish — under budget today! ✨".into(),
                        format!("{hi}{} entries, {} / {} spent ({} left). Rest well tonight!", ctx.entries_today, baht(ctx.spent_today), baht(bud), baht(left.max(0.0))),
                        "Wrap up today and check if anything is coming up tomorrow.".into(),
                    )
                } else {
                    (
                        format!("Evening wrap-up ({} entries) 🌙", ctx.entries_today),
                        format!("{hi}spent {} today ({} over budget). Fresh budget starts tomorrow — balance is {}.", baht(ctx.spent_today), baht(-left), baht(ctx.balance)),
                        "How can I smooth out my spending tomorrow?".into(),
                    )
                }
            } else {
                (
                    format!("Evening wrap-up ({} entries) 🌙", ctx.entries_today),
                    format!("{hi}spent {} today, current balance is {}.", baht(ctx.spent_today), baht(ctx.balance)),
                    "Summarize my spending today and this week.".into(),
                )
            };
            FeedItem {
                id: format!("local:brief:{}:{slot}", ctx.today),
                kind: "briefing".into(),
                who: who.into(),
                mood: mood.into(),
                title: clip_chars(&title, 110),
                body: clip_chars(&body, 360),
                ask_prompt: Some(prompt),
                target_tab: None,
                dedup_key: dedup,
                read: false,
                created_at: None,
            }
        }
    }
}

/// ตรวจจับจังหวะสำคัญทันทีหลังจดรายการใหม่ (Event-Driven Reaction — 0 tokens)
/// `txs` ต้องรวม `new_tx` ไว้แล้ว (หรือถ้ายังไม่มี ฟังก์ชันจะจัดการให้อย่างปลอดภัย)
#[allow(clippy::too_many_arguments)]
pub fn detect_tx_reaction(
    profile: &Profile,
    txs: &[Tx],
    new_tx: &Tx,
    recs: &[Recurring],
    loans: &[Loan],
    today: NaiveDate,
    th: bool,
    pokemon: bool,
) -> Option<FeedItem> {
    if profile.discipline.agent.living == LivingLevel::Quiet || new_tx.is_auto() {
        return None;
    }
    // ไม่ทักถ้าย้อนจดรายการเก่าเกินเมื่อวาน
    if new_tx.date < today - Duration::days(1) || new_tx.date > today + Duration::days(1) {
        return None;
    }

    let has_new = txs.iter().any(|t| !new_tx.id.is_empty() && t.id == new_tx.id);
    let mut combined: Vec<Tx>;
    let all_txs: &[Tx] = if has_new {
        txs
    } else {
        combined = txs.to_vec();
        combined.push(new_tx.clone());
        &combined
    };

    let savings = discipline::savings_total(&profile.discipline);
    let balance = cash::balance_as_of(profile, all_txs, loans, savings, today);

    // 1) รายรับก้อนใหญ่ (>= 1,000 บาท) — ฉลองและชวนวางแผนแบ่งเงิน
    if new_tx.kind == Kind::Income && new_tx.amount >= 1_000.0 {
        let dedup = format!("react:payday:{}:{}", new_tx.date, cash::satang(new_tx.amount));
        let (title, body, prompt) = if th {
            (
                if pokemon {
                    format!("⚡ เงินเข้า {}! กระเป๋าเติมพลังเต็มแล้ว", baht(new_tx.amount))
                } else {
                    format!("เย้! เงินเข้า {} 🎉", baht(new_tx.amount))
                },
                format!(
                    "ยอดเงินในมือขึ้นมาที่ {} แล้ว — อยากให้ช่วยแบ่งใส่กระปุกออมกับคำนวณงบต่อวันไหม?",
                    baht(balance)
                ),
                format!("เพิ่งมีเงินเข้า {} ช่วยแบ่งเงินออมกับตั้งงบรายวันให้หน่อย", baht(new_tx.amount)),
            )
        } else {
            (
                format!("Nice! {} received 🎉", baht(new_tx.amount)),
                format!("Your balance is now {} — want help splitting some to savings and pacing your daily budget?", baht(balance)),
                format!("I just received {}. Help me split savings and set a safe daily budget.", baht(new_tx.amount)),
            )
        };
        return Some(FeedItem {
            id: format!("local:{dedup}"),
            kind: "reaction".into(),
            who: "squirrel".into(),
            mood: "happy".into(),
            title: clip_chars(&title, 110),
            body: clip_chars(&body, 360),
            ask_prompt: Some(clip_chars(&prompt, 180)),
            target_tab: Some("savings".into()),
            dedup_key: Some(dedup),
            read: false,
            created_at: None,
        });
    }

    if new_tx.kind != Kind::Expense {
        return None;
    }

    // 2) งบรายวันเพิ่งข้ามเส้น 80% หรือ 100% วันนี้
    let scope = discipline::effective_daily_scope(profile);
    if new_tx.date == today && scope.includes(&new_tx.category) {
        if let Some(bud) = profile.daily_budget.filter(|b| b.is_finite() && *b > 0.0) {
            let after = budget::spent_on_scope(all_txs, today, &scope);
            let before = cash::baht((cash::satang(after) - cash::satang(new_tx.amount)).max(0));
            if let Some(level) = discipline::crossed(bud, before, after) {
                let (dedup, who, mood, title, body, prompt) = match level {
                    Level::Over => {
                        let over = cash::baht((cash::satang(after) - cash::satang(bud)).max(0));
                        if th {
                            (
                                format!("react:bud-over:{today}"),
                                "shiba",
                                "alert",
                                format!("วันนี้แตะเกินงบ {} แล้ว", baht(bud)),
                                format!("ตอนนี้ใช้ไป {} (เกินงบมา {}) ไม่ต้องเครียดนะ ค่อยๆ ชะลอของจุกจิกที่เหลือของวัน", baht(after), baht(over)),
                                format!("วันนี้ใช้ไป {} เกินงบ {} มานิดหน่อย พรุ่งนี้ปรับยังไงดี", baht(after), baht(bud)),
                            )
                        } else {
                            (
                                format!("react:bud-over:{today}"),
                                "shiba",
                                "alert",
                                format!("Crossed today's {} budget", baht(bud)),
                                format!("Spent {} so far ({} over). No stress — just keep optional extras light tonight.", baht(after), baht(over)),
                                format!("I went {} over today's budget. How should I pace tomorrow?", baht(over)),
                            )
                        }
                    }
                    Level::Near => {
                        let left = cash::baht((cash::satang(bud) - cash::satang(after)).max(0));
                        if th {
                            (
                                format!("react:bud-near:{today}"),
                                "cat",
                                "warm",
                                format!("งบวันนี้เหลืออีก {}", baht(left)),
                                format!("ใช้ไปแล้ว {} จากงบ {} — เตือนเบาๆ ไว้ก่อน จะได้วางแผนมื้อที่เหลือสบายใจ", baht(after), baht(bud)),
                                format!("วันนี้เหลืองบ {} ช่วยแนะนำแผนใช้ช่วงที่เหลือของวันหน่อย", baht(left)),
                            )
                        } else {
                            (
                                format!("react:bud-near:{today}"),
                                "cat",
                                "warm",
                                format!("{} left in today's budget", baht(left)),
                                format!("Spent {} of {} so far — quick heads-up so the rest of today stays easy.", baht(after), baht(bud)),
                                format!("I have {} left in today's budget. How should I pace the rest of today?", baht(left)),
                            )
                        }
                    }
                    Level::Ok => unreachable!(),
                };
                return Some(FeedItem {
                    id: format!("local:{dedup}"),
                    kind: "reaction".into(),
                    who: who.into(),
                    mood: mood.into(),
                    title: clip_chars(&title, 110),
                    body: clip_chars(&body, 360),
                    ask_prompt: Some(clip_chars(&prompt, 180)),
                    target_tab: Some("discipline".into()),
                    dedup_key: Some(dedup),
                    read: false,
                    created_at: None,
                });
            }
        }
    }

    // 3) งบหมวดรายเดือนเพิ่งข้ามเส้น 80% หรือ 100%
    if let Some(&lim) = profile
        .discipline
        .category_limits
        .get(&new_tx.category)
        .filter(|v| v.is_finite() && **v > 0.0)
    {
        let m_start = discipline::month_start(today);
        if new_tx.date >= m_start && new_tx.date <= today {
            let after_c: i64 = all_txs
                .iter()
                .filter(|t| {
                    t.kind == Kind::Expense
                        && !t.is_auto()
                        && t.category == new_tx.category
                        && t.date >= m_start
                        && t.date <= today
                })
                .map(|t| cash::satang(t.amount))
                .sum();
            let after = cash::baht(after_c);
            let before = cash::baht((after_c - cash::satang(new_tx.amount)).max(0));
            if let Some(level) = discipline::crossed(lim, before, after) {
                let cat = category::find_or_other(Kind::Expense, &new_tx.category);
                let tag = if level == Level::Over { "over" } else { "near" };
                let dedup = format!("react:cat-{tag}:{}:{}-{:02}", cat.id, today.year(), today.month());
                let (title, body, prompt) = if th {
                    if level == Level::Over {
                        (
                            format!("หมวด{}เกินงบเดือนนี้แล้ว", cat.th),
                            format!("เดือนนี้ใช้หมวด{}ไป {} จากงบที่ตั้งไว้ {}", cat.th, baht(after), baht(lim)),
                            format!("เดือนนี้หมวด{}เกินงบแล้ว ช่วยดูรายละเอียดให้หน่อย", cat.th),
                        )
                    } else {
                        let left = cash::baht((cash::satang(lim) - after_c).max(0));
                        (
                            format!("หมวด{}ใกล้เต็มงบแล้ว (เหลือ {})", cat.th, baht(left)),
                            format!("เดือนนี้ใช้ไป {} จากงบ {} — เหลืออีก {} สำหรับวันที่เหลือของเดือน", baht(after), baht(lim), baht(left)),
                            format!("เดือนนี้หมวด{}ใกล้เต็มงบแล้ว เหลืออีกกี่วันควรใช้ยังไงดี", cat.th),
                        )
                    }
                } else if level == Level::Over {
                    (
                        format!("{} crossed its monthly cap", cat.en),
                        format!("Spent {} on {} this month (cap {}).", baht(after), cat.en, baht(lim)),
                        format!("Show me my {} spending breakdown this month.", cat.en),
                    )
                } else {
                    let left = cash::baht((cash::satang(lim) - after_c).max(0));
                    (
                        format!("{} cap nearly full ({} left)", cat.en, baht(left)),
                        format!("Spent {} of {} on {} this month.", baht(after), baht(lim), cat.en),
                        format!("How's my {} budget looking for the rest of the month?", cat.en),
                    )
                };
                return Some(FeedItem {
                    id: format!("local:{dedup}"),
                    kind: "reaction".into(),
                    who: "owl".into(),
                    mood: if level == Level::Over { "alert" } else { "warm" }.into(),
                    title: clip_chars(&title, 110),
                    body: clip_chars(&body, 360),
                    ask_prompt: Some(clip_chars(&prompt, 180)),
                    target_tab: Some("discipline".into()),
                    dedup_key: Some(dedup),
                    read: false,
                    created_at: None,
                });
            }
        }
    }

    // 4) ร้าน/รายการเดิมติดกัน >= 3 วันใน 7 วันล่าสุด (เฉพาะโน้ตที่มีชื่อจริง)
    if let Some(raw_note) = new_tx.note.as_deref() {
        let label = clean_note(raw_note);
        let key = label.to_lowercase();
        if key.chars().count() >= 2 {
            let from7 = today - Duration::days(6);
            let mut days: BTreeSet<NaiveDate> = BTreeSet::new();
            let mut total_c: i64 = 0;
            for t in all_txs
                .iter()
                .filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date >= from7 && t.date <= today)
            {
                if t.note.as_deref().map(|n| clean_note(n).to_lowercase()).as_deref() == Some(key.as_str()) {
                    days.insert(t.date);
                    total_c += cash::satang(t.amount);
                }
            }
            if days.len() >= 3 {
                let iso = today.iso_week();
                let dedup = format!("react:streak:{}-w{:02}:{:08x}", iso.year(), iso.week(), fnv1a_32(&key));
                let short_lbl = clip_chars(&label, 24);
                let total = cash::baht(total_c);
                let (title, body, prompt) = if th {
                    (
                        format!("ร้านโปรดสัปดาห์นี้: \"{short_lbl}\" ({} วัน)", days.len()),
                        format!("7 วันล่าสุดแวะ \"{short_lbl}\" ไป {} วันแล้ว รวม {} — จดไวสุดๆ!", days.len(), baht(total)),
                        format!("เดือนนี้ฉันจ่ายให้ \"{short_lbl}\" ไปทั้งหมดเท่าไหร่แล้ว"),
                    )
                } else {
                    (
                        format!("Frequent spot: \"{short_lbl}\" ({} days)", days.len()),
                        format!("Visited \"{short_lbl}\" on {} days in the last week ({} total).", days.len(), baht(total)),
                        format!("How much have I spent at \"{short_lbl}\" this month?"),
                    )
                };
                return Some(FeedItem {
                    id: format!("local:{dedup}"),
                    kind: "reaction".into(),
                    who: "raccoon".into(),
                    mood: "happy".into(),
                    title: clip_chars(&title, 110),
                    body: clip_chars(&body, 360),
                    ask_prompt: Some(clip_chars(&prompt, 180)),
                    target_tab: Some("stats".into()),
                    dedup_key: Some(dedup),
                    read: false,
                    created_at: None,
                });
            }
        }
    }

    // 5) รายจ่ายก้อนใหญ่ผิดปกติ (>= 500 บาท และ >= 3 เท่าของค่าเฉลี่ยต่อวัน ไม่นับค่าหอ/บิลประจำ)
    if new_tx.amount >= 500.0 && !matches!(new_tx.category.as_str(), "housing" | "bills") {
        let hist_count = all_txs
            .iter()
            .filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date < today)
            .count();
        let reserved = utilities::reserved_kinds(all_txs, recs, &profile.discipline, today);
        let avg = budget::daily_average_excluding_utilities(all_txs, today - Duration::days(1), 21, &reserved)
            .map(|a| a.per_day)
            .unwrap_or(0.0);
        if hist_count >= 5 && avg > 0.0 && new_tx.amount >= avg * 3.0 {
            let target = plan::target_date(profile.goal_date, recs, today);
            let planned_target = utilities::effective_planned(all_txs, recs, &profile.discipline, today, target);
            let spent_all = budget::spent_on_excluding_utilities(all_txs, today, &reserved);
            let safe = cash::Schedule::new(balance, today, target, all_txs, recs, loans, &planned_target)
                .allowance(spent_all)
                .per_day
                .floor()
                .max(0.0);
            let dedup = format!("react:big:{}:{}", new_tx.date, cash::satang(new_tx.amount));
            let (title, body, prompt) = if th {
                (
                    format!("จดรายการก้อนใหญ่ {} แล้ว", baht(new_tx.amount)),
                    if safe >= 10.0 {
                        format!("ตอนนี้เงินในมือเหลือ {} · ถ้าใช้ราววันละ {} ยังไปถึงเป้าหมายสบายๆ นะ", baht(balance), baht(safe))
                    } else {
                        format!("ตอนนี้เงินในมือเหลือ {} — ลองเช็กแผนการใช้เงินช่วงที่เหลือกันไหม?", baht(balance))
                    },
                    format!("เพิ่งจ่ายก้อนใหญ่ {} ไป เงินที่เหลือจะพอถึงวันเป้าหมายไหม", baht(new_tx.amount)),
                )
            } else {
                (
                    format!("Logged big expense {}", baht(new_tx.amount)),
                    if safe >= 10.0 {
                        format!("Balance is now {} — pacing around {}/day keeps your goal safe.", baht(balance), baht(safe))
                    } else {
                        format!("Balance is now {} — want to check how this affects your goal?", baht(balance))
                    },
                    format!("After spending {}, will my balance still reach my goal?", baht(new_tx.amount)),
                )
            };
            return Some(FeedItem {
                id: format!("local:{dedup}"),
                kind: "reaction".into(),
                who: "cat".into(),
                mood: "warm".into(),
                title: clip_chars(&title, 110),
                body: clip_chars(&body, 360),
                ask_prompt: Some(clip_chars(&prompt, 180)),
                target_tab: Some("home".into()),
                dedup_key: Some(dedup),
                read: false,
                created_at: None,
            });
        }
    }

    None
}

fn fnv1a_32(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// ค้นพบนิสัยการเงินที่ชัดเจนจากข้อมูลย้อนหลัง 30 วันเพื่อบันทึกเป็นความจำระยะยาวอัตโนมัติ
/// (ทำงานตอนกลางคืนใน cron — เว้นที่ว่าง 2 ช่องให้ผู้ใช้เสมอ, สูงสุด 1 ข้อต่อ 7 วัน)
pub fn discover_auto_memory(
    profile: &Profile,
    txs: &[Tx],
    today: NaiveDate,
    th: bool,
) -> Option<(MemoryRule, FeedItem)> {
    if profile.discipline.agent.living == LivingLevel::Quiet {
        return None;
    }
    // เว้นที่ว่างอย่างน้อย 2 ช่องให้ผู้ใช้เพิ่มความจำเอง
    if profile.discipline.memories.len() + 2 > MAX_MEMORIES {
        return None;
    }
    // Cooldown 7 วันต่อความจำที่ AI เรียนรู้เอง
    let recently_learned = profile.discipline.memories.iter().any(|m| {
        m.id.starts_with("auto:") && m.created.is_some_and(|d| (today - d).num_days() < 7)
    });
    if recently_learned {
        return None;
    }

    let from30 = today - Duration::days(29);
    let recent: Vec<&Tx> = txs
        .iter()
        .filter(|t| t.kind == Kind::Expense && !t.is_auto() && t.date >= from30 && t.date <= today)
        .collect();
    if recent.len() < 10 {
        return None;
    }
    let min_date = recent.iter().map(|t| t.date).min()?;
    if (today - min_date).num_days() < 13 {
        return None;
    }

    let already_has = |id: &str, keyword: &str| {
        let kw = keyword.to_lowercase();
        profile.discipline.memories.iter().any(|m| {
            m.id == id || (!kw.is_empty() && m.text.to_lowercase().contains(&kw))
        })
    };

    // 1) ร้าน/รายการโปรดที่แวะประจำ >= 6 วันใน 30 วัน (ไม่นับค่าหอ/บิล)
    let mut shop_days: HashMap<String, (String, BTreeSet<NaiveDate>, i64, usize)> = HashMap::new();
    for t in &recent {
        if matches!(t.category.as_str(), "housing" | "bills") {
            continue;
        }
        let Some(raw) = t.note.as_deref() else { continue };
        let clean = clean_note(raw);
        let key = clean.to_lowercase();
        if key.chars().count() < 2 {
            continue;
        }
        let e = shop_days
            .entry(key)
            .or_insert_with(|| (clean, BTreeSet::new(), 0, 0));
        e.1.insert(t.date);
        e.2 += cash::satang(t.amount);
        e.3 += 1;
    }
    if let Some((key, (label, days, total_c, count))) = shop_days
        .into_iter()
        .filter(|(_, (_, days, _, _))| days.len() >= 6)
        .max_by_key(|(_, (_, days, total_c, _))| (days.len(), *total_c))
    {
        let id = format!("auto:shop:{:08x}", fnv1a_32(&key));
        if !already_has(&id, &label) {
            let avg = cash::baht(total_c / (count.max(1) as i64));
            let short = clip_chars(&label, 28);
            let text = if th {
                clip_chars(
                    &format!("มักแวะ \"{short}\" ประจำ ({} วันใน 30 วัน เฉลี่ยราว {}/ครั้ง)", days.len(), baht(avg.round())),
                    MAX_MEMORY_LEN,
                )
            } else {
                clip_chars(
                    &format!("Regular spot: \"{short}\" ({} days/30d, avg ~{}/visit)", days.len(), baht(avg.round())),
                    MAX_MEMORY_LEN,
                )
            };
            let rule = MemoryRule { id: id.clone(), text: text.clone(), kind: MemoryKind::Preference, created: Some(today) };
            let feed = memory_feed_item(&id, &text, today, th);
            return Some((rule, feed));
        }
    }

    // 2) สุดสัปดาห์ใช้เงินพุ่ง >= 1.6 เท่าของวันธรรมดา
    let mut by_day: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for t in &recent {
        if matches!(t.category.as_str(), "housing" | "bills") {
            continue;
        }
        *by_day.entry(t.date).or_default() += cash::satang(t.amount);
    }
    let (mut wd_c, mut wd_n, mut we_c, mut we_n) = (0i64, 0i64, 0i64, 0i64);
    for (d, c) in by_day {
        if matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
            we_c += c;
            we_n += 1;
        } else {
            wd_c += c;
            wd_n += 1;
        }
    }
    if we_n >= 4 && wd_n >= 6 && wd_c > 0 {
        let we_avg = cash::baht(we_c / we_n);
        let wd_avg = cash::baht(wd_c / wd_n);
        let ratio = we_avg / wd_avg;
        let id = "auto:weekend_spike".to_string();
        if we_avg >= 150.0 && ratio >= 1.6 && !already_has(&id, "เสาร์-อาทิตย์") && !already_has(&id, "weekend") {
            let text = if th {
                clip_chars(
                    &format!("วันเสาร์-อาทิตย์มักใช้เงินมากกว่าวันธรรมดาราว {:.1} เท่า (เฉลี่ย ~{}/วัน)", ratio, baht(we_avg.round())),
                    MAX_MEMORY_LEN,
                )
            } else {
                clip_chars(
                    &format!("Weekend spending averages {:.1}x weekdays (~{}/day)", ratio, baht(we_avg.round())),
                    MAX_MEMORY_LEN,
                )
            };
            let rule = MemoryRule { id: id.clone(), text: text.clone(), kind: MemoryKind::Preference, created: Some(today) };
            let feed = memory_feed_item(&id, &text, today, th);
            return Some((rule, feed));
        }
    }

    // 3) หมวดรายจ่ายเสริมที่เด่นชัด (>= 35% ของรายจ่ายที่ไม่ใช่ค่าหอ/บิล และ >= ฿600)
    // ไม่แตะ food/health/housing/bills/transport (Life & Wellbeing First)
    let total_non_fixed_c: i64 = recent
        .iter()
        .filter(|t| !matches!(t.category.as_str(), "housing" | "bills"))
        .map(|t| cash::satang(t.amount))
        .sum();
    if total_non_fixed_c > 0 {
        let mut opt_totals: HashMap<&str, (i64, usize)> = HashMap::new();
        for t in recent
            .iter()
            .filter(|t| matches!(t.category.as_str(), "drink" | "snack" | "shopping" | "fun"))
        {
            let e = opt_totals.entry(t.category.as_str()).or_default();
            e.0 += cash::satang(t.amount);
            e.1 += 1;
        }
        if let Some((cat_id, (sum_c, _count))) = opt_totals
            .into_iter()
            .filter(|(_, (sum_c, cnt))| *cnt >= 4 && *sum_c >= 60_000 && (*sum_c * 100 / total_non_fixed_c) >= 35)
            .max_by_key(|(_, (sum_c, _))| *sum_c)
        {
            let id = format!("auto:cat:{cat_id}");
            let cat = category::find_or_other(Kind::Expense, cat_id);
            if !already_has(&id, cat.th) && !already_has(&id, cat.en) {
                let text = if th {
                    clip_chars(
                        &format!("หมวด{}เป็นรายจ่ายเสริมหลักช่วงนี้ (ราว {} ใน 30 วันล่าสุด)", cat.th, baht(cash::baht(sum_c).round())),
                        MAX_MEMORY_LEN,
                    )
                } else {
                    clip_chars(
                        &format!("{} is the main discretionary spend (~{} in last 30d)", cat.en, baht(cash::baht(sum_c).round())),
                        MAX_MEMORY_LEN,
                    )
                };
                let rule = MemoryRule { id: id.clone(), text: text.clone(), kind: MemoryKind::Preference, created: Some(today) };
                let feed = memory_feed_item(&id, &text, today, th);
                return Some((rule, feed));
            }
        }
    }

    None
}

fn memory_feed_item(mem_id: &str, text: &str, today: NaiveDate, th: bool) -> FeedItem {
    let dedup = format!("mem:{mem_id}:{}-{:02}", today.year(), today.month());
    let (title, body, prompt) = if th {
        (
            "🧠 แม่หมอเรียนรู้จุดสังเกตใหม่ให้แล้ว",
            format!("จดจำไว้ในความจำระยะยาว: \"{text}\" (แก้หรือลบได้ในหน้าตั้งค่า)"),
            format!("เกี่ยวกับสิ่งที่จำไว้ว่า \"{text}\" ช่วยแนะนำเพิ่มเติมหน่อย"),
        )
    } else {
        (
            "🧠 Learned a new spending pattern",
            format!("Saved to long-term memory: \"{text}\" (editable anytime in Settings)."),
            format!("Tell me more about this pattern: \"{text}\""),
        )
    };
    FeedItem {
        id: format!("local:{dedup}"),
        kind: "memory".into(),
        who: "cat".into(),
        mood: "happy".into(),
        title: clip_chars(title, 110),
        body: clip_chars(&body, 360),
        ask_prompt: Some(clip_chars(&prompt, 180)),
        target_tab: Some("settings".into()),
        dedup_key: Some(dedup),
        read: false,
        created_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discipline::AgentPrefs;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn exp(id: &str, dt: &str, amount: f64, cat: &str, note: Option<&str>) -> Tx {
        Tx {
            id: id.into(),
            kind: Kind::Expense,
            amount,
            category: cat.into(),
            note: note.map(str::to_string),
            date: d(dt),
            created_at: None,
            source_key: None,
        }
    }

    #[test]
    fn slots_respect_quiet_hours_and_living_level() {
        assert_eq!(slot_for_hour(2, LivingLevel::Bestie), None);
        assert_eq!(slot_for_hour(5, LivingLevel::Balanced), None);
        assert_eq!(slot_for_hour(8, LivingLevel::Quiet), None);
        assert_eq!(slot_for_hour(8, LivingLevel::Balanced), Some("morning"));
        assert_eq!(slot_for_hour(14, LivingLevel::Balanced), None);
        assert_eq!(slot_for_hour(14, LivingLevel::Bestie), Some("afternoon"));
        assert_eq!(slot_for_hour(20, LivingLevel::Balanced), Some("evening"));
    }

    #[test]
    fn fallback_briefing_prioritizes_bills_and_formats_exact_numbers() {
        let today = d("2026-12-22");
        let rent = Recurring {
            id: "r1".into(),
            kind: Kind::Expense,
            name: "ค่าหอ".into(),
            amount: 3500.0,
            day: 23,
            category: "housing".into(),
            start_date: d("2026-01-01"),
            active: true,
            last_posted: None,
        };
        // Tight balance (5000 - 3500 < 7*300) triggers CashCliff alert first
        let tight = Profile { start_balance: 5000.0, daily_budget: Some(300.0), ..Default::default() };
        let ctx_cliff = build_pulse_context(&tight, &[], std::slice::from_ref(&rent), &[], today);
        let cliff_item = fallback_briefing(&ctx_cliff, "morning", "บอล", true, false);
        assert_eq!(cliff_item.who, "cat");
        assert_eq!(cliff_item.kind, "alert");
        assert!(cliff_item.body.contains("คุณบอล"));

        // Comfortable balance (10,000) shows upcoming bill from turtle
        let comfy = Profile { start_balance: 10_000.0, daily_budget: Some(300.0), ..Default::default() };
        let ctx = build_pulse_context(&comfy, &[], &[rent], &[], today);
        let item = fallback_briefing(&ctx, "morning", "บอล", true, false);
        assert_eq!(item.who, "turtle");
        assert!(item.title.contains("ค่าหอ"));
        assert!(item.title.contains("฿3,500"));
        assert!(item.body.contains("คุณบอล"));
        assert_eq!(item.dedup_key.as_deref(), Some("brief:2026-12-22:morning"));

        // Without bills, morning greeting comes from pig with exact budget
        let ctx2 = build_pulse_context(&tight, &[], &[], &[], today);
        let item2 = fallback_briefing(&ctx2, "morning", "", true, true);
        assert_eq!(item2.who, "pig");
        assert!(item2.title.contains("เทรนเนอร์"));
        assert!(item2.body.contains("฿5,000"));
        assert!(item2.body.contains("฿300"));
    }

    #[test]
    fn detect_tx_reaction_catches_payday_budget_cross_and_shop_streak() {
        let today = d("2026-12-22");
        let profile = Profile { start_balance: 2000.0, daily_budget: Some(200.0), ..Default::default() };

        // 1) Payday income
        let salary = Tx {
            id: "inc1".into(),
            kind: Kind::Income,
            amount: 15000.0,
            category: "salary".into(),
            note: Some("เงินเดือน".into()),
            date: today,
            created_at: None,
            source_key: None,
        };
        let r1 = detect_tx_reaction(&profile, std::slice::from_ref(&salary), &salary, &[], &[], today, true, false).unwrap();
        assert_eq!(r1.who, "squirrel");
        assert!(r1.title.contains("฿15,000"));

        // 2) Crossed 80% daily budget (120 -> 170 out of 200)
        let t1 = exp("t1", "2026-12-22", 120.0, "food", Some("ข้าวเช้า"));
        let t2 = exp("t2", "2026-12-22", 50.0, "drink", Some("ชานม"));
        let r2 = detect_tx_reaction(&profile, &[t1, t2.clone()], &t2, &[], &[], today, true, false).unwrap();
        assert_eq!(r2.who, "cat");
        assert!(r2.title.contains("฿30"));

        // 3) Repeat shop streak (3 distinct days in 7d) when no daily budget is set
        let no_bud = Profile { start_balance: 3000.0, ..Default::default() };
        let s1 = exp("s1", "2026-12-20", 35.0, "drink", Some("ร้านน้ำหอ6ชาย มช."));
        let s2 = exp("s2", "2026-12-21", 35.0, "drink", Some("ร้านน้ำหอ6ชาย มช."));
        let s3 = exp("s3", "2026-12-22", 35.0, "drink", Some("ร้านน้ำหอ6ชาย มช."));
        let r3 = detect_tx_reaction(&no_bud, &[s1, s2, s3.clone()], &s3, &[], &[], today, true, false).unwrap();
        assert_eq!(r3.who, "raccoon");
        assert!(r3.title.contains("ร้านน้ำหอ6ชาย มช."));
        assert!(r3.body.contains("฿105"));

        // 4) Quiet mode suppresses all reactions
        let mut quiet = profile.clone();
        quiet.discipline.agent = AgentPrefs { living: LivingLevel::Quiet, ..Default::default() };
        assert!(detect_tx_reaction(&quiet, std::slice::from_ref(&salary), &salary, &[], &[], today, true, false).is_none());
    }

    #[test]
    fn discover_auto_memory_learns_valid_rule_and_respects_cooldown() {
        let today = d("2026-12-22");
        let mut profile = Profile::default();
        // 10 entries across 16 days, including 6 distinct days at the same coffee shop
        let mut txs = Vec::new();
        for (i, day) in [1, 3, 5, 8, 11, 14, 17, 19, 20, 22].into_iter().enumerate() {
            let note = if i < 6 { "ร้านน้ำหอ6ชาย มช." } else { "ข้าวกล่อง" };
            txs.push(exp(&format!("t{i}"), &format!("2026-12-{day:02}"), 40.0, "drink", Some(note)));
        }
        let (rule, feed) = discover_auto_memory(&profile, &txs, today, true).expect("should discover favorite shop");
        assert!(rule.id.starts_with("auto:shop:"));
        assert!(rule.text.contains("ร้านน้ำหอ6ชาย มช."));
        assert_eq!(feed.kind, "memory");

        // Must pass discipline::validate
        profile.discipline.memories.push(rule);
        assert!(discipline::validate(&profile.discipline).is_ok());

        // Cooldown: calling again 3 days later returns None
        assert!(discover_auto_memory(&profile, &txs, today + Duration::days(3), true).is_none());
    }
}
