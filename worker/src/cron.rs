//! งานประจำวัน (Cloudflare Cron): ส่งอีเมลเตือนเมื่อใกล้ถึงวันนัดคืนเงิน + แจ้งเตือนให้จดตามเวลาที่แต่ละคนสะดวก
//!
//! ต้องตั้ง secret 3 ตัวก่อน (ดู README) ถ้ายังไม่ตั้ง จะข้ามไปเงียบๆ:
//!   SUPABASE_SERVICE_ROLE_KEY — อ่านรายการของทุกคนได้ (เก็บเป็น secret เท่านั้น ห้ามใส่ใน wrangler.toml)
//!   RESEND_API_KEY            — คีย์ส่งอีเมลจาก resend.com
//!   MAIL_FROM                 — ผู้ส่ง เช่น "กระปุกจด <onboarding@resend.dev>"

use crate::supa::{log_event, today_bangkok, Supa};
use piggy_core::{cash, Loan, LoanDir};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use worker::*;

/// เตือนล่วงหน้ากี่วัน
const DAYS_AHEAD: i64 = 2;
/// จำนวน user_id สูงสุดต่อ 1 query `in.(...)` (กัน URL ยาวเกิน HTTP 414)
const USER_BATCH_SIZE: usize = 40;
/// เพดาน subrequest ต่อรอบสำหรับ Workers Free Plan (50 subrequests/invocation)
const MAX_EMAIL_USERS_PER_RUN: usize = 12;
const MAX_SMART_PUSH_BATCHES: usize = 3;
const MAX_PUSH_PER_RUN: usize = 30;

#[derive(Deserialize)]
struct LoanRow {
    user_id: String,
    #[serde(flatten)]
    loan: Loan,
}

#[derive(Deserialize)]
struct ProfileRow {
    user_id: String,
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    email_reminders: Option<bool>,
    #[serde(default)]
    nickname: Option<String>,
}

pub fn secret(env: &Env, name: &str) -> Option<String> {
    env.secret(name).ok().map(|s| s.to_string()).filter(|s| !s.is_empty())
}

fn chunk_ids<T>(items: &[T], size: usize) -> Vec<&[T]> {
    items.chunks(size.max(1)).collect()
}

/// แปลงผลจาก RPC `user_net_before` (รับได้ทั้งตัวเลขและ string numeric จาก PostgREST)
fn parse_net_before_rows(body: &str) -> HashMap<String, f64> {
    let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(body) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    for r in rows {
        let Some(uid) = r.get("user_id").and_then(|v| v.as_str()) else { continue };
        let Some(v) = r
            .get("net_before")
            .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok())))
            .filter(|n| n.is_finite())
        else {
            continue;
        };
        out.insert(uid.to_string(), v);
    }
    out
}

/// รวมยอดตั้งต้นกับยอดรับ-จ่ายสุทธิทั้งหมดก่อนวันเริ่มหน้าต่าง 28 วัน (ระดับสตางค์)
fn effective_start_balance(start_balance: f64, net_before: f64) -> f64 {
    cash::baht(cash::satang(start_balance) + cash::satang(net_before))
}

pub async fn run(env: &Env) -> Result<()> {
    // ปลุกฐานข้อมูลวันละครั้ง: Supabase แบบฟรีจะพักโปรเจกต์ที่ไม่มีใครเรียกนานๆ
    if let Ok(s) = Supa::from_env(env) {
        if !s.ping(5).await {
            console_error!("keepalive ping failed");
        }
    }
    let Some(service) = secret(env, "SUPABASE_SERVICE_ROLE_KEY") else {
        console_log!("reminders skipped: service key not set");
        return Ok(());
    };
    let supa = Supa::from_env(env)?;
    // ล้างแถว rate_limits และ ai_cooldowns ที่หมดอายุแล้ววันละครั้ง (ไม่พังถ้ายังไม่ได้รัน 008)
    let _ = supa
        .raw_timeout(
            Method::Post,
            &format!("{}/rest/v1/rpc/cleanup_ephemeral_state", supa.url),
            &service,
            &service,
            Some("{}".into()),
            None,
            5,
        )
        .await;

    let (Some(resend), Some(from)) = (secret(env, "RESEND_API_KEY"), secret(env, "MAIL_FROM")) else {
        console_log!("reminders skipped: email secrets not set");
        return Ok(());
    };
    let today = today_bangkok();
    let until = today + chrono::Duration::days(DAYS_AHEAD);

    // หนี้ที่ยังไม่ปิด มีวันนัด ภายใน 2 วัน (หรือเลยแล้ว) และวันนี้ยังไม่ได้เตือน
    let path = format!(
        "{}/rest/v1/loans?select=*&settled=eq.false&due_date=lte.{until}&or=(reminded_on.is.null,reminded_on.lt.{today})&order=user_id.asc,id.asc",
        supa.url
    );
    let rows: Vec<LoanRow> = match supa.raw_paginated(&path, &service, &service, 2).await {
        Ok(r) => r,
        Err((status, body)) => {
            console_error!("cron loans {status}: {body}");
            return Ok(());
        }
    };
    let mut by_user: BTreeMap<String, Vec<Loan>> = BTreeMap::new();
    for r in rows.into_iter().filter(|r| r.loan.outstanding() > 0.0) {
        by_user.entry(r.user_id).or_default().push(r.loan);
    }
    if by_user.is_empty() {
        return Ok(());
    }

    let all_ids: Vec<String> = by_user.keys().cloned().collect();
    let mut profiles: HashMap<String, ProfileRow> = HashMap::new();
    for batch in chunk_ids(&all_ids, USER_BATCH_SIZE) {
        if let Ok((200, pbody)) = supa
            .raw(
                Method::Get,
                &format!(
                    "{}/rest/v1/profiles?select=user_id,lang,email_reminders,nickname&user_id=in.({})",
                    supa.url,
                    batch.join(",")
                ),
                &service,
                &service,
                None,
                None,
            )
            .await
        {
            for p in serde_json::from_str::<Vec<ProfileRow>>(&pbody).unwrap_or_default() {
                profiles.insert(p.user_id.clone(), p);
            }
        }
    }

    let total_users = by_user.len();
    let mut processed = 0usize;
    let mut sent = 0usize;
    let mut failed = 0usize;
    let mut capped = 0usize;

    for (user_id, loans) in by_user {
        let p = profiles.get(&user_id);
        if p.and_then(|p| p.email_reminders) == Some(false) {
            continue;
        }
        if processed >= MAX_EMAIL_USERS_PER_RUN {
            capped += 1;
            continue;
        }
        processed += 1;
        let th = p.and_then(|p| p.lang.as_deref()) != Some("en");
        // อีเมลอยู่ในระบบ Auth ไม่ได้อยู่ในตาราง → ใช้ admin API
        let Ok((st, ubody)) = supa
            .raw(Method::Get, &format!("{}/auth/v1/admin/users/{user_id}", supa.url), &service, &service, None, None)
            .await
        else {
            failed += 1;
            continue;
        };
        let email = serde_json::from_str::<serde_json::Value>(&ubody)
            .ok()
            .and_then(|v| v.get("email")?.as_str().map(String::from));
        let Some(email) = email.filter(|_| st == 200) else {
            failed += 1;
            continue;
        };

        let name = p.and_then(|p| p.nickname.clone()).unwrap_or_default();
        let (subject, html) = build_email(th, &name, &loans, today);
        match send_email(&resend, &from, &email, &subject, &html).await {
            Ok(true) => {
                sent += 1;
                let ids: Vec<&str> = loans.iter().map(|l| l.id.as_str()).collect();
                let _ = supa
                    .raw(
                        Method::Patch,
                        &format!("{}/rest/v1/loans?id=in.({})", supa.url, ids.join(",")),
                        &service,
                        &service,
                        Some(serde_json::json!({ "reminded_on": today }).to_string()),
                        None,
                    )
                    .await;
            }
            Ok(false) => failed += 1,
            Err(e) => {
                failed += 1;
                console_error!("send_email failed for {user_id}: {e}");
            }
        }
    }
    log_event(
        "cron_reminders",
        serde_json::json!({ "users": total_users, "sent": sent, "failed": failed, "capped": capped }),
    );
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn build_email(th: bool, name: &str, loans: &[Loan], today: chrono::NaiveDate) -> (String, String) {
    let mut items = String::new();
    for l in loans {
        let due = l.due_date.unwrap_or(today);
        let when = match (due - today).num_days() {
            d if d < 0 => if th { format!("เลยกำหนดมา {} วัน", -d) } else { format!("{} days overdue", -d) },
            0 => if th { "วันนี้".into() } else { "today".into() },
            1 => if th { "พรุ่งนี้".into() } else { "tomorrow".into() },
            d => if th { format!("อีก {d} วัน") } else { format!("in {d} days") },
        };
        let what = match (l.direction, th) {
            (LoanDir::Borrow, true) => format!("คืนเงิน <b>{}</b>", esc(&l.person)),
            (LoanDir::Borrow, false) => format!("Pay back <b>{}</b>", esc(&l.person)),
            (LoanDir::Lend, true) => format!("<b>{}</b> นัดคืนเงินคุณ", esc(&l.person)),
            (LoanDir::Lend, false) => format!("<b>{}</b> should pay you back", esc(&l.person)),
        };
        items += &format!("<li style=\"margin:6px 0\">{what} — ฿{:.2} ({when}, {due})</li>", l.outstanding());
    }
    let hi = if th { format!("สวัสดี{}!", if name.is_empty() { String::new() } else { format!(" {}", esc(name)) }) } else { format!("Hi{}!", if name.is_empty() { String::new() } else { format!(" {}", esc(name)) }) };
    let subject = if th { "🐷 กระปุกจด: ใกล้ถึงวันนัดคืนเงินแล้ว".to_string() } else { "🐷 PiggyNote: a loan is due soon".to_string() };
    let intro = if th { "รายการยืม/ให้ยืมที่ใกล้ถึงวันนัด:" } else { "These loans are due soon:" };
    let foot = if th { "ปิดอีเมลเตือนได้ที่ ตั้งค่า ในแอป" } else { "You can turn these emails off in Settings." };
    let html = format!(
        "<div style=\"font-family:sans-serif;color:#3b3355;background:#fffaf0;padding:20px;border-radius:14px\">\
         <h2 style=\"margin:0 0 8px\">{hi}</h2><p>{intro}</p><ul style=\"padding-left:18px\">{items}</ul>\
         <p style=\"color:#6d6487;font-size:13px\">{foot}</p></div>"
    );
    (subject, html)
}

async fn send_email(key: &str, from: &str, to: &str, subject: &str, html: &str) -> Result<bool> {
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {key}"))?;
    headers.set("Content-Type", "application/json")?;
    let body = serde_json::json!({ "from": from, "to": [to], "subject": subject, "html": html }).to_string();
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_headers(headers).with_body(Some(body.into()));
    let req = Request::new_with_init("https://api.resend.com/emails", &init)?;
    let send = Box::pin(async move {
        let mut resp = Fetch::Request(req).send().await?;
        let ok = (200..300).contains(&resp.status_code());
        if !ok {
            console_error!("resend {}: {}", resp.status_code(), resp.text().await.unwrap_or_default());
        }
        Ok::<bool, Error>(ok)
    });
    let limit = Box::pin(Delay::from(std::time::Duration::from_secs(10)));
    match futures_util::future::select(send, limit).await {
        futures_util::future::Either::Left((res, _)) => res,
        futures_util::future::Either::Right(_) => {
            console_error!("resend timeout");
            Ok(false)
        }
    }
}

/// แจ้งเตือนให้จด "ตอนที่แต่ละคนสะดวก" — รันทุกชั่วโมง (cron "0 * * * *")
///
/// ต่อคน: หาเวลาที่มักจดรายการสุดท้ายของวัน (routine::usual_log_minute, ยังไม่รู้ = 2 ทุ่ม)
/// แล้วส่งเฉพาะชั่วโมงนั้น (วันละครั้งโดยปริยาย) และเฉพาะเมื่อ
///   - วันนี้ยังไม่ได้จดอะไรเลย → "วันนี้ยังไม่ได้จดเลยนะ" (บอกของที่น่าจะลืมด้วยถ้ามี)
///   - จดแล้วบางส่วน แต่ของที่ปกติซื้อเกือบทุกวันยังไม่เห็น → "ลืมจดข้าวเที่ยง ฿50 หรือเปล่า?"
///
/// ไม่ส่งถ้าวันนี้ยืนยันว่าไม่ได้ใช้เงิน · ส่งได้ระหว่าง 6 โมงเช้า–5 ทุ่ม (เลือกเอง) หรือ 9 โมง–4 ทุ่ม (เรียนรู้อัตโนมัติ)
/// (ต้องการแค่ SUPABASE_SERVICE_ROLE_KEY)
pub async fn smart_push(env: &Env) -> Result<()> {
    let Some(service) = secret(env, "SUPABASE_SERVICE_ROLE_KEY") else {
        console_log!("push skipped: service key not set");
        return Ok(());
    };
    // ชั่วโมงตอนนี้ (เวลาไทย) — ผู้ใช้เลือกเวลาเองได้ 6 โมงเช้า–5 ทุ่ม · ถ้าให้แอปเรียนรู้เอง ส่งเฉพาะ 9 โมง–4 ทุ่ม
    let hour = ((Date::now().as_millis() / 3_600_000 + 7) % 24) as u32;
    let range = piggy_core::discipline::REMIND_HOURS;
    if !(*range.start() as u32..=*range.end() as u32).contains(&hour) {
        return Ok(());
    }
    let supa = Supa::from_env(env)?;
    let today = today_bangkok();
    let tomorrow = today + chrono::Duration::days(1);
    let subs: Vec<crate::push::Sub> = supa
        .raw_paginated(&format!("{}/rest/v1/push_subscriptions?select=endpoint,p256dh,auth,user_id&order=endpoint.asc", supa.url), &service, &service, 2)
        .await
        .map_err(|(st, b)| Error::RustError(format!("{st}: {b}")))?;
    let users: Vec<String> = subs
        .iter()
        .filter_map(|s| s.user_id.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if users.is_empty() {
        return Ok(());
    }
    #[derive(Deserialize)]
    struct Row {
        user_id: String,
        #[serde(flatten)]
        tx: piggy_core::Tx,
    }
    #[derive(Deserialize)]
    struct RecRow {
        user_id: String,
        #[serde(flatten)]
        rec: piggy_core::Recurring,
    }
    #[derive(Deserialize)]
    struct P {
        user_id: String,
        #[serde(default)]
        lang: Option<String>,
        #[serde(default)]
        nickname: Option<String>,
        #[serde(default)]
        start_balance: f64,
        #[serde(default)]
        goal_date: Option<chrono::NaiveDate>,
        #[serde(default)]
        daily_budget: Option<f64>,
        #[serde(default)]
        discipline: serde_json::Value,
    }

    let from = today - chrono::Duration::days(piggy_core::routine::WINDOW);
    let mut txs: HashMap<String, Vec<piggy_core::Tx>> = HashMap::new();
    let mut profiles: HashMap<String, P> = HashMap::new();
    let mut recs_by_user: HashMap<String, Vec<piggy_core::Recurring>> = HashMap::new();
    let mut loans_by_user: HashMap<String, Vec<Loan>> = HashMap::new();
    let mut net_before_by_user: HashMap<String, f64> = HashMap::new();
    let mut net_before_rpc_ok = true;

    let batches = chunk_ids(&users, USER_BATCH_SIZE);
    let batch_capped = batches.len().saturating_sub(MAX_SMART_PUSH_BATCHES);
    for batch in batches.into_iter().take(MAX_SMART_PUSH_BATCHES) {
        let ids = batch.join(",");
        let tx_url = format!("{}/rest/v1/transactions?select=user_id,id,kind,amount,category,note,date,created_at,source_key&user_id=in.({ids})&date=gte.{from}&date=lte.{today}&order=date.desc,id.desc", supa.url);
        let prof_url = format!("{}/rest/v1/profiles?select=user_id,lang,nickname,start_balance,goal_date,daily_budget,discipline&user_id=in.({ids})&order=user_id.asc", supa.url);
        let rec_url = format!("{}/rest/v1/recurring_incomes?select=user_id,id,kind,name,amount,day,category,start_date,active,last_posted&user_id=in.({ids})&active=eq.true&order=id.asc", supa.url);
        let loan_url = format!("{}/rest/v1/loans?select=user_id,id,direction,person,amount,paid,date,due_date,note,settled&user_id=in.({ids})&settled=eq.false&order=id.asc", supa.url);
        let net_url = format!("{}/rest/v1/rpc/user_net_before", supa.url);
        let net_body = serde_json::json!({ "p_user_ids": batch, "p_before": from }).to_string();

        let tx_fut = supa.raw_paginated::<Row>(&tx_url, &service, &service, 2);
        let prof_fut = supa.raw_paginated::<P>(&prof_url, &service, &service, 1);
        let rec_fut = supa.raw_paginated::<RecRow>(&rec_url, &service, &service, 1);
        let loan_fut = supa.raw_paginated::<LoanRow>(&loan_url, &service, &service, 1);
        let net_fut = supa.raw_timeout(Method::Post, &net_url, &service, &service, Some(net_body), None, 8);

        let (((tx_res, prof_res), (rec_res, loan_res)), net_res) = futures_util::future::join(
            futures_util::future::join(
                futures_util::future::join(tx_fut, prof_fut),
                futures_util::future::join(rec_fut, loan_fut),
            ),
            net_fut,
        )
        .await;

        let rows: Vec<Row> = tx_res.map_err(|(st, b)| Error::RustError(format!("{st}: {b}")))?;
        for r in rows {
            txs.entry(r.user_id).or_default().push(r.tx);
        }
        for p in prof_res.unwrap_or_default() {
            profiles.insert(p.user_id.clone(), p);
        }
        if let Ok(rs) = rec_res {
            for r in rs {
                recs_by_user.entry(r.user_id).or_default().push(r.rec);
            }
        }
        if let Ok(ls) = loan_res {
            for l in ls {
                loans_by_user.entry(l.user_id).or_default().push(l.loan);
            }
        }
        match net_res {
            Ok((200..=299, body)) => {
                net_before_by_user.extend(parse_net_before_rows(&body));
            }
            _ => {
                net_before_rpc_ok = false;
            }
        }
    }

    // ตัดสินใจทีละคน: ส่งอะไร (ไม่ส่ง = None) + เขียนโน้ตเช้า/ค่ำลง agent_feed แบบ batch เดียว
    let mut message: HashMap<String, serde_json::Value> = HashMap::new();
    let mut feed_briefings: Vec<(String, piggy_core::living::FeedItem)> = Vec::new();
    let cron_brief_slot = match hour {
        8 => Some("morning"),
        21 => Some("evening"),
        _ => None,
    };
    let empty = vec![];
    let empty_recs = vec![];
    let empty_loans = vec![];
    for uid in users.iter().take(USER_BATCH_SIZE * MAX_SMART_PUSH_BATCHES) {
        let t = txs.get(uid).unwrap_or(&empty);
        let user_recs = recs_by_user.get(uid).unwrap_or(&empty_recs);
        let user_loans = loans_by_user.get(uid).unwrap_or(&empty_loans);
        let p = profiles.get(uid);
        let disc_parsed: Option<piggy_core::discipline::Discipline> =
            p.and_then(|pr| serde_json::from_value(pr.discipline.clone()).ok());
        let living = disc_parsed
            .as_ref()
            .map(|d| d.agent.living)
            .unwrap_or_default();
        let pokemon = disc_parsed
            .as_ref()
            .is_some_and(|d| d.active_theme_id() == piggy_core::discipline::THEME_POKEMON);
        let th = p.and_then(|p| p.lang.as_deref()) != Some("en");
        let name = p.and_then(|p| p.nickname.as_deref()).unwrap_or("");

        // ตอน 08:00 / 21:00 เตรียมการ์ดทักทายประจำวันใน agent_feed ล่วงหน้า (1 batch POST, 0 tokens)
        if let (Some(slot), Some(pr)) = (cron_brief_slot, p) {
            if living != piggy_core::discipline::LivingLevel::Quiet && net_before_rpc_ok && feed_briefings.len() < 40 {
                let net_before = net_before_by_user.get(uid).copied().unwrap_or(0.0);
                let full = piggy_core::Profile {
                    start_balance: effective_start_balance(pr.start_balance, net_before),
                    goal_date: pr.goal_date,
                    daily_budget: pr.daily_budget,
                    nickname: pr.nickname.clone(),
                    lang: pr.lang.clone(),
                    email_reminders: None,
                    discipline: disc_parsed.clone().unwrap_or_default(),
                    updated_at: None,
                };
                let pctx = piggy_core::living::build_pulse_context(&full, t, user_recs, user_loans, today);
                let item = piggy_core::living::fallback_briefing(&pctx, slot, name, th, pokemon);
                feed_briefings.push((uid.clone(), item));
            }
        }

        let no_spend: Vec<chrono::NaiveDate> = p
            .and_then(|p| p.discipline.get("no_spend").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        // เวลาที่ผู้ใช้เลือกเองมาก่อน · ไม่ได้เลือก = เวลาที่มักจด (เรียนรู้เอง, ยังไม่รู้ = 2 ทุ่ม)
        let chosen = p
            .and_then(|p| p.discipline.get("remind_hour"))
            .and_then(|v| v.as_u64())
            .map(|h| h as u32)
            .filter(|h| (*range.start() as u32..=*range.end() as u32).contains(h));
        let want = chosen.unwrap_or_else(|| (piggy_core::routine::usual_log_minute(t, today, 420).unwrap_or(20 * 60) / 60).clamp(9, 22));
        if hour != want {
            continue;
        }
        let daily_budget = p.and_then(|p| p.daily_budget).filter(|b| b.is_finite() && *b > 0.0);
        let scope = match (daily_budget.is_some(), &disc_parsed) {
            (true, Some(d)) => d.daily_budget_scope.clone(),
            (true, None) => piggy_core::discipline::DailyBudgetScope::default(),
            (false, _) => piggy_core::discipline::DailyBudgetScope::All,
        };
        let logged_today = t.iter().any(|x| x.date == today && !x.is_auto());
        let missing = piggy_core::routine::missing(t, today, hour * 60 + 59, 420, &no_spend, &[], 2);
        let entries_today = t.iter().filter(|x| x.date == today && !x.is_auto()).count();
        let spent_today = piggy_core::budget::spent_on_scope(t, today, &scope);
        let streak_days = daily_budget
            .map(|b| piggy_core::discipline::streak_in_scope(t, today, b, &scope).current)
            .unwrap_or(0);

        // หาบิลประจำ / รายจ่ายก้อนที่วางไว้ วันนี้หรือพรุ่งนี้ (เลือกยอดใหญ่สุด)
        let mut upcoming_bill: Option<crate::push::UpcomingBill> = None;
        for r in user_recs.iter().filter(|r| r.active && r.kind == piggy_core::Kind::Expense) {
            let d = piggy_core::plan::next_pay_date(r, today);
            let days_away = (d - today).num_days();
            if (0..=1).contains(&days_away) && upcoming_bill.as_ref().is_none_or(|b| r.amount > b.amount) {
                upcoming_bill = Some(crate::push::UpcomingBill { name: r.name.clone(), amount: r.amount, days_away });
            }
        }
        let planned: Vec<piggy_core::discipline::Planned> = p
            .and_then(|p| p.discipline.get("planned").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        for pl in &planned {
            let days_away = (pl.date - today).num_days();
            if (0..=1).contains(&days_away) && (pl.date == today || pl.date == tomorrow) && upcoming_bill.as_ref().is_none_or(|b| pl.amount > b.amount) {
                upcoming_bill = Some(crate::push::UpcomingBill { name: pl.name.clone(), amount: pl.amount, days_away });
            }
        }

        // หานัดคืนเงิน วันนี้หรือพรุ่งนี้ (เลือกยอดค้างสูงสุด)
        let due_loan = user_loans
            .iter()
            .filter(|l| !l.settled && l.outstanding() > 0.0)
            .filter_map(|l| l.due_date.map(|d| (l, (d - today).num_days())))
            .filter(|(_, da)| (0..=1).contains(da))
            .max_by(|(a, _), (b, _)| a.outstanding().total_cmp(&b.outstanding()))
            .map(|(l, days_away)| crate::push::DueLoan {
                person: l.person.clone(),
                amount: l.outstanding(),
                borrow: l.direction == LoanDir::Borrow,
                days_away,
            });

        // ตรวจ Cash-Cliff 7 วันข้างหน้าด้วยยอดเงินคงเหลือจริงทั้งหมด (บวกยอดก่อนหน้าต่าง 28 วันจาก user_net_before)
        // ถ้า RPC ยังไม่ได้ติดตั้ง (008_backend_hardening.sql) จะข้ามเพื่อไม่ให้ส่งแจ้งเตือน Cash-Cliff ผิดพลาด
        let cash_cliff = if net_before_rpc_ok {
            p.and_then(|pr| {
                let disc = disc_parsed.clone().unwrap_or_default();
                if !disc.agent.proactive {
                    return None;
                }
                let net_before = net_before_by_user.get(uid).copied().unwrap_or(0.0);
                let full = piggy_core::Profile {
                    start_balance: effective_start_balance(pr.start_balance, net_before),
                    goal_date: pr.goal_date,
                    daily_budget: pr.daily_budget,
                    nickname: pr.nickname.clone(),
                    lang: pr.lang.clone(),
                    email_reminders: None,
                    discipline: disc,
                    updated_at: None,
                };
                piggy_core::proactive::scan(&full, t, user_recs, user_loans, today, None)
                    .into_iter()
                    .find(|tr| tr.kind == piggy_core::proactive::TriggerKind::CashCliff && tr.urgency == piggy_core::proactive::Urgency::High)
                    .map(|tr| crate::push::CashCliffAlert {
                        title: if th { tr.title_th } else { tr.title_en },
                        body: if th { tr.body_th } else { tr.body_en },
                    })
            })
        } else {
            None
        };

        let push_ctx = crate::push::PushContext {
            th,
            pokemon,
            living,
            name,
            hour,
            logged_today,
            no_spend_today: no_spend.contains(&today),
            entries_today,
            spent_today,
            daily_budget,
            streak_days,
            chosen_hour: chosen.is_some(),
            missing: &missing,
            upcoming_bill,
            due_loan,
            cash_cliff,
        };
        if let Some(msg) = crate::push::compose_smart_push(&push_ctx) {
            message.insert(uid.clone(), msg);
        }
    }

    let mut sent = 0usize;
    let mut gone = 0usize;
    let mut failed = 0usize;
    let mut capped = 0usize;
    if !message.is_empty() {
        let v = crate::push::vapid(&supa, &service).await?;
        let mut attempts = 0usize;
        for sub in subs {
            let Some(msg) = sub.user_id.as_ref().and_then(|u| message.get(u)) else { continue };
            if attempts >= MAX_PUSH_PER_RUN {
                capped += 1;
                continue;
            }
            attempts += 1;
            match crate::push::send(&v, &sub, msg).await {
                Ok(crate::push::Sent::Ok) => sent += 1,
                Ok(crate::push::Sent::Gone) => {
                    gone += 1;
                    crate::push::forget(&supa, &service, &sub.endpoint).await;
                }
                Ok(crate::push::Sent::Failed) => failed += 1,
                Err(e) => {
                    failed += 1;
                    console_error!("smart_push send failed: {e}");
                }
            }
        }
    }
    let briefed = feed_briefings.len();
    if !feed_briefings.is_empty() {
        crate::living::cron_save_briefings(&supa, &service, feed_briefings).await;
    }
    log_event(
        "cron_smart_push",
        serde_json::json!({
            "hour": hour,
            "users": users.len(),
            "to_send": message.len(),
            "sent": sent,
            "gone": gone,
            "failed": failed,
            "capped": capped,
            "briefed": briefed,
            "batches_capped": batch_capped,
            "net_before_rpc": net_before_rpc_ok,
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use piggy_core::{Kind, Profile, Recurring, Tx};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn chunks_user_batches_and_parses_net_before_rpc_rows() {
        let ids: Vec<String> = (0..95).map(|i| format!("u{i}")).collect();
        let chunks = chunk_ids(&ids, USER_BATCH_SIZE);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0].len(), 40);
        assert_eq!(chunks[1].len(), 40);
        assert_eq!(chunks[2].len(), 15);

        let body = serde_json::json!([
            { "user_id": "u1", "net_before": "12345.50" },
            { "user_id": "u2", "net_before": -400.25 },
            { "user_id": "u3", "net_before": "bad" }
        ])
        .to_string();
        let map = parse_net_before_rows(&body);
        assert_eq!(map.get("u1").copied(), Some(12345.5));
        assert_eq!(map.get("u2").copied(), Some(-400.25));
        assert!(!map.contains_key("u3"));
    }

    #[test]
    fn pre_window_net_prevents_false_cash_cliff_in_smart_push() {
        let today = d("2026-12-17");
        // ผู้ใช้ตั้งต้น 0 บาท แต่ก่อนหน้าต่าง 28 วันมีรายรับสุทธิ +20,000 บาท
        // เดือนนี้มีค่าหอ 5,000 บาทพรุ่งนี้ → ความจริงเงินเหลือเฟือ ไม่ควรแจ้ง Cash-Cliff
        let rent = Recurring {
            id: "r1".into(),
            kind: Kind::Expense,
            name: "ค่าหอ".into(),
            amount: 5000.0,
            day: 18,
            category: "housing".into(),
            start_date: d("2026-01-01"),
            active: true,
            last_posted: None,
        };
        let window_txs = vec![Tx {
            id: "t1".into(),
            kind: Kind::Expense,
            amount: 100.0,
            category: "food".into(),
            note: Some("ข้าว".into()),
            date: today,
            created_at: None,
            source_key: Some("client:tx-1".into()),
        }];
        // client:tx-1 ต้องไม่ถูกมองเป็น auto recurring
        assert!(!window_txs[0].is_auto());

        let broken_profile = Profile { start_balance: 0.0, ..Default::default() };
        let false_cliff = piggy_core::proactive::scan(&broken_profile, &window_txs, std::slice::from_ref(&rent), &[], today, None);
        assert!(false_cliff.iter().any(|t| t.kind == piggy_core::proactive::TriggerKind::CashCliff));

        let accurate_profile = Profile {
            start_balance: effective_start_balance(0.0, 20_000.0),
            ..Default::default()
        };
        let accurate = piggy_core::proactive::scan(&accurate_profile, &window_txs, &[rent], &[], today, None);
        assert!(!accurate.iter().any(|t| t.kind == piggy_core::proactive::TriggerKind::CashCliff));
    }
}
