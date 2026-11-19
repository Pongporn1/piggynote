//! สแกนใบเสร็จด้วย Workers AI (โมเดลที่มองเห็นรูปได้)
//!
//! รูปถูกส่งมาในคำขอ ใช้อ่านครั้งเดียวในหน่วยความจำ แล้วทิ้งทันที — ไม่บันทึกที่ไหนเลย

use crate::supa::{bearer, error, json_response, Supa};
use piggy_core::{category, plan, Kind};
use serde::Deserialize;
use worker::*;

/// โมเดลที่ใช้: Llama 4 Scout อ่านภาษาไทยและตัวเลขบนรูปได้ดี
const MODEL: &str = "@cf/meta/llama-4-scout-17b-16e-instruct";
/// รูปหลังย่อในเครื่องมักไม่เกิน ~300KB; กันไว้ที่ 2MB
const MAX_DATA_URL: usize = 2_000_000;

#[derive(Deserialize)]
struct ScanRequest {
    /// "data:image/jpeg;base64,..."
    image: String,
    /// วันนี้ของผู้ใช้ (ให้ AI ใช้เดาวันที่ถ้าใบเสร็จไม่ชัด)
    today: String,
}

pub async fn scan(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let supa = Supa::from_env(&ctx.env)?;
    // AI มีโควตา ต้องเป็นผู้ใช้จริงเท่านั้น
    if !supa.verify_user(&token).await? {
        return error(401, "session expired");
    }
    let body: ScanRequest = match req.json().await {
        Ok(b) => b,
        Err(_) => return error(400, "invalid JSON"),
    };
    if !body.image.starts_with("data:image/") || body.image.len() > MAX_DATA_URL {
        return error(400, "image must be a data URL under 2MB");
    }

    let cats: Vec<&str> = category::list(Kind::Expense).iter().map(|c| c.id).collect();
    let prompt = format!(
        "You read shop receipts (often Thai). Reply with ONLY one JSON object, no other text:\n\
         {{\"merchant\": shop name or null, \"total\": grand total paid as a number (the final amount, not subtotal) or null, \
         \"date\": \"YYYY-MM-DD\" in the Gregorian calendar (convert Buddhist year 25xx by subtracting 543) or null, \
         \"category\": one of [{}]}}.\nToday is {}. If the image is not a receipt, reply {{\"total\": null}}.",
        cats.join(", "),
        body.today
    );
    let input = serde_json::json!({
        "messages": [{
            "role": "user",
            "content": [
                { "type": "text", "text": prompt },
                { "type": "image_url", "image_url": { "url": body.image } }
            ]
        }],
        "max_tokens": 200,
        "temperature": 0.1
    });

    let ai = ctx.env.ai("AI")?;
    let out: serde_json::Value = match crate::usage::run(&ai, MODEL, input).await {
        Ok(v) => v,
        Err(e) => {
            console_error!("ai error: {e}");
            return error(502, "could not read receipt");
        }
    };
    // ผลอาจเป็นข้อความ หรือเป็น object ที่แปลง JSON มาให้แล้ว
    let text = match out.get("response") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => out.to_string(),
    };
    let guess = plan::parse_receipt_json(&text).unwrap_or_default();
    json_response(200, serde_json::to_string(&guess)?)
}
