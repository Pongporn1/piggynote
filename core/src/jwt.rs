//! อ่านข้อมูลใน token ที่ Supabase ออกให้ตอนล็อกอิน (JWT)
//! JWT มี 3 ส่วนคั่นด้วยจุด: header.payload.signature — เราอ่านแค่ payload
//!
//! ⚠️ ฟังก์ชันนี้ "ไม่ได้ตรวจลายเซ็น" ใช้แค่ดึง user id / อีเมลมาแสดงหรือแนบไปกับคำขอ
//! ความปลอดภัยจริงอยู่ที่ Supabase: ทุกคำขอที่ Worker ส่งต่อไป Supabase จะตรวจ token
//! และ Row Level Security จะยอมให้แตะเฉพาะแถวที่ user_id = auth.uid() เท่านั้น

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

#[derive(Debug, Clone, PartialEq)]
pub struct Claims {
    pub sub: String,
    pub email: Option<String>,
    /// เวลาหมดอายุ (วินาทีนับจาก 1970)
    pub exp: Option<i64>,
}

pub fn claims(token: &str) -> Option<Claims> {
    let payload = token.split('.').nth(1)?;
    // บาง library ใส่ '=' ต่อท้าย ตัดทิ้งก่อน decode
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(Claims {
        sub: v.get("sub")?.as_str()?.to_string(),
        email: v.get("email").and_then(|e| e.as_str()).map(String::from),
        exp: v.get("exp").and_then(|e| e.as_i64()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_payload() {
        let payload = URL_SAFE_NO_PAD.encode(br#"{"sub":"abc-123","email":"a@b.co","exp":99}"#);
        let token = format!("xx.{payload}.sig");
        let c = claims(&token).unwrap();
        assert_eq!(c.sub, "abc-123");
        assert_eq!(c.email.as_deref(), Some("a@b.co"));
        assert_eq!(c.exp, Some(99));
        assert!(claims("garbage").is_none());
    }
}
