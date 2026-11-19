//! ลูกแก้วพลัง: บอกว่าวันนี้ "พลังลูกแก้ว" (โควตา AI ฟรีรายวัน) เหลือเท่าไร อยู่บนหัวแชตแม่หมอ
//!
//! หน้าตา: ลูกแก้วกลมบนแท่นทอง ข้างในมีน้ำเรืองแสงที่ระดับลดลงตามพลังที่ใช้ไป มีหน้าน่ารักบนแก้ว
//!
//! | สถานะ   | เมื่อไหร่                                   | หน้าตา                                                  |
//! |---------|---------------------------------------------|---------------------------------------------------------|
//! | Bright  | ใช้ไปไม่ถึง 80%                              | น้ำม่วงกระเพื่อม ตาแป๋ว ดาวลอยวนรอบลูกแก้ว               |
//! | Low     | ใช้ไป 80% ขึ้นไป (ยังใช้ได้)                  | น้ำเหลือก้นลูก แสงกะพริบ ตาง่วง เหงื่อตก                  |
//! | Backup  | ลูกแก้วหลักหมด แต่มีลูกแก้วสำรอง              | ลูกหลักหลับ (zzz ลอย) + ลูกแก้วจิ๋วสีฟ้าเด้งออกมาช่วย      |
//! | Out     | ลูกแก้วหลักหมด และไม่มีตัวสำรอง                | น้ำสีเทา หลับ มีรอยร้าวเล็กๆ                              |
//!
//! แตะที่ลูกแก้ว → การ์ดเล็กเด้งออกมาอธิบาย (ข้อความยาวไม่ต้องค้างบนจอตลอดเหมือนแถบเดิม)
//! ภาพเป็น SVG ล้วน การเคลื่อนไหวทั้งหมดเป็น CSS ใน style.css หัวข้อ "ลูกแก้วพลัง" (ปิดเองเมื่อเครื่องตั้งลดการเคลื่อนไหว)

use std::sync::atomic::{AtomicU32, Ordering};

use leptos::prelude::*;

use crate::i18n::{tr, Lang};
use crate::state::AppState;

/// ข้อมูลพลังจากเซิร์ฟเวอร์ (GET /api/ask/quota)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Power {
    /// พลังที่ใช้ไปวันนี้ (Neurons โดยประมาณ)
    pub used: f64,
    pub limit: f64,
    /// มีลูกแก้วสำรอง (AI เจ้าอื่น) รับช่วงต่อได้
    pub backup: bool,
    /// เซิร์ฟเวอร์ลองเรียก AI หลักจริงแล้ว: Some(true) = ยังใช้ได้ (แม้ตัวเลขจะนับว่าเต็ม), Some(false) = ใช้ไม่ได้
    pub main_ok: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Bright,
    Low,
    Backup,
    Out,
}

impl State {
    fn key(self) -> &'static str {
        match self {
            State::Bright => "bright",
            State::Low => "low",
            State::Backup => "backup",
            State::Out => "out",
        }
    }
}

impl Power {
    /// สัดส่วนที่ใช้ไป 0..1
    pub fn used_ratio(&self) -> f64 {
        if self.limit > 0.0 { (self.used / self.limit).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// ลูกแก้วหลักหมดจริงไหม: ตัวเลขนับว่าเต็ม และเซิร์ฟเวอร์ไม่ได้ยืนยันว่ายังใช้ได้
    pub fn main_empty(&self) -> bool {
        self.main_ok == Some(false) || (self.used_ratio() >= 1.0 && self.main_ok != Some(true))
    }

    pub fn state(&self) -> State {
        match (self.main_empty(), self.backup) {
            (true, true) => State::Backup,
            (true, false) => State::Out,
            (false, _) if self.used_ratio() >= 0.8 => State::Low,
            _ => State::Bright,
        }
    }

    /// ระดับน้ำในลูกแก้วหลัก 0..1 (หมดจริง = เหลือติดก้น ไม่ใช่ว่างเปล่า จะได้ยังเห็นว่าเป็นน้ำ)
    pub fn fill(&self) -> f64 {
        if self.main_empty() {
            0.05
        } else {
            (1.0 - self.used_ratio()).max(0.08)
        }
    }
}

/// ลำดับเลขกันชื่อ id ใน SVG ชนกัน (หน้าเดียวมีลูกแก้วได้หลายลูก: บนหัวแชต + ในการ์ดอธิบาย)
static NEXT_ID: AtomicU32 = AtomicU32::new(0);

/// SVG ลูกแก้ว (viewBox 0 0 96 96) — ทุกชิ้นมี class ให้ CSS ซ่อน/ขยับตามสถานะ
fn orb_svg() -> String {
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    // ผิวน้ำเป็นคลื่นยาวเกินลูกแก้ว เลื่อนซ้ายวนไปเรื่อยๆ (ระยะเลื่อน = ความยาวคลื่น 1 ลูก = 24 → ต่อกันไม่มีรอยสะดุด)
    let wave = |amp: f64| {
        let mut d = String::from("M-48 0");
        let mut x = -48.0;
        while x < 144.0 {
            d.push_str(&format!(" q6 {:.1} 12 0 t12 0", -amp));
            x += 24.0;
        }
        d.push_str(" V80 H-48 Z");
        d
    };
    let (front, back) = (wave(3.2), wave(2.4));
    format!(
        r##"<svg class="orb-svg" viewBox="0 0 96 96" aria-hidden="true" focusable="false">
<defs>
  <clipPath id="orb-cp-{n}"><circle cx="44" cy="42" r="26.5"/></clipPath>
  <radialGradient id="orb-glass-{n}" cx="36%" cy="30%" r="75%">
    <stop offset="0" stop-color="#fff" stop-opacity=".95"/>
    <stop offset=".45" style="stop-color:var(--orb-glass);stop-opacity:.55"/>
    <stop offset="1" style="stop-color:var(--orb-glass);stop-opacity:.9"/>
  </radialGradient>
  <linearGradient id="orb-liq-{n}" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" style="stop-color:var(--orb-liq-top)"/>
    <stop offset="1" style="stop-color:var(--orb-liq-bottom)"/>
  </linearGradient>
  <radialGradient id="orb-halo-{n}">
    <stop offset=".55" style="stop-color:var(--orb-halo);stop-opacity:.75"/>
    <stop offset="1" style="stop-color:var(--orb-halo);stop-opacity:0"/>
  </radialGradient>
  <linearGradient id="orb-mini-{n}" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#bfeaff"/>
    <stop offset="1" stop-color="#4f9ff0"/>
  </linearGradient>
</defs>
<circle class="orb-halo" cx="44" cy="42" r="40" fill="url(#orb-halo-{n})"/>
<g class="orb-stand">
  <path d="M27 69 Q44 62 61 69 L66 80 Q44 86 22 80 Z"/>
  <path class="orb-stand-band" d="M24.5 75 Q44 80 63.5 75"/>
  <circle class="orb-gem" cx="44" cy="76.5" r="2.4"/>
</g>
<circle class="orb-glass" cx="44" cy="42" r="27" fill="url(#orb-glass-{n})"/>
<g clip-path="url(#orb-cp-{n})">
  <g class="orb-level">
    <g class="orb-wave back"><path d="{back}" fill="url(#orb-liq-{n})"/></g>
    <g class="orb-wave front"><path d="{front}" fill="url(#orb-liq-{n})"/></g>
    <g class="orb-bubbles"><circle cx="34" cy="20" r="1.6"/><circle cx="50" cy="26" r="1.2"/><circle cx="42" cy="32" r="1.9"/></g>
  </g>
  <path class="orb-crack" d="M58 22 l-5 7 l4 3 l-6 8"/>
</g>
<g class="orb-face">
  <g class="eyes happy"><ellipse cx="35" cy="45" rx="2.6" ry="3.3"/><ellipse cx="53" cy="45" rx="2.6" ry="3.3"/><circle class="shine" cx="36" cy="43.6" r=".9"/><circle class="shine" cx="54" cy="43.6" r=".9"/></g>
  <g class="eyes tired"><path d="M31.5 45.5 q3.5 -2 7 0"/><path d="M49.5 45.5 q3.5 -2 7 0"/></g>
  <g class="eyes sleep"><path d="M31.5 44 q3.5 3.2 7 0"/><path d="M49.5 44 q3.5 3.2 7 0"/></g>
  <path class="mouth smile" d="M40.5 50.5 q3.5 3 7 0"/>
  <ellipse class="mouth o" cx="44" cy="51.8" rx="1.8" ry="2.1"/>
  <ellipse class="blush" cx="29.5" cy="50" rx="3.2" ry="1.8"/><ellipse class="blush" cx="58.5" cy="50" rx="3.2" ry="1.8"/>
  <path class="sweat" d="M64 30 q-3 5 0 7 q3 -2 0 -7 Z"/>
</g>
<path class="orb-shine" d="M26 33 Q29 21 40 17"/>
<circle class="orb-shine-dot" cx="25.5" cy="39" r="1.7"/>
<circle class="orb-rim" cx="44" cy="42" r="27"/>
<g class="orb-orbit">
  <path class="spark s1" d="M44 7 l1.6 4 l4 1.6 l-4 1.6 l-1.6 4 l-1.6 -4 l-4 -1.6 l4 -1.6 Z"/>
  <path class="spark s2" d="M79 46 l1.2 3 l3 1.2 l-3 1.2 l-1.2 3 l-1.2 -3 l-3 -1.2 l3 -1.2 Z"/>
  <path class="spark s3" d="M11 52 l1 2.4 l2.4 1 l-2.4 1 l-1 2.4 l-1 -2.4 l-2.4 -1 l2.4 -1 Z"/>
</g>
<g class="orb-zzz"><text class="z z1" x="64" y="20">z</text><text class="z z2" x="71" y="12">z</text><text class="z z3" x="78" y="5">Z</text></g>
<g class="orb-mini">
  <g class="orb-mini-in">
    <circle cx="80" cy="66" r="11" fill="url(#orb-mini-{n})"/>
    <path class="mini-shine" d="M73 63 Q74.5 58 79 56.5"/>
    <circle class="mini-rim" cx="80" cy="66" r="11"/>
    <circle class="mini-eye" cx="76.6" cy="67" r="1.3"/><circle class="mini-eye" cx="83.4" cy="67" r="1.3"/>
    <path class="mini-mouth" d="M78.4 70 q1.6 1.5 3.2 0"/>
    <path class="mini-spark" d="M91 52 l1 2.4 l2.4 1 l-2.4 1 l-1 2.4 l-1 -2.4 l-2.4 -1 l2.4 -1 Z"/>
  </g>
</g>
</svg>"##
    )
}

/// ข้อความในการ์ดอธิบาย: (หัวข้อ, รายละเอียด)
fn copy(l: Lang, s: State, p: &Power) -> (String, String) {
    let pct = (p.used_ratio() * 100.0).round();
    let left = (100.0 - pct).max(0.0);
    match (s, l) {
        (State::Bright, Lang::Th) => ("ลูกแก้วพลังเต็มเปี่ยม ✨".into(), format!("แม่หมอพร้อมดูดวงการเงินให้เลยค่ะ วันนี้ใช้พลังไปราว {pct:.0}%")),
        (State::Bright, Lang::En) => ("Crystal ball fully charged ✨".into(), format!("Madam Meow is ready to read your money fortune. About {pct:.0}% of today's power used.")),
        (State::Low, Lang::Th) => (
            "ลูกแก้วเริ่มง่วงแล้ว".into(),
            if p.backup {
                format!("พลังเหลือราว {left:.0}% ถ้าหมดเมื่อไหร่ ลูกแก้วสำรองจะมาช่วยตอบแทนให้อัตโนมัติ คุยต่อได้ไม่สะดุดค่ะ")
            } else {
                format!("พลังเหลือราว {left:.0}% ถ้าหมด แม่หมอจะพักจนถึง 7 โมงเช้านะคะ")
            },
        ),
        (State::Low, Lang::En) => (
            "The crystal ball is getting sleepy".into(),
            if p.backup {
                format!("About {left:.0}% left. When it runs out, the backup crystal ball takes over automatically — chat keeps working.")
            } else {
                format!("About {left:.0}% left. When it runs out, Madam Meow rests until 7 AM.")
            },
        ),
        (State::Backup, Lang::Th) => (
            "ลูกแก้วหลักหลับพักผ่อนอยู่ 💤".into(),
            "ตอนนี้ลูกแก้วสำรองช่วยตอบแทน คุยได้ตามปกติค่ะ คำตอบอาจต่างสไตล์ไปนิดนึง".into(),
        ),
        (State::Backup, Lang::En) => (
            "The main crystal ball is napping 💤".into(),
            "A backup crystal ball is answering for now — chat works as usual, replies may sound a little different.".into(),
        ),
        (State::Out, Lang::Th) => (
            "ลูกแก้วหมดพลังทุกลูกแล้ว".into(),
            "พักก่อนนะคะ ระหว่างนี้ถาม \"ซื้อ X บาทได้ไหม\" หรือ \"ใช้วันละ X อยู่ได้ถึงวันไหน\" ได้ แม่หมอคิดเลขเองได้ค่ะ".into(),
        ),
        (State::Out, Lang::En) => (
            "Every crystal ball is out of power".into(),
            "Taking a short rest. You can still ask \"Can I buy X?\" or \"How long will X a day last?\" — those are calculated on your phone.".into(),
        ),
    }
}

/// ป้ายสั้นข้างลูกแก้ว (สถานะปกติไม่มีป้าย ให้ลูกแก้วพูดแทน)
fn tag(l: Lang, s: State) -> Option<&'static str> {
    match s {
        State::Bright => None,
        State::Low => Some(tr(l, "ใกล้หมด", "low")),
        State::Backup => Some(tr(l, "ใช้สำรอง", "backup")),
        State::Out => Some(tr(l, "พัก", "resting")),
    }
}

/// ลูกแก้วพลังบนหัวแชต (ไม่มีข้อมูล = ไม่แสดงอะไร)
#[component]
pub fn PowerOrb(st: AppState, power: RwSignal<Option<Power>>) -> impl IntoView {
    let open = RwSignal::new(false);
    // SVG สร้างครั้งเดียวต่อลูก (สถานะเปลี่ยน = เปลี่ยน class/ตัวแปร CSS เท่านั้น แอนิเมชันเลยไม่สะดุด)
    let (small, big) = (StoredValue::new(orb_svg()), StoredValue::new(orb_svg()));
    let state = Memo::new(move |_| power.get().map(|p| p.state()));
    let fill = Memo::new(move |_| power.get().map(|p| p.fill()).unwrap_or(1.0));
    // wet = น้ำท่วมถึงหน้า → หน้าใช้สีเข้มเสมอ (ธีมมืดเส้นเป็นสีอ่อน จะจมหายไปในน้ำสีพาสเทล)
    let class = move |extra: &str| {
        let wet = if fill.get() >= 0.45 { " wet" } else { "" };
        format!("orb {extra} s-{}{wet}", state.get().map(State::key).unwrap_or("bright"))
    };
    let style = move || format!("--fill:{:.3}", fill.get());
    let close = move || open.set(false);
    view! {
        <Show when=move || state.get().is_some()>
            <div class="orb-wrap">
                <button
                    type="button"
                    class=move || class("orb-btn")
                    style=style
                    aria-expanded=move || open.get().to_string()
                    aria-label=move || {
                        let l = st.lang.get();
                        power.get().map(|p| copy(l, p.state(), &p).0).unwrap_or_default()
                    }
                    on:click=move |_| open.update(|o| *o = !*o)
                >
                    <span class="orb-art" inner_html=small.get_value()></span>
                    {move || state.get().and_then(|s| tag(st.lang.get(), s)).map(|t| view! { <span class="orb-tag">{t}</span> })}
                </button>
                <Show when=move || open.get()>
                    // แตะที่ว่างตรงไหนก็ได้ = ปิด
                    <div class="orb-scrim" on:click=move |_| close()></div>
                    <div
                        class=move || class("orb-pop")
                        style=style
                        role="dialog"
                        aria-modal="false"
                        tabindex="-1"
                        on:keydown=move |e| if e.key() == "Escape" { close() }
                    >
                        <span class="orb-art big" inner_html=big.get_value()></span>
                        {move || power.get().map(|p| {
                            let l = st.lang.get();
                            let s = p.state();
                            let (title, body) = copy(l, s, &p);
                            // จุด 10 ดวง = พลังที่เหลือของลูกแก้วหลัก
                            let lit = ((1.0 - p.used_ratio()) * 10.0).round() as usize;
                            let lit = if p.main_empty() { 0 } else { lit.max(1) };
                            view! {
                                <div class="orb-copy">
                                    <b class="hand">{title}</b>
                                    <p>{body}</p>
                                    <div class="orb-dots" aria-hidden="true">
                                        {(0..10).map(|i| view! { <i class=if i < lit { "on" } else { "" } style=format!("--d:{i}")></i> }).collect_view()}
                                    </div>
                                    <p class="orb-foot">
                                        {match s {
                                            State::Bright | State::Low => tr(l, "พลังเติมเต็มใหม่ทุกวัน 07:00 น.", "Recharges every day at 7 AM"),
                                            State::Backup | State::Out => tr(l, "ลูกแก้วหลักตื่นอีกที 07:00 น.", "The main crystal ball wakes at 7 AM"),
                                        }}
                                        " · "
                                        {tr(l, "ตัวเลขพลังเป็นค่าประมาณ", "power is an estimate")}
                                    </p>
                                </div>
                            }
                        })}
                        <button type="button" class="orb-x" aria-label=move || tr(st.lang.get(), "ปิด", "Close") on:click=move |_| close()>"×"</button>
                    </div>
                </Show>
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(used: f64, backup: bool, main_ok: Option<bool>) -> Power {
        Power { used, limit: 10_000.0, backup, main_ok }
    }

    #[test]
    fn states() {
        assert_eq!(p(1_000.0, true, None).state(), State::Bright);
        assert_eq!(p(8_500.0, false, None).state(), State::Low);
        assert_eq!(p(10_000.0, true, None).state(), State::Backup);
        assert_eq!(p(10_000.0, false, None).state(), State::Out);
        // นับว่าเต็ม แต่เซิร์ฟเวอร์ลองแล้วยังใช้ได้ → ใกล้หมด (ไม่ใช่หลับ)
        assert_eq!(p(10_000.0, true, Some(true)).state(), State::Low);
        // ตัวเลขยังไม่เต็ม แต่เรียกจริงแล้วใช้ไม่ได้ → ใช้สำรอง
        assert_eq!(p(2_000.0, true, Some(false)).state(), State::Backup);
    }

    #[test]
    fn fill_level() {
        assert!((p(0.0, true, None).fill() - 1.0).abs() < 1e-9);
        assert!((p(5_000.0, true, None).fill() - 0.5).abs() < 1e-9);
        assert!((p(9_900.0, true, Some(true)).fill() - 0.08).abs() < 1e-9);
        assert!((p(10_000.0, true, None).fill() - 0.05).abs() < 1e-9);
    }

    #[test]
    fn svg_ids_are_unique() {
        let (a, b) = (orb_svg(), orb_svg());
        let id = |s: &str| s.split("orb-cp-").nth(1).and_then(|r| r.split('"').next()).map(str::to_string);
        assert_ne!(id(&a), id(&b));
    }
}
