//! สถิติความเร็ว/ข้อผิดพลาดจากเครื่องผู้ใช้จริง (ไม่ระบุตัวตน)
//!
//! หน้าเว็บส่งมาครั้งเดียวตอนออกจากแอป (navigator.sendBeacon, ดู index.html "piggyRum")
//! เก็บแค่ตัวเลขเวลาโหลด + ข้อความ error สั้นๆ + ขนาดจอ/ชนิดเน็ต — ไม่มีอีเมล ไม่มี user id ไม่มีข้อมูลเงิน
//! บันทึกลง Workers Logs (เปิดใน wrangler.toml [observability], เก็บ 7 วัน) ดูได้ที่ Cloudflare Dashboard
//! → Workers → piggynote → Logs แล้วกรอง event = "rum"
//!
//! ไม่ต้องล็อกอิน (sendBeacon แนบ token ไม่ได้) จึงตรวจทุกช่องเข้มงวด: ตัวเลขต้องอยู่ในช่วง ข้อความตัดสั้น ไฟล์ไม่เกิน 4 KB

use serde::Deserialize;
use worker::*;

const MAX_BODY: usize = 4096;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Rum {
    /// รุ่นของแอป (hash ของไฟล์ wasm)
    v: String,
    /// หน้าที่เปิดอยู่ตอนส่ง: app / login / other
    page: String,
    ttfb: Option<f64>,
    fcp: Option<f64>,
    lcp: Option<f64>,
    cls: Option<f64>,
    inp: Option<f64>,
    /// เวลาจนแอป (wasm) เริ่มทำงาน
    boot: Option<f64>,
    /// โหลดไฟล์ wasm นานแค่ไหน และโหลดจริงกี่ KB (0 = ใช้ของในเครื่อง)
    wasm_ms: Option<f64>,
    wasm_kb: Option<f64>,
    /// เปิดแอปค้างไว้นานแค่ไหน
    dur: Option<f64>,
    vw: Option<f64>,
    standalone: Option<bool>,
    net: String,
    theme: String,
    errors: Vec<String>,
}

/// ตัวเลขต้องเป็นจำนวนจริงในช่วงที่สมเหตุสมผล ไม่งั้นทิ้ง
fn num(v: Option<f64>, max: f64) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x >= 0.0 && *x <= max).map(|x| (x * 1000.0).round() / 1000.0)
}

/// เก็บเฉพาะตัวอักษรที่พิมพ์ได้ ตัดความยาว
fn text(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

fn word(s: &str, max: usize) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(max).collect()
}

fn clean(r: Rum) -> serde_json::Value {
    serde_json::json!({
        "event": "rum",
        "v": word(&r.v, 20),
        "page": word(&r.page, 10),
        "ttfb": num(r.ttfb, 120_000.0),
        "fcp": num(r.fcp, 120_000.0),
        "lcp": num(r.lcp, 120_000.0),
        "cls": num(r.cls, 50.0),
        "inp": num(r.inp, 60_000.0),
        "boot": num(r.boot, 300_000.0),
        "wasm_ms": num(r.wasm_ms, 300_000.0),
        "wasm_kb": num(r.wasm_kb, 50_000.0),
        "dur": num(r.dur, 86_400_000.0),
        "vw": num(r.vw, 10_000.0),
        "standalone": r.standalone,
        "net": word(&r.net, 10),
        "theme": word(&r.theme, 10),
        "errors": r.errors.iter().take(5).map(|e| text(e, 200)).collect::<Vec<_>>(),
    })
}

/// console.log เป็น object (Workers Logs แยกเป็นช่องให้กรอง/สรุปได้ ไม่ใช่ข้อความก้อนเดียว)
fn log_object(v: &serde_json::Value) {
    use wasm_bindgen::JsCast;
    let Ok(obj) = js_sys::JSON::parse(&v.to_string()) else { return };
    let Ok(console) = js_sys::Reflect::get(&js_sys::global(), &"console".into()) else { return };
    let Ok(log) = js_sys::Reflect::get(&console, &"log".into()) else { return };
    if let Ok(f) = log.dyn_into::<js_sys::Function>() {
        let _ = f.call1(&console, &obj);
    }
}

fn allowed_origin(req_host: Option<&str>, origin: Option<&str>, sec_fetch_site: Option<&str>) -> bool {
    if let Some(site) = sec_fetch_site {
        if site != "same-origin" {
            return false;
        }
    }
    match (req_host, origin) {
        (Some(host), Some(orig)) => Url::parse(orig).ok().and_then(|u| u.host_str().map(str::to_string)).is_some_and(|h| h.eq_ignore_ascii_case(host)),
        // ไม่อนุญาตคำขอที่ไม่มี Origin (กันบอท curl ยิงปั่น log quota)
        _ => false,
    }
}

fn has_signal(r: &Rum) -> bool {
    let page_ok = matches!(r.page.as_str(), "app" | "login" | "other");
    let has_v = !word(&r.v, 20).is_empty();
    let has_metric = r.fcp.is_some() || r.lcp.is_some() || r.boot.is_some() || !r.errors.is_empty();
    page_ok && (has_v || has_metric)
}

thread_local! {
    /// จำกัดความถี่ RUM ใน isolate: (นาทีที่, นับรวม, นับต่อ IP) — กันยิงปั่น Workers Logs 200k/วัน
    static RUM_LIMIT: std::cell::RefCell<(u64, u32, std::collections::HashMap<String, u32>)> =
        std::cell::RefCell::new((0, 0, std::collections::HashMap::new()));
}

fn allow_rum_rate(ip: &str, now_ms: u64) -> bool {
    let minute = now_ms / 60_000;
    RUM_LIMIT.with(|cell| {
        let mut st = cell.borrow_mut();
        if st.0 != minute {
            st.0 = minute;
            st.1 = 0;
            st.2.clear();
        }
        if st.1 >= 120 {
            return false;
        }
        let count = st.2.entry(ip.chars().take(64).collect()).or_insert(0);
        if *count >= 10 {
            return false;
        }
        *count += 1;
        st.1 += 1;
        true
    })
}

pub async fn collect(mut req: Request, _ctx: RouteContext<()>) -> Result<Response> {
    let req_host = req.url().ok().and_then(|u| u.host_str().map(str::to_string));
    let origin = req.headers().get("Origin").ok().flatten();
    let site = req.headers().get("Sec-Fetch-Site").ok().flatten();
    if !allowed_origin(req_host.as_deref(), origin.as_deref(), site.as_deref()) {
        return Response::empty().map(|r| r.with_status(204));
    }
    let ip = req.headers().get("CF-Connecting-IP").ok().flatten().unwrap_or_default();
    if !allow_rum_rate(&ip, Date::now().as_millis()) {
        return Response::empty().map(|r| r.with_status(204));
    }
    let bytes = match crate::supa::read_bytes(&mut req, MAX_BODY).await {
        Ok(b) => b,
        Err(_) => return Response::empty().map(|r| r.with_status(413)),
    };
    if let Ok(r) = serde_json::from_slice::<Rum>(&bytes) {
        if has_signal(&r) {
            log_object(&clean(r));
        }
    }
    // ตอบว่าง ๆ เสมอ (ไม่บอกว่าข้อมูลผิดตรงไหน)
    Response::empty().map(|r| r.with_status(204))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rum_origin_signal_and_rate_guards() {
        assert!(allowed_origin(Some("piggynote.app"), Some("https://piggynote.app"), Some("same-origin")));
        assert!(!allowed_origin(Some("piggynote.app"), Some("https://evil.com"), Some("same-origin")));
        assert!(!allowed_origin(Some("piggynote.app"), Some("https://piggynote.app"), Some("cross-site")));
        assert!(!allowed_origin(Some("piggynote.app"), None, None));

        assert!(!has_signal(&Rum::default()));
        assert!(has_signal(&Rum { page: "app".into(), v: "abcd1234".into(), ..Default::default() }));
        assert!(!has_signal(&Rum { page: "invalid".into(), v: "abcd1234".into(), ..Default::default() }));

        let ip = "203.0.113.9";
        for _ in 0..10 {
            assert!(allow_rum_rate(ip, 600_000));
        }
        assert!(!allow_rum_rate(ip, 600_000));
        // Next minute resets cleanly
        assert!(allow_rum_rate(ip, 660_000));
    }

    #[test]
    fn cleans_untrusted_input() {
        let r: Rum = serde_json::from_str(
            r#"{"v":"abc123<script>","page":"app","lcp":2500.5,"cls":0.05,"inp":-3,"fcp":1e12,"net":"4g\n","errors":["boom\u0007!","b","c","d","e","f"],"extra":"ignored"}"#,
        )
        .unwrap();
        let v = clean(r);
        assert_eq!(v["v"], "abc123script");
        assert_eq!(v["lcp"], 2500.5);
        assert!(v["inp"].is_null(), "ติดลบ = ทิ้ง");
        assert!(v["fcp"].is_null(), "เกินช่วง = ทิ้ง");
        assert_eq!(v["net"], "4g");
        assert_eq!(v["errors"].as_array().unwrap().len(), 5);
        assert_eq!(v["errors"][0], "boom!");
        assert!(v.get("extra").is_none());
    }
}
