//! ร้านค้าธีม & ระบบตรวจสอบโค้ดปลดล็อกฝั่งเซิร์ฟเวอร์ (Theme Shop)
//!
//! หลักความปลอดภัย:
//! - ไม่ฝังโค้ดปลดล็อกในโค้ดฝั่ง client หรือ git repo เด็ดขาด
//! - ตรวจสอบโค้ดผ่าน Supabase RPC `redeem_theme_code` (เก็บเฉพาะ SHA-256 hash + ล็อกแถว `FOR UPDATE`)
//!   และรองรับ promo secret `POKEMON_REDEEM_CODE` บน Cloudflare Worker เป็นตัวเลือกเสริม
//! - จำกัดอัตราการลองโค้ดต่อผู้ใช้ (8 ครั้ง / 10 นาที) ทั้ง L1 ใน isolate และ L2 กลางผ่าน `check_rate_limit`
//! - ตรวจสิทธิ์ `theme_redemptions` ทุกครั้งที่ `PUT /api/profile` ขอใช้/บันทึกธีมพรีเมียม เพื่อกันปลอม payload

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use piggy_core::discipline::{valid_theme_pack, THEME_CLASSIC, THEME_POKEMON};
use piggy_core::Profile;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::*;

use crate::supa::{bearer, constant_time_eq, error, first_row, forward, json_response, log_event, read_json, Supa};

const REDEEM_WINDOW_MS: u64 = 10 * 60_000;
const REDEEM_MAX_ATTEMPTS: u32 = 8;
const MAX_TRACKED_USERS: usize = 2048;
const PROFILE_COLS: &str = "start_balance,goal_date,daily_budget,nickname,lang,email_reminders,discipline,updated_at";

thread_local! {
    /// จำกัดอัตราการลองกรอกโค้ดต่อผู้ใช้ใน isolate: user_id -> (window_bucket, attempts)
    static REDEEM_LIMIT: RefCell<HashMap<String, (u64, u32)>> = RefCell::new(HashMap::new());
    /// จำเวลาที่เห็น RPC `check_rate_limit` เป็น 404 (ข้าม 10 นาที ไม่ยิงซ้ำ)
    static SHARED_LIMIT_MISSING_AT: Cell<Option<f64>> = const { Cell::new(None) };
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RedeemIn {
    code: String,
}

#[derive(Deserialize)]
struct RedemptionRow {
    theme_id: String,
}

#[derive(Deserialize)]
struct RpcRedeemRow {
    status: String,
    #[serde(default)]
    theme_id: Option<String>,
}

#[derive(Serialize)]
struct ProfileUpsert<'a> {
    user_id: &'a str,
    #[serde(flatten)]
    profile: &'a Profile,
}

/// แปลงโค้ดให้เป็นมาตรฐานเดียวกันทั้งฝั่ง SQL และ Worker:
/// ตัดเว้นวรรคและขีดกลางออก แปลงเป็นตัวพิมพ์ใหญ่ และตรวจว่าเป็น A-Z / 0-9 ยาว 4-40 ตัว
pub fn normalize_code(raw: &str) -> std::result::Result<String, &'static str> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if !(4..=40).contains(&cleaned.len()) || !cleaned.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("invalid_code");
    }
    Ok(cleaned)
}

/// คืนค่า SHA-256 hex ตัวพิมพ์เล็ก (64 อักขระ) ตรงกับ `pg_catalog.encode(pg_catalog.sha256(...), 'hex')`
pub fn hash_code_hex(normalized: &str) -> String {
    let digest = Sha256::digest(normalized.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// ตรวจว่าโค้ดที่กรอกตรงกับ promo secret (`POKEMON_REDEEM_CODE`) หรือไม่ (รองรับหลายโค้ดคั่นด้วย `,`)
fn matches_secret_code(normalized_input: &str, secret_raw: &str) -> bool {
    let mut matched = false;
    for part in secret_raw.split(',') {
        if let Ok(norm) = normalize_code(part) {
            if constant_time_eq(normalized_input, &norm) {
                matched = true;
            }
        }
    }
    matched
}

fn check_redeem_limit_at(uid: &str, now_ms: u64) -> bool {
    let bucket = now_ms / REDEEM_WINDOW_MS;
    REDEEM_LIMIT.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() >= MAX_TRACKED_USERS && !map.contains_key(uid) {
            map.retain(|_, (b, _)| *b == bucket);
            if map.len() >= MAX_TRACKED_USERS {
                map.clear();
            }
        }
        let entry = map.entry(uid.to_string()).or_insert((bucket, 0));
        if entry.0 != bucket {
            *entry = (bucket, 0);
        }
        if entry.1 >= REDEEM_MAX_ATTEMPTS {
            return false;
        }
        entry.1 += 1;
        true
    })
}

async fn check_redeem_limit(s: &Supa, service: Option<&str>, uid: &str) -> bool {
    let now_ms = Date::now().as_millis();
    if !check_redeem_limit_at(uid, now_ms) {
        return false;
    }
    let Some(svc) = service else {
        return true;
    };
    let now_f = now_ms as f64;
    if SHARED_LIMIT_MISSING_AT.with(Cell::get).is_some_and(|at| now_f - at < 10.0 * 60_000.0) {
        return true;
    }
    let bucket = now_ms / REDEEM_WINDOW_MS;
    let body = serde_json::json!({
        "p_key": format!("redeem:{uid}:{bucket}"),
        "p_window_secs": REDEEM_WINDOW_MS / 1000,
        "p_limit": REDEEM_MAX_ATTEMPTS,
    });
    let rpc = format!("{}/rest/v1/rpc/check_rate_limit", s.url);
    match s.raw_timeout(Method::Post, &rpc, svc, svc, Some(body.to_string()), None, 3).await {
        Ok((200..=299, text)) => serde_json::from_str::<bool>(text.trim()).unwrap_or(true),
        Ok((404, _)) => {
            SHARED_LIMIT_MISSING_AT.with(|c| c.set(Some(now_f)));
            true
        }
        _ => true,
    }
}

/// แปลงรายชื่อ theme_id ที่ปลดล็อกให้เป็นรายการสะอาด (ตัด classic, ตัดซ้ำ, เรียงลำดับ)
pub fn sanitize_unlocked(raw: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = raw
        .into_iter()
        .filter(|t| t != THEME_CLASSIC && valid_theme_pack(t))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// แยก list ของ theme_id จาก JSON array ที่ได้จาก `theme_redemptions?select=theme_id`
pub fn parse_redemptions(body: &str) -> Vec<String> {
    let rows: Vec<RedemptionRow> = serde_json::from_str(body).unwrap_or_default();
    sanitize_unlocked(rows.into_iter().map(|r| r.theme_id))
}

/// บังคับสิทธิ์ธีมในโปรไฟล์ตามรายการที่เซิร์ฟเวอร์ยืนยัน (กันการปลอม `unlocked_themes` / `active_theme`)
pub fn clamp_profile_themes(profile: &mut Profile, authoritative_unlocked: &[String]) {
    profile.discipline.unlocked_themes = sanitize_unlocked(authoritative_unlocked.iter().cloned());
    if let Some(ref active) = profile.discipline.active_theme {
        if !piggy_core::discipline::is_free_theme(active)
            && !profile.discipline.unlocked_themes.iter().any(|t| t == active)
        {
            profile.discipline.active_theme = None;
        }
    }
}

/// รวมรายการธีมที่ปลดล็อกฝั่งเซิร์ฟเวอร์เข้าไปใน JSON โปรไฟล์ (ใช้ใน `/api/bootstrap`)
pub fn inject_owned_into_profile_json(profile_val: &mut serde_json::Value, unlocked: &[String]) {
    let clean = sanitize_unlocked(unlocked.iter().cloned());
    let Some(obj) = profile_val.as_object_mut() else {
        return;
    };
    let disc = obj
        .entry("discipline".to_string())
        .or_insert_with(|| serde_json::json!({}));
    if !disc.is_object() {
        *disc = serde_json::json!({});
    }
    if let Some(dmap) = disc.as_object_mut() {
        if clean.is_empty() {
            dmap.remove("unlocked_themes");
        } else {
            dmap.insert("unlocked_themes".into(), serde_json::json!(clean));
        }
        if let Some(active) = dmap.get("active_theme").and_then(|v| v.as_str()).map(str::to_string) {
            if !piggy_core::discipline::is_free_theme(&active) && !clean.iter().any(|t| t == &active) {
                dmap.remove("active_theme");
            }
        }
    }
}

/// ดึงสิทธิ์ธีมที่ผู้ใช้ปลดล็อกจริงจากตาราง `theme_redemptions` (ผ่าน RLS ของผู้ใช้เอง)
/// คืน `Ok(Some(list))` เมื่ออ่านตารางได้, `Ok(None)` เมื่อยังไม่ได้รัน migration 009 (404)
pub async fn fetch_owned_themes(s: &Supa, token: &str) -> Result<std::result::Result<Option<Vec<String>>, (u16, String)>> {
    let (st, body) = s.rest(Method::Get, "theme_redemptions?select=theme_id", token, None, None).await?;
    match st {
        200 => Ok(Ok(Some(parse_redemptions(&body)))),
        404 => Ok(Ok(None)),
        _ => Ok(Err((st, body))),
    }
}

/// ตรวจสิทธิ์ธีมก่อนบันทึก `PUT /api/profile`:
/// - ถ้าผู้ใช้ไม่ได้ขอใช้หรือบันทึกธีมพรีเมียมเลย → ไม่เสีย query เพิ่ม
/// - ถ้าขอใช้/บันทึกธีมพรีเมียม → ยืนยันกับ `theme_redemptions` (หรือ fallback อ่านแถวโปรไฟล์เดิมบนเซิร์ฟเวอร์ถ้ายังไม่รัน 009)
pub async fn enforce_theme_ownership(
    s: &Supa,
    token: &str,
    uid: &str,
    profile: &mut Profile,
) -> Result<std::result::Result<(), (u16, String)>> {
    let wants_premium = !profile.discipline.unlocked_themes.is_empty()
        || profile
            .discipline
            .active_theme
            .as_deref()
            .is_some_and(|t| !piggy_core::discipline::is_free_theme(t));
    if !wants_premium {
        return Ok(Ok(()));
    }
    match fetch_owned_themes(s, token).await? {
        Ok(Some(owned)) => {
            clamp_profile_themes(profile, &owned);
            Ok(Ok(()))
        }
        Ok(None) => {
            // ยังไม่ได้รัน 009_theme_shop.sql → ยึดสิทธิ์จากแถว profiles ปัจจุบันบนเซิร์ฟเวอร์ กันปลอม payload
            let (pst, pb) = s
                .rest(Method::Get, &format!("profiles?select={PROFILE_COLS}&user_id=eq.{uid}"), token, None, None)
                .await?;
            if pst != 200 {
                return Ok(Err((pst, pb)));
            }
            let raw = first_row(&pb)?;
            let server_unlocked = if raw == "null" {
                Vec::new()
            } else {
                serde_json::from_str::<Profile>(&raw)
                    .map(|p| p.discipline.unlocked_themes)
                    .unwrap_or_default()
            };
            clamp_profile_themes(profile, &server_unlocked);
            Ok(Ok(()))
        }
        Err(e) => Ok(Err(e)),
    }
}

/// คลังธีมของผู้ใช้ (GET /api/shop/inventory)
pub async fn inventory(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let s = Supa::from_env(&ctx.env)?;
    let p_path = format!("profiles?select={PROFILE_COLS}");
    let (red_res, prof_res) = futures_util::try_join!(
        s.rest(Method::Get, "theme_redemptions?select=theme_id", &token, None, None),
        s.rest(Method::Get, &p_path, &token, None, None),
    )?;
    if prof_res.0 != 200 {
        return forward(prof_res.0, prof_res.1);
    }
    let profile_raw = first_row(&prof_res.1)?;
    let profile: Option<Profile> = if profile_raw == "null" {
        None
    } else {
        serde_json::from_str(&profile_raw).ok()
    };
    let mut unlocked = match red_res.0 {
        200 => parse_redemptions(&red_res.1),
        404 => profile
            .as_ref()
            .map(|p| sanitize_unlocked(p.discipline.unlocked_themes.clone()))
            .unwrap_or_default(),
        st => return forward(st, red_res.1),
    };
    if piggy_core::discipline::POKEMON_FREE_ACCESS && !unlocked.iter().any(|t| t == THEME_POKEMON) {
        unlocked.push(THEME_POKEMON.to_string());
    }
    let mut owned = vec![THEME_CLASSIC.to_string()];
    owned.extend(unlocked.iter().cloned());
    let active = profile
        .as_ref()
        .and_then(|p| p.discipline.active_theme.as_deref())
        .filter(|t| piggy_core::discipline::is_free_theme(t) || unlocked.iter().any(|u| u == t))
        .unwrap_or(THEME_CLASSIC)
        .to_string();
    json_response(
        200,
        serde_json::json!({
            "owned": owned,
            "unlocked": unlocked,
            "active": active,
        })
        .to_string(),
    )
}

/// อัปเดต `profiles.discipline.unlocked_themes` ให้สอดคล้องกับธีมที่เพิ่งปลดล็อก (คงข้อมูลเดิมทุกช่องไว้)
async fn sync_profile_unlock(s: &Supa, token: &str, uid: &str, theme_id: &str) -> Result<Option<serde_json::Value>> {
    let (gst, gb) = s
        .rest(Method::Get, &format!("profiles?select={PROFILE_COLS}&user_id=eq.{uid}"), token, None, None)
        .await?;
    if gst != 200 {
        return Ok(None);
    }
    let raw = first_row(&gb)?;
    let mut profile: Profile = if raw == "null" {
        Profile::default()
    } else {
        serde_json::from_str(&raw).unwrap_or_default()
    };
    let mut list = profile.discipline.unlocked_themes.clone();
    list.push(theme_id.to_string());
    profile.discipline.unlocked_themes = sanitize_unlocked(list);
    profile.updated_at = None;
    let payload = serde_json::to_string(&ProfileUpsert { user_id: uid, profile: &profile })?;
    let (ust, ub) = s
        .rest(
            Method::Post,
            &format!("profiles?on_conflict=user_id&select={PROFILE_COLS}"),
            token,
            Some(payload),
            Some("resolution=merge-duplicates,return=representation"),
        )
        .await?;
    if !(200..300).contains(&ust) {
        return Ok(None);
    }
    let updated_raw = first_row(&ub)?;
    Ok(serde_json::from_str(&updated_raw).ok())
}

/// กรอกโค้ดเพื่อปลดล็อกธีม (POST /api/shop/redeem)
pub async fn redeem(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let s = Supa::from_env(&ctx.env)?;
    let uid = match s.verify_user_id(&token).await? {
        Some(u) => u,
        None => return error(401, "session expired"),
    };
    let body: RedeemIn = match read_json(&mut req, 512).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let service = crate::cron::secret(&ctx.env, "SUPABASE_SERVICE_ROLE_KEY");
    if !check_redeem_limit(&s, service.as_deref(), &uid).await {
        log_event("theme_redeem", serde_json::json!({ "status": "rate_limited" }));
        return json_response(429, serde_json::json!({ "ok": false, "status": "rate_limited", "error": "too many attempts" }).to_string());
    }
    let normalized = match normalize_code(&body.code) {
        Ok(n) => n,
        Err(_) => {
            log_event("theme_redeem", serde_json::json!({ "status": "invalid_format" }));
            return json_response(400, serde_json::json!({ "ok": false, "status": "invalid", "error": "invalid code" }).to_string());
        }
    };

    // ทางเลือกที่ 1: โค้ดโปรโมลับบน Cloudflare Worker (`POKEMON_REDEEM_CODE`)
    let secret_code = crate::cron::secret(&ctx.env, "POKEMON_REDEEM_CODE");
    if let Some(ref secret_raw) = secret_code {
        if matches_secret_code(&normalized, secret_raw) {
            let mut already_owned = false;
            if let Some(ref svc) = service {
                let rpc = format!("{}/rest/v1/rpc/grant_theme_unlock", s.url);
                let payload = serde_json::json!({ "p_user_id": uid, "p_theme_id": THEME_POKEMON }).to_string();
                if let Ok((200..=299, txt)) = s.raw(Method::Post, &rpc, svc, svc, Some(payload), None).await {
                    if txt.trim() == "false" {
                        already_owned = true;
                    }
                }
            }
            let profile = sync_profile_unlock(&s, &token, &uid, THEME_POKEMON).await?;
            let owned = match fetch_owned_themes(&s, &token).await? {
                Ok(Some(list)) => {
                    let mut all = vec![THEME_CLASSIC.to_string()];
                    all.extend(list);
                    if !all.iter().any(|t| t == THEME_POKEMON) {
                        all.push(THEME_POKEMON.to_string());
                    }
                    all
                }
                _ => vec![THEME_CLASSIC.to_string(), THEME_POKEMON.to_string()],
            };
            let status = if already_owned { "already_owned" } else { "ok" };
            log_event("theme_redeem", serde_json::json!({ "method": "secret", "status": status, "theme": THEME_POKEMON }));
            return json_response(
                200,
                serde_json::json!({
                    "ok": true,
                    "status": status,
                    "theme_id": THEME_POKEMON,
                    "owned": owned,
                    "profile": profile,
                })
                .to_string(),
            );
        }
    }

    // ทางเลือกที่ 2: โค้ดในฐานข้อมูล Supabase (single-use / multi-use ผ่าน RPC `redeem_theme_code`)
    let Some(svc) = service else {
        if secret_code.is_some() {
            log_event("theme_redeem", serde_json::json!({ "status": "invalid" }));
            return json_response(400, serde_json::json!({ "ok": false, "status": "invalid", "error": "invalid code" }).to_string());
        }
        return json_response(503, serde_json::json!({ "ok": false, "status": "unavailable", "error": "redeem not configured" }).to_string());
    };

    let code_hash = hash_code_hex(&normalized);
    let rpc = format!("{}/rest/v1/rpc/redeem_theme_code", s.url);
    let payload = serde_json::json!({
        "p_user_id": uid,
        "p_code_hash": code_hash,
    })
    .to_string();
    let (st, txt) = s.raw(Method::Post, &rpc, &svc, &svc, Some(payload), None).await?;
    if st == 404 {
        console_error!("theme_redeem: rpc/redeem_theme_code missing (run supabase/009_theme_shop.sql)");
        if secret_code.is_some() {
            return json_response(400, serde_json::json!({ "ok": false, "status": "invalid", "error": "invalid code" }).to_string());
        }
        return json_response(503, serde_json::json!({ "ok": false, "status": "unavailable", "error": "shop migration required" }).to_string());
    }
    if !(200..300).contains(&st) {
        console_error!("theme_redeem rpc failed ({st})");
        return json_response(502, serde_json::json!({ "ok": false, "status": "error", "error": "redeem failed" }).to_string());
    }
    let rows: Vec<RpcRedeemRow> = serde_json::from_str(&txt).unwrap_or_default();
    let Some(res) = rows.into_iter().next() else {
        return json_response(400, serde_json::json!({ "ok": false, "status": "invalid", "error": "invalid code" }).to_string());
    };

    match res.status.as_str() {
        "ok" | "already_owned" => {
            let theme_id = res
                .theme_id
                .filter(|t| valid_theme_pack(t) && t != THEME_CLASSIC)
                .unwrap_or_else(|| THEME_POKEMON.to_string());
            let profile = sync_profile_unlock(&s, &token, &uid, &theme_id).await?;
            let owned = match fetch_owned_themes(&s, &token).await? {
                Ok(Some(list)) => {
                    let mut all = vec![THEME_CLASSIC.to_string()];
                    all.extend(list);
                    if !all.iter().any(|t| t == &theme_id) {
                        all.push(theme_id.clone());
                    }
                    all
                }
                _ => vec![THEME_CLASSIC.to_string(), theme_id.clone()],
            };
            log_event("theme_redeem", serde_json::json!({ "method": "db", "status": res.status, "theme": theme_id }));
            json_response(
                200,
                serde_json::json!({
                    "ok": true,
                    "status": res.status,
                    "theme_id": theme_id,
                    "owned": owned,
                    "profile": profile,
                })
                .to_string(),
            )
        }
        "expired" => {
            log_event("theme_redeem", serde_json::json!({ "status": "expired" }));
            json_response(400, serde_json::json!({ "ok": false, "status": "expired", "error": "code expired" }).to_string())
        }
        "exhausted" => {
            log_event("theme_redeem", serde_json::json!({ "status": "exhausted" }));
            json_response(400, serde_json::json!({ "ok": false, "status": "exhausted", "error": "code already used" }).to_string())
        }
        _ => {
            log_event("theme_redeem", serde_json::json!({ "status": "invalid" }));
            json_response(400, serde_json::json!({ "ok": false, "status": "invalid", "error": "invalid code" }).to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_normalization_and_sha256_match_postgres_spec() {
        assert_eq!(normalize_code(" poke-vip 001 ").unwrap(), "POKEVIP001");
        assert_eq!(normalize_code("pikachu2026").unwrap(), "PIKACHU2026");
        assert!(normalize_code("abc").is_err());
        assert!(normalize_code("bad!code").is_err());
        assert!(normalize_code("โค้ดไทย").is_err());
        // SHA-256("POKEVIP001") is deterministic 64-char lowercase hex
        let h = hash_code_hex("POKEVIP001");
        assert_eq!(h.len(), 64);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_eq!(h, hash_code_hex(&normalize_code("poke-vip-001").unwrap()));
    }

    #[test]
    fn secret_matcher_supports_single_and_csv_codes() {
        assert!(matches_secret_code("PIKA2026", "pika-2026"));
        assert!(matches_secret_code("POKEVIP", "alpha-1, poke-vip , beta-2"));
        assert!(!matches_secret_code("WRONG123", "pika-2026, poke-vip"));
    }

    #[test]
    fn clamp_profile_themes_blocks_forged_unlocks() {
        let mut p = Profile::default();
        p.discipline.unlocked_themes = vec![THEME_POKEMON.into()];
        p.discipline.active_theme = Some(THEME_POKEMON.into());
        // Server says user owns nothing -> forged unlock is wiped; active_theme stays only if theme is free
        clamp_profile_themes(&mut p, &[]);
        assert!(p.discipline.unlocked_themes.is_empty());
        let expected_active = piggy_core::discipline::is_free_theme(THEME_POKEMON).then_some(THEME_POKEMON);
        assert_eq!(p.discipline.active_theme.as_deref(), expected_active);

        // Unknown theme is always cleared even when free access is enabled
        p.discipline.active_theme = Some("unknown_pack".into());
        clamp_profile_themes(&mut p, &[]);
        assert_eq!(p.discipline.active_theme, None);

        // Server confirms ownership -> pokemon stays active
        p.discipline.active_theme = Some(THEME_POKEMON.into());
        clamp_profile_themes(&mut p, &[THEME_POKEMON.into(), THEME_CLASSIC.into(), "fake".into()]);
        assert_eq!(p.discipline.unlocked_themes, vec![THEME_POKEMON.to_string()]);
        assert_eq!(p.discipline.active_theme.as_deref(), Some(THEME_POKEMON));
    }

    #[test]
    fn inject_owned_into_profile_json_merges_and_clamps() {
        let mut val = serde_json::json!({
            "start_balance": 1000.0,
            "discipline": { "active_theme": "pokemon" }
        });
        // Not in redemption table -> unlocked_themes removed; active_theme kept iff free
        inject_owned_into_profile_json(&mut val, &[]);
        let expected = piggy_core::discipline::is_free_theme(THEME_POKEMON).then_some("pokemon");
        assert_eq!(val.pointer("/discipline/active_theme").and_then(|v| v.as_str()), expected);
        assert!(val.pointer("/discipline/unlocked_themes").is_none());

        // Unknown theme always stripped
        val["discipline"]["active_theme"] = serde_json::json!("unknown_pack");
        inject_owned_into_profile_json(&mut val, &[]);
        assert!(val.pointer("/discipline/active_theme").is_none());

        // Owned -> unlocked_themes injected and active_theme preserved
        val["discipline"]["active_theme"] = serde_json::json!("pokemon");
        inject_owned_into_profile_json(&mut val, &[THEME_POKEMON.into()]);
        assert_eq!(val.pointer("/discipline/active_theme").and_then(|v| v.as_str()), Some("pokemon"));
        assert_eq!(val.pointer("/discipline/unlocked_themes/0").and_then(|v| v.as_str()), Some("pokemon"));
    }

    #[test]
    fn redeem_rate_limit_caps_at_eight_per_window() {
        let uid = "test-redeem-user-1";
        let t0 = 6_000_000_000u64;
        for i in 0..REDEEM_MAX_ATTEMPTS {
            assert!(check_redeem_limit_at(uid, t0 + i as u64 * 1000), "attempt {i}");
        }
        assert!(!check_redeem_limit_at(uid, t0 + 10_000));
        // Next 10-minute bucket resets
        assert!(check_redeem_limit_at(uid, t0 + REDEEM_WINDOW_MS));
    }
}
