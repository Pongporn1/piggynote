//! ท้องฟ้าหลังการ์ดเงินคงเหลือ: สภาพอากาศ = สภาพเงิน · สีฟ้า = เวลาจริง
//!
//! สภาพอากาศดูจาก "เงินพอใช้ถึงรอบหน้าไหม" (สกินของทีม ดู skin.rs) ไม่ใช่ยอดเงินดิบ
//! — ฿273 ที่อีก 2 วันเงินเข้า สบายกว่า ฿2,000 ที่อีกเดือนครึ่ง
//!
//! - ☀️ แจ่มใส: ปกติ / พอใช้สบาย
//! - ⛅ มีเมฆ: แนวโน้มเริ่มน่าห่วง หรือวันนี้ใช้เกินงบ
//! - 🌧️ ฝนตก: เงินจะไม่พอ / ติดลบ
//! - 🌈 รุ้ง: วันนี้มีเงินเข้า
//!
//! เวลา: เช้าตรู่ (05–07) · กลางวัน (07–17) · เย็น (17–19) · กลางคืน (19–05, มีดาวถ้าฟ้าใส)
//! ทั้งหมดเป็น CSS ล้วน ไม่มีรูปภาพ ไม่ใช้ข้อมูลเน็ต และหยุดขยับถ้าเครื่องตั้งให้ลดการเคลื่อนไหว

use crate::skin::Skin;
use crate::state::use_app;
use leptos::prelude::*;

/// สภาพอากาศจากสกิน
pub fn weather(skin: Skin) -> &'static str {
    match skin {
        Skin::Storm => "rain",
        Skin::Payday => "rainbow",
        Skin::Hardhat | Skin::Chilly => "cloudy",
        _ => "clear",
    }
}

/// ช่วงเวลาของวันจากนาทีที่ผ่านไป (เวลาท้องถิ่น)
pub fn time_of(minute: u32) -> &'static str {
    match minute / 60 {
        5..=6 => "dawn",
        7..=16 => "day",
        17..=18 => "dusk",
        _ => "night",
    }
}

/// สุ่มแบบคงที่ (ได้ค่าเดิมทุกครั้ง) — ตำแหน่งเม็ดฝน/ก้อนเมฆไม่กระโดดตอนวาดใหม่
fn rnd(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(2_654_435_761).wrapping_add(salt.wrapping_mul(40_503));
    x ^= x >> 15;
    x = x.wrapping_mul(2_246_822_519);
    x ^= x >> 13;
    (x % 10_000) as f32 / 10_000.0
}

/// เมฆหนึ่งก้อน: วงกลมหลายวงซ้อนกัน (ปุยๆ) + เงาใต้ก้อน (มีมิติ) + แสงด้านบน
fn cloud(x: f32, y: f32, w: f32, seed: u32) -> String {
    let n = 5;
    let mut puffs = String::new();
    for k in 0..n {
        let t = k as f32 / (n - 1) as f32;
        // กลางก้อนสูง ขอบเตี้ย
        let r = w * (0.17 + 0.13 * (1.0 - (2.0 * t - 1.0).abs()) + 0.04 * rnd(k, seed));
        let cx = x + w * (0.12 + 0.76 * t);
        let cy = y - r * 0.55 + 2.0 * rnd(k + 7, seed);
        puffs.push_str(&format!(r#"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}"/>"#));
    }
    let base = format!(r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}"/>"#, x + w * 0.06, y - w * 0.12, w * 0.88, w * 0.2, w * 0.1);
    format!(
        r#"<g class="cl"><g class="cl-shade" transform="translate(0 {:.1})">{puffs}{base}</g><g class="cl-body">{puffs}{base}</g><g class="cl-hi" transform="translate(0 {:.1}) scale(1)">{}</g></g>"#,
        w * 0.07,
        -w * 0.05,
        // แสงขอบบน: วงเล็กกว่าเดิมนิด วางเยื้องขึ้น
        (0..n).map(|k| {
            let t = k as f32 / (n - 1) as f32;
            let r = w * (0.11 + 0.1 * (1.0 - (2.0 * t - 1.0).abs()));
            format!(r#"<circle cx="{:.1}" cy="{:.1}" r="{r:.1}"/>"#, x + w * (0.16 + 0.68 * t), y - r * 0.9)
        }).collect::<String>()
    )
}

/// ฝนหนึ่งชั้น: เม็ดฝนเส้นสั้นๆ วาง 2 ชุดซ้อน (บน-ล่าง) แล้วเลื่อนลงวนไปเรื่อยๆ ต่อกันเนียน
fn rain_layer(class: &str, count: u32, len: f32, width: f32, seed: u32) -> String {
    let mut drops = String::new();
    for i in 0..count {
        let x = -20.0 + 440.0 * rnd(i, seed);
        let y = 200.0 * rnd(i, seed + 1);
        let l = len * (0.75 + 0.5 * rnd(i, seed + 2));
        for dy in [0.0, -200.0] {
            drops.push_str(&format!(r#"<line x1="{x:.1}" y1="{:.1}" x2="{x:.1}" y2="{:.1}"/>"#, y + dy, y + dy + l));
        }
    }
    format!(r#"<g class="rain {class}" stroke-width="{width}" stroke-linecap="round"><g class="fall">{drops}</g></g>"#)
}

fn scene() -> String {
    // เมฆไกล (จาง ช้า) · เมฆใกล้ (ชัด) · แผงเมฆฝน (หนาเต็มขอบบน เฉพาะตอนฝนตก)
    let far = [(10.0, 40.0, 70.0), (150.0, 30.0, 60.0), (300.0, 46.0, 74.0)]
        .iter().enumerate().map(|(i, (x, y, w))| cloud(*x, *y, *w, 11 + i as u32)).collect::<String>();
    let near = [(-14.0, 64.0, 104.0), (205.0, 56.0, 92.0)]
        .iter().enumerate().map(|(i, (x, y, w))| cloud(*x, *y, *w, 31 + i as u32)).collect::<String>();
    let bank = (0..7).map(|i| cloud(-50.0 + i as f32 * 74.0, 26.0 + 10.0 * rnd(i, 5), 104.0 + 16.0 * rnd(i, 6), 51 + i)).collect::<String>();
    format!(
        r##"<svg class="sky-svg" viewBox="0 0 400 200" preserveAspectRatio="xMidYMin slice" aria-hidden="true">
<defs><filter id="sky-soft" x="-10%" y="-30%" width="120%" height="160%"><feGaussianBlur stdDeviation="1.1"/></filter>
<linearGradient id="sky-fade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff"/><stop offset=".45" stop-color="#fff" stop-opacity=".75"/><stop offset=".9" stop-color="#fff" stop-opacity="0"/></linearGradient>
<mask id="sky-rainmask"><rect width="400" height="200" fill="url(#sky-fade)"/></mask></defs>
<g mask="url(#sky-rainmask)"><g transform="rotate(12 200 100)">{}{}{}</g></g>
<g class="clouds far" filter="url(#sky-soft)">{far}</g>
<g class="clouds bank" filter="url(#sky-soft)">{bank}</g>
<g class="clouds near" filter="url(#sky-soft)">{near}</g>
</svg>"##,
        rain_layer("r-far", 44, 8.0, 1.0, 101),
        rain_layer("r-mid", 28, 12.0, 1.4, 202),
        rain_layer("r-near", 14, 16.0, 1.8, 303),
    )
}

#[component]
pub fn Sky() -> impl IntoView {
    let st = use_app();
    let skin = use_context::<crate::skin::Current>();
    let class = Memo::new(move |_| {
        let w = skin.map(|s| weather(s.0.get())).unwrap_or("clear");
        format!("bal-sky w-{w} t-{}", time_of(st.clock.get().minute))
    });
    thread_local! { static SCENE: String = scene(); }
    let svg = SCENE.with(|s| s.clone());
    view! {
        <div class=move || class.get() aria-hidden="true">
            <span class="sky-bow"></span>
            <span class="sky-stars"></span>
            <span class="sky-orb"></span>
            <span class="sky-flash"></span>
            <span class="sky-art" inner_html=svg></span>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_money_state_to_weather_and_clock_to_time() {
        assert_eq!(weather(Skin::Storm), "rain");
        assert_eq!(weather(Skin::Payday), "rainbow");
        assert_eq!(weather(Skin::Hardhat), "cloudy");
        assert_eq!(weather(Skin::Tycoon), "clear");
        assert_eq!(time_of(5 * 60), "dawn");
        assert_eq!(time_of(12 * 60), "day");
        assert_eq!(time_of(18 * 60 + 59), "dusk");
        assert_eq!(time_of(23 * 60), "night");
        assert_eq!(time_of(60), "night");
    }

    #[test]
    fn scene_is_stable_and_complete() {
        let a = scene();
        assert_eq!(a, scene(), "วาดซ้ำต้องได้ภาพเดิม");
        assert_eq!(a.matches("<line x1").count(), (44 + 28 + 14) * 2);
        assert!(a.contains("clouds bank") && a.contains("clouds near") && a.contains("clouds far"));
        assert!((0..500).all(|i| (0.0..1.0).contains(&rnd(i, 9))));
    }
}
#[cfg(test)]
#[test]
fn dump_scene_for_preview() {
    if let Ok(p) = std::env::var("SKY_DUMP") { std::fs::write(p, scene()).unwrap(); }
}
