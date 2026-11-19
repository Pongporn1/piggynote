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

    /// ตรวจกับ Supabase ว่า token ยังใช้ได้จริง (ไม่ใช่แค่อ่าน JWT) — ใช้กับงานที่เปลือง เช่น AI
    pub async fn verify_user(&self, token: &str) -> Result<bool> {
        let (status, _) = self.raw(Method::Get, &format!("{}/auth/v1/user", self.url), &self.anon, token, None, None).await?;
        match status {
            200 => Ok(true),
            // token หมดอายุ / การล็อกอินถูกปิดไปแล้ว → แอปจะต่ออายุ token หรือพาไปล็อกอินใหม่
            401 | 403 => Ok(false),
            // Supabase ล่มหรือจำกัดความถี่ชั่วคราว: อย่าตอบ 401 (แอปจะคิดว่าต้องล็อกอินใหม่) → ตอบ 500 แทน
            _ => {
                console_error!("auth check {status}");
                Err(Error::RustError(format!("auth check failed ({status})")))
            }
        }
    }
}

/// ตอบกลับเป็น JSON และห้าม cache (ข้อมูลส่วนตัว)
pub fn json_response(status: u16, body: String) -> Result<Response> {
    let mut r = Response::ok(body)?.with_status(status);
    r.headers_mut().set("Content-Type", "application/json; charset=utf-8")?;
    r.headers_mut().set("Cache-Control", "no-store")?;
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
