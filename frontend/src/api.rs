//! คุยกับ Worker (/api/*) และ Supabase Auth (ล็อกอิน Google แบบ PKCE)
//!
//! ขั้นตอนล็อกอิน (OAuth 2.0 Authorization Code + PKCE S256):
//! 1. กดปุ่ม → สร้าง code_verifier (เก็บชั่วคราวใน sessionStorage) + code_challenge (SHA-256)
//!    แล้วไปที่ {SUPABASE}/auth/v1/authorize?provider=google&code_challenge=...&code_challenge_method=s256
//! 2. Google ถามบัญชี → Supabase ส่งกลับมาที่หน้าเว็บเรา พร้อม ?code=...
//! 3. นำ code + code_verifier ไปแลก token ที่ /auth/v1/token?grant_type=pkce (กัน Login CSRF / Session Fixation)
//! 4. access_token หมดอายุทุก ~1 ชม. → ใช้ refresh_token ขอใหม่อัตโนมัติ

use crate::state::{AppState, Phase};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use gloo_net::http::{Request, RequestBuilder};
use gloo_storage::{LocalStorage, SessionStorage, Storage};
use leptos::prelude::*;
use piggy_core::model::{LoanEdit, LoanUpdate, ReceiptGuess, RecurringUpdate};
use piggy_core::{Loan, NewLoan, NewRecurring, NewTx, Profile, Recurring, Tx};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SESSION_KEY: &str = "piggynote.session";
const CACHE_KEY: &str = "piggynote.cache";
const CONFIG_KEY: &str = "piggynote.config";
const QUEUE_KEY: &str = "piggynote.queue";
const PAYEE_QUEUE_KEY: &str = "piggynote.payee_queue";
const BRAIN_KEY: &str = "piggynote.brain";
const AVATAR_KEY: &str = "piggynote.avatar";
/// ฟีด Living AI ในเครื่อง (แสดงทันทีตอนเปิดแอป + ใช้ตอนออฟไลน์)
const FEED_KEY: &str = "piggynote.feed";
const FEED_PULSE_SLOT_KEY: &str = "piggynote.feed_slot";
/// สัปดาห์ที่ขอให้เซิร์ฟเวอร์สรุปล่าสุด + เวลาที่ขอ (กันขอซ้ำทุกครั้งที่เปิดแอปตอน AI ล่ม)
const BRAIN_ASKED_KEY: &str = "piggynote.brain_asked";
/// PKCE verifier ชั่วคราวสำหรับรอบล็อกอินปัจจุบัน (เก็บใน sessionStorage, ใช้ครั้งเดียวแล้วลบ, หมดอายุใน 10 นาที)
const PKCE_KEY: &str = "piggynote.pkce";
const PKCE_TTL_MS: f64 = 10.0 * 60_000.0;

#[derive(Deserialize, Serialize)]
struct PkceState {
    verifier: String,
    expires_at: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Config {
    pub supabase_url: String,
    pub supabase_anon_key: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    /// หมดอายุเมื่อไหร่ (มิลลิวินาที แบบ Date.now())
    pub expires_at: f64,
    pub email: Option<String>,
}

/// ข้อมูลที่เก็บสำรองในเครื่อง เปิดแอปครั้งต่อไปจะเห็นทันทีไม่ต้องรอเน็ต
#[derive(Deserialize, Serialize)]
pub struct Cache {
    pub profile: Option<Profile>,
    pub txs: Vec<Tx>,
    #[serde(default)]
    pub recurring: Vec<Recurring>,
    #[serde(default)]
    pub loans: Vec<Loan>,
}

fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// RAII guard รีเซ็ต Cell<bool> กลับเป็น false เสมอแม้เกิด panic หรือ return ก่อนจบ
struct FlagGuard(&'static std::thread::LocalKey<std::cell::Cell<bool>>);
impl Drop for FlagGuard {
    fn drop(&mut self) {
        self.0.with(|f| f.set(false));
    }
}

/// ส่งคำขอ HTTP พร้อม AbortController timeout กันเน็ตค้าง (zombie connection บนมือถือ)
async fn send_with_timeout(b: RequestBuilder, body: Option<&str>, timeout_ms: i32) -> Result<gloo_net::http::Response, String> {
    use wasm_bindgen::JsCast;
    let ctrl = web_sys::AbortController::new().ok();
    let b = if let Some(ref c) = ctrl { b.abort_signal(Some(&c.signal())) } else { b };
    let req = match body {
        Some(text) => b.body(text.to_string()),
        None => b.build(),
    }
    .map_err(|e| e.to_string())?;

    let mut timer: Option<(i32, wasm_bindgen::closure::Closure<dyn FnMut()>)> = None;
    if let (Some(c), Some(w)) = (ctrl.clone(), web_sys::window()) {
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            c.abort();
        });
        if let Ok(id) = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), timeout_ms) {
            timer = Some((id, cb));
        }
    }

    let res = req.send().await.map_err(|_| "offline".to_string());
    if let (Some((id, _cb)), Some(w)) = (timer, web_sys::window()) {
        w.clear_timeout_with_handle(id);
    }
    res
}

fn timeout_for_path(path: &str) -> i32 {
    if path.starts_with("/api/ask/")
        || path.starts_with("/api/receipts/")
        || path.starts_with("/api/ai/")
        || path.starts_with("/api/brain/refresh")
        || path.starts_with("/api/agent/pulse")
    {
        45_000
    } else {
        15_000
    }
}

/// บันทึกคีย์สำคัญ (session / คิวออฟไลน์): ถ้า localStorage เต็ม ให้ล้างแคชที่ไม่จำเป็นแล้วลองใหม่ 1 ครั้ง
fn set_critical_storage<T: Serialize + ?Sized>(key: &str, value: &T) {
    if LocalStorage::set(key, value).is_ok() {
        return;
    }
    for expendable in [BRAIN_KEY, AVATAR_KEY, FEED_KEY, FEED_PULSE_SLOT_KEY, "piggynote.lines", "piggynote.stories", BRAIN_ASKED_KEY] {
        LocalStorage::delete(expendable);
    }
    let _ = LocalStorage::set(key, value);
}

pub(crate) fn session_gen() -> u64 {
    SESSION_GEN.with(std::cell::Cell::get)
}

/// คำนวณ PKCE S256 code_challenge = BASE64URL(SHA256(verifier)) ตาม RFC 7636
fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// สร้างคู่ (code_verifier, code_challenge) แบบสุ่ม 256-bit
fn pkce_pair() -> Option<(String, String)> {
    let mut raw = [0u8; 32];
    getrandom::getrandom(&mut raw).ok()?;
    let verifier = URL_SAFE_NO_PAD.encode(raw);
    let challenge = pkce_challenge(&verifier);
    Some((verifier, challenge))
}

/// ดึงพารามิเตอร์ ?code=... จาก query string หลังกลับจาก OAuth
fn extract_query_code(search: &str) -> Option<String> {
    let q = search.strip_prefix('?')?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "code" && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// คีย์การตั้งค่าหน้าตาแอปที่ไม่มีข้อมูลส่วนตัว (อนุญาตให้คงไว้หลังออกจากระบบ/สลับบัญชี)
fn is_ui_pref_key(k: &str) -> bool {
    matches!(
        k,
        "piggynote.theme"
            | "piggynote.ui_scale"
            | "piggynote.lang"
            | "piggynote.font"
            | "piggynote.font_en"
            | "piggynote.config"
            | "piggynote.film_seen"
            | "piggynote.sky"
            | "piggynote.chat_bg"
            | "piggynote.hide"
            | "piggynote.poke_anim_mode"
            | "piggynote.poke_seed"
    )
}

/// โหลดค่า Supabase จาก Worker — ถ้าไม่มีเน็ต ใช้ค่าที่จำไว้ครั้งก่อน (เปิดแอปออฟไลน์ได้)
pub async fn load_config() -> Result<Config, String> {
    let fresh = async {
        let r = send_with_timeout(Request::get("/api/config"), None, 10_000).await?;
        if !r.ok() {
            return Err(format!("config {}", r.status()));
        }
        r.json::<Config>().await.map_err(|e| e.to_string())
    };
    match fresh.await {
        Ok(c) => {
            let _ = LocalStorage::set(CONFIG_KEY, &c);
            Ok(c)
        }
        Err(e) => LocalStorage::get(CONFIG_KEY).map_err(|_| e),
    }
}

/// ลิงก์ไปหน้าเลือกบัญชี Google (ผ่าน Supabase แบบ PKCE S256)
pub fn login_url(cfg: &Config) -> String {
    let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
    let back = js_sys::encode_uri_component(&format!("{origin}/"));
    if let Some((verifier, challenge)) = pkce_pair() {
        let _ = SessionStorage::set(PKCE_KEY, &PkceState { verifier, expires_at: now_ms() + PKCE_TTL_MS });
        format!(
            "{}/auth/v1/authorize?provider=google&redirect_to={back}&code_challenge={challenge}&code_challenge_method=s256",
            cfg.supabase_url
        )
    } else {
        format!("{}/auth/v1/authorize?provider=google&redirect_to={back}", cfg.supabase_url)
    }
}

/// หลังล็อกอิน Google/Supabase ส่ง ?code=... กลับมา → แลกเป็น token ด้วย PKCE verifier ใน sessionStorage
/// ปฏิเสธ #access_token=... จาก URL fragment (กัน Login CSRF / Session Fixation) และล้างแถบที่อยู่ทันที
pub async fn take_session_from_url(cfg: &Config) -> Option<Session> {
    let win = web_sys::window()?;
    // ปฏิเสธและล้าง fragment เก่าที่มี token ทันที (ไม่รับ Implicit Grant จาก URL)
    if let Ok(hash) = win.location().hash() {
        if hash.contains("access_token=") || hash.contains("refresh_token=") {
            if let Ok(h) = win.history() {
                let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("/"));
            }
            return None;
        }
    }
    let search = win.location().search().ok()?;
    let raw_code = extract_query_code(&search)?;
    let code = js_sys::decode_uri_component(&raw_code).ok()?.as_string()?;
    // ลบ ?code=... ออกจากแถบที่อยู่ทันที ไม่ให้ติดประวัติหรือยิงซ้ำเมื่อรีเฟรช
    if let Ok(h) = win.history() {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("/"));
    }
    let pkce: Option<PkceState> = SessionStorage::get(PKCE_KEY).ok();
    SessionStorage::delete(PKCE_KEY);
    let pkce = pkce.filter(|p| now_ms() <= p.expires_at && !p.verifier.is_empty())?;
    let url = format!("{}/auth/v1/token?grant_type=pkce", cfg.supabase_url);
    let r = Request::post(&url)
        .header("apikey", &cfg.supabase_anon_key)
        .json(&serde_json::json!({ "auth_code": code, "code_verifier": pkce.verifier }))
        .ok()?
        .send()
        .await
        .ok()?;
    if !r.ok() {
        return None;
    }
    let t: TokenResponse = r.json().await.ok()?;
    let email = piggy_core::jwt::claims(&t.access_token).and_then(|c| c.email);
    Some(Session {
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        expires_at: now_ms() + t.expires_in * 1000.0,
        email,
    })
}

pub fn load_session() -> Option<Session> {
    LocalStorage::get(SESSION_KEY).ok()
}
pub fn save_session(s: &Session) {
    set_critical_storage(SESSION_KEY, s);
}

fn clear_user_data(keep_session: bool) {
    let raw = LocalStorage::raw();
    let keys: Vec<String> = (0..raw.length().unwrap_or(0))
        .filter_map(|i| raw.key(i).ok().flatten())
        .filter(|k| k.starts_with("piggynote.") && !is_ui_pref_key(k) && !(keep_session && k == SESSION_KEY))
        .collect();
    for k in keys {
        LocalStorage::delete(&k);
    }
    if !keep_session {
        SessionStorage::delete(PKCE_KEY);
        SESSION_GEN.with(|g| g.set(g.get().wrapping_add(1)));
        PUSH_KEY.with(|c| *c.borrow_mut() = None);
    }
    BRAIN_ASKED.with(|a| a.set(None));
    crate::lines::clear();
    crate::smart::reset();
}

/// ล้างข้อมูลส่วนตัวทั้งหมดในเครื่อง (ใช้ตอนออกจากระบบ / สลับบัญชี) คงไว้เฉพาะการตั้งค่าหน้าตาแอป
pub fn clear_local() {
    clear_user_data(false);
}

/// ล้างแคชข้อมูลส่วนตัวทั้งหมดแต่คง session ไว้ (ใช้หลังผู้ใช้กด "ลบข้อมูลทั้งหมด")
pub fn clear_user_data_keep_session() {
    clear_user_data(true);
}

pub fn load_cache() -> Option<Cache> {
    LocalStorage::get(CACHE_KEY).ok()
}
pub fn save_cache(profile: &Option<Profile>, txs: &[Tx], recurring: &[Recurring], loans: &[Loan]) {
    let _ = LocalStorage::set(
        CACHE_KEY,
        Cache { profile: profile.clone(), txs: txs.to_vec(), recurring: recurring.to_vec(), loans: loans.to_vec() },
    );
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: f64,
}

/// ขอ access_token ใหม่ด้วย refresh_token
async fn refresh(cfg: &Config, s: &Session) -> Result<Session, String> {
    let url = format!("{}/auth/v1/token?grant_type=refresh_token", cfg.supabase_url);
    let payload = serde_json::json!({ "refresh_token": s.refresh_token }).to_string();
    let req = Request::post(&url)
        .header("apikey", &cfg.supabase_anon_key)
        .header("Content-Type", "application/json");
    let r = send_with_timeout(req, Some(&payload), 15_000).await?; // เน็ตหลุด/หมดเวลา ≠ ต้องล็อกอินใหม่
    if !r.ok() {
        // 400/401/403 = refresh_token ใช้ไม่ได้แล้วจริงๆ (ถูกเพิกถอน/หมดอายุ) → ต้องล็อกอินใหม่
        // อย่างอื่น (429 ถูกจำกัดความถี่, 5xx Supabase ล่ม) = ชั่วคราว → เก็บการล็อกอินไว้ ลองใหม่ทีหลัง
        return Err(if matches!(r.status(), 400 | 401 | 403) { "refresh failed" } else { "busy" }.into());
    }
    let t: TokenResponse = r.json().await.map_err(|e| e.to_string())?;
    Ok(Session {
        email: piggy_core::jwt::claims(&t.access_token).and_then(|c| c.email).or_else(|| s.email.clone()),
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        expires_at: now_ms() + t.expires_in * 1000.0,
    })
}

thread_local! {
    /// เลขรุ่นของ session — เพิ่มขึ้นทุกครั้งที่ออกจากระบบ/ล้างเครื่อง กันคำขอ refresh/reload ที่ค้างอยู่คืนชีพ session เก่า
    static SESSION_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static SYNCING_PAYEES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// กำลังต่ออายุ token อยู่ไหม (กันสองคำขอต่ออายุพร้อมกันด้วย refresh_token ตัวเดียวกัน
    /// ซึ่ง Supabase อาจมองว่าถูกขโมยแล้วตัดการล็อกอินทิ้ง)
    static REFRESHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// กำลังโหลดข้อมูลใหม่อยู่ไหม (กันโหลดซ้อน และกันส่งรายการออฟไลน์ซ้ำสองรอบ)
    static RELOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

async fn sleep_ms(ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

/// ต่ออายุ token แบบ "ทีละคำขอ": ถ้ามีคนกำลังต่ออยู่ รอแล้วใช้ผลของเขา
/// ถ้าต่อไม่สำเร็จ แต่ session ในเครื่องถูกอัปเดตไปแล้ว (อีกคำขอต่อให้แล้ว) ก็ใช้ตัวนั้น
async fn refresh_once(st: AppState, cfg: &Config, used: &Session) -> Result<Session, String> {
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    for _ in 0..160 {
        if !REFRESHING.with(|r| r.get()) {
            break;
        }
        sleep_ms(100).await;
    }
    if SESSION_GEN.with(std::cell::Cell::get) != gen || st.phase.get_untracked() == Phase::LoggedOut {
        return Err("not signed in".into());
    }
    if REFRESHING.with(|r| r.get()) {
        return Err("busy".into());
    }
    if let Some(cur) = load_session().filter(|c| c.refresh_token != used.refresh_token) {
        st.session.set(Some(cur.clone()));
        return Ok(cur);
    }
    REFRESHING.with(|r| r.set(true));
    let _guard = FlagGuard(&REFRESHING);
    let result = refresh(cfg, used).await;
    drop(_guard);
    if SESSION_GEN.with(std::cell::Cell::get) != gen || st.phase.get_untracked() == Phase::LoggedOut {
        return Err("not signed in".into());
    }
    match result {
        Ok(s) => {
            save_session(&s);
            st.session.set(Some(s.clone()));
            Ok(s)
        }
        Err(e) => match load_session().filter(|c| c.refresh_token != used.refresh_token) {
            Some(cur) => {
                st.session.set(Some(cur.clone()));
                Ok(cur)
            }
            None => Err(e),
        },
    }
}

/// ออกจากระบบ: ไปหน้าล็อกอินทันที + ลบข้อมูลในเครื่อง แล้วค่อยแจ้ง Supabase เบื้องหลัง (เน็ตช้า/ไม่มีก็ไม่ต้องรอ)
///
/// ลำดับสำคัญ: เปลี่ยนหน้าก่อน → หน้าหลักถูกรื้อครั้งเดียว ไม่ต้องคำนวณสมอง/ตัวละครใหม่ทุกครั้งที่ล้างข้อมูลแต่ละชิ้น
pub async fn logout(st: AppState) {
    let (cfg, session) = (st.config.get_untracked(), st.session.get_untracked());
    if session.is_none() && st.phase.get_untracked() == Phase::LoggedOut {
        return; // กดซ้ำ / ออกไปแล้ว
    }
    st.phase.set(Phase::LoggedOut);
    clear_local();
    st.session.set(None);
    st.avatar.set(None);
    st.weeks.set(Vec::new());
    st.feed.set(Vec::new());
    st.ask_prefill.set(None);
    st.pending.set(0);
    st.profile.set(None);
    st.txs.set(Vec::new());
    st.recurring.set(Vec::new());
    st.loans.set(Vec::new());
    st.owned_themes.set(Vec::new());
    st.set_pack(crate::pack::ThemePack::Classic);
    if let Some(ep) = crate::bridge::push_disable().await {
        if let Some(ref s) = session {
            let body = serde_json::json!({ "endpoint": ep }).to_string();
            let _ = send_with_timeout(
                Request::post("/api/push/unsubscribe")
                    .header("Authorization", &format!("Bearer {}", s.access_token))
                    .header("Content-Type", "application/json"),
                Some(&body),
                5_000,
            )
            .await;
        }
    }
    if let (Some(cfg), Some(s)) = (cfg, session) {
        // scope=local = ออกจากระบบเฉพาะเครื่องนี้ (ค่าเริ่มต้นของ Supabase คือ global
        // ซึ่งเตะทุกเครื่องที่ล็อกอินบัญชีเดียวกันออกหมด เช่น กดออกบนคอม แล้ว iPad ก็หลุดตาม)
        let _ = Request::post(&format!("{}/auth/v1/logout?scope=local", cfg.supabase_url))
            .header("apikey", &cfg.supabase_anon_key)
            .header("Authorization", &format!("Bearer {}", s.access_token))
            .send()
            .await;
    }
}

#[derive(Clone, Copy)]
enum M {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// ส่งคำขอพร้อม token + extra headers — คืน (status, raw_body) หลังจัดการ 401 refresh อัตโนมัติ
async fn authed_raw(st: AppState, m: M, path: &str, body: Option<String>, headers: &[(&str, &str)]) -> Result<(u16, String), String> {
    let cfg = st.config.get_untracked().ok_or("no config")?;
    let mut session = st.session.get_untracked().ok_or("not signed in")?;

    // ต่ออายุล่วงหน้าถ้าจะหมดใน 1 นาที
    if session.expires_at < now_ms() + 60_000.0 {
        if let Ok(s) = refresh_once(st, &cfg, &session).await {
            session = s;
        }
    }

    for attempt in 0..2 {
        let mut b: RequestBuilder = match m {
            M::Get => Request::get(path),
            M::Post => Request::post(path),
            M::Put => Request::put(path),
            M::Patch => Request::patch(path),
            M::Delete => Request::delete(path),
        }
        .header("Authorization", &format!("Bearer {}", session.access_token))
        .header("Content-Type", "application/json");
        for (k, v) in headers {
            b = b.header(k, v);
        }
        let r = send_with_timeout(b, body.as_deref(), timeout_for_path(path)).await?;
        if r.status() == 401 && attempt == 0 {
            match refresh_once(st, &cfg, &session).await {
                Ok(s) => {
                    session = s;
                    continue;
                }
                // เน็ตหลุด / เซิร์ฟเวอร์ล่มชั่วคราว ≠ ต้องล็อกอินใหม่
                Err(e) if e == "offline" || e == "busy" => return Err(e),
                Err(_) => break,
            }
        }
        let status = r.status();
        let text = r.text().await.map_err(|e| e.to_string())?;
        return Ok((status, text));
    }
    // ต่ออายุไม่ได้ → ให้ล็อกอินใหม่
    logout(st).await;
    Err("session expired".into())
}

fn parse_api_error(status: u16, text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(String::from))
        .unwrap_or_else(|| format!("HTTP {status}"))
}

/// ส่งคำขอพร้อม token — ถ้าเจอ 401 จะต่ออายุ token แล้วลองใหม่ 1 ครั้ง
async fn authed(st: AppState, m: M, path: &str, body: Option<String>) -> Result<String, String> {
    let (status, text) = authed_raw(st, m, path, body, &[]).await?;
    if (200..300).contains(&status) {
        Ok(text)
    } else {
        Err(parse_api_error(status, &text))
    }
}

/// เรียก API แล้วแปลงผลเป็น type ที่ต้องการ
async fn call<T: serde::de::DeserializeOwned>(st: AppState, m: M, path: &str, body: Option<String>) -> Result<T, String> {
    let t = authed(st, m, path, body).await?;
    serde_json::from_str(&t).map_err(|e| e.to_string())
}

fn to_json<T: Serialize>(v: &T) -> Result<Option<String>, String> {
    serde_json::to_string(v).map(Some).map_err(|e| e.to_string())
}

pub async fn fetch_profile(st: AppState) -> Result<Option<Profile>, String> {
    call(st, M::Get, "/api/profile", None).await
}

enum SaveProfileOutcome {
    Saved(Profile),
    Conflict(Option<Profile>),
}

async fn put_profile_checked(st: AppState, p: &Profile) -> Result<SaveProfileOutcome, String> {
    let hdr_val = p.updated_at.clone();
    let hdrs: Vec<(&str, &str)> = hdr_val.as_deref().map(|ts| vec![("If-Match", ts)]).unwrap_or_default();
    let (status, text) = authed_raw(st, M::Put, "/api/profile", to_json(p)?, &hdrs).await?;
    if (200..300).contains(&status) {
        let saved: Profile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        return Ok(SaveProfileOutcome::Saved(saved));
    }
    if status == 409 {
        let current = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("current").cloned())
            .and_then(|c| serde_json::from_value::<Profile>(c).ok());
        return Ok(SaveProfileOutcome::Conflict(current));
    }
    Err(parse_api_error(status, &text))
}

pub async fn save_profile(st: AppState, p: &Profile) -> Result<Profile, String> {
    match put_profile_checked(st, p).await? {
        SaveProfileOutcome::Saved(saved) => Ok(saved),
        SaveProfileOutcome::Conflict(current) => {
            if let Some(fresh) = current {
                st.profile.set(Some(fresh));
                st.persist_cache();
            }
            let l = st.lang.get_untracked();
            Err(crate::i18n::tr(
                l,
                "อีกเครื่องเพิ่งแก้ไขข้อมูลนี้ไป — โหลดค่าล่าสุดมาให้แล้ว ลองกดบันทึกอีกครั้งนะ",
                "Another device updated your profile — refreshed with the latest version, please save again",
            )
            .into())
        }
    }
}

/// บันทึกการเปลี่ยนโปรไฟล์แบบ merge อัตโนมัติถ้าเจอ 409 Conflict (กัน 2 เครื่องเขียนทับกัน)
/// คืน (ค่าก่อนแก้, ค่าที่เซิร์ฟเวอร์บันทึกแล้ว)
pub async fn save_profile_merged(
    st: AppState,
    mut change: impl FnMut(&mut Profile),
) -> Result<(Profile, Profile), String> {
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    let before = st.profile.get_untracked().unwrap_or_default();
    let mut candidate = before.clone();
    change(&mut candidate);
    piggy_core::discipline::validate(&candidate.discipline)?;
    match put_profile_checked(st, &candidate).await? {
        SaveProfileOutcome::Saved(saved) => Ok((before, saved)),
        SaveProfileOutcome::Conflict(current) => {
            if SESSION_GEN.with(std::cell::Cell::get) != gen {
                return Err("session expired".into());
            }
            let fresh = match current {
                Some(p) => p,
                None => fetch_profile(st).await?.unwrap_or_default(),
            };
            let mut merged = fresh.clone();
            change(&mut merged);
            piggy_core::discipline::validate(&merged.discipline)?;
            match put_profile_checked(st, &merged).await? {
                SaveProfileOutcome::Saved(saved) => Ok((fresh, saved)),
                SaveProfileOutcome::Conflict(latest) => {
                    if let Some(p) = latest {
                        st.profile.set(Some(p));
                        st.persist_cache();
                    }
                    let l = st.lang.get_untracked();
                    Err(crate::i18n::tr(
                        l,
                        "ข้อมูลมีการแก้พร้อมกันจากอีกเครื่อง ลองใหม่อีกครั้งนะ",
                        "Profile was updated on another device — please try again",
                    )
                    .into())
                }
            }
        }
    }
}

pub async fn fetch_txs(st: AppState) -> Result<Vec<Tx>, String> {
    call(st, M::Get, "/api/transactions", None).await
}
pub async fn add_tx(st: AppState, tx: &NewTx) -> Result<Tx, String> {
    call(st, M::Post, "/api/transactions", to_json(tx)?).await
}
pub async fn add_tx_with_key(st: AppState, tx: &NewTx, idempotency_key: &str) -> Result<Tx, String> {
    let (status, text) = authed_raw(st, M::Post, "/api/transactions", to_json(tx)?, &[("Idempotency-Key", idempotency_key)]).await?;
    if (200..300).contains(&status) {
        serde_json::from_str(&text).map_err(|e| e.to_string())
    } else {
        Err(parse_api_error(status, &text))
    }
}
/// แก้ไขรายการ — รายการที่ยังรอส่ง (จดตอนไม่มีเน็ต) แก้ในคิวในเครื่อง
pub async fn update_tx(st: AppState, id: &str, tx: &NewTx) -> Result<Tx, String> {
    if id.starts_with(LOCAL_PREFIX) {
        let mut q = queued_entries();
        let item = &mut q.iter_mut().find(|entry| entry.tx.id == id).ok_or_else(|| "not found".to_string())?.tx;
        item.kind = tx.kind;
        item.amount = (tx.amount * 100.0).round() / 100.0;
        item.category = tx.category.clone();
        item.note = tx.note.clone();
        item.date = tx.date;
        let out = item.clone();
        save_queue(&q);
        return Ok(out);
    }
    call(st, M::Patch, &format!("/api/transactions/{id}"), to_json(tx)?).await
}

pub async fn delete_tx(st: AppState, id: &str) -> Result<(), String> {
    // รายการที่ยังรอส่ง (จดตอนไม่มีเน็ต) → ลบจากคิวในเครื่องอย่างเดียว
    if id.starts_with(LOCAL_PREFIX) {
        let mut q = queued_entries();
        q.retain(|entry| entry.tx.id != id);
        save_queue(&q);
        st.pending.set(q.len());
        return Ok(());
    }
    authed(st, M::Delete, &format!("/api/transactions/{id}"), None).await.map(|_| ())
}

// ───────────────────────── จดตอนไม่มีเน็ต ─────────────────────────
//
// จดแล้วส่งไม่ได้เพราะไม่มีเน็ต → เก็บรายการไว้ในเครื่อง (localStorage) พร้อม id ชั่วคราว "local-..."
// และ client_key (Idempotency-Key) — พอเน็ตกลับมาค่อยส่งซ้ำด้วยคีย์เดิม กันรายการเบิ้ลบนเซิร์ฟเวอร์

const LOCAL_PREFIX: &str = "local-";

/// ข้อมูลจากสลิปที่ผูกมากับรายการ (ใช้จำผู้รับ + ลายนิ้วมือบัญชี + กันจดซ้ำด้วยเลขที่รายการ)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlipMeta {
    pub payee: Option<String>,
    pub account: Option<String>,
    pub reference: Option<String>,
}

impl SlipMeta {
    pub fn has_payee_info(&self) -> bool {
        self.payee.as_deref().is_some_and(|s| !s.trim().is_empty())
            || self.account.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}

#[derive(Deserialize, Serialize)]
struct QueuedTx {
    #[serde(flatten)]
    tx: Tx,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slip_payee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slip_account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_key: Option<String>,
}

fn new_client_key() -> String {
    format!("tx-{}-{}", now_ms() as u64, (js_sys::Math::random() * 1_000_000.0) as u32)
}

pub fn load_queue() -> Vec<Tx> {
    queued_entries().into_iter().map(|entry| entry.tx).collect()
}
fn queued_entries() -> Vec<QueuedTx> {
    LocalStorage::get(QUEUE_KEY).unwrap_or_default()
}
fn save_queue(q: &[QueuedTx]) {
    if q.is_empty() {
        LocalStorage::delete(QUEUE_KEY);
    } else {
        set_critical_storage(QUEUE_KEY, q);
    }
}

/// จดรายการ: ส่งขึ้นเซิร์ฟเวอร์ — ถ้าไม่มีเน็ต เก็บไว้ในเครื่องก่อน
/// คืน (รายการ, เก็บไว้ในเครื่องหรือเปล่า)
pub async fn add_tx_or_queue(st: AppState, tx: &NewTx) -> Result<(Tx, bool), String> {
    add_tx_with_slip(st, tx, None).await
}

/// จดรายการจากสลิปพร้อมผูกชื่อผู้รับ + ลายนิ้วมือเลขบัญชี + เลขที่อ้างอิงสลิป (เป็น Idempotency-Key กันจดซ้ำระดับฐานข้อมูล)
pub async fn add_tx_with_slip(st: AppState, tx: &NewTx, slip: Option<SlipMeta>) -> Result<(Tx, bool), String> {
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    let slip_payee = slip.as_ref().and_then(|s| s.payee.clone());
    let slip_account = slip.as_ref().and_then(|s| s.account.clone());
    let client_key = slip
        .as_ref()
        .and_then(|s| s.reference.as_deref())
        .and_then(piggy_core::plan::slip_source_key)
        .unwrap_or_else(new_client_key);
    // ถ้ามีรายการรอส่งค้างอยู่ ลองส่งคิวก่อน (กรณีเน็ตกลับมาแล้วจะได้ไม่ต้องค้างออฟไลน์)
    if !queued_entries().is_empty() {
        flush_queue(st).await;
        if SESSION_GEN.with(std::cell::Cell::get) != gen {
            return Err("session expired".into());
        }
    }
    if queued_entries().is_empty() {
        let result = add_tx_with_key(st, tx, &client_key).await;
        if SESSION_GEN.with(std::cell::Cell::get) != gen {
            return Err("session expired".into());
        }
        match result {
            Ok(t) => {
                stage_payee(slip_payee.as_deref(), slip_account.as_deref(), &t.id);
                record_local_tx_reaction(st, &t);
                return Ok((t, false));
            }
            Err(e) if e != "offline" => return Err(e),
            Err(_) => {}
        }
    }
    let local = Tx {
        id: format!("{LOCAL_PREFIX}{}{}", now_ms() as u64, (js_sys::Math::random() * 1000.0) as u32),
        kind: tx.kind,
        amount: (tx.amount * 100.0).round() / 100.0,
        category: tx.category.clone(),
        note: tx.note.clone(),
        date: tx.date,
        created_at: js_sys::Date::new_0().to_iso_string().as_string(),
        source_key: client_key.starts_with("slip-").then(|| format!("client:{client_key}")),
    };
    let mut q = queued_entries();
    q.push(QueuedTx { tx: local.clone(), slip_payee, slip_account, client_key: Some(client_key) });
    save_queue(&q);
    st.pending.set(q.len());
    st.offline.set(true);
    record_local_tx_reaction(st, &local);
    Ok((local, true))
}

/// แยกความผิดพลาดชั่วคราว (ต้องเก็บรายการไว้ในคิวลองส่งใหม่) ออกจากข้อมูลผิดถาวร (400)
fn should_retry_queue_err(err: &str) -> bool {
    let e = err.trim().to_ascii_lowercase();
    if matches!(
        e.as_str(),
        "offline" | "busy" | "session expired" | "not signed in" | "no config" | "too many requests" | "database error"
    ) {
        return true;
    }
    if let Some(code) = e.strip_prefix("http ").and_then(|s| s.parse::<u16>().ok()) {
        return code == 429 || code >= 500;
    }
    false
}

/// ส่งรายการที่รออยู่ขึ้นเซิร์ฟเวอร์ คืนจำนวนที่ส่งสำเร็จ
pub async fn flush_queue(st: AppState) -> usize {
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    let mut sent = 0;
    while let Some(QueuedTx { tx: local, slip_payee, slip_account, client_key }) = queued_entries().into_iter().next() {
        let new = NewTx {
            kind: local.kind,
            amount: local.amount,
            category: local.category.clone(),
            note: local.note.clone(),
            date: local.date,
        };
        let idem = client_key.as_deref().unwrap_or(&local.id);
        let result = add_tx_with_key(st, &new, idem).await;
        if SESSION_GEN.with(std::cell::Cell::get) != gen {
            return sent;
        }
        if result.as_ref().is_err_and(|e| should_retry_queue_err(e)) {
            break; // ปัญหาชั่วคราว (เน็ตหลุด/เซิร์ฟเวอร์ยุ่ง/เซสชันหมด) → เก็บไว้ในคิวลองส่งใหม่
        }
        // อ่านคิวใหม่อีกรอบ (ระหว่างรอ ผู้ใช้อาจลบรายการนี้ทิ้งไปแล้ว)
        let mut q = queued_entries();
        if let Ok(saved) = result.as_ref() {
            if q.iter().any(|entry| entry.tx.id == local.id) {
                stage_payee(slip_payee.as_deref(), slip_account.as_deref(), &saved.id);
            }
        }
        q.retain(|entry| entry.tx.id != local.id);
        save_queue(&q);
        match result {
            Ok(saved) => {
                st.txs.update(|v| {
                    if let Some(t) = v.iter_mut().find(|t| t.id == local.id) {
                        *t = saved;
                    }
                });
                sent += 1;
            }
            // เซิร์ฟเวอร์ปฏิเสธถาวร (เช่นข้อมูลไม่ผ่านการตรวจ 400) → ทิ้ง แล้วบอกผู้ใช้
            Err(e) => {
                st.txs.update(|v| v.retain(|t| t.id != local.id));
                st.notify(e);
            }
        }
    }
    st.pending.set(queued_entries().len());
    if sent > 0 {
        st.persist_cache();
    }
    sent
}

fn pending_payees() -> Vec<piggy_core::payee::PayeeLink> {
    LocalStorage::get(PAYEE_QUEUE_KEY).unwrap_or_default()
}

fn save_pending_payees(links: &[piggy_core::payee::PayeeLink]) {
    if links.is_empty() {
        LocalStorage::delete(PAYEE_QUEUE_KEY);
    } else {
        let _ = LocalStorage::set(PAYEE_QUEUE_KEY, links);
    }
}

fn stage_payee(payee: Option<&str>, account: Option<&str>, id: &str) {
    let p = payee.unwrap_or("");
    if p.trim().is_empty() && account.is_none() {
        return;
    }
    let mut links = pending_payees();
    if piggy_core::payee::remember_with_account(&mut links, p, account, id) {
        save_pending_payees(&links);
    }
}

/// เก็บชื่อผู้รับรอไว้จนกว่าโปรไฟล์จะบันทึกสำเร็จ แล้วค่อยเอาออกจากคิว (merge อัตโนมัติถ้าอีกเครื่องเพิ่งแก้โปรไฟล์)
pub async fn sync_payees(st: AppState) {
    if SYNCING_PAYEES.with(|r| r.replace(true)) {
        return;
    }
    let _guard = FlagGuard(&SYNCING_PAYEES);
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    loop {
        let pending = pending_payees();
        if pending.is_empty() {
            break;
        }
        if st.profile.get_untracked().is_none() {
            break;
        }
        let saved = match save_profile_merged(st, |p| {
            for link in &pending {
                piggy_core::payee::insert(&mut p.discipline.payees, link.clone());
            }
        })
        .await
        {
            Ok((_, saved)) if SESSION_GEN.with(std::cell::Cell::get) == gen => saved,
            _ => break,
        };
        st.profile.set(Some(saved));
        let mut remaining = pending_payees();
        remaining.retain(|link| !pending.contains(link));
        save_pending_payees(&remaining);
        st.persist_cache();
    }
}

// ───────────────────────── แจ้งเตือนบนมือถือ ─────────────────────────

/// public key ของแอปสำหรับลงทะเบียนแจ้งเตือน (None = ฝั่งเซิร์ฟเวอร์ยังไม่ได้ตั้งค่า)
pub async fn push_key(st: AppState) -> Option<String> {
    #[derive(Deserialize)]
    struct K {
        key: String,
    }
    // กุญแจนี้สร้างครั้งเดียวแล้วไม่เปลี่ยน → จำไว้ทั้งรอบที่เปิดแอป (เดิมถามเซิร์ฟเวอร์ทุกครั้งที่เข้าหน้าตั้งค่า)
    // (จำทั้งกรณีได้กุญแจ และกรณีเซิร์ฟเวอร์ตอบว่ายังไม่ได้ตั้งค่า · เน็ตหลุดไม่จำ จะได้ลองใหม่ได้)
    if let Some(k) = PUSH_KEY.with(|c| c.borrow().clone()) {
        return k;
    }
    match call::<K>(st, M::Get, "/api/push/key", None).await {
        Ok(k) => {
            PUSH_KEY.with(|c| *c.borrow_mut() = Some(Some(k.key.clone())));
            Some(k.key)
        }
        Err(e) => {
            if e.to_ascii_lowercase().contains("not set up") {
                PUSH_KEY.with(|c| *c.borrow_mut() = Some(None));
            }
            None
        }
    }
}

thread_local! {
    /// None = ยังไม่เคยถาม · Some(None) = เซิร์ฟเวอร์ยังไม่ได้ตั้งค่าแจ้งเตือน · Some(Some(k)) = กุญแจ
    static PUSH_KEY: std::cell::RefCell<Option<Option<String>>> = const { std::cell::RefCell::new(None) };
}
pub async fn push_subscribe(st: AppState, subscription_json: String) -> Result<(), String> {
    authed(st, M::Post, "/api/push/subscribe", Some(subscription_json)).await.map(|_| ())
}
pub async fn push_unsubscribe(st: AppState, endpoint: &str) -> Result<(), String> {
    let body = serde_json::json!({ "endpoint": endpoint }).to_string();
    authed(st, M::Post, "/api/push/unsubscribe", Some(body)).await.map(|_| ())
}
/// ส่งแจ้งเตือนทดสอบ คืนจำนวนเครื่องที่ส่งถึง
pub async fn push_test(st: AppState) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct R {
        sent: usize,
    }
    let path = format!("/api/push/test?lang={}", st.lang.get_untracked().code());
    call::<R>(st, M::Post, &path, None).await.map(|r| r.sent)
}

// ───────────────────────── รูปโปรไฟล์ ─────────────────────────
//
// รูปจริงอยู่บน Cloudflare R2 — ในเครื่องเก็บสำเนาไว้ (เปิดแอปแล้วเห็นทันที และใช้ได้ตอนไม่มีเน็ต)
// พร้อม etag = "ลายนิ้วมือ" ของรูป ไว้ถามเซิร์ฟเวอร์ว่า "รูปเปลี่ยนไหม" โดยไม่ต้องโหลดรูปซ้ำ

#[derive(Serialize, Deserialize)]
struct AvatarCache {
    etag: String,
    image: String,
}

pub fn load_avatar() -> Option<String> {
    LocalStorage::get::<AvatarCache>(AVATAR_KEY).ok().map(|c| c.image)
}

/// เช็กกับเซิร์ฟเวอร์ว่ารูปเปลี่ยนไหม (เช่น เปลี่ยนจากอีกเครื่อง) แล้วอัปเดตสำเนาในเครื่อง
pub async fn sync_avatar(st: AppState) {
    #[derive(Deserialize)]
    struct R {
        #[serde(default)]
        none: bool,
        #[serde(default)]
        etag: Option<String>,
        #[serde(default)]
        image: Option<String>,
    }
    let have = LocalStorage::get::<AvatarCache>(AVATAR_KEY).map(|c| c.etag).unwrap_or_default();
    let path = format!("/api/avatar?have={}", js_sys::encode_uri_component(&have));
    let Ok(r) = call::<R>(st, M::Get, &path, None).await else { return };
    if r.none {
        LocalStorage::delete(AVATAR_KEY);
        st.avatar.set(None);
    } else if let (Some(etag), Some(image)) = (r.etag, r.image) {
        // รับเฉพาะรูป JPEG แบบ data URL (กันค่าแปลกปลอมไปโผล่ใน <img>)
        if image.starts_with("data:image/jpeg;base64,") {
            let _ = LocalStorage::set(AVATAR_KEY, &AvatarCache { etag, image: image.clone() });
            st.avatar.set(Some(image));
        }
    } // ไม่งั้น = unchanged ใช้ของเดิม
}

/// อัปโหลดรูปใหม่ (data URL ที่ย่อแล้ว)
pub async fn upload_avatar(st: AppState, image: String) -> Result<(), String> {
    #[derive(Deserialize)]
    struct R {
        etag: String,
    }
    let body = serde_json::json!({ "image": image }).to_string();
    let r: R = call(st, M::Post, "/api/avatar", Some(body)).await?;
    let _ = LocalStorage::set(AVATAR_KEY, &AvatarCache { etag: r.etag, image: image.clone() });
    st.avatar.set(Some(image));
    Ok(())
}

pub async fn delete_avatar(st: AppState) -> Result<(), String> {
    authed(st, M::Delete, "/api/avatar", None).await?;
    LocalStorage::delete(AVATAR_KEY);
    st.avatar.set(None);
    Ok(())
}

// ───────────────────────── สมองหมู: สรุปรายสัปดาห์ ─────────────────────────

/// สรุปหนึ่งสัปดาห์ที่เซิร์ฟเวอร์คำนวณและเก็บไว้ (ตัวเลข + คำแนะนำจาก AI)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainWeek {
    pub week_start: chrono::NaiveDate,
    pub through: chrono::NaiveDate,
    pub report: piggy_core::brain::WeekReport,
    #[serde(default)]
    pub ai_text: Option<String>,
}

/// อ่านทีละแถวแบบยืดหยุ่น: แถวไหนรูปแบบเก่า/เสีย ข้ามไป ไม่ทำให้ทั้งรายการพัง
fn parse_weeks(rows: Vec<serde_json::Value>) -> Vec<BrainWeek> {
    rows.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

/// สรุปที่จำไว้ในเครื่อง (เปิดแอปแล้วเห็นทันที ไม่ต้องรอเน็ต)
pub fn load_weeks() -> Vec<BrainWeek> {
    LocalStorage::get::<Vec<serde_json::Value>>(BRAIN_KEY).map(parse_weeks).unwrap_or_default()
}

thread_local! {
    /// สัปดาห์ที่ขอให้เซิร์ฟเวอร์สรุปไปแล้วในการเปิดแอปครั้งนี้ (กันขอซ้ำถ้า AI ล่ม)
    static BRAIN_ASKED: std::cell::Cell<Option<(chrono::NaiveDate, chrono::NaiveDate)>> = const { std::cell::Cell::new(None) };
}

/// ดึงสรุปรายสัปดาห์ และถ้ายังไม่มีของสัปดาห์ล่าสุด ขอให้เซิร์ฟเวอร์คิด + ให้ AI เขียน (สัปดาห์ละครั้ง)
pub async fn sync_brain(st: AppState) {
    if let Ok(rows) = call::<Vec<serde_json::Value>>(st, M::Get, "/api/brain", None).await {
        let weeks = parse_weeks(rows);
        let _ = LocalStorage::set(BRAIN_KEY, &weeks);
        st.weeks.set(weeks);
    }
    let today = crate::i18n::today();
    let Some(target) = st.txs.with_untracked(|t| piggy_core::brain::report_target(t, today)) else { return };
    let have = st.weeks.with_untracked(|w| w.iter().any(|w| w.week_start == target.0 && w.through >= target.1 && w.ai_text.is_some()));
    if have || BRAIN_ASKED.with(|a| a.replace(Some(target))) == Some(target) {
        return;
    }
    // ขอสัปดาห์เดียวกันไปแล้วไม่ถึง 6 ชม. (เช่น AI ล่มตอนนั้น) → ไม่ขอซ้ำทุกครั้งที่เปิดแอป
    let now = now_ms();
    let recent = LocalStorage::get::<(chrono::NaiveDate, chrono::NaiveDate, f64)>(BRAIN_ASKED_KEY)
        .is_ok_and(|(w, t, at)| (w, t) == target && now - at < 6.0 * 3_600_000.0);
    if recent {
        return;
    }
    let _ = LocalStorage::set(BRAIN_ASKED_KEY, (target.0, target.1, now));
    let body = serde_json::json!({ "today": today }).to_string();
    if let Ok(v) = call::<serde_json::Value>(st, M::Post, "/api/brain/refresh", Some(body)).await {
        if let Ok(row) = serde_json::from_value::<BrainWeek>(v) {
            st.weeks.update(|w| {
                w.retain(|x| x.week_start != row.week_start);
                w.insert(0, row);
                w.sort_by_key(|a| std::cmp::Reverse(a.week_start));
            });
            let _ = LocalStorage::set(BRAIN_KEY, st.weeks.get_untracked());
        }
    }
}

pub async fn fetch_recurring(st: AppState) -> Result<Vec<Recurring>, String> {
    call(st, M::Get, "/api/recurring", None).await
}
pub async fn add_recurring(st: AppState, r: &NewRecurring) -> Result<Recurring, String> {
    call(st, M::Post, "/api/recurring", to_json(r)?).await
}
pub async fn update_recurring(st: AppState, id: &str, u: &RecurringUpdate) -> Result<Recurring, String> {
    call(st, M::Patch, &format!("/api/recurring/{id}"), to_json(u)?).await
}
pub async fn delete_recurring(st: AppState, id: &str) -> Result<(), String> {
    authed(st, M::Delete, &format!("/api/recurring/{id}"), None).await.map(|_| ())
}
/// ลงรายรับประจำที่ถึงกำหนด คืนจำนวนรายการที่เพิ่ม
pub async fn sync_recurring(st: AppState) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct R {
        added: usize,
    }
    let body = serde_json::json!({ "today": crate::i18n::today() }).to_string();
    call::<R>(st, M::Post, "/api/recurring/sync", Some(body)).await.map(|r| r.added)
}

pub async fn fetch_loans(st: AppState) -> Result<Vec<Loan>, String> {
    call(st, M::Get, "/api/loans", None).await
}
pub async fn add_loan(st: AppState, l: &NewLoan) -> Result<Loan, String> {
    call(st, M::Post, "/api/loans", to_json(l)?).await
}

/// จดยืม/ให้ยืม แล้วอัปเดตในเครื่อง — ถ้า "เขาจ่ายค่าของให้แทน" (paid_for) จดรายจ่ายคู่กันด้วย
/// ไม่งั้นยอดเงินจะเพิ่มเองทั้งที่ไม่ได้เงินสดมาจริง (ใช้ทั้งหน้ายืม/ให้ยืม และตอนสั่งผ่านแชต)
/// คืนค่า: true = จดรายจ่ายคู่ให้แล้ว
pub async fn add_loan_full(st: AppState, l: &NewLoan, paid_for: Option<&str>) -> Result<bool, String> {
    let saved = add_loan(st, l).await?;
    st.loans.update(|v| v.insert(0, saved));
    st.persist_cache();
    let Some(what) = paid_for else { return Ok(false) };
    let cat = st
        .txs
        .with_untracked(|t| piggy_core::guess::category_for(what, piggy_core::Kind::Expense, t))
        .unwrap_or_else(|| "other".into());
    let Some(tx) = piggy_core::model::paid_for_expense(l, what, cat) else { return Ok(false) };
    let lang = st.lang.get_untracked();
    let (t, _) = add_tx_or_queue(st, &tx).await.map_err(|e| {
        crate::i18n::tr(lang, "จดยืมแล้ว แต่จดรายจ่ายคู่ไม่สำเร็จ — ไปจดรายจ่ายเองด้วยนะ: ", "Loan saved, but the matching expense failed — please add it: ").to_string() + &e
    })?;
    st.txs.update(|v| {
        v.insert(0, t);
        v.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.created_at.cmp(&a.created_at)));
    });
    st.persist_cache();
    Ok(true)
}
pub async fn update_loan(st: AppState, id: &str, u: &LoanUpdate) -> Result<Loan, String> {
    call(st, M::Patch, &format!("/api/loans/{id}"), to_json(u)?).await
}
pub async fn edit_loan(st: AppState, id: &str, e: &LoanEdit) -> Result<Loan, String> {
    call(st, M::Put, &format!("/api/loans/{id}"), to_json(e)?).await
}
pub async fn delete_loan(st: AppState, id: &str) -> Result<(), String> {
    authed(st, M::Delete, &format!("/api/loans/{id}"), None).await.map(|_| ())
}

/// ส่งรูปใบเสร็จ (data URL ที่ย่อแล้ว) พร้อมรายชื่อผู้รับที่จำไว้และเลข MiniQR (ถ้าถอดได้ในเครื่อง) ให้ AI อ่าน
pub async fn scan_receipt(
    st: AppState,
    data_url: String,
    hints: Vec<String>,
    qr_ref: Option<String>,
) -> Result<ReceiptGuess, String> {
    let body = serde_json::json!({
        "image": data_url,
        "today": crate::i18n::today(),
        "hints": hints,
        "qr_ref": qr_ref,
    })
    .to_string();
    call(st, M::Post, "/api/receipts/scan", Some(body)).await
}

pub async fn wipe_all(st: AppState) -> Result<(), String> {
    authed(st, M::Delete, "/api/all", None).await.map(|_| ())
}

/// โหลดข้อมูลล่าสุดจากเซิร์ฟเวอร์: ส่งรายการที่ค้างในเครื่อง → ลงรายการประจำที่ถึงกำหนด → ดึงทุกอย่าง
pub async fn reload(st: AppState) {
    if RELOADING.with(|r| r.replace(true)) {
        return; // กำลังโหลดอยู่แล้ว
    }
    let _guard = FlagGuard(&RELOADING);
    reload_inner(st).await;
}

#[derive(Deserialize)]
struct BootstrapResponse {
    profile: Option<Profile>,
    txs: Vec<Tx>,
    recurring: Vec<Recurring>,
    loans: Vec<Loan>,
    #[serde(default)]
    added: usize,
    #[serde(default)]
    owned_themes: Vec<String>,
}

async fn reload_inner(st: AppState) {
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    let pack_gen = crate::state::AppState::pack_gen();
    let flushed = flush_queue(st).await;
    if SESSION_GEN.with(std::cell::Cell::get) != gen {
        return;
    }
    let boot_path = format!("/api/bootstrap?today={}", crate::i18n::today());
    let loaded: Result<BootstrapResponse, String> =
        match authed_raw(st, M::Get, &boot_path, None, &[]).await {
            Ok((200..=299, body)) => serde_json::from_str::<BootstrapResponse>(&body).map_err(|e| e.to_string()),
            // Rolling deploy fallback: ถ้า Worker ยังไม่มี /api/bootstrap → ใช้เส้นทางเดิม
            Ok((404, _)) => {
                let added = sync_recurring(st).await.unwrap_or(0);
                let (p, t, r, l) = futures_util::future::join4(
                    fetch_profile(st),
                    fetch_txs(st),
                    fetch_recurring(st),
                    fetch_loans(st),
                )
                .await;
                match (p, t, r, l) {
                    (Ok(profile), Ok(txs), Ok(recurring), Ok(loans)) => {
                        Ok(BootstrapResponse { profile, txs, recurring, loans, added, owned_themes: Vec::new() })
                    }
                    (Err(e), ..) | (_, Err(e), ..) | (_, _, Err(e), _) | (.., Err(e)) => Err(e),
                }
            }
            Ok((st_code, body)) => Err(parse_api_error(st_code, &body)),
            Err(e) => Err(e),
        };
    match loaded {
        Ok(BootstrapResponse { profile: mut p, txs: mut t, recurring: r, loans: l, added, owned_themes }) => {
            // ระหว่างรอ ผู้ใช้กดออกจากระบบ/สลับบัญชีไปแล้ว → ทิ้งผล (ไม่งั้นข้อมูลเก่าจะกลับมาเต็มจอ)
            if SESSION_GEN.with(std::cell::Cell::get) != gen || st.session.get_untracked().is_none() {
                return;
            }
            // รายการที่ยังส่งไม่ได้ ยังต้องโชว์อยู่ (ไม่งั้นจะหายไปจากจอ)
            let pending = load_queue();
            st.pending.set(pending.len());
            if !pending.is_empty() {
                t.extend(pending);
                t.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
            }
            // ถ้าผู้ใช้เพิ่งกดสลับธีมระหว่างรอ หรือเคยสลับตอนออฟไลน์ ให้คงธีมนั้นไว้ในโปรไฟล์ที่โหลดมาด้วย
            let pending_pack = crate::pack::ThemePack::load_pending();
            if let (Some(prof), Some(want)) = (p.as_mut(), pending_pack) {
                prof.discipline.active_theme = (want != crate::pack::ThemePack::Classic).then(|| want.id().to_string());
            } else if crate::state::AppState::pack_gen() != pack_gen || crate::state::AppState::is_pack_saving() {
                if let Some(prof) = p.as_mut() {
                    let cur = st.pack.get_untracked();
                    prof.discipline.active_theme = (cur != crate::pack::ThemePack::Classic).then(|| cur.id().to_string());
                }
            }
            save_cache(&p, &t, &r, &l);
            if let Some(code) = p.as_ref().and_then(|p| p.lang.clone()) {
                let server_lang = crate::i18n::Lang::from_code(&code);
                if server_lang != st.lang.get_untracked() {
                    st.set_lang(server_lang);
                }
            }
            st.sync_pack_if_fresh(pack_gen, &p, &owned_themes);
            st.profile.set(p);
            st.txs.set(t);
            st.recurring.set(r);
            st.loans.set(l);
            st.offline.set(st.pending.get_untracked() > 0);
            st.phase.set(Phase::Ready);
            if let Some(want) = pending_pack {
                leptos::task::spawn_local(sync_pending_pack(st, want));
            }
            leptos::task::spawn_local(sync_payees(st));
            // ข้อมูลตรงกับเซิร์ฟเวอร์แล้ว → จดของประจำที่ถึงเวลาได้ (ดู smart::run_autos)
            crate::smart::mark_synced();
            crate::smart::run_autos(st);
            // สมองหมู: ทำเบื้องหลัง ไม่ให้หน้าจอรอ (AI ใช้เวลาหลายวินาที)
            leptos::task::spawn_local(sync_brain(st));
            // คำพูดประจำวันของทีม (AI วันละครั้ง)
            leptos::task::spawn_local(crate::lines::refresh(st));
            // ฟีด Living AI เบื้องหลัง (ทักเช้า/บ่าย/ค่ำ + รับบันทึกใหม่จากเซิร์ฟเวอร์)
            leptos::task::spawn_local(sync_living_pulse(st));
            leptos::task::spawn_local(sync_avatar(st));
            let lang = st.lang.get_untracked();
            if added > 0 {
                st.notify(match lang {
                    crate::i18n::Lang::Th => format!("ลงรายการประจำให้แล้ว {added} รายการ"),
                    crate::i18n::Lang::En => format!("Added {added} recurring entries"),
                });
            } else if flushed > 0 {
                st.notify(match lang {
                    crate::i18n::Lang::Th => format!("ส่งรายการที่จดตอนออฟไลน์แล้ว {flushed} รายการ"),
                    crate::i18n::Lang::En => format!("Synced {flushed} entries saved offline"),
                });
            }
        }
        Err(e) => {
            if SESSION_GEN.with(std::cell::Cell::get) != gen || st.phase.get_untracked() == Phase::LoggedOut {
                return;
            }
            if st.phase.get_untracked() == Phase::Ready {
                st.offline.set(true);
            } else {
                st.phase.set(Phase::Error(e));
            }
        }
    }
}

/// คุยกับแม่หมอเหมียว: ส่งคำถาม + สรุปตัวเลข (ไม่ใช่รายการดิบ) ให้ AI ตอบเป็นภาษาคน
/// คำตอบของแม่หมอเหมียว: ข้อความ อารมณ์ งานที่เสนอให้ทำ (รอผู้ใช้ยืนยัน) และโมเดลที่ใช้ตอบ
#[derive(serde::Deserialize)]
pub struct ChatReply {
    #[serde(default)]
    pub sources: Vec<piggy_core::meals::Source>,
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub mood: Option<String>,
    /// อ่านทีละชิ้น — ชิ้นที่แอปเวอร์ชันนี้ไม่รู้จักถูกข้าม (ไม่ทำให้ทั้งคำตอบพัง)
    #[serde(default, deserialize_with = "lenient_actions")]
    pub actions: Vec<piggy_core::agent::Action>,
    /// fast / deep / vision
    #[serde(default)]
    pub model: String,
    /// สรุปว่ารูปที่ส่งไปคืออะไร (เก็บแทนรูปในประวัติแชต)
    #[serde(default)]
    pub photo: Option<String>,
    /// ฟองของแต่ละตัวละคร (ตัวหลักก่อน แล้วแขกรับเชิญ / ทีมในสภากระปุก)
    #[serde(default)]
    pub turns: Vec<ChatTurn>,
    /// ผู้รับบนสลิปที่ตรงกับการ์ดจดรายการตามยอด ประเภท และวันที่
    #[serde(default)]
    pub slips: Vec<SlipPayee>,
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Debug, PartialEq)]
pub struct SlipPayee {
    pub amount: f64,
    pub payee: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<piggy_core::Kind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub remembered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct ChatTurn {
    #[serde(default)]
    pub who: String,
    #[serde(default)]
    pub mood: String,
    #[serde(default)]
    pub text: String,
}

fn lenient_actions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<piggy_core::agent::Action>, D::Error> {
    let raw: Vec<serde_json::Value> = serde::Deserialize::deserialize(d).unwrap_or_default();
    Ok(raw.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// คุยกับแม่หมอเหมียว
pub async fn chat(st: AppState, body: &serde_json::Value) -> Result<ChatReply, String> {
    call(st, M::Post, "/api/ask/chat", to_json(body)?).await
}

/// พลังลูกแก้ววันนี้: โควตา AI ฟรีรายวันของ Cloudflare (Neurons) ใช้ไปเท่าไหร่
/// used = None ถ้าฝั่งเซิร์ฟเวอร์ยังไม่ได้ตั้งที่เก็บยอด (หน้าแชตจะซ่อนแถบไว้)
#[derive(serde::Deserialize, Clone, PartialEq, Debug)]
pub struct AiQuota {
    #[serde(default)]
    pub used: Option<f64>,
    #[serde(default)]
    pub limit: f64,
    /// มีลูกแก้วสำรอง (AI เจ้าอื่น) รับช่วงต่อเมื่อโควตาหลักหมด
    #[serde(default)]
    pub backup: bool,
    /// เซิร์ฟเวอร์ลองเรียก AI หลักจริง: "ok" ใช้ได้ / "empty" โควตาหมด / null ไม่ได้ลอง
    #[serde(default)]
    pub main: Option<String>,
}

pub async fn ai_quota(st: AppState) -> Result<AiQuota, String> {
    call(st, M::Get, "/api/ask/quota", None).await
}

/// AI เขียนคำพูดประจำวันของทีม (ส่งแค่ตัวเลขสรุป) → {"pig": "...", "cat": "...", ...}
pub async fn ai_lines(st: AppState, lang: &str, facts: &str) -> Result<std::collections::HashMap<String, String>, String> {
    #[derive(serde::Deserialize)]
    struct R { lines: std::collections::HashMap<String, String> }
    let r: R = call(st, M::Post, "/api/ai/lines", to_json(&serde_json::json!({ "lang": lang, "facts": facts }))?).await?;
    Ok(r.lines)
}

/// AI (คุณฮูก) เล่าเรื่องเงินประจำเดือนจากตัวเลขที่แอปคิดไว้
pub async fn ai_month(st: AppState, lang: &str, facts: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct R { story: String }
    let r: R = call(st, M::Post, "/api/ai/month", to_json(&serde_json::json!({ "lang": lang, "facts": facts }))?).await?;
    Ok(r.story)
}

// ───────────────────────── ร้านค้าธีม & คลังธีม ─────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct ShopInventory {
    #[serde(default)]
    pub unlocked: Vec<String>,
    #[serde(default)]
    pub active: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedeemResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub theme_id: Option<String>,
    #[serde(default)]
    pub owned: Vec<String>,
    #[serde(default)]
    pub profile: Option<Profile>,
}

/// ดึงรายการธีมที่บัญชีนี้ปลดล็อกแล้วจากเซิร์ฟเวอร์
pub async fn fetch_shop_inventory(st: AppState) -> Result<ShopInventory, String> {
    call(st, M::Get, "/api/shop/inventory", None).await
}

/// ส่งโค้ดปลดล็อกธีมไปตรวจสอบที่เซิร์ฟเวอร์ (ไม่เก็บโค้ดในฝั่ง client)
pub async fn redeem_theme_code(st: AppState, code: &str) -> Result<RedeemResult, String> {
    let body = serde_json::json!({ "code": code }).to_string();
    let (status, text) = authed_raw(st, M::Post, "/api/shop/redeem", Some(body), &[]).await?;
    if let Ok(res) = serde_json::from_str::<RedeemResult>(&text) {
        if res.ok || !res.status.is_empty() {
            return Ok(res);
        }
    }
    Err(parse_api_error(status, &text))
}

/// ซิงค์ธีมที่ผู้ใช้สลับไว้ตอนออฟไลน์/เน็ตหลุดขึ้นเซิร์ฟเวอร์เมื่อกลับมาออนไลน์
pub async fn sync_pending_pack(st: AppState, want: crate::pack::ThemePack) {
    if crate::state::AppState::is_pack_saving() {
        return;
    }
    if st.profile.get_untracked().is_none() {
        return;
    }
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    let pack_gen = crate::state::AppState::pack_gen();
    crate::state::AppState::set_pack_saving(true);
    struct PackSaveGuard;
    impl Drop for PackSaveGuard {
        fn drop(&mut self) {
            crate::state::AppState::set_pack_saving(false);
        }
    }
    let _guard = PackSaveGuard;
    let target_id = (want != crate::pack::ThemePack::Classic).then(|| want.id().to_string());
    if let Ok((_, saved)) = save_profile_merged(st, |p| {
        p.discipline.active_theme = target_id.clone();
    })
    .await
    {
        if SESSION_GEN.with(std::cell::Cell::get) == gen && crate::state::AppState::pack_gen() == pack_gen {
            crate::pack::ThemePack::clear_pending();
            st.profile.set(Some(saved));
            st.persist_cache();
        }
    }
}

// ───────────────────────── Living AI Feed & Pulse ─────────────────────────

#[derive(Deserialize)]
struct PulseResponse {
    #[serde(default)]
    items: Vec<piggy_core::living::FeedItem>,
}

thread_local! {
    static LIVING_SYNCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LIVING_LAST_FETCH: std::cell::Cell<Option<(u64, f64)>> = const { std::cell::Cell::new(None) };
}

pub fn load_feed() -> Vec<piggy_core::living::FeedItem> {
    LocalStorage::get(FEED_KEY).unwrap_or_default()
}

pub fn save_feed(items: &[piggy_core::living::FeedItem]) {
    let trimmed: Vec<_> = items.iter().take(12).cloned().collect();
    if trimmed.is_empty() {
        LocalStorage::delete(FEED_KEY);
    } else {
        let _ = LocalStorage::set(FEED_KEY, &trimmed);
    }
}

fn merge_feed_items(
    mut server: Vec<piggy_core::living::FeedItem>,
    local: Vec<piggy_core::living::FeedItem>,
) -> Vec<piggy_core::living::FeedItem> {
    // ถ้า local เคยทำเครื่องหมาย read ไว้ (กรณีช่วงก่อนรัน SQL 010) ให้คงสถานะอ่านแล้วไว้ด้วย
    for s in &mut server {
        if !s.read {
            if let Some(dk) = s.dedup_key.as_deref() {
                if local
                    .iter()
                    .any(|l| l.read && l.dedup_key.as_deref() == Some(dk))
                {
                    s.read = true;
                }
            }
        }
    }
    let mut seen_dedup: std::collections::HashSet<String> = server
        .iter()
        .filter_map(|i| i.dedup_key.clone())
        .collect();
    let mut seen_id: std::collections::HashSet<String> =
        server.iter().map(|i| i.id.clone()).collect();
    for item in local {
        let dup_key = item
            .dedup_key
            .as_ref()
            .is_some_and(|k| seen_dedup.contains(k));
        if dup_key || seen_id.contains(&item.id) {
            continue;
        }
        if let Some(ref k) = item.dedup_key {
            seen_dedup.insert(k.clone());
        }
        seen_id.insert(item.id.clone());
        server.push(item);
    }
    server.truncate(12);
    server
}

/// ทักทายทันทีบนเครื่องเมื่อผู้ใช้เพิ่งจดรายการสำคัญ (<1ms, 0 tokens, ใช้ได้แม้ตอนออฟไลน์)
pub fn record_local_tx_reaction(st: AppState, saved_tx: &Tx) {
    let Some(profile) = st.profile.get_untracked() else { return };
    if profile.discipline.agent.living == piggy_core::discipline::LivingLevel::Quiet {
        return;
    }
    let today = st.clock.get_untracked().today;
    let th = st.lang.get_untracked() == crate::i18n::Lang::Th;
    let pokemon = st.pack.get_untracked().is_pokemon();
    let recs = st.recurring.get_untracked();
    let loans = st.loans.get_untracked();
    let maybe = st.txs.with_untracked(|txs| {
        piggy_core::living::detect_tx_reaction(&profile, txs, saved_tx, &recs, &loans, today, th, pokemon)
    });
    let Some(mut item) = maybe else { return };
    item.created_at = js_sys::Date::new_0().to_iso_string().as_string();
    st.feed.update(|list| {
        if let Some(dk) = item.dedup_key.as_deref() {
            if list.iter().any(|x| x.dedup_key.as_deref() == Some(dk)) {
                return;
            }
        }
        list.insert(0, item.clone());
        list.truncate(12);
        save_feed(list);
    });
}

/// ซิงค์ฟีด Living AI เบื้องหลัง: ปลุก /api/agent/pulse ช่วงเวลาละ 1 ครั้ง (เช้า/บ่าย/ค่ำ)
/// และทำงานได้ทันทีแม้ออฟไลน์หรือก่อนรัน SQL 010 ด้วย fallback บนเครื่อง
pub async fn sync_living_pulse(st: AppState) {
    if LIVING_SYNCING.with(|f| f.replace(true)) {
        return;
    }
    let _guard = FlagGuard(&LIVING_SYNCING);
    let gen = SESSION_GEN.with(std::cell::Cell::get);
    let Some(profile) = st.profile.get_untracked() else { return };
    let living = profile.discipline.agent.living;
    if living == piggy_core::discipline::LivingLevel::Quiet {
        return;
    }

    let clk = st.clock.get_untracked();
    let hour = clk.minute / 60;
    let slot = piggy_core::living::slot_for_hour(hour, living);
    let want_slot = slot.map(|s| format!("{}:{s}", clk.today));
    let last_slot: Option<String> = LocalStorage::get(FEED_PULSE_SLOT_KEY).ok();
    let cur_feed = st.feed.get_untracked();
    let need_pulse = want_slot
        .as_ref()
        .is_some_and(|ws| last_slot.as_deref() != Some(ws.as_str()) || cur_feed.is_empty());

    if !need_pulse {
        // ดึงรายการใหม่จาก cron / background tx watch ไม่เกินนาทีละครั้ง (0 tokens)
        let now = now_ms();
        let recent = LIVING_LAST_FETCH
            .with(std::cell::Cell::get)
            .is_some_and(|(g, at)| g == gen && now - at < 60_000.0);
        if recent {
            return;
        }
        LIVING_LAST_FETCH.with(|c| c.set(Some((gen, now))));
        if let Ok(items) = call::<Vec<piggy_core::living::FeedItem>>(st, M::Get, "/api/agent/feed", None).await {
            if SESSION_GEN.with(std::cell::Cell::get) != gen || st.session.get_untracked().is_none() {
                return;
            }
            if !items.is_empty() {
                let merged = merge_feed_items(items, st.feed.get_untracked());
                save_feed(&merged);
                st.feed.set(merged);
            }
        }
        return;
    }

    LIVING_LAST_FETCH.with(|c| c.set(Some((gen, now_ms()))));
    match call::<PulseResponse>(st, M::Post, "/api/agent/pulse", Some("{}".into())).await {
        Ok(resp) => {
            if SESSION_GEN.with(std::cell::Cell::get) != gen || st.session.get_untracked().is_none() {
                return;
            }
            if let Some(ws) = want_slot {
                let _ = LocalStorage::set(FEED_PULSE_SLOT_KEY, &ws);
            }
            let merged = merge_feed_items(resp.items, st.feed.get_untracked());
            save_feed(&merged);
            st.feed.set(merged);
        }
        Err(_) => {
            if SESSION_GEN.with(std::cell::Cell::get) != gen || st.session.get_untracked().is_none() {
                return;
            }
            // ออฟไลน์หรือเซิร์ฟเวอร์ยังไม่พร้อม → สร้างการ์ดทักทายจากคณิตศาสตร์ในเครื่องแทน
            let Some(slot_name) = slot else { return };
            let dedup = format!("brief:{}:{slot_name}", clk.today);
            if st
                .feed
                .with_untracked(|list| list.iter().any(|x| x.dedup_key.as_deref() == Some(dedup.as_str())))
            {
                return;
            }
            let th = st.lang.get_untracked() == crate::i18n::Lang::Th;
            let pokemon = st.pack.get_untracked().is_pokemon();
            let recs = st.recurring.get_untracked();
            let loans = st.loans.get_untracked();
            let mut item = st.txs.with_untracked(|txs| {
                let ctx = piggy_core::living::build_pulse_context(&profile, txs, &recs, &loans, clk.today);
                piggy_core::living::fallback_briefing(
                    &ctx,
                    slot_name,
                    profile.nickname.as_deref().unwrap_or(""),
                    th,
                    pokemon,
                )
            });
            item.created_at = js_sys::Date::new_0().to_iso_string().as_string();
            st.feed.update(|list| {
                list.insert(0, item);
                list.truncate(12);
                save_feed(list);
            });
        }
    }
}

/// กด "✓ รับทราบ" หรือซ่อนการ์ดในฟีด Living AI (อัปเดตหน้าจอทันที แล้วซิงค์ขึ้นเซิร์ฟเวอร์เบื้องหลัง)
pub async fn mark_feed_read(st: AppState, id: String, dismiss: bool) {
    st.feed.update(|list| {
        if dismiss {
            list.retain(|x| x.id != id);
        } else if let Some(it) = list.iter_mut().find(|x| x.id == id) {
            it.read = true;
        }
        save_feed(list);
    });
    if piggy_core::is_uuid(&id) {
        let body = serde_json::json!({ "id": id, "dismiss": dismiss }).to_string();
        let _ = authed_raw(st, M::Post, "/api/agent/feed/read", Some(body), &[]).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_matches_rfc7636_test_vector() {
        // RFC 7636 Appendix B
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_challenge(verifier), expected);
    }

    #[test]
    fn pkce_pair_generates_unique_url_safe_verifiers() {
        let (v1, c1) = pkce_pair().unwrap();
        let (v2, c2) = pkce_pair().unwrap();
        assert_eq!(v1.len(), 43);
        assert_eq!(c1.len(), 43);
        assert_ne!(v1, v2);
        assert_ne!(c1, c2);
        assert_eq!(pkce_challenge(&v1), c1);
        assert!(!v1.contains(['+', '/', '=']));
    }

    #[test]
    fn extract_query_code_parses_pkce_callback() {
        assert_eq!(extract_query_code("?code=abc-123").as_deref(), Some("abc-123"));
        assert_eq!(extract_query_code("?foo=1&code=xyz&bar=2").as_deref(), Some("xyz"));
        assert_eq!(extract_query_code("?code="), None);
        assert_eq!(extract_query_code("?add=food&amt=50"), None);
        assert_eq!(extract_query_code(""), None);
    }

    #[test]
    fn queue_retry_preserves_entries_on_transient_errors() {
        for err in ["offline", "busy", "session expired", "not signed in", "too many requests", "database error", "HTTP 500", "HTTP 503", "HTTP 429"] {
            assert!(should_retry_queue_err(err), "should retry: {err}");
        }
        for err in ["amount must be > 0", "invalid category", "HTTP 400", "HTTP 422"] {
            assert!(!should_retry_queue_err(err), "should not retry: {err}");
        }
    }

    #[test]
    fn slip_payee_survives_queue_round_trip_and_legacy_entries_still_load() {
        let legacy = r#"[{"id":"local-1","kind":"expense","amount":40,"category":"food","note":"ร้านข้าว","date":"2026-11-29"}]"#;
        let mut queue: Vec<QueuedTx> = serde_json::from_str(legacy).unwrap();
        assert_eq!(queue[0].tx.id, "local-1");
        assert_eq!(queue[0].slip_payee, None);
        assert_eq!(queue[0].client_key, None);
        queue[0].slip_payee = Some("น.ส. สมมติ ก".into());
        queue[0].client_key = Some("tx-1700000000-42".into());
        let json = serde_json::to_string(&queue).unwrap();
        let queued: Vec<QueuedTx> = serde_json::from_str(&json).unwrap();
        assert_eq!(queued[0].tx, queue[0].tx);
        assert_eq!(queued[0].slip_payee, queue[0].slip_payee);
        assert_eq!(queued[0].client_key, queue[0].client_key);
        let plain: Vec<Tx> = serde_json::from_str(&json).unwrap();
        assert_eq!(plain[0], queue[0].tx);
    }

    #[test]
    fn merge_feed_items_dedups_and_preserves_local_read_state() {
        let mk = |id: &str, dk: &str, read: bool| piggy_core::living::FeedItem {
            id: id.into(),
            kind: "briefing".into(),
            who: "pig".into(),
            mood: "happy".into(),
            title: "hi".into(),
            body: "body".into(),
            ask_prompt: None,
            target_tab: None,
            dedup_key: Some(dk.into()),
            read,
            created_at: None,
        };
        let merged = merge_feed_items(
            vec![mk("srv-1", "brief:2026-12-22:morning", false)],
            vec![
                mk("local:1", "brief:2026-12-22:morning", true),
                mk("local:2", "react:payday:2026-12-22:100000", false),
            ],
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].id, "srv-1");
        assert!(merged[0].read);
        assert_eq!(merged[1].id, "local:2");
    }

    #[test]
    fn ui_pref_allowlist_protects_user_data_keys() {
        assert!(is_ui_pref_key("piggynote.theme"));
        assert!(is_ui_pref_key("piggynote.lang"));
        assert!(is_ui_pref_key("piggynote.config"));
        assert!(is_ui_pref_key(crate::pack::POKE_ANIM_KEY));
        assert!(is_ui_pref_key(crate::pokedex::POKE_SEED_KEY));
        for sensitive in [
            "piggynote.session",
            "piggynote.cache",
            "piggynote.queue",
            PAYEE_QUEUE_KEY,
            "piggynote.avatar",
            "piggynote.brain",
            "piggynote.brain_asked",
            FEED_KEY,
            FEED_PULSE_SLOT_KEY,
            "piggynote.chat.user-1",
            "piggynote.lines",
            "piggynote.fclog",
            "piggynote.coachlog",
            "piggynote.stories",
            "piggynote.auto_done",
            crate::pack::PACK_KEY,
            crate::pack::PACK_PENDING_KEY,
        ] {
            assert!(!is_ui_pref_key(sensitive), "must be cleared: {sensitive}");
        }
    }
}
