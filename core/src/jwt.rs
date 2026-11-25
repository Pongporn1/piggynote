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
    let mut parts = token.split('.');
    let (header, payload, sig) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || header.is_empty() || payload.is_empty() || sig.is_empty() {
        return None;
    }
    // บาง library ใส่ '=' ต่อท้ายได้ไม่เกิน 2 ตัว ตัดทิ้งก่อน decode
    let trimmed = payload.trim_end_matches('=');
    if payload.len() - trimmed.len() > 2 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(trimmed).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let sub = v.get("sub")?.as_str()?.trim().to_string();
    if sub.is_empty() {
        return None;
    }
    let exp = v.get("exp").and_then(|e| {
        e.as_i64().or_else(|| e.as_f64().filter(|f| f.is_finite() && *f >= 0.0 && *f <= i64::MAX as f64).map(|f| f.trunc() as i64))
    });
    Some(Claims {
        sub,
        email: v.get("email").and_then(|e| e.as_str()).map(String::from),
        exp,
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

    #[test]
    fn rejects_malformed_jwt_shapes() {
        let payload = URL_SAFE_NO_PAD.encode(br#"{"sub":"abc-123","exp":1700000000.0}"#);
        // 3 segments required, none empty
        assert!(claims(&format!("xx.{payload}")).is_none());
        assert!(claims(&format!("xx.{payload}.sig.extra")).is_none());
        assert!(claims(&format!(".{payload}.sig")).is_none());
        assert!(claims(&format!("xx.{payload}.")).is_none());
        // Excessive '=' padding rejected
        assert!(claims(&format!("xx.{payload}===.sig")).is_none());
        // Float exp supported
        assert_eq!(claims(&format!("xx.{payload}.sig")).unwrap().exp, Some(1_700_000_000));
        // Empty sub rejected
        let empty = URL_SAFE_NO_PAD.encode(br#"{"sub":"   "}"#);
        assert!(claims(&format!("xx.{empty}.sig")).is_none());
    }
}
