//! แจ้งเตือนบนมือถือ (Web Push) — ไม่ต้องใช้บริการเสริม ส่งตรงไปที่ Apple/Google เอง
//!
//! ภาพรวม:
//! 1. หน้าเว็บขออนุญาต แล้วได้ "subscription" (ที่อยู่ endpoint + กุญแจของเครื่อง p256dh/auth)
//!    → ส่งมาเก็บในตาราง push_subscriptions
//! 2. ตอนจะส่ง เราต้อง
//!    - เข้ารหัสข้อความด้วยกุญแจของเครื่อง (RFC 8291) — Apple/Google อ่านเนื้อหาไม่ได้
//!    - แนบลายเซ็น VAPID (RFC 8292) เพื่อยืนยันว่ามาจากเซิร์ฟเวอร์เราจริง
//! 3. กุญแจ VAPID สร้างครั้งเดียวอัตโนมัติ แล้วเก็บในตาราง app_keys (อ่านได้เฉพาะ service role)
//!    → ไม่ต้องตั้ง secret เพิ่ม ใช้ SUPABASE_SERVICE_ROLE_KEY ตัวเดียวกับอีเมลเตือน

use crate::supa::Supa;
use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use serde::Deserialize;
use sha2::Sha256;
use worker::*;

/// หนึ่งเครื่องที่ลงทะเบียนรับแจ้งเตือนไว้
#[derive(Debug, Clone, Deserialize)]
pub struct Sub {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    #[serde(default)]
    pub user_id: Option<String>,
}

/// สุ่มกุญแจลับ P-256 (โอกาสได้ค่าที่ใช้ไม่ได้ต่ำมาก แต่วนซ้ำกันไว้)
fn random_secret() -> SecretKey {
    loop {
        let mut b = [0u8; 32];
        getrandom::getrandom(&mut b).expect("random");
        if let Ok(k) = SecretKey::from_slice(&b) {
            return k;
        }
    }
}

/// จุดบนกราฟ (public key) แบบไม่บีบอัด 65 ไบต์: 0x04 | x | y
fn raw_public(pk: &PublicKey) -> Vec<u8> {
    pk.to_encoded_point(false).as_bytes().to_vec()
}

/// ตรวจว่า endpoint เป็นผู้ให้บริการ Web Push จริงเท่านั้น (กัน SSRF ไปปลายทางอื่นหรือเครือข่ายภายใน)
pub fn valid_endpoint(endpoint: &str) -> bool {
    if endpoint.len() > 900 || !endpoint.starts_with("https://") {
        return false;
    }
    let Ok(url) = Url::parse(endpoint) else { return false };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else { return false };
    let host = host.to_ascii_lowercase();
    // ห้าม IP literal หรือ hostname แปลกๆ
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') || host.ends_with('.') {
        return false;
    }
    const EXACT: &[&str] = &[
        "fcm.googleapis.com",
        "android.googleapis.com",
        "updates.push.services.mozilla.com",
        "web.push.apple.com",
        "push.api.opera.com",
    ];
    const SUFFIXES: &[&str] = &[
        ".push.apple.com",
        ".push.services.mozilla.com",
        ".notify.windows.com",
        ".push.samsungosp.com",
    ];
    EXACT.contains(&host.as_str()) || SUFFIXES.iter().any(|s| host.ends_with(s) && host.len() > s.len())
}

/// ตรวจว่ากุญแจ p256dh (จุด P-256) และ auth (16 ไบต์) ถูกต้องจริงก่อนบันทึก
pub fn valid_keys(p256dh: &str, auth: &str) -> bool {
    if p256dh.len() > 150 || auth.len() > 60 {
        return false;
    }
    let Ok(pub_bytes) = B64.decode(p256dh.trim_end_matches('=')) else { return false };
    let Ok(auth_bytes) = B64.decode(auth.trim_end_matches('=')) else { return false };
    auth_bytes.len() == 16 && PublicKey::from_sec1_bytes(&pub_bytes).is_ok()
}

// ───────────────────────── กุญแจ VAPID ─────────────────────────

#[derive(Clone)]
pub struct Vapid {
    key: SigningKey,
    /// public key แบบ base64url — หน้าเว็บต้องใช้ตอนลงทะเบียน
    pub public_b64: String,
}

thread_local! {
    /// แคชกุญแจ VAPID ใน isolate (สร้างครั้งเดียวไม่เปลี่ยน — ลดการยิง service role ไป Supabase ซ้ำๆ)
    static VAPID_CACHE: std::cell::RefCell<Option<Vapid>> = const { std::cell::RefCell::new(None) };
}

impl Vapid {
    fn from_secret(sk: &SecretKey) -> Self {
        Self { public_b64: B64.encode(raw_public(&sk.public_key())), key: SigningKey::from(sk) }
    }

    /// หัวข้อ Authorization: "vapid t=<JWT>, k=<public key>"
    /// JWT บอกว่า "ข้อความนี้สำหรับเซิร์ฟเวอร์ push เจ้านี้ (aud) หมดอายุเมื่อไหร่ (exp) ติดต่อใคร (sub)"
    fn header(&self, endpoint: &str, now_s: u64) -> Option<String> {
        let aud = Url::parse(endpoint).ok()?.origin().ascii_serialization();
        let head = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = serde_json::json!({ "aud": aud, "exp": now_s + 12 * 3600, "sub": "mailto:noreply@piggynote.app" });
        let body = B64.encode(claims.to_string());
        let signing_input = format!("{head}.{body}");
        // ES256 = ECDSA P-256 + SHA-256; ลายเซ็นแบบ r||s 64 ไบต์ (ไม่ใช่ DER)
        let sig: Signature = self.key.sign(signing_input.as_bytes());
        Some(format!("vapid t={signing_input}.{}, k={}", B64.encode(sig.to_bytes()), self.public_b64))
    }
}

/// อ่านกุญแจจากตาราง app_keys — ถ้ายังไม่มี สร้างใหม่แล้วบันทึก
/// (ถ้าสองคำขอสร้างพร้อมกัน ใช้ ignore-duplicates แล้วอ่านซ้ำ → ทุกคนได้กุญแจตัวเดียวกัน)
pub async fn vapid(supa: &Supa, service: &str) -> Result<Vapid> {
    if let Some(cached) = VAPID_CACHE.with(|c| c.borrow().clone()) {
        return Ok(cached);
    }
    let url = format!("{}/rest/v1/app_keys?select=value&name=eq.vapid_private", supa.url);
    for _ in 0..2 {
        let (st, body) = supa.raw(Method::Get, &url, service, service, None, None).await?;
        if st != 200 {
            return Err(Error::RustError(format!("app_keys {st}: {body}")));
        }
        let rows: Vec<serde_json::Value> = serde_json::from_str(&body)?;
        if let Some(v) = rows.first().and_then(|r| r.get("value")?.as_str().map(String::from)) {
            let bytes = B64.decode(v).map_err(|e| Error::RustError(e.to_string()))?;
            let sk = SecretKey::from_slice(&bytes).map_err(|e| Error::RustError(e.to_string()))?;
            let vapid = Vapid::from_secret(&sk);
            VAPID_CACHE.with(|c| *c.borrow_mut() = Some(vapid.clone()));
            return Ok(vapid);
        }
        let fresh = B64.encode(random_secret().to_bytes());
        supa.raw(
            Method::Post,
            &format!("{}/rest/v1/app_keys", supa.url),
            service,
            service,
            Some(serde_json::json!({ "name": "vapid_private", "value": fresh }).to_string()),
            Some("resolution=ignore-duplicates"),
        )
        .await?;
    }
    Err(Error::RustError("could not create VAPID key".into()))
}

// ───────────────────────── เข้ารหัสข้อความ (RFC 8291) ─────────────────────────

/// เข้ารหัส `payload` สำหรับเครื่องที่มีกุญแจ p256dh/auth
/// ผลลัพธ์ = salt(16) | ขนาดก้อน(4) | ความยาวกุญแจ(1) | กุญแจชั่วคราวของเรา(65) | ข้อความเข้ารหัส
pub fn encrypt(payload: &[u8], p256dh_b64: &str, auth_b64: &str) -> Option<Vec<u8>> {
    let ua_public_raw = B64.decode(p256dh_b64.trim_end_matches('=')).ok()?;
    let auth_secret = B64.decode(auth_b64.trim_end_matches('=')).ok()?;
    let ua_public = PublicKey::from_sec1_bytes(&ua_public_raw).ok()?;

    // 1) กุญแจชั่วคราวฝั่งเรา ใช้ครั้งเดียวทิ้ง แล้วทำ ECDH ได้ "ความลับร่วม" กับเครื่องผู้ใช้
    let as_secret = random_secret();
    let as_public_raw = raw_public(&as_secret.public_key());
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua_public.as_affine());

    // 2) ผสมความลับร่วมกับ auth secret ของเครื่อง → IKM
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(&ua_public_raw);
    key_info.extend_from_slice(&as_public_raw);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&auth_secret), shared.raw_secret_bytes()).expand(&key_info, &mut ikm).ok()?;

    // 3) salt สุ่ม → ได้กุญแจ AES (16 ไบต์) และ nonce (12 ไบต์)
    let mut salt = [0u8; 16];
    getrandom::getrandom(&mut salt).ok()?;
    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).ok()?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).ok()?;

    // 4) เข้ารหัส: ต่อท้ายด้วย 0x02 = "ก้อนสุดท้าย"
    let mut plain = payload.to_vec();
    plain.push(2);
    let cipher = Aes128Gcm::new_from_slice(&cek).ok()?.encrypt(Nonce::from_slice(&nonce), plain.as_ref()).ok()?;

    let mut out = Vec::with_capacity(86 + cipher.len());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&4096u32.to_be_bytes());
    out.push(as_public_raw.len() as u8);
    out.extend_from_slice(&as_public_raw);
    out.extend_from_slice(&cipher);
    Some(out)
}

/// ผลการส่งหนึ่งครั้ง
#[derive(Debug, PartialEq)]
pub enum Sent {
    Ok,
    /// เครื่องนี้ยกเลิกแล้ว (ลบแอป/ปิดสิทธิ์) → ควรลบออกจากตาราง
    Gone,
    Failed,
}

/// ส่งข้อความ JSON {title, body, url} ไปยังเครื่องหนึ่ง (มี timeout 8 วินาที และไม่บัฟเฟอร์ body ไม่จำกัด)
pub async fn send(v: &Vapid, sub: &Sub, payload: &serde_json::Value) -> Result<Sent> {
    if !valid_endpoint(&sub.endpoint) {
        return Ok(Sent::Gone);
    }
    let now_s = Date::now().as_millis() / 1000;
    let (Some(auth), Some(body)) =
        (v.header(&sub.endpoint, now_s), encrypt(payload.to_string().as_bytes(), &sub.p256dh, &sub.auth))
    else {
        return Ok(Sent::Gone); // ข้อมูลเครื่องเสีย ใช้ต่อไม่ได้
    };
    let headers = Headers::new();
    headers.set("Authorization", &auth)?;
    headers.set("Content-Encoding", "aes128gcm")?;
    headers.set("Content-Type", "application/octet-stream")?;
    headers.set("TTL", "43200")?; // ถ้าเครื่องปิดอยู่ เก็บไว้ส่งได้ถึง 12 ชม.
    headers.set("Urgency", "normal")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(js_sys::Uint8Array::from(body.as_slice()).into()));
    let req = Request::new_with_init(&sub.endpoint, &init)?;
    let fetch = Fetch::Request(req);
    let send = Box::pin(fetch.send());
    let limit = Box::pin(Delay::from(std::time::Duration::from_secs(8)));
    let resp = match futures_util::future::select(send, limit).await {
        futures_util::future::Either::Left((Ok(r), _)) => r,
        futures_util::future::Either::Left((Err(e), _)) => {
            console_error!("push network error: {e}");
            return Ok(Sent::Failed);
        }
        futures_util::future::Either::Right(_) => {
            console_error!("push timeout");
            return Ok(Sent::Failed);
        }
    };
    Ok(match resp.status_code() {
        200..=299 => Sent::Ok,
        404 | 410 => Sent::Gone,
        s => {
            console_error!("push status {s}");
            Sent::Failed
        }
    })
}

/// ลบเครื่องที่ใช้ไม่ได้แล้ว
pub async fn forget(supa: &Supa, service: &str, endpoint: &str) {
    let url = format!("{}/rest/v1/push_subscriptions?endpoint=eq.{}", supa.url, js_sys::encode_uri_component(endpoint));
    let _ = supa.raw(Method::Delete, &url, service, service, None, None).await;
}

fn items(th: bool, missing: &[piggy_core::routine::Habit]) -> String {
    missing
        .iter()
        .map(|h| format!("{} ฿{}", h.note, h.amount.round()))
        .collect::<Vec<_>>()
        .join(if th { " กับ " } else { " and " })
}

/// ข้อความเตือนให้จด (ภาษาตามที่ผู้ใช้ตั้ง) — ถ้ารู้ว่าปกติวันนี้ซื้ออะไร บอกด้วย
pub fn reminder(th: bool, name: &str, missing: &[piggy_core::routine::Habit]) -> serde_json::Value {
    let title = match (th, name.is_empty()) {
        (true, true) => "วันนี้ยังไม่ได้จดเลยนะ 🐷".to_string(),
        (true, false) => format!("{name} วันนี้ยังไม่ได้จดเลยนะ 🐷"),
        (false, true) => "Nothing logged today 🐷".to_string(),
        (false, false) => format!("{name}, nothing logged today 🐷"),
    };
    let body = match (th, missing.is_empty()) {
        (true, true) => "ใช้อะไรไปบ้าง? จดสั้นๆ ไม่ถึงนาที ให้สตรีคไม่ขาด".to_string(),
        (true, false) => format!("วันนี้ซื้อ{}เหมือนทุกวันไหม? แตะเดียวจดได้เลย", items(true, missing)),
        (false, true) => "Spent anything? A 10-second note keeps your streak alive.".to_string(),
        (false, false) => format!("Had your usual {} today? One tap logs it.", items(false, missing)),
    };
    serde_json::json!({ "title": title, "body": body, "url": "/?tab=home" })
}

/// ผู้ใช้เลือกเวลาเตือนเอง และวันนี้จดครบแล้ว → ส่งสรุปสั้นๆ (ให้รู้ว่าเตือนตามเวลาจริง ไม่เงียบหาย)
pub fn summary(th: bool, entries: usize, spent: f64) -> serde_json::Value {
    let spent = spent.round() as i64;
    let (title, body) = if th {
        ("วันนี้จดครบแล้ว เก่งมาก ✨".to_string(), format!("จดไป {entries} รายการ ใช้ไป ฿{spent} — มีอะไรเพิ่มจดต่อได้เลย"))
    } else {
        ("All logged today ✨".to_string(), format!("{entries} entries, ฿{spent} spent — add more anytime"))
    };
    serde_json::json!({ "title": title, "body": body, "url": "/?tab=home" })
}

/// จดแล้วบางส่วน แต่ของประจำยังไม่เห็น
pub fn forgot(th: bool, missing: &[piggy_core::routine::Habit]) -> serde_json::Value {
    let (title, body) = if th {
        ("ลืมจดอะไรไปหรือเปล่า? 🐰".to_string(), format!("ยังไม่เห็น{}ของวันนี้ แตะเดียวจดได้ที่หน้าแรก", items(true, missing)))
    } else {
        ("Forgot one? 🐰".to_string(), format!("No {} yet today — one tap on the home screen logs it", items(false, missing)))
    };
    serde_json::json!({ "title": title, "body": body, "url": "/?tab=home" })
}

#[derive(Debug, Clone)]
pub struct UpcomingBill {
    pub name: String,
    pub amount: f64,
    pub days_away: i64,
}

#[derive(Debug, Clone)]
pub struct DueLoan {
    pub person: String,
    pub amount: f64,
    pub borrow: bool,
    pub days_away: i64,
}

#[derive(Debug, Clone)]
pub struct CashCliffAlert {
    pub title: String,
    pub body: String,
}

/// แนบปุ่มกดลัดบนการแจ้งเตือน ("เปิดดู" และ "คุยต่อ") สำหรับ Service Worker
pub fn with_actions(mut msg: serde_json::Value, ask_url: Option<&str>, th: bool) -> serde_json::Value {
    if let Some(obj) = msg.as_object_mut() {
        let mut actions = vec![serde_json::json!({
            "action": "open",
            "title": if th { "เปิดดู" } else { "Open" }
        })];
        if let Some(ask) = ask_url.filter(|s| s.starts_with('/')) {
            obj.insert("ask_url".into(), serde_json::Value::String(ask.to_string()));
            actions.push(serde_json::json!({
                "action": "ask",
                "title": if th { "💬 คุยต่อ" } else { "💬 Chat" }
            }));
        }
        obj.insert("actions".into(), serde_json::Value::Array(actions));
    }
    msg
}

pub struct PushContext<'a> {
    pub th: bool,
    pub pokemon: bool,
    pub living: piggy_core::discipline::LivingLevel,
    pub name: &'a str,
    pub hour: u32,
    pub logged_today: bool,
    pub no_spend_today: bool,
    pub entries_today: usize,
    pub spent_today: f64,
    pub daily_budget: Option<f64>,
    pub streak_days: u32,
    pub chosen_hour: bool,
    pub missing: &'a [piggy_core::routine::Habit],
    pub upcoming_bill: Option<UpcomingBill>,
    pub due_loan: Option<DueLoan>,
    pub cash_cliff: Option<CashCliffAlert>,
}

/// สร้างแจ้งเตือนแบบรู้สถานการณ์ (เตือนเงินขาดมือล่วงหน้า · ลุงเต่าบิลใกล้ถึง · คุณจิ้งจอกนัดคืน · น้องต่ายลืมจด · โค้ชชิบะ/น้องหมูสรุปวัน)
pub fn compose_smart_push(ctx: &PushContext<'_>) -> Option<serde_json::Value> {
    let th = ctx.th;
    let icon = if ctx.pokemon { "⚡" } else { "🐷" };
    // 0) เตือนเงินขาดมือล่วงหน้า (Cash-Cliff) จาก Proactive Engine — สำคัญสุดเพื่อให้ผู้ใช้ปรับงบก่อนบิลตัด
    if let Some(cc) = &ctx.cash_cliff {
        let ask = if th {
            "/?ask=%E0%B8%8A%E0%B9%88%E0%B8%A7%E0%B8%A2%E0%B8%A7%E0%B8%B2%E0%B8%87%E0%B9%81%E0%B8%9C%E0%B8%99%E0%B8%9B%E0%B8%A3%E0%B8%B1%E0%B8%9A%E0%B8%87%E0%B8%9A%E0%B8%81%E0%B9%88%E0%B8%AD%E0%B8%99%E0%B8%9A%E0%B8%B4%E0%B8%A5%E0%B8%95%E0%B8%B1%E0%B8%94%E0%B8%AB%E0%B8%99%E0%B9%88%E0%B8%AD%E0%B8%A2"
        } else {
            "/?ask=Help+me+adjust+my+budget+before+upcoming+bills"
        };
        return Some(with_actions(
            serde_json::json!({
                "title": format!("⚡ {} {icon}", cc.title),
                "body": cc.body,
                "url": "/?tab=home"
            }),
            Some(ask),
            th,
        ));
    }
    // 1) ลุงเต่าเตือนบิล/รายจ่ายที่วางไว้ (พรุ่งนี้ทั้งวัน หรือเช้าวันนี้ก่อนเที่ยง)
    if let Some(b) = ctx.upcoming_bill.as_ref().filter(|b| b.days_away == 1 || (b.days_away == 0 && ctx.hour <= 12)) {
        let amt = b.amount.round().max(0.0) as i64;
        let em = if ctx.pokemon { "⚡" } else { "🐢" };
        let title = if th {
            if b.days_away == 0 {
                format!("วันนี้มีบิล {} ฿{amt} {em}", b.name)
            } else {
                format!("พรุ่งนี้มีบิล {} ฿{amt} {em}", b.name)
            }
        } else if b.days_away == 0 {
            format!("Bill due today: {} ฿{amt} {em}", b.name)
        } else {
            format!("Bill tomorrow: {} ฿{amt} {em}", b.name)
        };
        let body = match ctx.daily_budget.filter(|d| d.is_finite() && *d > 0.0) {
            Some(bud) => {
                let rem = (bud - ctx.spent_today).max(0.0).round() as i64;
                if th {
                    if ctx.pokemon {
                        format!("กันยอดบิลไว้แล้ว วันนี้เหลืองบใช้ได้ ฿{rem} นะ")
                    } else {
                        format!("ลุงเต่ากันยอดไว้แล้ว วันนี้เหลืองบใช้ได้ ฿{rem} นะ")
                    }
                } else {
                    format!("Already reserved — ฿{rem} left in today's budget.")
                }
            }
            None => {
                if th {
                    "กันยอดไว้ในคำทำนายแล้ว อย่าลืมเช็กยอดก่อนจ่ายนะ".to_string()
                } else {
                    "Already accounted for — double-check before it comes due.".to_string()
                }
            }
        };
        let ask = if th {
            "/?ask=%E0%B8%9A%E0%B8%B4%E0%B8%A5%E0%B8%97%E0%B8%B5%E0%B9%88%E0%B9%83%E0%B8%81%E0%B8%A5%E0%B9%89%E0%B8%96%E0%B8%B6%E0%B8%87%E0%B9%80%E0%B8%87%E0%B8%B4%E0%B8%99%E0%B9%83%E0%B8%99%E0%B8%A1%E0%B8%B7%E0%B8%AD%E0%B8%9E%E0%B8%AD%E0%B8%AA%E0%B8%9A%E0%B8%B2%E0%B8%A2%E0%B9%84%E0%B8%AB%E0%B8%A1"
        } else {
            "/?ask=Will+my+balance+comfortably+cover+my+upcoming+bill"
        };
        return Some(with_actions(
            serde_json::json!({ "title": title, "body": body, "url": "/?tab=recurring" }),
            Some(ask),
            th,
        ));
    }

    // 2) คุณจิ้งจอกเตือนนัดคืนเงินวันนี้/พรุ่งนี้
    if let Some(l) = ctx.due_loan.as_ref().filter(|l| l.days_away == 0 || l.days_away == 1) {
        let amt = l.amount.round().max(0.0) as i64;
        let em = if ctx.pokemon { "⚡" } else { "🦊" };
        let title = match (th, l.borrow, l.days_away == 0) {
            (true, true, true) => format!("วันนี้ครบกำหนดคืน {} ฿{amt} {em}", l.person),
            (true, true, false) => format!("พรุ่งนี้ครบกำหนดคืน {} ฿{amt} {em}", l.person),
            (true, false, true) => format!("วันนี้ {} นัดคืนเงิน ฿{amt} {em}", l.person),
            (true, false, false) => format!("พรุ่งนี้ {} นัดคืนเงิน ฿{amt} {em}", l.person),
            (false, true, true) => format!("Today: pay back {} ฿{amt} {em}", l.person),
            (false, true, false) => format!("Tomorrow: pay back {} ฿{amt} {em}", l.person),
            (false, false, true) => format!("Today: {} owes ฿{amt} {em}", l.person),
            (false, false, false) => format!("Tomorrow: {} owes ฿{amt} {em}", l.person),
        };
        let body = if th {
            if l.borrow {
                "จดคืนในหน้ายืม-คืนเพื่ออัปเดตยอดจริงได้เลย".to_string()
            } else {
                "ถ้าได้คืนแล้ว กดบันทึกในหน้ายืม-คืนได้เลยนะ".to_string()
            }
        } else if l.borrow {
            "Tap to mark it repaid once you settle up.".to_string()
        } else {
            "Tap to record it when they pay you back.".to_string()
        };
        return Some(with_actions(
            serde_json::json!({ "title": title, "body": body, "url": "/?tab=loans" }),
            None,
            th,
        ));
    }

    // โหมดเงียบ (Quiet): ส่งเฉพาะเรื่องด่วน (Cash-Cliff / บิล / หนี้) หรือเวลาที่ผู้ใช้ตั้งเองเท่านั้น
    if ctx.living == piggy_core::discipline::LivingLevel::Quiet && !ctx.chosen_hour {
        return None;
    }

    // 3) ยืนยันว่าวันนี้ไม่ได้ใช้เงิน → ไม่รบกวนเรื่องการจด
    if ctx.no_spend_today {
        return None;
    }

    // 4) จดแล้วบางส่วน แต่ของประจำยังไม่เห็น (น้องต่าย)
    if ctx.logged_today && !ctx.missing.is_empty() {
        let mut v = forgot(th, ctx.missing);
        if let Some(bud) = ctx.daily_budget.filter(|d| d.is_finite() && *d > 0.0) {
            let rem = (bud - ctx.spent_today).round() as i64;
            if rem > 0 {
                if let Some(body) = v.get("body").and_then(|b| b.as_str()).map(String::from) {
                    let extra = if th { format!(" · งบวันนี้เหลือ ฿{rem}") } else { format!(" · ฿{rem} left today") };
                    v["body"] = serde_json::Value::String(format!("{body}{extra}"));
                }
            }
        }
        return Some(with_actions(v, None, th));
    }

    // 5) วันนี้ยังไม่ได้จดเลย (น้องหมู)
    if !ctx.logged_today {
        let mut v = reminder(th, ctx.name, ctx.missing);
        if ctx.pokemon {
            if let Some(t) = v.get("title").and_then(|s| s.as_str()).map(|s| s.replace('🐷', "⚡")) {
                v["title"] = serde_json::Value::String(t);
            }
        }
        if ctx.missing.is_empty() {
            let bud_opt = ctx.daily_budget.filter(|d| d.is_finite() && *d > 0.0).map(|d| d.round() as i64);
            let body = match (th, ctx.streak_days >= 3, bud_opt) {
                (true, true, Some(b)) => format!("สตรีค {s} วันกำลังสวย (งบวันนี้ ฿{b}) — จดสั้นๆ ให้สตรีคไม่ขาดนะ", s = ctx.streak_days),
                (true, true, None) => format!("สตรีค {s} วันกำลังสวย — จดสั้นๆ ไม่ถึงนาทีให้สตรีคไปต่อ!", s = ctx.streak_days),
                (true, false, Some(b)) => format!("งบวันนี้ ฿{b} — ใช้อะไรไปบ้าง จดเก็บไว้เลยนะ"),
                (false, true, Some(b)) => format!("{s}-day streak going strong (฿{b} budget today) — a quick log keeps it alive!", s = ctx.streak_days),
                (false, true, None) => format!("{s}-day streak going strong — a 10-second note keeps it alive!", s = ctx.streak_days),
                (false, false, Some(b)) => format!("Today's budget is ฿{b} — jot down what you spent!"),
                _ => v["body"].as_str().unwrap_or_default().to_string(),
            };
            v["body"] = serde_json::Value::String(body);
        }
        return Some(with_actions(v, None, th));
    }

    // 6) วันนี้จดครบแล้ว
    let ask_wrap = if th {
        "/?ask=%E0%B8%AA%E0%B8%A3%E0%B8%B8%E0%B8%9B%E0%B8%81%E0%B8%B2%E0%B8%A3%E0%B9%83%E0%B8%8A%E0%B9%89%E0%B9%80%E0%B8%87%E0%B8%B4%E0%B8%99%E0%B8%A7%E0%B8%B1%E0%B8%99%E0%B8%99%E0%B8%B5%E0%B9%89%E0%B9%83%E0%B8%AB%E0%B9%89%E0%B8%AB%E0%B8%99%E0%B9%88%E0%B8%AD%E0%B8%A2"
    } else {
        "/?ask=Summarize+my+spending+today"
    };
    if let Some(bud) = ctx.daily_budget.filter(|d| d.is_finite() && *d > 0.0) {
        let spent = ctx.spent_today.max(0.0);
        if spent <= bud + 0.005 && (ctx.chosen_hour || ctx.streak_days >= 3) {
            let s = spent.round() as i64;
            let b = bud.round() as i64;
            let saved = (bud - spent).max(0.0).round() as i64;
            let title = if th {
                if ctx.streak_days >= 2 {
                    format!("อยู่ในงบวันที่ {} แล้ว! 🔥", ctx.streak_days)
                } else {
                    "วันนี้อยู่ในงบ เยี่ยมเลย! 🔥".to_string()
                }
            } else if ctx.streak_days >= 2 {
                format!("{}-day in-budget streak! 🔥", ctx.streak_days)
            } else {
                "Under budget today! 🔥".to_string()
            };
            let body = if th {
                if saved > 0 {
                    if ctx.pokemon {
                        format!("วันนี้ใช้ไป ฿{s} / ฿{b} (เหลืองบ ฿{saved}) คู่หูปรบมือให้เลย! ⚡")
                    } else {
                        format!("วันนี้ใช้ไป ฿{s} / ฿{b} (เหลืองบ ฿{saved}) โค้ชชิบะปรบมือให้!")
                    }
                } else {
                    format!("วันนี้ใช้ไป ฿{s} พอดีงบ ฿{b} เป๊ะ เก่งมาก!")
                }
            } else if saved > 0 {
                format!("Spent ฿{s} / ฿{b} (฿{saved} saved today) — great discipline!")
            } else {
                format!("Spent ฿{s} right on your ฿{b} daily budget!")
            };
            return Some(with_actions(
                serde_json::json!({ "title": title, "body": body, "url": "/?tab=discipline" }),
                Some(ask_wrap),
                th,
            ));
        }
        if ctx.chosen_hour && spent > bud + 0.005 {
            let s = spent.round() as i64;
            let (title, body) = if th {
                (
                    format!("สรุปวันนี้ ({} รายการ) {icon}", ctx.entries_today),
                    format!("วันนี้ใช้ไป ฿{s} เกินงบนิดหน่อย พรุ่งนี้ค่อยเริ่มงบใหม่กันนะ"),
                )
            } else {
                (
                    format!("Today's wrap-up ({} entries) {icon}", ctx.entries_today),
                    format!("Spent ฿{s} today — fresh budget starts tomorrow!"),
                )
            };
            return Some(with_actions(
                serde_json::json!({ "title": title, "body": body, "url": "/?tab=home" }),
                Some(ask_wrap),
                th,
            ));
        }
    }

    if ctx.chosen_hour {
        Some(with_actions(summary(th, ctx.entries_today, ctx.spent_today), Some(ask_wrap), th))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::aead::Aead;

    /// ลองเป็น "เครื่องผู้ใช้": สร้างกุญแจ, ให้เราเข้ารหัส, แล้วถอดรหัสกลับตามสเปกเอง
    #[test]
    fn encrypt_roundtrip() {
        let ua = random_secret();
        let ua_pub = raw_public(&ua.public_key());
        let auth = [7u8; 16];
        let out = encrypt(b"hello piggy", &B64.encode(&ua_pub), &B64.encode(auth)).unwrap();

        let salt = &out[..16];
        assert_eq!(u32::from_be_bytes(out[16..20].try_into().unwrap()), 4096);
        assert_eq!(out[20], 65);
        let as_pub = PublicKey::from_sec1_bytes(&out[21..86]).unwrap();
        let shared = p256::ecdh::diffie_hellman(ua.to_nonzero_scalar(), as_pub.as_affine());
        let mut info = b"WebPush: info\0".to_vec();
        info.extend_from_slice(&ua_pub);
        info.extend_from_slice(&out[21..86]);
        let mut ikm = [0u8; 32];
        Hkdf::<Sha256>::new(Some(&auth), shared.raw_secret_bytes()).expand(&info, &mut ikm).unwrap();
        let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
        let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
        hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
        hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
        let plain = Aes128Gcm::new_from_slice(&cek).unwrap().decrypt(Nonce::from_slice(&nonce), &out[86..]).unwrap();
        assert_eq!(&plain, b"hello piggy\x02");
    }

    #[test]
    fn vapid_jwt_verifies() {
        use p256::ecdsa::signature::Verifier;
        let v = Vapid::from_secret(&random_secret());
        let h = v.header("https://web.push.apple.com/abc/def", 1_000).unwrap();
        let t = h.strip_prefix("vapid t=").unwrap().split(", k=").next().unwrap();
        let parts: Vec<&str> = t.split('.').collect();
        let claims: serde_json::Value = serde_json::from_slice(&B64.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com");
        assert_eq!(claims["exp"], 1_000 + 43_200);
        let sig = Signature::from_slice(&B64.decode(parts[2]).unwrap()).unwrap();
        v.key.verifying_key().verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).unwrap();
        assert!(h.ends_with(&v.public_b64));
    }

    #[test]
    fn endpoint_allowlist_blocks_ssrf() {
        assert!(valid_endpoint("https://fcm.googleapis.com/fcm/send/abc"));
        assert!(valid_endpoint("https://web.push.apple.com/QABCD"));
        assert!(valid_endpoint("https://updates.push.services.mozilla.com/wpush/v2/abc"));
        assert!(valid_endpoint("https://sg2p.notify.windows.com/w/?token=xyz"));

        // Block arbitrary hosts, HTTP, IPs, credentials, custom ports, subdomain spoofing
        assert!(!valid_endpoint("http://fcm.googleapis.com/fcm/send/abc"));
        assert!(!valid_endpoint("https://evil.example.com/hook"));
        assert!(!valid_endpoint("https://169.254.169.254/latest/meta-data"));
        assert!(!valid_endpoint("https://127.0.0.1/admin"));
        assert!(!valid_endpoint("https://fcm.googleapis.com.evil.com/x"));
        assert!(!valid_endpoint("https://user@fcm.googleapis.com/x"));
        assert!(!valid_endpoint("https://fcm.googleapis.com:8443/x"));
        assert!(!valid_endpoint("https://notify.windows.com/x"));
    }

    #[test]
    fn validates_push_crypto_keys() {
        let ua = random_secret();
        let pub_b64 = B64.encode(raw_public(&ua.public_key()));
        let auth_b64 = B64.encode([9u8; 16]);
        assert!(valid_keys(&pub_b64, &auth_b64));
        assert!(!valid_keys("not-a-key", &auth_b64));
        assert!(!valid_keys(&pub_b64, &B64.encode([9u8; 8])));
    }

    fn base_ctx<'a>() -> PushContext<'a> {
        PushContext {
            th: true,
            pokemon: false,
            living: piggy_core::discipline::LivingLevel::Balanced,
            name: "บอล",
            hour: 20,
            logged_today: false,
            no_spend_today: false,
            entries_today: 0,
            spent_today: 0.0,
            daily_budget: Some(300.0),
            streak_days: 4,
            chosen_hour: true,
            missing: &[],
            upcoming_bill: None,
            due_loan: None,
            cash_cliff: None,
        }
    }

    #[test]
    fn compose_smart_push_covers_all_contexts() {
        // 0) เตือนเงินขาดมือล่วงหน้า (Cash-Cliff) สำคัญสุด + มีปุ่ม คุยต่อ
        let mut ctx = base_ctx();
        ctx.cash_cliff = Some(CashCliffAlert {
            title: "ระวังเงินขาดมืออีก 3 วัน".into(),
            body: "มีโอกาสขาดมือราว ฿1,200".into(),
        });
        let v = compose_smart_push(&ctx).unwrap();
        assert!(v["title"].as_str().unwrap().contains("ขาดมือ"));
        assert_eq!(v["url"], "/?tab=home");
        assert!(v["ask_url"].as_str().unwrap().starts_with("/?ask="));
        assert_eq!(v["actions"].as_array().unwrap().len(), 2);

        // 1) บิลพรุ่งนี้ (ลุงเต่า) แม้กดไม่ใช้เงินก็ยังเตือนสำคัญ
        let mut ctx = base_ctx();
        ctx.no_spend_today = true;
        ctx.spent_today = 120.0;
        ctx.upcoming_bill = Some(UpcomingBill { name: "ค่าหอ".into(), amount: 4500.0, days_away: 1 });
        let v = compose_smart_push(&ctx).unwrap();
        assert!(v["title"].as_str().unwrap().contains("4500"));
        assert!(v["body"].as_str().unwrap().contains("180"));
        assert_eq!(v["url"], "/?tab=recurring");

        // 2) นัดคืนหนี้วันนี้ (คุณจิ้งจอก)
        let mut ctx = base_ctx();
        ctx.th = false;
        ctx.due_loan = Some(DueLoan { person: "Mint".into(), amount: 500.0, borrow: false, days_away: 0 });
        let v = compose_smart_push(&ctx).unwrap();
        assert!(v["title"].as_str().unwrap().contains("Mint"));
        assert_eq!(v["url"], "/?tab=loans");

        // 3) ยืนยันไม่ใช้เงิน & ไม่มีบิล/หนี้ → ไม่รบกวน
        let mut ctx = base_ctx();
        ctx.no_spend_today = true;
        assert!(compose_smart_push(&ctx).is_none());

        // 3b) โหมดเงียบ (Quiet) เมื่อไม่ได้ตั้งชั่วโมงเอง → ข้ามการทักทั่วไป แต่ยังเตือนบิลได้
        let mut ctx = base_ctx();
        ctx.living = piggy_core::discipline::LivingLevel::Quiet;
        ctx.chosen_hour = false;
        assert!(compose_smart_push(&ctx).is_none());

        // 4) ยังไม่จด + สตรีค + งบวันนี้ (รองรับธีม Pokémon)
        let mut ctx = base_ctx();
        ctx.pokemon = true;
        let v = compose_smart_push(&ctx).unwrap();
        assert!(v["title"].as_str().unwrap().contains("⚡"));
        assert!(v["body"].as_str().unwrap().contains("4 วัน"));
        assert!(v["body"].as_str().unwrap().contains("300"));

        // 5) จดครบ & อยู่ในงบ (โค้ชชิบะ)
        let mut ctx = base_ctx();
        ctx.logged_today = true;
        ctx.entries_today = 3;
        ctx.spent_today = 190.0;
        let v = compose_smart_push(&ctx).unwrap();
        assert!(v["body"].as_str().unwrap().contains("190"));
        assert!(v["body"].as_str().unwrap().contains("110"));
        assert_eq!(v["url"], "/?tab=discipline");

        // 6) จดครบ & เกินงบ → สรุปแบบไม่ซ้ำเติม
        let mut ctx = base_ctx();
        ctx.logged_today = true;
        ctx.entries_today = 2;
        ctx.spent_today = 350.0;
        let v = compose_smart_push(&ctx).unwrap();
        assert!(v["body"].as_str().unwrap().contains("350"));
        assert_eq!(v["url"], "/?tab=home");
    }
}
