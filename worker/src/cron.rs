//! งานประจำวัน (Cloudflare Cron): ส่งอีเมลเตือนเมื่อใกล้ถึงวันนัดคืนเงิน + แจ้งเตือนให้จดตอน 2 ทุ่ม
//!
//! ต้องตั้ง secret 3 ตัวก่อน (ดู README) ถ้ายังไม่ตั้ง จะข้ามไปเงียบๆ:
//!   SUPABASE_SERVICE_ROLE_KEY — อ่านรายการของทุกคนได้ (เก็บเป็น secret เท่านั้น ห้ามใส่ใน wrangler.toml)
//!   RESEND_API_KEY            — คีย์ส่งอีเมลจาก resend.com
//!   MAIL_FROM                 — ผู้ส่ง เช่น "กระปุกจด <onboarding@resend.dev>"

use crate::supa::{today_bangkok, Supa};
use piggy_core::{Loan, LoanDir};
use serde::Deserialize;
use std::collections::HashMap;
use worker::*;

/// เตือนล่วงหน้ากี่วัน
const DAYS_AHEAD: i64 = 2;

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

pub async fn run(env: &Env) -> Result<()> {
    // ปลุกฐานข้อมูลวันละครั้ง: Supabase แบบฟรีจะพักโปรเจกต์ที่ไม่มีใครเรียกนานๆ
    // ส่งเฉพาะ apikey (ไม่ส่ง sb_publishable_* เป็น Authorization: Bearer ซึ่ง PostgREST ตอบ 401)
    if let Ok(s) = Supa::from_env(env) {
        let url = format!("{}/rest/v1/profiles?select=user_id&limit=1", s.url);
        let headers = Headers::new();
        if headers.set("apikey", &s.anon).is_ok() {
            let mut init = RequestInit::new();
            init.with_method(Method::Get).with_headers(headers);
            if let Ok(req) = Request::new_with_init(&url, &init) {
                match Fetch::Request(req).send().await {
                    Ok(r) if !(200..300).contains(&r.status_code()) => {
                        console_error!("keepalive status {}", r.status_code());
                    }
                    Err(e) => console_error!("keepalive error: {e}"),
                    _ => {}
                }
            }
        }
    }
    let (Some(service), Some(resend), Some(from)) =
        (secret(env, "SUPABASE_SERVICE_ROLE_KEY"), secret(env, "RESEND_API_KEY"), secret(env, "MAIL_FROM"))
    else {
        console_log!("reminders skipped: secrets not set");
        return Ok(());
    };
    let supa = Supa::from_env(env)?;
    let today = today_bangkok();
    let until = today + chrono::Duration::days(DAYS_AHEAD);

    // หนี้ที่ยังไม่ปิด มีวันนัด ภายใน 2 วัน (หรือเลยแล้ว) และวันนี้ยังไม่ได้เตือน
    let path = format!(
        "{}/rest/v1/loans?select=*&settled=eq.false&due_date=lte.{until}&or=(reminded_on.is.null,reminded_on.lt.{today})",
        supa.url
    );
    let (status, body) = supa.raw(Method::Get, &path, &service, &service, None, None).await?;
    if status != 200 {
        console_error!("cron loans {status}: {body}");
        return Ok(());
    }
    let rows: Vec<LoanRow> = serde_json::from_str(&body)?;
    let mut by_user: HashMap<String, Vec<Loan>> = HashMap::new();
    for r in rows.into_iter().filter(|r| r.loan.outstanding() > 0.0) {
        by_user.entry(r.user_id).or_default().push(r.loan);
    }
    if by_user.is_empty() {
        return Ok(());
    }

    let ids: Vec<&str> = by_user.keys().map(String::as_str).collect();
    let (_, pbody) = supa
        .raw(
            Method::Get,
            &format!("{}/rest/v1/profiles?select=user_id,lang,email_reminders,nickname&user_id=in.({})", supa.url, ids.join(",")),
            &service,
            &service,
            None,
            None,
        )
        .await?;
    let profiles: HashMap<String, ProfileRow> = serde_json::from_str::<Vec<ProfileRow>>(&pbody)
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.user_id.clone(), p))
        .collect();

    for (user_id, loans) in by_user {
        let p = profiles.get(&user_id);
        if p.and_then(|p| p.email_reminders) == Some(false) {
            continue;
        }
        let th = p.and_then(|p| p.lang.as_deref()) != Some("en");
        // อีเมลอยู่ในระบบ Auth ไม่ได้อยู่ในตาราง → ใช้ admin API
        let Ok((st, ubody)) = supa
            .raw(Method::Get, &format!("{}/auth/v1/admin/users/{user_id}", supa.url), &service, &service, None, None)
            .await
        else {
            continue;
        };
        let email = serde_json::from_str::<serde_json::Value>(&ubody)
            .ok()
            .and_then(|v| v.get("email")?.as_str().map(String::from));
        let Some(email) = email.filter(|_| st == 200) else { continue };

        let name = p.and_then(|p| p.nickname.clone()).unwrap_or_default();
        let (subject, html) = build_email(th, &name, &loans, today);
        match send_email(&resend, &from, &email, &subject, &html).await {
            Ok(true) => {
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
            Ok(false) => {}
            Err(e) => console_error!("send_email failed for {user_id}: {e}"),
        }
    }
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
    let mut resp = Fetch::Request(req).send().await?;
    let ok = (200..300).contains(&resp.status_code());
    if !ok {
        console_error!("resend {}: {}", resp.status_code(), resp.text().await.unwrap_or_default());
    }
    Ok(ok)
}

/// แจ้งเตือนให้จด "ตอนที่แต่ละคนสะดวก" — รันทุกชั่วโมง (cron "0 * * * *")
///
/// ต่อคน: หาเวลาที่มักจดรายการสุดท้ายของวัน (routine::usual_log_minute, ยังไม่รู้ = 2 ทุ่ม)
/// แล้วส่งเฉพาะชั่วโมงนั้น (วันละครั้งโดยปริยาย) และเฉพาะเมื่อ
///   - วันนี้ยังไม่ได้จดอะไรเลย → "วันนี้ยังไม่ได้จดเลยนะ" (บอกของที่น่าจะลืมด้วยถ้ามี)
///   - จดแล้วบางส่วน แต่ของที่ปกติซื้อเกือบทุกวันยังไม่เห็น → "ลืมจดข้าวเที่ยง ฿50 หรือเปล่า?"
/// ไม่ส่งถ้าวันนี้ยืนยันว่าไม่ได้ใช้เงิน · ส่งได้ระหว่าง 9 โมงเช้า–4 ทุ่มเท่านั้น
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
    let get = |path: String| {
        let (supa, service) = (&supa, &service);
        async move {
            let (st, b) = supa.raw(Method::Get, &format!("{}/rest/v1/{path}", supa.url), service, service, None, None).await?;
            if st != 200 {
                return Err(Error::RustError(format!("{st}: {b}")));
            }
            Ok::<String, Error>(b)
        }
    };
    let subs: Vec<crate::push::Sub> = serde_json::from_str(&get("push_subscriptions?select=endpoint,p256dh,auth,user_id".into()).await?)?;
    let users: std::collections::BTreeSet<String> = subs.iter().filter_map(|s| s.user_id.clone()).collect();
    if users.is_empty() {
        return Ok(());
    }
    let ids = users.iter().cloned().collect::<Vec<_>>().join(",");
    #[derive(Deserialize)]
    struct Row {
        user_id: String,
        #[serde(flatten)]
        tx: piggy_core::Tx,
    }
    let from = today - chrono::Duration::days(piggy_core::routine::WINDOW);
    let rows: Vec<Row> = serde_json::from_str(&get(format!(
        "transactions?select=user_id,id,kind,amount,category,note,date,created_at,source_key&user_id=in.({ids})&date=gte.{from}&date=lte.{today}"
    )).await?)?;
    let mut txs: HashMap<String, Vec<piggy_core::Tx>> = HashMap::new();
    for r in rows {
        txs.entry(r.user_id).or_default().push(r.tx);
    }
    #[derive(Deserialize)]
    struct P {
        user_id: String,
        #[serde(default)]
        lang: Option<String>,
        #[serde(default)]
        nickname: Option<String>,
        #[serde(default)]
        discipline: serde_json::Value,
    }
    let profiles: HashMap<String, P> = serde_json::from_str::<Vec<P>>(&get(format!("profiles?select=user_id,lang,nickname,discipline&user_id=in.({ids})")).await?)
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.user_id.clone(), p))
        .collect();
    // ตัดสินใจทีละคน: ส่งอะไร (ไม่ส่ง = None)
    let mut message: HashMap<String, serde_json::Value> = HashMap::new();
    let empty = vec![];
    for uid in &users {
        let t = txs.get(uid).unwrap_or(&empty);
        let p = profiles.get(uid);
        let no_spend: Vec<chrono::NaiveDate> = p
            .and_then(|p| p.discipline.get("no_spend").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        if no_spend.contains(&today) {
            continue;
        }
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
        let th = p.and_then(|p| p.lang.as_deref()) != Some("en");
        let name = p.and_then(|p| p.nickname.clone()).unwrap_or_default();
        let logged = t.iter().any(|x| x.date == today && x.source_key.is_none());
        let missing = piggy_core::routine::missing(t, today, hour * 60 + 59, 420, &no_spend, &[], 2);
        if !logged {
            message.insert(uid.clone(), crate::push::reminder(th, &name, &missing));
        } else if !missing.is_empty() {
            message.insert(uid.clone(), crate::push::forgot(th, &missing));
        } else if chosen.is_some() {
            // เลือกเวลาเอง = อยากได้แจ้งเตือนทุกวันตามเวลานั้น → จดครบแล้วก็ส่งสรุปสั้นๆ แทนการเงียบ
            let mine: Vec<_> = t.iter().filter(|x| x.date == today && x.source_key.is_none()).collect();
            let spent: f64 = mine.iter().filter(|x| x.kind == piggy_core::Kind::Expense).map(|x| x.amount).sum();
            message.insert(uid.clone(), crate::push::summary(th, mine.len(), spent));
        }
    }
    // บันทึกแค่จำนวน (ไม่มีข้อมูลส่วนตัว) ไว้ดูใน wrangler tail / Workers Logs
    console_log!("smart_push hour={hour} users={} to_send={}", users.len(), message.len());
    if message.is_empty() {
        return Ok(());
    }
    let v = crate::push::vapid(&supa, &service).await?;
    for sub in subs {
        let Some(msg) = sub.user_id.as_ref().and_then(|u| message.get(u)) else { continue };
        match crate::push::send(&v, &sub, msg).await {
            Ok(crate::push::Sent::Gone) => crate::push::forget(&supa, &service, &sub.endpoint).await,
            Ok(_) => {}
            Err(e) => console_error!("smart_push send failed: {e}"),
        }
    }
    Ok(())
}
