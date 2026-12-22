//! API ของกระปุกจด รันบน Cloudflare Workers
//!
//! หน้าเว็บ ──(Bearer token ของผู้ใช้)──▶ Worker ──▶ Supabase REST (PostgREST)
//!
//! Worker ส่ง token ของผู้ใช้ต่อไปให้ Supabase เสมอ (ไม่ใช้ service key ในคำขอของผู้ใช้)
//! Supabase จึงรู้ว่าใครเรียก และ Row Level Security จะกันไม่ให้เห็นข้อมูลคนอื่น

mod ask;
mod meals;
mod verify;
mod context;
mod write;
mod avatar;
mod brain;
mod cron;
mod living;
mod push;
mod receipt;
mod rum;
mod shop;
mod supa;
mod tools;
mod usage;

use piggy_core::model::{validate_loan, validate_loan_edit, validate_recurring, validate_recurring_update, LoanEdit, LoanUpdate, RecurringUpdate};
use piggy_core::{is_uuid, jwt, model, plan, NewLoan, NewRecurring, NewTx, Profile, Recurring};
use serde::{Deserialize, Serialize};
use supa::{bearer, error, first_row, forward, json_response, Supa};
use worker::*;

const TX_COLS: &str = "id,kind,amount,category,note,date,created_at,source_key";
const PROFILE_COLS: &str = "start_balance,goal_date,daily_budget,nickname,lang,email_reminders,discipline,updated_at";
const REC_COLS: &str = "id,kind,name,amount,day,category,start_date,active,last_posted";
const LOAN_COLS: &str = "id,direction,person,amount,paid,date,due_date,note,settled";

#[derive(Serialize)]
struct PublicConfig {
    supabase_url: String,
    supabase_anon_key: String,
}

#[derive(Serialize)]
struct ProfileRow<'a> {
    user_id: &'a str,
    #[serde(flatten)]
    profile: &'a Profile,
}

/// ช่วยเขียน: ดึง token + ตัวเชื่อม Supabase ในบรรทัดเดียว
macro_rules! auth {
    ($req:expr, $ctx:expr) => {{
        let token = match bearer(&$req) {
            Ok(t) => t,
            Err(r) => return r,
        };
        (token, Supa::from_env(&$ctx.env)?)
    }};
}

/// อ่าน JSON body แบบจำกัดขนาดก่อน parse (กัน OOM) ถ้าผิดรูปแบบตอบ 400 / เกินขนาดตอบ 413
macro_rules! body {
    ($req:expr, $t:ty) => {
        body!($req, $t, 64 * 1024)
    };
    ($req:expr, $t:ty, $max:expr) => {{
        match crate::supa::read_json::<$t>(&mut $req, $max).await {
            Ok(v) => v,
            Err(r) => return r,
        }
    }};
}

fn user_id(token: &str) -> std::result::Result<String, Result<Response>> {
    match jwt::claims(token) {
        Some(c) if is_uuid(&c.sub) => Ok(c.sub),
        _ => Err(error(401, "bad token")),
    }
}

/// เข้ารหัสค่าสำหรับ PostgREST query string (สำคัญมากกับ '+' ใน timestamp เช่น +00:00)
fn encode_pg_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// ดึงรายการรับ-จ่ายทั้งหมด (หรือเฉพาะตั้งแต่ `since`) แบบแบ่งหน้าทีละ 1,000 แถว
async fn fetch_transactions_all(s: &Supa, token: &str, since: Option<&str>) -> Result<std::result::Result<Vec<serde_json::Value>, (u16, String)>> {
    const PAGE: usize = 1000;
    let since_filter = since
        .map(|ts| format!("&created_at=gte.{}", encode_pg_value(ts.trim())))
        .unwrap_or_default();
    let mut all: Vec<serde_json::Value> = Vec::new();
    for page in 0..50 {
        let path = format!(
            "transactions?select={TX_COLS}{since_filter}&order=date.desc,created_at.desc&limit={PAGE}&offset={}",
            page * PAGE
        );
        let (st, b) = s.rest(Method::Get, &path, token, None, None).await?;
        if st != 200 {
            return Ok(Err((st, b)));
        }
        let rows: Vec<serde_json::Value> = serde_json::from_str(&b)?;
        let n = rows.len();
        all.extend(rows);
        if n < PAGE {
            break;
        }
    }
    Ok(Ok(all))
}

/// ลงรายการประจำที่ถึงกำหนดทั้งหมดในคำสั่ง batch เดียว (ลดจาก 2*N เหลือ ~2 subrequests)
async fn run_recurring_sync(
    s: &Supa,
    token: &str,
    uid: &str,
    today: chrono::NaiveDate,
) -> Result<std::result::Result<usize, (u16, String)>> {
    let (st, b) = s.rest(Method::Get, &format!("recurring_incomes?select={REC_COLS}&active=eq.true"), token, None, None).await?;
    if st != 200 {
        return Ok(Err((st, b)));
    }
    let recs: Vec<Recurring> = serde_json::from_str(&b)?;
    let mut all_rows: Vec<serde_json::Value> = Vec::new();
    let mut by_last_posted: std::collections::BTreeMap<chrono::NaiveDate, Vec<String>> = std::collections::BTreeMap::new();
    for r in &recs {
        let dates = plan::due_dates(r, today);
        let Some(last) = dates.last().copied() else { continue };
        for d in dates {
            all_rows.push(serde_json::json!({
                "user_id": uid,
                "kind": r.kind,
                "amount": r.amount,
                "category": r.category,
                "note": r.name,
                "date": d,
                "source_key": plan::source_key(&r.id, d),
            }));
        }
        by_last_posted.entry(last).or_default().push(r.id.clone());
    }
    if all_rows.is_empty() {
        return Ok(Ok(0));
    }
    let mut added = 0usize;
    for chunk in all_rows.chunks(200) {
        let (st, b) = s
            .rest(
                Method::Post,
                "transactions?on_conflict=user_id,source_key&select=id",
                token,
                Some(serde_json::to_string(chunk)?),
                Some("resolution=ignore-duplicates,return=representation"),
            )
            .await?;
        if !(200..300).contains(&st) {
            return Ok(Err((st, b)));
        }
        added += serde_json::from_str::<Vec<serde_json::Value>>(&b).map(|v| v.len()).unwrap_or(0);
    }
    for (last, ids) in by_last_posted {
        for id_chunk in ids.chunks(40) {
            let (st, b) = s
                .rest(
                    Method::Patch,
                    &format!("recurring_incomes?id=in.({})", id_chunk.join(",")),
                    token,
                    Some(serde_json::json!({ "last_posted": last }).to_string()),
                    None,
                )
                .await?;
            if !(200..300).contains(&st) {
                return Ok(Err((st, b)));
            }
        }
    }
    Ok(Ok(added))
}

#[derive(Deserialize)]
struct PushKeys {
    p256dh: String,
    auth: String,
}
#[derive(Deserialize)]
struct PushSubIn {
    endpoint: String,
    keys: PushKeys,
}
#[derive(Deserialize)]
struct PushEndpoint {
    endpoint: String,
}

#[derive(Deserialize)]
struct SyncRequest {
    /// วันนี้ตามเครื่องผู้ใช้ "YYYY-MM-DD"
    today: chrono::NaiveDate,
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, ctx: Context) -> Result<Response> {
    crate::usage::init(&env);
    let usage_env = env.clone();
    let response = Router::new()
        // ค่า Supabase สาธารณะ → แก้ใน wrangler.toml ที่เดียว ไม่ต้อง build หน้าเว็บใหม่
        .get("/api/config", |_, ctx| {
            let s = Supa::from_env(&ctx.env)?;
            json_response(200, serde_json::to_string(&PublicConfig { supabase_url: s.url, supabase_anon_key: s.anon })?)
        })
        // ตรวจสุขภาพระบบ + การเชื่อมต่อฐานข้อมูล (ไม่มีข้อมูลส่วนตัว)
        .get_async("/api/health", |_, ctx| async move {
            let s = Supa::from_env(&ctx.env)?;
            let db_ok = s.ping(3).await;
            let now_ms = Date::now().as_millis() as i64;
            let now_iso = chrono::DateTime::from_timestamp_millis(now_ms)
                .map(|d| d.to_rfc3339())
                .unwrap_or_default();
            let body = serde_json::json!({
                "ok": db_ok,
                "service": "piggynote-api",
                "db": if db_ok { "ok" } else { "degraded" },
                "time": now_iso,
            });
            json_response(if db_ok { 200 } else { 503 }, body.to_string())
        })
        // โหลดข้อมูลเริ่มต้นทั้งแอปใน 1 รอบ (ซิงค์รายการประจำ + ดึง profile/txs/recurring/loans ขนานกันใน Worker)
        .get_async("/api/bootstrap", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let server_today = supa::today_bangkok();
            let client_today = req
                .url()
                .ok()
                .and_then(|u| u.query_pairs().find(|(k, _)| k == "today").map(|(_, v)| v.to_string()))
                .and_then(|s| chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok());
            let today = match client_today {
                Some(d) if (d - server_today).num_days().abs() <= 2 => d,
                _ => server_today,
            };
            let added = match run_recurring_sync(&s, &token, &uid, today).await? {
                Ok(n) => n,
                Err((401, b)) => return forward(401, b),
                Err(_) => 0,
            };
            let p_path = format!("profiles?select={PROFILE_COLS}");
            let r_path = format!("recurring_incomes?select={REC_COLS}&order=day.asc");
            let l_path = format!("loans?select={LOAN_COLS}&order=settled.asc,due_date.asc.nullslast,date.desc");
            let (p_res, t_res, r_res, l_res, theme_res) = futures_util::try_join!(
                s.rest(Method::Get, &p_path, &token, None, None),
                fetch_transactions_all(&s, &token, None),
                s.rest(Method::Get, &r_path, &token, None, None),
                s.rest(Method::Get, &l_path, &token, None, None),
                s.rest(Method::Get, "theme_redemptions?select=theme_id", &token, None, None),
            )?;
            if p_res.0 != 200 {
                return forward(p_res.0, p_res.1);
            }
            let txs = match t_res {
                Ok(rows) => rows,
                Err((st, b)) => return forward(st, b),
            };
            if r_res.0 != 200 {
                return forward(r_res.0, r_res.1);
            }
            if l_res.0 != 200 {
                return forward(l_res.0, l_res.1);
            }
            let mut profile: serde_json::Value = serde_json::from_str(&first_row(&p_res.1)?)?;
            let mut owned_themes = if theme_res.0 == 200 {
                let unlocked = shop::parse_redemptions(&theme_res.1);
                shop::inject_owned_into_profile_json(&mut profile, &unlocked);
                unlocked
            } else {
                profile
                    .pointer("/discipline/unlocked_themes")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        shop::sanitize_unlocked(
                            arr.iter().filter_map(|x| x.as_str().map(str::to_string)),
                        )
                    })
                    .unwrap_or_default()
            };
            if piggy_core::discipline::POKEMON_FREE_ACCESS
                && !owned_themes.iter().any(|t| t == piggy_core::discipline::THEME_POKEMON)
            {
                owned_themes.push(piggy_core::discipline::THEME_POKEMON.to_string());
            }
            let recurring: serde_json::Value = serde_json::from_str(&r_res.1)?;
            let loans: serde_json::Value = serde_json::from_str(&l_res.1)?;
            let now_ms = Date::now().as_millis() as i64;
            let server_time = chrono::DateTime::from_timestamp_millis(now_ms).map(|d| d.to_rfc3339()).unwrap_or_default();
            json_response(
                200,
                serde_json::json!({
                    "profile": profile,
                    "txs": txs,
                    "recurring": recurring,
                    "loans": loans,
                    "added": added,
                    "owned_themes": owned_themes,
                    "server_time": server_time,
                })
                .to_string(),
            )
        })
        // ───── การตั้งค่า ─────
        .get_async("/api/profile", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let p_path = format!("profiles?select={PROFILE_COLS}");
            let (p_res, theme_res) = futures_util::try_join!(
                s.rest(Method::Get, &p_path, &token, None, None),
                s.rest(Method::Get, "theme_redemptions?select=theme_id", &token, None, None),
            )?;
            if p_res.0 != 200 {
                return forward(p_res.0, p_res.1);
            }
            let raw = first_row(&p_res.1)?;
            if raw == "null" || theme_res.0 != 200 {
                return json_response(200, raw);
            }
            let mut profile: serde_json::Value = serde_json::from_str(&raw)?;
            let unlocked = shop::parse_redemptions(&theme_res.1);
            shop::inject_owned_into_profile_json(&mut profile, &unlocked);
            json_response(200, profile.to_string())
        })
        .put_async("/api/profile", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let if_match = req
                .headers()
                .get("If-Match")
                .ok()
                .flatten()
                .map(|v| v.trim().trim_matches('"').to_string())
                .filter(|v| !v.is_empty());
            let mut profile = body!(req, Profile, 128 * 1024);
            if let Err(e) = model::validate_profile(&profile) {
                return error(400, e);
            }
            // ยืนยันสิทธิ์ธีมกับฝั่งเซิร์ฟเวอร์ (กันปลอม unlocked_themes/active_theme จากฝั่ง client)
            if let Err((st, b)) = shop::enforce_theme_ownership(&s, &token, &uid, &mut profile).await? {
                return forward(st, b);
            }
            // ดึง updated_at ที่คาดหวังสำหรับ Optimistic Lock แล้วล้างออกจาก payload (ให้ trigger บน DB กำหนดเอง)
            let expected = if_match.or_else(|| profile.updated_at.take());
            profile.updated_at = None;
            if let Some(ref ts) = expected {
                if !supa::valid_iso_ts(ts) {
                    return error(400, "invalid updated_at");
                }
            }
            let row = serde_json::to_string(&ProfileRow { user_id: &uid, profile: &profile })?;
            if let Some(expected_ts) = expected {
                let path = format!("profiles?user_id=eq.{uid}&updated_at=eq.{}&select={PROFILE_COLS}", encode_pg_value(&expected_ts));
                let (st, b) = s
                    .rest(Method::Patch, &path, &token, Some(row.clone()), Some("return=representation"))
                    .await?;
                if !(200..300).contains(&st) {
                    return forward(st, b);
                }
                let updated = first_row(&b)?;
                if updated != "null" {
                    return json_response(200, updated);
                }
                // ไม่มีแถวตรงกับ updated_at → เช็กว่าอีกเครื่องเพิ่งอัปเดตไปก่อน (409) หรือยังไม่มีแถวเลย (insert)
                let (gst, gb) = s.rest(Method::Get, &format!("profiles?select={PROFILE_COLS}&user_id=eq.{uid}"), &token, None, None).await?;
                if gst != 200 {
                    return forward(gst, gb);
                }
                let current_raw = first_row(&gb)?;
                if current_raw != "null" {
                    let current: serde_json::Value = serde_json::from_str(&current_raw).unwrap_or(serde_json::Value::Null);
                    supa::log_event("profile_conflict", serde_json::json!({ "status": 409 }));
                    return json_response(
                        409,
                        serde_json::json!({ "error": "profile conflict", "current": current }).to_string(),
                    );
                }
            }
            let (st, b) = s
                .rest(Method::Post, &format!("profiles?on_conflict=user_id&select={PROFILE_COLS}"), &token, Some(row),
                    Some("resolution=merge-duplicates,return=representation"))
                .await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(200, first_row(&b)?)
        })
        // ───── ร้านค้าธีม & คลังธีม (ปลดล็อกด้วยโค้ดฝั่งเซิร์ฟเวอร์เท่านั้น) ─────
        .get_async("/api/shop/inventory", shop::inventory)
        .post_async("/api/shop/redeem", shop::redeem)
        // ───── รูปโปรไฟล์ (เก็บใน Cloudflare R2) ─────
        .get_async("/api/avatar", avatar::get)
        .post_async("/api/avatar", avatar::put)
        .delete_async("/api/avatar", avatar::delete)
        // ───── รายการรับ-จ่าย ─────
        .get_async("/api/transactions", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let since = req
                .url()
                .ok()
                .and_then(|u| u.query_pairs().find(|(k, _)| k == "since").map(|(_, v)| v.to_string()))
                .filter(|s| !s.trim().is_empty());
            if let Some(ref ts) = since {
                if !supa::valid_iso_ts(ts) {
                    return error(400, "invalid since timestamp");
                }
            }
            match fetch_transactions_all(&s, &token, since.as_deref()).await? {
                Ok(all) => json_response(200, serde_json::to_string(&all)?),
                Err((st, b)) => forward(st, b),
            }
        })
        .post_async("/api/transactions", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let raw_idem = req.headers().get("Idempotency-Key").ok().flatten();
            let idem_key = match supa::normalize_idempotency_key(raw_idem.as_deref()) {
                Ok(k) => k,
                Err(e) => return error(400, e),
            };
            let mut tx = body!(req, NewTx);
            tx.note = tx.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
            tx.amount = (tx.amount * 100.0).round() / 100.0;
            if let Err(e) = model::validate_new_tx(&tx) {
                return error(400, e);
            }
            let mut v = serde_json::to_value(&tx)?;
            v["user_id"] = uid.clone().into();
            if let Some(skey) = idem_key {
                v["source_key"] = skey.clone().into();
                let (st, b) = s
                    .rest(
                        Method::Post,
                        &format!("transactions?on_conflict=user_id,source_key&select={TX_COLS}"),
                        &token,
                        Some(v.to_string()),
                        Some("resolution=ignore-duplicates,return=representation"),
                    )
                    .await?;
                if !(200..300).contains(&st) {
                    return forward(st, b);
                }
                let row = first_row(&b)?;
                if row != "null" {
                    if let Ok(saved) = serde_json::from_str::<piggy_core::Tx>(&row) {
                        living::queue_tx_watch(token.clone(), uid.clone(), saved);
                    }
                    return json_response(201, row);
                }
                // ซ้ำกับคีย์เดิมที่บันทึกไปแล้ว → คืนรายการเดิม (idempotent) ไม่สร้างซ้ำ
                let (gst, gb) = s
                    .rest(
                        Method::Get,
                        &format!("transactions?select={TX_COLS}&source_key=eq.{}&limit=1", encode_pg_value(&skey)),
                        &token,
                        None,
                        None,
                    )
                    .await?;
                if gst != 200 {
                    return forward(gst, gb);
                }
                let existing = first_row(&gb)?;
                if existing == "null" {
                    return error(409, "duplicate transaction conflict");
                }
                return json_response(200, existing);
            }
            let (st, b) = s
                .rest(Method::Post, &format!("transactions?select={TX_COLS}"), &token, Some(v.to_string()), Some("return=representation"))
                .await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            let row = first_row(&b)?;
            if let Ok(saved) = serde_json::from_str::<piggy_core::Tx>(&row) {
                living::queue_tx_watch(token, uid, saved);
            }
            json_response(201, row)
        })
        // แก้ไขรายการ (จำนวนเงิน / หมวด / โน้ต / วันที่ / รับ-จ่าย) — RLS ให้แก้ได้แค่ของตัวเอง
        .patch_async("/api/transactions/:id", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let mut tx = body!(req, NewTx);
            tx.note = tx.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
            tx.amount = (tx.amount * 100.0).round() / 100.0;
            if let Err(e) = model::validate_new_tx(&tx) {
                return error(400, e);
            }
            let (st, b) = s
                .rest(Method::Patch, &format!("transactions?id=eq.{id}&select={TX_COLS}"), &token, Some(serde_json::to_string(&tx)?), Some("return=representation"))
                .await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            // ไม่เจอแถว (ไม่ใช่ของผู้ใช้นี้ หรือถูกลบไปแล้ว)
            let row = first_row(&b)?;
            if row == "null" {
                return error(404, "not found");
            }
            json_response(200, row)
        })
        .delete_async("/api/transactions/:id", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let (st, b) = s.rest(Method::Delete, &format!("transactions?id=eq.{id}"), &token, None, None).await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(200, "{\"ok\":true}".into())
        })
        // ───── รายการประจำ (รับ/จ่าย) ─────
        .get_async("/api/recurring", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let (st, b) = s.rest(Method::Get, &format!("recurring_incomes?select={REC_COLS}&order=day.asc"), &token, None, None).await?;
            forward(st, b)
        })
        .post_async("/api/recurring", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let mut r = body!(req, NewRecurring);
            r.name = r.name.trim().to_string();
            r.amount = (r.amount * 100.0).round() / 100.0;
            if let Err(e) = validate_recurring(&r) {
                return error(400, e);
            }
            let mut v = serde_json::to_value(&r)?;
            v["user_id"] = uid.into();
            let (st, b) = s
                .rest(Method::Post, &format!("recurring_incomes?select={REC_COLS}"), &token, Some(v.to_string()), Some("return=representation"))
                .await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(201, first_row(&b)?)
        })
        .delete_async("/api/recurring/:id", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let (st, b) = s.rest(Method::Delete, &format!("recurring_incomes?id=eq.{id}"), &token, None, None).await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(200, "{\"ok\":true}".into())
        })
        .patch_async("/api/recurring/:id", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let mut u = body!(req, RecurringUpdate);
            u.name = u.name.trim().to_string();
            u.amount = (u.amount * 100.0).round() / 100.0;
            if let Err(e) = validate_recurring_update(&u) {
                return error(400, e);
            }
            let (st, b) = s
                .rest(
                    Method::Patch,
                    &format!("recurring_incomes?id=eq.{id}&select={REC_COLS}"),
                    &token,
                    Some(serde_json::to_string(&u)?),
                    Some("return=representation"),
                )
                .await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            let row = first_row(&b)?;
            if row == "null" {
                return error(404, "not found");
            }
            json_response(200, row)
        })
        // ลงรายรับ/รายจ่ายประจำที่ถึงกำหนดแล้วให้อัตโนมัติ (หน้าเว็บเรียกตอนเปิดแอป)
        // ปลอดภัยถ้าเรียกซ้ำ: มีทั้ง last_posted และ source_key กันลงซ้ำ
        .post_async("/api/recurring/sync", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let SyncRequest { today } = body!(req, SyncRequest, 1024);
            let server_today = supa::today_bangkok();
            let today = if (today - server_today).num_days().abs() <= 2 { today } else { server_today };
            match run_recurring_sync(&s, &token, &uid, today).await? {
                Ok(added) => json_response(200, serde_json::json!({ "added": added }).to_string()),
                Err((st, b)) => forward(st, b),
            }
        })
        // ───── ยืม / ให้ยืม ─────
        .get_async("/api/loans", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let (st, b) = s
                .rest(Method::Get, &format!("loans?select={LOAN_COLS}&order=settled.asc,due_date.asc.nullslast,date.desc"), &token, None, None)
                .await?;
            forward(st, b)
        })
        .post_async("/api/loans", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let mut l = body!(req, NewLoan);
            l.person = l.person.trim().to_string();
            l.note = l.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
            l.amount = (l.amount * 100.0).round() / 100.0;
            if let Err(e) = validate_loan(&l) {
                return error(400, e);
            }
            let mut v = serde_json::to_value(&l)?;
            v["user_id"] = uid.into();
            let (st, b) = s
                .rest(Method::Post, &format!("loans?select={LOAN_COLS}"), &token, Some(v.to_string()), Some("return=representation"))
                .await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(201, first_row(&b)?)
        })
        // บันทึกการคืนเงิน / ปิดรายการ
        .patch_async("/api/loans/:id", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let u = body!(req, LoanUpdate, 1024);
            if !u.paid.is_finite() || u.paid < 0.0 || u.paid > 100_000_000.0 {
                return error(400, "invalid amount");
            }
            // ฐานข้อมูลเช็กอีกชั้นว่า paid ไม่เกิน amount
            let patch = serde_json::json!({ "paid": (u.paid * 100.0).round() / 100.0, "settled": u.settled });
            let (st, b) = s
                .rest(Method::Patch, &format!("loans?id=eq.{id}&select={LOAN_COLS}"), &token, Some(patch.to_string()), Some("return=representation"))
                .await?;
            if !(200..300).contains(&st) {
                return if st == 400 && (b.contains("check") || b.contains("paid")) {
                    error(400, "repaid more than the loan")
                } else {
                    forward(st, b)
                };
            }
            let row = first_row(&b)?;
            if row == "null" {
                return error(404, "not found");
            }
            json_response(200, row)
        })
        // แก้ไขรายการยืม/ให้ยืม (ชื่อคน ยอด นัดคืน โน้ต)
        .put_async("/api/loans/:id", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let mut e = body!(req, LoanEdit);
            e.person = e.person.trim().to_string();
            e.note = e.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
            e.amount = (e.amount * 100.0).round() / 100.0;
            if let Err(err) = validate_loan_edit(&e) {
                return error(400, err);
            }
            let (st, b) = s
                .rest(
                    Method::Patch,
                    &format!("loans?id=eq.{id}&select={LOAN_COLS}"),
                    &token,
                    Some(serde_json::to_string(&e)?),
                    Some("return=representation"),
                )
                .await?;
            if !(200..300).contains(&st) {
                return if st == 400 && (b.contains("check") || b.contains("paid") || b.contains("amount")) {
                    error(400, "amount below repaid")
                } else {
                    forward(st, b)
                };
            }
            let row = first_row(&b)?;
            if row == "null" {
                return error(404, "not found");
            }
            json_response(200, row)
        })
        .delete_async("/api/loans/:id", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let id = ctx.param("id").cloned().unwrap_or_default();
            if !is_uuid(&id) {
                return error(400, "bad id");
            }
            let (st, b) = s.rest(Method::Delete, &format!("loans?id=eq.{id}"), &token, None, None).await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(200, "{\"ok\":true}".into())
        })
        // ───── สแกนใบเสร็จ ─────
        .post_async("/api/ask/interpret", ask::interpret)
        .post_async("/api/ask/chat", ask::chat)
        // พลังลูกแก้ววันนี้: ใช้โควตา AI ไปเท่าไหร่ (นับเอง เพราะ Cloudflare ไม่บอก)
        .get_async("/api/ask/quota", usage::quota)
        // ชุดทดสอบความแม่น — ทำงานเฉพาะเครื่องทดสอบ (EVAL_MODE=1) บนเว็บจริงตอบ 404
        .post_async("/api/eval/chat", ask::eval)
        // ทดสอบ AI ทุกตัว — เปิดเฉพาะช่วงเวลาที่ตั้ง SELFTEST_UNTIL + secret ตอน deploy (ดู usage::selftest)
        .get_async("/api/ai/selftest", usage::selftest)
        .post_async("/api/ai/lines", write::lines)
        .post_async("/api/ai/month", write::month)
        .post_async("/api/receipts/scan", receipt::scan)
        // สถิติความเร็ว/ข้อผิดพลาดจากเครื่องผู้ใช้ (ไม่ระบุตัวตน ไม่ต้องล็อกอิน) → Workers Logs
        .post_async("/api/rum", rum::collect)
        // ───── สมองหมู: สรุปนิสัยการใช้เงินรายสัปดาห์ ─────
        .get_async("/api/brain", brain::list)
        .post_async("/api/brain/refresh", brain::refresh)
        // ───── Living AI: ฟีดชีวิตชีวาและการปลุกทีมเบื้องหลัง ─────
        .get_async("/api/agent/feed", living::list_feed)
        .post_async("/api/agent/pulse", living::pulse)
        .post_async("/api/agent/feed/read", living::mark_read)
        // ───── แจ้งเตือนบนมือถือ ─────
        // public key ของแอป (หน้าเว็บใช้ตอนลงทะเบียน) — ต้องล็อกอินและแคชใน isolate
        .get_async("/api/push/key", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            if !s.verify_user(&token).await? {
                return error(401, "session expired");
            }
            let Some(service) = cron::secret(&ctx.env, "SUPABASE_SERVICE_ROLE_KEY") else {
                return error(503, "push not set up");
            };
            let v = push::vapid(&s, &service).await?;
            json_response(200, serde_json::json!({ "key": v.public_b64 }).to_string())
        })
        .post_async("/api/push/subscribe", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let sub = body!(req, PushSubIn, 4096);
            if !push::valid_endpoint(&sub.endpoint) || !push::valid_keys(&sub.keys.p256dh, &sub.keys.auth) {
                return error(400, "bad subscription");
            }
            // จำกัดจำนวนเครื่องต่อผู้ใช้ (สูงสุด 8 เครื่อง กันยิงสแปมตาราง/cron)
            let (st, existing_body) = s.rest(Method::Get, "push_subscriptions?select=endpoint", &token, None, None).await?;
            if st != 200 {
                return forward(st, existing_body);
            }
            let existing: Vec<serde_json::Value> = serde_json::from_str(&existing_body).unwrap_or_default();
            let already = existing.iter().any(|r| r.get("endpoint").and_then(|v| v.as_str()) == Some(sub.endpoint.as_str()));
            if !already && existing.len() >= 8 {
                return error(400, "too many devices");
            }
            let row = serde_json::json!({ "endpoint": sub.endpoint, "user_id": uid, "p256dh": sub.keys.p256dh, "auth": sub.keys.auth });
            let (st, b) = s
                .rest(Method::Post, "push_subscriptions?on_conflict=endpoint", &token, Some(row.to_string()), Some("resolution=merge-duplicates"))
                .await?;
            if !(200..300).contains(&st) {
                if st == 403 || st == 409 {
                    return error(403, "push endpoint owned by another account");
                }
                return forward(st, b);
            }
            json_response(200, "{\"ok\":true}".into())
        })
        .post_async("/api/push/unsubscribe", |mut req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let sub = body!(req, PushEndpoint, 2048);
            let path = format!("push_subscriptions?endpoint=eq.{}", js_sys::encode_uri_component(&sub.endpoint));
            let (st, b) = s.rest(Method::Delete, &path, &token, None, None).await?;
            if !(200..300).contains(&st) {
                return forward(st, b);
            }
            json_response(200, "{\"ok\":true}".into())
        })
        // ส่งแจ้งเตือนทดสอบไปทุกเครื่องของตัวเอง (กดหลังเปิดแจ้งเตือน จะได้รู้ว่าใช้ได้จริง)
        .post_async("/api/push/test", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let Some(service) = cron::secret(&ctx.env, "SUPABASE_SERVICE_ROLE_KEY") else {
                return error(503, "push not set up");
            };
            // ดึง subscription ผ่าน Supabase RLS ก่อนเพื่อยืนยันลายเซ็น JWT จริง แล้วค่อยหักโควต้า rate limit
            let (st, b) = s.rest(Method::Get, "push_subscriptions?select=endpoint,p256dh,auth", &token, None, None).await?;
            if st != 200 {
                return forward(st, b);
            }
            if !usage::check_push_test_limit(&uid) {
                return error(429, "too many requests");
            }
            let subs: Vec<push::Sub> = serde_json::from_str(&b)?;
            let v = push::vapid(&s, &service).await?;
            let th = !req.url()?.query_pairs().any(|(k, v)| k == "lang" && v == "en");
            let msg = if th {
                serde_json::json!({ "title": "แจ้งเตือนใช้ได้แล้ว 🐷", "body": "ทุก 2 ทุ่ม ถ้าวันนั้นยังไม่ได้จด หมูจะมาเตือน", "url": "/" })
            } else {
                serde_json::json!({ "title": "Notifications are on 🐷", "body": "At 8 pm, if you haven't logged anything, Piggy will remind you.", "url": "/" })
            };
            let mut sent = 0;
            for sub in subs.iter().take(8) {
                match push::send(&v, sub, &msg).await {
                    Ok(push::Sent::Ok) => sent += 1,
                    Ok(push::Sent::Gone) => push::forget(&s, &service, &sub.endpoint).await,
                    Ok(push::Sent::Failed) => {}
                    Err(e) => console_error!("push test error: {e}"),
                }
            }
            json_response(200, serde_json::json!({ "sent": sent }).to_string())
        })
        // ───── ลบข้อมูลทั้งหมดของตัวเอง (atomic ผ่าน RPC delete_my_data, fallback ลบทีละตารางถ้ายังไม่ได้รัน 008) ─────
        .delete_async("/api/all", |req, ctx| async move {
            let (token, s) = auth!(req, ctx);
            let uid = match user_id(&token) { Ok(u) => u, Err(r) => return r };
            let (rpc_st, rpc_b) = s.rest(Method::Post, "rpc/delete_my_data", &token, Some("{}".into()), None).await?;
            if rpc_st == 404 {
                for table in ["transactions", "recurring_incomes", "loans", "push_subscriptions", "brain_weeks", "agent_feed", "profiles"] {
                    // PostgREST บังคับให้ DELETE มีเงื่อนไขเสมอ
                    let (st, b) = s.rest(Method::Delete, &format!("{table}?user_id=eq.{uid}"), &token, None, None).await?;
                    if st == 404 && table == "agent_feed" {
                        continue;
                    }
                    if !(200..300).contains(&st) {
                        return forward(st, b);
                    }
                }
            } else if !(200..300).contains(&rpc_st) {
                return forward(rpc_st, rpc_b);
            }
            // รูปโปรไฟล์ใน R2 (ลบไม่สำเร็จก็ไม่ให้ทั้งคำสั่งล้ม — ข้อมูลหลักลบไปแล้ว)
            if let Err(e) = avatar::remove(&ctx.env, &uid).await {
                console_error!("avatar delete: {e}");
            }
            json_response(200, "{\"ok\":true}".into())
        })
        .or_else_any_method("/api/*path", |_, _| error(404, "not found"))
        .run(req, env)
        .await;
    // รันงานเบื้องหลัง (Living AI tx watch + บันทึกยอด AI) แบบไม่บล็อกการส่งคำตอบกลับให้ผู้ใช้
    if living::has_pending_watch() || usage::has_pending() {
        ctx.wait_until(async move {
            living::flush_tx_watch(&usage_env).await;
            usage::flush(&usage_env).await;
        });
    }
    response
}

/// ทำงานตาม [triggers] ใน wrangler.toml
///   "0 1 * * *" = 08:00 น. เวลาไทย → อีเมลเตือนนัดคืนเงิน + คัมภีร์ประจำสัปดาห์ (วันเสาร์)
///   "0 * * * *" = ทุกชั่วโมง → แจ้งเตือนให้จด ตามเวลาที่แต่ละคนมักจด (cron::smart_push) + เรียนรู้ความจำตี 2 (living::nightly_reflect_all)
#[event(scheduled)]
async fn scheduled(event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    crate::usage::init(&env);
    let daily = event.cron() == "0 1 * * *";
    let r = if daily { cron::run(&env).await } else { cron::smart_push(&env).await };
    if let Err(e) = r {
        console_error!("cron failed: {e}");
    }
    // เช้าวันเสาร์: ม้วนคัมภีร์ประจำสัปดาห์ใหม่ให้ทุกคน (ฟังก์ชันเช็กวันเอง วันอื่นไม่ทำอะไร)
    if daily {
        if let Err(e) = brain::weekly_all(&env).await {
            console_error!("brain weekly failed: {e}");
        }
    } else if let Err(e) = living::nightly_reflect_all(&env).await {
        console_error!("living nightly reflect failed: {e}");
    }
    usage::flush(&env).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_postgrest_timestamps_and_source_keys_safely() {
        assert_eq!(
            encode_pg_value("2026-12-17T20:30:00.123456+00:00"),
            "2026-12-17T20%3A30%3A00.123456%2B00%3A00"
        );
        assert_eq!(encode_pg_value("client:tx-123_abc.1"), "client%3Atx-123_abc.1");
    }
}
