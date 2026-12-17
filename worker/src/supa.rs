//! ตัวช่วยคุยกับ Supabase (REST/PostgREST และ Auth)

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use base64::Engine;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use std::cell::RefCell;
use worker::*;

/// เวลารอสูงสุดของคำขอไป Supabase (กันการเชื่อมต่อค้างจน Worker หมดเวลา)
pub const SUPA_TIMEOUT_SECS: u64 = 15;
const JWKS_TTL_MS: f64 = 15.0 * 60_000.0;
const JWKS_REFRESH_COOLDOWN_MS: f64 = 30_000.0;

#[derive(Clone, Debug)]
struct JwkEc {
    kid: Option<String>,
    key: VerifyingKey,
}

#[derive(Default)]
struct JwksCache {
    url: String,
    fetched_at: f64,
    keys: Vec<JwkEc>,
}

thread_local! {
    static JWKS: RefCell<JwksCache> = RefCell::new(JwksCache::default());
}

#[derive(Debug, PartialEq, Eq)]
enum JwtCheck {
    Valid(String),
    Invalid,
    NeedsRefresh,
    Fallback,
}

pub struct Supa {
    pub url: String,
    pub anon: String,
}

impl Supa {
    pub fn from_env(env: &Env) -> Result<Self> {
        Ok(Self {
            url: env.var("SUPABASE_URL")?.to_string().trim_end_matches('/').to_string(),
            anon: env.var("SUPABASE_ANON_KEY")?.to_string(),
        })
    }

    /// ยิงคำขอไป Supabase REST ด้วย token ของผู้ใช้ (RLS ทำงาน) แล้วคืน (status, body)
    pub async fn rest(&self, method: Method, path: &str, token: &str, body: Option<String>, prefer: Option<&str>) -> Result<(u16, String)> {
        self.raw(method, &format!("{}/rest/v1/{}", self.url, path), &self.anon, token, body, prefer).await
    }

    /// ยิงคำขอแบบกำหนด key/token เอง (ใช้กับ service key ใน cron) พร้อม timeout ป้องกันค้าง
    pub async fn raw(&self, method: Method, url: &str, apikey: &str, token: &str, body: Option<String>, prefer: Option<&str>) -> Result<(u16, String)> {
        self.raw_timeout(method, url, apikey, token, body, prefer, SUPA_TIMEOUT_SECS).await
    }

    /// ยิงคำขอแบบกำหนด timeout เอง (วินาที)
    #[allow(clippy::too_many_arguments)]
    pub async fn raw_timeout(
        &self,
        method: Method,
        url: &str,
        apikey: &str,
        token: &str,
        body: Option<String>,
        prefer: Option<&str>,
        timeout_secs: u64,
    ) -> Result<(u16, String)> {
        let headers = Headers::new();
        headers.set("apikey", apikey)?;
        if !token.is_empty() {
            headers.set("Authorization", &format!("Bearer {token}"))?;
        }
        headers.set("Content-Type", "application/json")?;
        if let Some(p) = prefer {
            headers.set("Prefer", p)?;
        }
        let mut init = RequestInit::new();
        init.with_method(method).with_headers(headers);
        if let Some(b) = body {
            init.with_body(Some(b.into()));
        }
        let req = Request::new_with_init(url, &init)?;
        let send = Box::pin(async move {
            let mut resp = Fetch::Request(req).send().await?;
            let status = resp.status_code();
            let text = resp.text().await?;
            Ok::<(u16, String), Error>((status, text))
        });
        let limit = Box::pin(Delay::from(std::time::Duration::from_secs(timeout_secs.max(1))));
        match futures_util::future::select(send, limit).await {
            futures_util::future::Either::Left((res, _)) => res,
            futures_util::future::Either::Right(_) => {
                console_error!("supabase timeout ({timeout_secs}s)");
                Err(Error::RustError(format!("supabase timeout ({timeout_secs}s)")))
            }
        }
    }

    /// เช็ก/ปลุก Supabase แบบเบา (ส่งเฉพาะ apikey ไม่ส่ง sb_publishable_* เป็น Bearer token)
    pub async fn ping(&self, timeout_secs: u64) -> bool {
        let url = format!("{}/rest/v1/profiles?select=user_id&limit=1", self.url);
        matches!(self.raw_timeout(Method::Get, &url, &self.anon, "", None, None, timeout_secs).await, Ok((st, _)) if (200..300).contains(&st))
    }

    async fn fetch_jwks(&self) -> Option<Vec<JwkEc>> {
        let url = format!("{}/auth/v1/.well-known/jwks.json", self.url);
        let (st, body) = self.raw_timeout(Method::Get, &url, &self.anon, "", None, None, 5).await.ok()?;
        if st != 200 {
            return None;
        }
        let keys = parse_jwks(&body);
        (!keys.is_empty()).then_some(keys)
    }

    async fn verify_jwt_local(&self, token: &str) -> JwtCheck {
        let now_ms = Date::now().as_millis() as f64;
        let now_secs = (now_ms / 1000.0) as i64;
        let expected_iss = format!("{}/auth/v1", self.url);

        let (cached_keys, is_stale, can_refresh) = JWKS.with(|cell| {
            let c = cell.borrow();
            let same_url = c.url == self.url;
            let stale = !same_url || c.keys.is_empty() || (now_ms - c.fetched_at >= JWKS_TTL_MS);
            let can_ref = !same_url || (now_ms - c.fetched_at >= JWKS_REFRESH_COOLDOWN_MS);
            (if same_url { c.keys.clone() } else { Vec::new() }, stale, can_ref)
        });

        if !is_stale {
            let first = verify_es256_jwt(token, &cached_keys, &expected_iss, now_secs);
            if first != JwtCheck::NeedsRefresh {
                return first;
            }
        }

        if !can_refresh {
            return if cached_keys.is_empty() {
                JwtCheck::Fallback
            } else {
                match verify_es256_jwt(token, &cached_keys, &expected_iss, now_secs) {
                    JwtCheck::NeedsRefresh => JwtCheck::Fallback,
                    other => other,
                }
            };
        }

        // โหลด JWKS ใหม่ (จำเวลาไว้เสมอเพื่อกันยิงซ้ำเมื่อ JWKS ไม่พร้อม)
        let fetched = self.fetch_jwks().await;
        JWKS.with(|cell| {
            let mut c = cell.borrow_mut();
            c.url = self.url.clone();
            c.fetched_at = Date::now().as_millis() as f64;
            if let Some(ref ks) = fetched {
                c.keys = ks.clone();
            }
        });
        let keys = match fetched {
            Some(ks) => ks,
            None => return JwtCheck::Fallback,
        };
        match verify_es256_jwt(token, &keys, &expected_iss, now_secs) {
            JwtCheck::NeedsRefresh => JwtCheck::Fallback,
            other => other,
        }
    }

    /// ตรวจยืนยัน token แล้วคืน user_id ที่ยืนยันแล้ว (None = หมดอายุ/ปลอม/ถูกเพิกถอน)
    /// พยายามตรวจลายเซ็น ES256 ด้วย Supabase JWKS ใน isolate ก่อน (0ms, ไม่ต้องยิง /auth/v1/user)
    /// ถ้าเป็น alg อื่น (เช่น HS256) หรือ JWKS โหลดไม่ได้ จะ fallback ไปถาม Supabase Auth ตามเดิม
    pub async fn verify_user_id(&self, token: &str) -> Result<Option<String>> {
        match self.verify_jwt_local(token).await {
            JwtCheck::Valid(uid) => return Ok(Some(uid)),
            JwtCheck::Invalid => return Ok(None),
            JwtCheck::NeedsRefresh | JwtCheck::Fallback => {}
        }
        let (status, body) = self.raw(Method::Get, &format!("{}/auth/v1/user", self.url), &self.anon, token, None, None).await?;
        match status {
            200 => {
                let id = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| v.get("id")?.as_str().map(str::to_string))
                    .or_else(|| piggy_core::jwt::claims(token).map(|c| c.sub));
                Ok(id.filter(|s| !s.trim().is_empty()))
            }
            // token หมดอายุ / การล็อกอินถูกปิดไปแล้ว → แอปจะต่ออายุ token หรือพาไปล็อกอินใหม่
            401 | 403 => Ok(None),
            // Supabase ล่มหรือจำกัดความถี่ชั่วคราว: อย่าตอบ 401 (แอปจะคิดว่าต้องล็อกอินใหม่) → ตอบ 500 แทน
            _ => {
                console_error!("auth check {status}");
                Err(Error::RustError(format!("auth check failed ({status})")))
            }
        }
    }

    /// ตรวจกับ Supabase ว่า token ยังใช้ได้จริง (ไม่ใช่แค่อ่าน JWT) — ใช้กับงานที่เปลือง เช่น AI
    pub async fn verify_user(&self, token: &str) -> Result<bool> {
        Ok(self.verify_user_id(token).await?.is_some())
    }

    /// ดึงข้อมูลหลายหน้าอัตโนมัติ (PostgREST จำกัดค่าเริ่มต้นที่ 1,000 แถวต่อคำขอ)
    pub async fn raw_paginated<T: serde::de::DeserializeOwned>(
        &self,
        base_url: &str,
        apikey: &str,
        token: &str,
        max_pages: usize,
    ) -> std::result::Result<Vec<T>, (u16, String)> {
        const PAGE_SIZE: usize = 1000;
        let sep = if base_url.contains('?') { '&' } else { '?' };
        let mut all = Vec::new();
        for page in 0..max_pages.max(1) {
            let url = format!("{base_url}{sep}limit={PAGE_SIZE}&offset={}", page * PAGE_SIZE);
            let (status, body) = self.raw(Method::Get, &url, apikey, token, None, None).await.map_err(|e| (502u16, e.to_string()))?;
            if !(200..300).contains(&status) {
                return Err((status, body));
            }
            let batch: Vec<T> = serde_json::from_str(&body).map_err(|_| (502u16, "invalid context response".to_string()))?;
            let done = batch.len() < PAGE_SIZE;
            all.extend(batch);
            if done {
                break;
            }
        }
        Ok(all)
    }

    /// ดึงข้อมูลหลายหน้าผ่าน token ของผู้ใช้ (RLS ทำงาน)
    pub async fn rest_paginated<T: serde::de::DeserializeOwned>(&self, path: &str, token: &str, max_pages: usize) -> Result<Vec<T>> {
        self.raw_paginated(&format!("{}/rest/v1/{}", self.url, path), &self.anon, token, max_pages)
            .await
            .map_err(|(st, msg)| {
                Error::RustError(if st == 502 && msg == "invalid context response" {
                    msg
                } else {
                    format!("context unavailable: HTTP {st}")
                })
            })
    }
}

fn decode_b64url(s: &str) -> Option<Vec<u8>> {
    let trimmed = s.trim_end_matches('=');
    if s.len().saturating_sub(trimmed.len()) > 2 {
        return None;
    }
    B64URL.decode(trimmed).ok()
}

fn parse_jwks(body: &str) -> Vec<JwkEc> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let Some(arr) = v.get("keys").and_then(|k| k.as_array()) else { return Vec::new() };
    let mut out = Vec::new();
    for k in arr {
        if k.get("kty").and_then(|x| x.as_str()) != Some("EC") || k.get("crv").and_then(|x| x.as_str()) != Some("P-256") {
            continue;
        }
        let (Some(x_s), Some(y_s)) = (k.get("x").and_then(|x| x.as_str()), k.get("y").and_then(|x| x.as_str())) else {
            continue;
        };
        let (Some(x), Some(y)) = (decode_b64url(x_s), decode_b64url(y_s)) else { continue };
        if x.len() != 32 || y.len() != 32 {
            continue;
        }
        let mut sec1 = [0u8; 65];
        sec1[0] = 0x04;
        sec1[1..33].copy_from_slice(&x);
        sec1[33..65].copy_from_slice(&y);
        if let Ok(key) = VerifyingKey::from_sec1_bytes(&sec1) {
            out.push(JwkEc {
                kid: k.get("kid").and_then(|x| x.as_str()).map(String::from),
                key,
            });
        }
    }
    out
}

fn verify_es256_jwt(token: &str, keys: &[JwkEc], expected_iss: &str, now_secs: i64) -> JwtCheck {
    let mut parts = token.split('.');
    let (Some(h_b64), Some(p_b64), Some(s_b64)) = (parts.next(), parts.next(), parts.next()) else {
        return JwtCheck::Invalid;
    };
    if parts.next().is_some() || h_b64.is_empty() || p_b64.is_empty() || s_b64.is_empty() {
        return JwtCheck::Invalid;
    }
    let Some(h_bytes) = decode_b64url(h_b64) else { return JwtCheck::Invalid };
    let Ok(header) = serde_json::from_slice::<serde_json::Value>(&h_bytes) else { return JwtCheck::Invalid };
    let alg = header.get("alg").and_then(|v| v.as_str()).unwrap_or("");
    if alg != "ES256" {
        return JwtCheck::Fallback;
    }
    let kid = header.get("kid").and_then(|v| v.as_str());

    let Some(p_bytes) = decode_b64url(p_b64) else { return JwtCheck::Invalid };
    let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&p_bytes) else { return JwtCheck::Invalid };

    let Some(sub) = payload.get("sub").and_then(|v| v.as_str()).filter(|s| piggy_core::is_uuid(s)) else {
        return JwtCheck::Invalid;
    };
    let Some(exp) = payload.get("exp").and_then(|v| v.as_i64()) else {
        return JwtCheck::Invalid;
    };
    if exp <= now_secs {
        return JwtCheck::Invalid;
    }
    if let Some(nbf) = payload.get("nbf").and_then(|v| v.as_i64()) {
        if nbf > now_secs + 60 {
            return JwtCheck::Invalid;
        }
    }
    let iss = payload.get("iss").and_then(|v| v.as_str()).unwrap_or("").trim_end_matches('/');
    if iss != expected_iss.trim_end_matches('/') {
        return JwtCheck::Invalid;
    }
    let aud_ok = match payload.get("aud") {
        Some(serde_json::Value::String(s)) => s == "authenticated",
        Some(serde_json::Value::Array(arr)) => arr.iter().any(|x| x.as_str() == Some("authenticated")),
        _ => false,
    };
    if !aud_ok {
        return JwtCheck::Invalid;
    }
    if let Some(role) = payload.get("role").and_then(|v| v.as_str()) {
        if role != "authenticated" {
            return JwtCheck::Invalid;
        }
    }

    let Some(sig_bytes) = decode_b64url(s_b64) else { return JwtCheck::Invalid };
    let Ok(sig) = Signature::from_slice(&sig_bytes) else { return JwtCheck::Invalid };

    if keys.is_empty() {
        return JwtCheck::NeedsRefresh;
    }
    let signing_input = format!("{h_b64}.{p_b64}");
    if let Some(want_kid) = kid {
        let matched: Vec<&JwkEc> = keys.iter().filter(|k| k.kid.as_deref() == Some(want_kid)).collect();
        if matched.is_empty() {
            return JwtCheck::NeedsRefresh;
        }
        if matched.iter().any(|k| k.key.verify(signing_input.as_bytes(), &sig).is_ok()) {
            return JwtCheck::Valid(sub.to_string());
        }
        return JwtCheck::Invalid;
    }
    if keys.iter().any(|k| k.key.verify(signing_input.as_bytes(), &sig).is_ok()) {
        JwtCheck::Valid(sub.to_string())
    } else {
        JwtCheck::NeedsRefresh
    }
}

/// บันทึก structured JSON event ลง Workers Logs (ห้ามใส่ PII/token/เนื้อหาดิบของผู้ใช้)
pub fn log_event(event: &str, mut fields: serde_json::Value) {
    if let Some(obj) = fields.as_object_mut() {
        obj.insert("event".into(), serde_json::Value::String(event.into()));
    }
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let Ok(obj) = js_sys::JSON::parse(&fields.to_string()) else { return };
        let Ok(console) = js_sys::Reflect::get(&js_sys::global(), &"console".into()) else { return };
        let Ok(log) = js_sys::Reflect::get(&console, &"log".into()) else { return };
        if let Ok(f) = log.dyn_into::<js_sys::Function>() {
            let _ = f.call1(&console, &obj);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = fields;
}

/// ตรวจและแปลง Idempotency-Key จาก client เป็น source_key ("client:<key>")
/// ห้ามขึ้นต้นด้วย "rec:" เพื่อไม่ให้ปนกับรายการประจำอัตโนมัติ
pub fn normalize_idempotency_key(raw: Option<&str>) -> std::result::Result<Option<String>, &'static str> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if s.len() > 64 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) {
        return Err("bad idempotency key");
    }
    Ok(Some(format!("client:{s}")))
}

/// ตรวจรูปแบบ timestamp ISO-8601 สั้นๆ สำหรับ Optimistic Lock (updated_at) หรือ delta sync (?since=)
pub fn valid_iso_ts(s: &str) -> bool {
    let t = s.trim();
    (10..=64).contains(&t.len())
        && t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b' ' | b'.' | b'+' | b'Z'))
}

/// ตอบกลับเป็น JSON และห้าม cache (ข้อมูลส่วนตัว) + หัวข้อป้องกันความปลอดภัย
pub fn json_response(status: u16, body: String) -> Result<Response> {
    let mut r = Response::ok(body)?.with_status(status);
    r.headers_mut().set("Content-Type", "application/json; charset=utf-8")?;
    r.headers_mut().set("Cache-Control", "no-store")?;
    r.headers_mut().set("X-Content-Type-Options", "nosniff")?;
    r.headers_mut().set("X-Frame-Options", "DENY")?;
    Ok(r)
}

pub fn error(status: u16, msg: &str) -> Result<Response> {
    json_response(status, serde_json::json!({ "error": msg }).to_string())
}

/// ดึง token จาก header "Authorization: Bearer xxx"
pub fn bearer(req: &Request) -> std::result::Result<String, Result<Response>> {
    let h = req.headers().get("Authorization").ok().flatten().unwrap_or_default();
    match h.strip_prefix("Bearer ") {
        Some(t) if !t.is_empty() => Ok(t.to_string()),
        _ => Err(error(401, "not signed in")),
    }
}

/// อ่าน body แบบจำกัดขนาดตั้งแต่ตอนสตรีม (กัน OOM จาก payload ใหญ่เกิน)
pub async fn read_bytes(req: &mut Request, max: usize) -> std::result::Result<Vec<u8>, Result<Response>> {
    use futures_util::StreamExt;
    let mut bytes = Vec::new();
    let mut stream = req.stream().map_err(Err)?;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(Err)?;
        if bytes.len().saturating_add(chunk.len()) > max {
            return Err(error(413, "payload too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// อ่าน JSON body แบบจำกัดขนาดก่อน parse
pub async fn read_json<T: serde::de::DeserializeOwned>(req: &mut Request, max: usize) -> std::result::Result<T, Result<Response>> {
    let bytes = read_bytes(req, max).await?;
    serde_json::from_slice(&bytes).map_err(|_| error(400, "invalid JSON"))
}

/// ตรวจ data URL ของรูปอย่างเข้มงวด: รับเฉพาะ JPEG/PNG/WebP + ตรวจ magic bytes จริง (กัน SVG/HTML/ไฟล์ปลอม)
pub fn valid_image_data_url(data_url: &str, max_len: usize) -> bool {
    use base64::engine::general_purpose::STANDARD as B64;
    if data_url.len() > max_len {
        return false;
    }
    let (kind, b64) = if let Some(rest) = data_url.strip_prefix("data:image/jpeg;base64,") {
        ("jpeg", rest)
    } else if let Some(rest) = data_url.strip_prefix("data:image/png;base64,") {
        ("png", rest)
    } else if let Some(rest) = data_url.strip_prefix("data:image/webp;base64,") {
        ("webp", rest)
    } else {
        return false;
    };
    if b64.is_empty() {
        return false;
    }
    let Ok(bytes) = B64.decode(b64) else { return false };
    if bytes.len() < 16 || bytes.len() > max_len {
        return false;
    }
    match kind {
        "jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "png" => bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        "webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

/// เทียบความลับแบบ constant-time (กัน timing side-channel)
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    if ab.len() != bb.len() || ab.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// ส่งต่อผลจาก Supabase: สำเร็จส่ง body เดิม, ผิดพลาดส่งข้อความสั้น (401 = token หมดอายุ)
pub fn forward(status: u16, body: String) -> Result<Response> {
    if (200..300).contains(&status) {
        json_response(status, body)
    } else {
        console_error!("supabase {status}: {body}");
        let msg = if status == 401 { "session expired" } else { "database error" };
        error(status, msg)
    }
}

/// PostgREST คืน array เสมอ — เอาแถวแรก (หรือ null)
pub fn first_row(body: &str) -> Result<String> {
    let rows: Vec<serde_json::Value> = serde_json::from_str(body)?;
    Ok(rows.into_iter().next().unwrap_or(serde_json::Value::Null).to_string())
}

/// วันนี้ตามเวลาไทย (UTC+7 ไม่มี daylight saving)
pub fn today_bangkok() -> chrono::NaiveDate {
    let ms = Date::now().as_millis() as i64 + 7 * 3600 * 1000;
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.date_naive()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD as B64;
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::SigningKey;

    #[test]
    fn validates_image_data_urls_strictly() {
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpg.extend_from_slice(&[0u8; 32]);
        assert!(valid_image_data_url(&format!("data:image/jpeg;base64,{}", B64.encode(&jpg)), 10_000));

        let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&[0u8; 32]);
        assert!(valid_image_data_url(&format!("data:image/png;base64,{}", B64.encode(&png)), 10_000));

        let mut webp = b"RIFF\x24\x00\x00\x00WEBP".to_vec();
        webp.extend_from_slice(&[0u8; 32]);
        assert!(valid_image_data_url(&format!("data:image/webp;base64,{}", B64.encode(&webp)), 10_000));

        // Reject SVG, spoofed MIME, bad base64, and oversized payloads
        assert!(!valid_image_data_url(&format!("data:image/svg+xml;base64,{}", B64.encode(b"<svg onload=alert(1)>")), 10_000));
        assert!(!valid_image_data_url(&format!("data:image/jpeg;base64,{}", B64.encode(b"<svg onload=alert(1)>")), 10_000));
        assert!(!valid_image_data_url("data:image/jpeg;base64,!!!not-base64!!!", 10_000));
        assert!(!valid_image_data_url(&format!("data:image/jpeg;base64,{}", B64.encode(&jpg)), 10));
    }

    #[test]
    fn constant_time_compare_works() {
        assert!(constant_time_eq("secret-123", "secret-123"));
        assert!(!constant_time_eq("secret-123", "secret-124"));
        assert!(!constant_time_eq("secret-123", "secret-12"));
        assert!(!constant_time_eq("", ""));
    }

    #[test]
    fn idempotency_key_and_iso_ts_validation() {
        assert_eq!(normalize_idempotency_key(None).unwrap(), None);
        assert_eq!(normalize_idempotency_key(Some("  ")).unwrap(), None);
        assert_eq!(
            normalize_idempotency_key(Some("tx-1700000-42.1")).unwrap().as_deref(),
            Some("client:tx-1700000-42.1")
        );
        assert!(normalize_idempotency_key(Some("bad key!")).is_err());
        assert!(normalize_idempotency_key(Some("a=b&c=d")).is_err());
        assert!(normalize_idempotency_key(Some(&"a".repeat(65))).is_err());

        assert!(valid_iso_ts("2026-12-17T20:30:00.123456+00:00"));
        assert!(valid_iso_ts("2026-12-17T20:30:00Z"));
        assert!(!valid_iso_ts("2026-12-17;DROP TABLE profiles"));
        assert!(!valid_iso_ts("short"));
    }

    #[test]
    fn es256_jwks_verification_accepts_valid_and_rejects_bad_tokens() {
        let sk = SigningKey::from_slice(&[7u8; 32]).unwrap();
        let vk = *sk.verifying_key();
        let pt = vk.to_encoded_point(false);
        let jwks_json = serde_json::json!({
            "keys": [{
                "kty": "EC",
                "crv": "P-256",
                "kid": "k1",
                "x": B64URL.encode(pt.x().unwrap().as_slice()),
                "y": B64URL.encode(pt.y().unwrap().as_slice()),
            }]
        })
        .to_string();
        let keys = parse_jwks(&jwks_json);
        assert_eq!(keys.len(), 1);

        let iss = "https://example.supabase.co/auth/v1";
        let uid = "11111111-2222-3333-4444-555555555555";
        let sign = |hdr: serde_json::Value, pay: serde_json::Value| {
            let h = B64URL.encode(hdr.to_string().as_bytes());
            let p = B64URL.encode(pay.to_string().as_bytes());
            let sig: Signature = sk.sign(format!("{h}.{p}").as_bytes());
            format!("{h}.{p}.{}", B64URL.encode(sig.to_bytes()))
        };

        let ok_tok = sign(
            serde_json::json!({ "alg": "ES256", "kid": "k1" }),
            serde_json::json!({ "sub": uid, "iss": iss, "aud": "authenticated", "role": "authenticated", "exp": 2_000_000_000 }),
        );
        assert_eq!(verify_es256_jwt(&ok_tok, &keys, iss, 1_900_000_000), JwtCheck::Valid(uid.into()));

        // Expired token rejected immediately
        assert_eq!(verify_es256_jwt(&ok_tok, &keys, iss, 2_000_000_001), JwtCheck::Invalid);

        // Tampered payload rejected
        let mut parts: Vec<&str> = ok_tok.split('.').collect();
        let bad_pay = B64URL.encode(
            serde_json::json!({ "sub": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "iss": iss, "aud": "authenticated", "exp": 2_000_000_000 })
                .to_string()
                .as_bytes(),
        );
        parts[1] = &bad_pay;
        assert_eq!(verify_es256_jwt(&parts.join("."), &keys, iss, 1_900_000_000), JwtCheck::Invalid);

        // Unknown kid triggers refresh
        let rotated_tok = sign(
            serde_json::json!({ "alg": "ES256", "kid": "k2" }),
            serde_json::json!({ "sub": uid, "iss": iss, "aud": "authenticated", "exp": 2_000_000_000 }),
        );
        assert_eq!(verify_es256_jwt(&rotated_tok, &keys, iss, 1_900_000_000), JwtCheck::NeedsRefresh);

        // Wrong issuer rejected
        let bad_iss = sign(
            serde_json::json!({ "alg": "ES256", "kid": "k1" }),
            serde_json::json!({ "sub": uid, "iss": "https://evil.example/auth/v1", "aud": "authenticated", "exp": 2_000_000_000 }),
        );
        assert_eq!(verify_es256_jwt(&bad_iss, &keys, iss, 1_900_000_000), JwtCheck::Invalid);

        // Legacy HS256 falls back cleanly to /auth/v1/user
        let hs = format!(
            "{}.{}.sig",
            B64URL.encode(br#"{"alg":"HS256"}"#),
            B64URL.encode(format!(r#"{{"sub":"{uid}","exp":2000000000}}"#).as_bytes())
        );
        assert_eq!(verify_es256_jwt(&hs, &keys, iss, 1_900_000_000), JwtCheck::Fallback);
    }
}
