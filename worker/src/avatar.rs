//! รูปโปรไฟล์ — เก็บใน Cloudflare R2 (ที่เก็บไฟล์ของ Cloudflare) ชื่อไฟล์ avatars/<user id>.jpg
//!
//! ความปลอดภัย:
//! - ทุกคำขอต้องล็อกอิน และแตะได้เฉพาะรูปของตัวเอง (ชื่อไฟล์มาจาก user id ใน token ไม่ได้มาจากผู้ใช้พิมพ์)
//! - รูปไม่มีลิงก์สาธารณะ: แอปขอผ่าน API นี้เท่านั้น
//! - รับเฉพาะ JPEG ที่แอปย่อแล้ว (ไม่เกิน 200 KB) — ตรวจหัวไฟล์จริง ไม่เชื่อแค่ชื่อชนิด
//!
//! เพื่อไม่ต้องโหลดรูปซ้ำทุกครั้งที่เปิดแอป: แอปส่ง etag (ลายนิ้วมือของรูปที่มีอยู่) มาด้วย
//! ถ้ารูปบนเซิร์ฟเวอร์ยังเป็นรูปเดิม จะตอบแค่ {"unchanged":true}

use crate::supa::{bearer, error, json_response, Supa};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use piggy_core::jwt;
use serde::Deserialize;
use worker::*;

const PREFIX: &str = "data:image/jpeg;base64,";
const MAX_BYTES: usize = 200 * 1024;

fn key(uid: &str) -> String {
    format!("avatars/{uid}.jpg")
}

/// user id จาก token (ต้องเป็น UUID จริง — กันชื่อไฟล์แปลกๆ)
fn uid_of(token: &str) -> Option<String> {
    jwt::claims(token).map(|c| c.sub).filter(|s| piggy_core::is_uuid(s))
}

/// GET /api/avatar?have=<etag> → {"none":true} | {"unchanged":true} | {"etag":"…","image":"data:image/jpeg;base64,…"}
pub async fn get(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    // ต้องยืนยัน token กับ Supabase ก่อนอ่านไฟล์จาก R2 (กันปลอม JWT มาดึงรูปคนอื่น)
    if !Supa::from_env(&ctx.env)?.verify_user(&token).await? {
        return error(401, "session expired");
    }
    let Some(uid) = uid_of(&token) else { return error(401, "bad token") };
    let have = req.url()?.query_pairs().find(|(k, _)| k == "have").map(|(_, v)| v.to_string()).unwrap_or_default();
    let bucket = ctx.env.bucket("AVATARS")?;
    let Some(obj) = bucket.get(key(&uid)).execute().await? else {
        return json_response(200, "{\"none\":true}".into());
    };
    let etag = obj.etag();
    if !have.is_empty() && have == etag {
        return json_response(200, "{\"unchanged\":true}".into());
    }
    let Some(body) = obj.body() else { return json_response(200, "{\"none\":true}".into()) };
    let bytes = body.bytes().await?;
    json_response(200, serde_json::json!({ "etag": etag, "image": format!("{PREFIX}{}", B64.encode(bytes)) }).to_string())
}

#[derive(Deserialize)]
struct Upload {
    /// รูปที่แอปย่อแล้ว เป็น data URL แบบ JPEG
    image: String,
}

/// POST /api/avatar {image} → {"etag":"…"}
pub async fn put(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    // เขียนไฟล์ลงที่เก็บ → ต้องเป็นผู้ใช้จริงที่ token ยังใช้ได้ (ถาม Supabase)
    if !Supa::from_env(&ctx.env)?.verify_user(&token).await? {
        return error(401, "session expired");
    }
    let Some(uid) = uid_of(&token) else { return error(401, "bad token") };
    let up = match crate::supa::read_json::<Upload>(&mut req, MAX_BYTES * 4 / 3 + 4096).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(b64) = up.image.strip_prefix(PREFIX) else { return error(400, "image must be a JPEG") };
    if b64.len() > MAX_BYTES * 4 / 3 + 8 {
        return error(413, "image is too large");
    }
    let Ok(bytes) = B64.decode(b64) else { return error(400, "bad image data") };
    // ไฟล์ JPEG จริงขึ้นต้นด้วย FF D8 FF เสมอ
    if bytes.len() < 100 || bytes.len() > MAX_BYTES || bytes[..3] != [0xFF, 0xD8, 0xFF] {
        return error(400, "image must be a JPEG");
    }
    let obj = ctx
        .env
        .bucket("AVATARS")?
        .put(key(&uid), bytes)
        .http_metadata(HttpMetadata { content_type: Some("image/jpeg".into()), ..Default::default() })
        .execute()
        .await?;
    // put คืน None ได้เฉพาะเมื่อใส่เงื่อนไข (เราไม่ได้ใส่) — กันไว้เผื่อ
    let Some(obj) = obj else { return error(502, "could not save image") };
    json_response(200, serde_json::json!({ "etag": obj.etag() }).to_string())
}

/// DELETE /api/avatar
pub async fn delete(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    if !Supa::from_env(&ctx.env)?.verify_user(&token).await? {
        return error(401, "session expired");
    }
    let Some(uid) = uid_of(&token) else { return error(401, "bad token") };
    remove(&ctx.env, &uid).await?;
    json_response(200, "{\"ok\":true}".into())
}

/// ลบรูปของผู้ใช้ (ใช้ตอน "ลบข้อมูลทั้งหมด" ด้วย)
pub async fn remove(env: &Env, uid: &str) -> Result<()> {
    env.bucket("AVATARS")?.delete(key(uid)).await
}
