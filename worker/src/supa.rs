//! ตัวช่วยคุยกับ Supabase (REST/PostgREST และ Auth)

use worker::*;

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

    /// ยิงคำขอแบบกำหนด key/token เอง (ใช้กับ service key ใน cron)
    pub async fn raw(&self, method: Method, url: &str, apikey: &str, token: &str, body: Option<String>, prefer: Option<&str>) -> Result<(u16, String)> {
        let headers = Headers::new();
        headers.set("apikey", apikey)?;
        headers.set("Authorization", &format!("Bearer {token}"))?;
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
        let mut resp = Fetch::Request(req).send().await?;
        let status = resp.status_code();
        let text = resp.text().await?;
        Ok((status, text))
    }

    /// ตรวจกับ Supabase ว่า token ยังใช้ได้จริง แล้วคืน user_id ที่ยืนยันแล้ว (None = หมดอายุ/ถูกเพิกถอน)
    pub async fn verify_user_id(&self, token: &str) -> Result<Option<String>> {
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
    use base64::Engine;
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
    use base64::Engine;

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
}
