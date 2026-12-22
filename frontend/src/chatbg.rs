//! พื้นหลังหน้าแชต: ให้ผู้ใช้เลือกบรรยากาศได้ 7 แบบ (จำไว้ในเครื่อง)
//!
//! แต่ละแบบ = ชั้น `.chat-bg` ข้างหลังบทสนทนา: SVG ฉาก (ม่าน พระจันทร์ เมฆ ชั้นวาง …) + CSS ไล่สี/ลวดลาย/การขยับเบาๆ
//! สีทั้งหมดอยู่ใน style.css หัวข้อ "พื้นหลังแชต" (มีทั้งธีมสว่างและมืด · หยุดขยับเมื่อเครื่องตั้งลดการเคลื่อนไหว)
//! SVG ใช้ preserveAspectRatio="xMidYMid slice" → เต็มจอทุกขนาด (มือถือ/แผงขวาบนจอกว้าง/รูปตัวอย่างจิ๋ว)

use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;

use crate::i18n::{tr, Lang};

const KEY: &str = "piggynote.chat_bg";

/// (รหัส, ชื่อไทย, ชื่ออังกฤษ, ไอคอน)
pub const ALL: [(&str, &str, &str, &str); 10] = [
    ("notebook", "สมุดจด", "Notebook", "📒"),
    ("mystic", "ห้องดูดวง", "Fortune room", "🔮"),
    ("night", "คืนดาว", "Starry night", "🌙"),
    ("meadow", "ทุ่งยามเช้า", "Morning meadow", "☀️"),
    ("piggy", "ห้องกระปุก", "Piggy room", "🐷"),
    ("candy", "ลูกกวาด", "Candy", "🍬"),
    ("plain", "เรียบๆ", "Plain", "⬜"),
    ("poke-totodile", "ลำธารวานิโนโกะ", "Totodile river", "🐊"),
    ("poke-snorlax", "ทุ่งหิ่งห้อยคาบิกอน", "Snorlax meadow", "🌿"),
    ("poke-psyduck", "คืนดาวตกโกดัก", "Psyduck starfall", "🌠"),
];

pub fn is_pokemon_bg(key: &str) -> bool {
    key.starts_with("poke-")
}

/// ผู้ใช้เคยกดเลือกพื้นหลังเองแล้วหรือยัง
pub fn has_saved() -> bool {
    LocalStorage::get::<String>(KEY).is_ok()
}

/// พื้นหลังที่เลือกไว้ (ค่าเริ่มต้น: สมุดจด — เข้ากับลายมือ/กระดาษของทั้งแอป)
pub fn load() -> &'static str {
    let saved: Option<String> = LocalStorage::get(KEY).ok();
    saved.and_then(|s| ALL.iter().find(|b| b.0 == s).map(|b| b.0)).unwrap_or("notebook")
}

/// พื้นหลังเริ่มต้นตามแพ็กธีม (ถ้าผู้ใช้ยังไม่เคยเลือกเอง)
pub fn load_for(pack: crate::pack::ThemePack) -> &'static str {
    if has_saved() {
        load()
    } else if pack.is_pokemon() {
        "poke-totodile"
    } else {
        "notebook"
    }
}

pub fn save(key: &str) {
    let _ = LocalStorage::set(KEY, key);
}

pub fn name(key: &str, l: Lang) -> &'static str {
    ALL.iter().find(|b| b.0 == key).map(|b| tr(l, b.1, b.2)).unwrap_or("")
}

/// ดาว 4 แฉกที่ (x, y) ขนาด r
fn spark(x: f64, y: f64, r: f64, i: usize) -> String {
    let q = r * 0.28;
    format!(
        r#"<path class="tw" style="--i:{i}" d="M{x} {y0} Q{xq1} {yq1} {x1} {y} Q{xq1} {yq2} {x} {y1} Q{xq2} {yq2} {x0} {y} Q{xq2} {yq1} {x} {y0}Z"/>"#,
        y0 = y - r, y1 = y + r, x0 = x - r, x1 = x + r, xq1 = x + q, xq2 = x - q, yq1 = y - q, yq2 = y + q
    )
}

/// ฉาก SVG ของแต่ละแบบ (ว่าง = ใช้แค่ CSS)
fn scene(key: &str) -> String {
    let svg = |inner: String| format!(r#"<svg class="bg-svg" viewBox="0 0 400 800" preserveAspectRatio="xMidYMid slice" aria-hidden="true" focusable="false">{inner}</svg>"#);
    match key {
        // ม่านกำมะหยี่สองข้าง + พู่ทอง + ดาวกะพริบ + ลูกแก้วเรืองแสงไกลๆ บนโต๊ะคลุมผ้า
        "mystic" => {
            let stars: String = [(70.0, 190.0, 7.0), (330.0, 150.0, 9.0), (300.0, 330.0, 6.0), (95.0, 420.0, 8.0), (210.0, 120.0, 5.0), (350.0, 520.0, 6.0)]
                .iter().enumerate().map(|(i, (x, y, r))| spark(*x, *y, *r, i)).collect();
            svg(format!(
                r#"<g class="curtain l"><path d="M0 0 H150 Q118 70 128 150 Q86 120 62 200 Q40 150 0 230 Z"/><path class="fold" d="M38 0 Q48 90 34 180 M80 0 Q92 70 82 150 M118 0 Q122 50 116 110"/><circle class="tassel" cx="62" cy="206" r="7"/></g>
<g class="curtain r"><path d="M400 0 H250 Q282 70 272 150 Q314 120 338 200 Q360 150 400 230 Z"/><path class="fold" d="M362 0 Q352 90 366 180 M320 0 Q308 70 318 150 M282 0 Q278 50 284 110"/><circle class="tassel" cx="338" cy="206" r="7"/></g>
<path class="valance" d="M0 0 H400 V26 Q370 46 340 26 Q310 46 280 26 Q250 46 220 26 Q190 46 160 26 Q130 46 100 26 Q70 46 40 26 Q20 40 0 28 Z"/>
<g class="stars">{stars}</g>
<ellipse class="table" cx="200" cy="840" rx="260" ry="110"/>
<circle class="orb-glow" cx="200" cy="700" r="90"/><circle class="orb-ball" cx="200" cy="700" r="38"/><path class="orb-hi" d="M180 684 Q186 670 200 666"/>"#
            ))
        }
        // พระจันทร์เสี้ยว + ดาวระยิบ + ดาวตกนานๆ ครั้ง + เนินเขาสีเข้ม
        "night" => {
            let stars: String = [(40.0, 120.0, 1.6), (120.0, 60.0, 1.2), (180.0, 210.0, 1.8), (260.0, 90.0, 1.3), (60.0, 300.0, 1.4), (230.0, 340.0, 1.1), (340.0, 260.0, 1.7), (150.0, 420.0, 1.2), (300.0, 470.0, 1.5), (90.0, 520.0, 1.3), (360.0, 380.0, 1.0), (20.0, 440.0, 1.6)]
                .iter().enumerate().map(|(i, (x, y, r))| format!(r#"<circle class="tw dot" style="--i:{i}" cx="{x}" cy="{y}" r="{r}"/>"#)).collect();
            let big: String = [(90.0, 170.0, 6.0), (290.0, 300.0, 7.0), (200.0, 520.0, 5.0)].iter().enumerate().map(|(i, (x, y, r))| spark(*x, *y, *r, i + 3)).collect();
            svg(format!(
                r#"<circle class="moon-glow" cx="320" cy="110" r="70"/><path class="moon" d="M322 62 A50 50 0 1 0 352 152 A40 40 0 1 1 322 62 Z"/>
<g class="stars">{stars}{big}</g>
<path class="shoot" d="M60 90 L150 140"/>
<path class="hill b" d="M0 690 Q90 640 180 680 T400 660 V800 H0 Z"/><path class="hill f" d="M0 730 Q120 690 230 725 T400 715 V800 H0 Z"/>"#
            ))
        }
        // ดวงอาทิตย์ยามเช้า + เมฆลอยช้าๆ + เนินหญ้า + ดอกไม้จุดเล็กๆ
        "meadow" => {
            let cloud = |x: f64, y: f64, s: f64, c: &str| format!(
                r#"<g class="cloud {c}" transform="translate({x} {y}) scale({s})"><path d="M0 40 Q0 18 24 20 Q32 0 56 6 Q76 -6 90 14 Q116 10 116 34 Q120 52 98 52 H14 Q0 52 0 40 Z"/></g>"#
            );
            let flowers: String = [(40.0, 742.0), (110.0, 768.0), (190.0, 750.0), (262.0, 772.0), (330.0, 746.0), (372.0, 776.0)]
                .iter().enumerate().map(|(i, (x, y))| format!(r#"<g class="flower" style="--i:{i}"><circle cx="{x}" cy="{y}" r="5"/><circle class="mid" cx="{x}" cy="{y}" r="2"/></g>"#)).collect();
            svg(format!(
                r#"<circle class="sun-glow" cx="70" cy="110" r="80"/><circle class="sun" cx="70" cy="110" r="34"/>
{}{}{}
<path class="hill b" d="M0 650 Q110 600 220 640 T400 620 V800 H0 Z"/><path class="hill f" d="M0 700 Q140 660 260 700 T400 690 V800 H0 Z"/>{flowers}"#,
                cloud(180.0, 70.0, 0.9, "c1"),
                cloud(20.0, 250.0, 0.7, "c2"),
                cloud(250.0, 380.0, 0.8, "c3")
            ))
        }
        // ผนังลายจุด + ชั้นวางไม้ที่มีกระปุกหมู/กองเหรียญ + เหรียญลอยวิบวับ
        "piggy" => {
            let pig = |x: f64, s: f64| format!(
                r#"<g class="pig" transform="translate({x} 560) scale({s})"><ellipse cx="0" cy="-26" rx="34" ry="26"/><circle class="snout" cx="30" cy="-26" r="9"/><path class="ear" d="M-10 -48 L-2 -64 L6 -46 Z"/><rect x="-22" y="-6" width="8" height="10" rx="3"/><rect x="12" y="-6" width="8" height="10" rx="3"/><rect class="slot" x="-10" y="-50" width="18" height="4" rx="2"/></g>"#
            );
            let coins: String = [(70.0, 360.0), (320.0, 300.0), (200.0, 220.0), (110.0, 140.0), (300.0, 120.0)]
                .iter().enumerate().map(|(i, (x, y))| format!(r#"<g class="coin" style="--i:{i}"><circle cx="{x}" cy="{y}" r="11"/><text x="{x}" y="{}" text-anchor="middle">฿</text></g>"#, y + 4.5)).collect();
            svg(format!(
                r#"<g class="coins">{coins}</g>
<rect class="shelf" x="20" y="562" width="360" height="12" rx="4"/><path class="bracket" d="M60 574 V600 M340 574 V600"/>
{}{}<g class="stack" transform="translate(205 560)"><rect x="-16" y="-10" width="32" height="8" rx="4"/><rect x="-16" y="-19" width="32" height="8" rx="4"/><rect x="-16" y="-28" width="32" height="8" rx="4"/></g>
{}"#,
                pig(120.0, 1.0),
                pig(300.0, 0.8),
                [(56.0, 470.0, 5.0), (346.0, 440.0, 6.0), (250.0, 500.0, 4.0)].iter().enumerate().map(|(i, (x, y, r))| spark(*x, *y, *r, i)).collect::<String>()
            ))
        }
        // ลูกกวาดลอยฟุ้ง (วงกลม/ลูกอมห่อ) บนพื้นพาสเทลไล่สี
        "candy" => {
            let sweets: String = [(60.0, 120.0, 0), (320.0, 200.0, 1), (140.0, 330.0, 2), (280.0, 470.0, 0), (80.0, 600.0, 1), (340.0, 680.0, 2), (200.0, 60.0, 1)]
                .iter().enumerate().map(|(i, (x, y, k))| match k {
                    0 => format!(r#"<g class="sweet s{k}" style="--i:{i}"><circle cx="{x}" cy="{y}" r="16"/><path d="M{} {y} a16 16 0 0 1 32 0" class="swirl"/></g>"#, x - 16.0),
                    1 => format!(r#"<g class="sweet s{k}" style="--i:{i}"><rect x="{}" y="{}" width="34" height="20" rx="10"/><path d="M{} {} l-12 -8 v16 Z M{} {} l12 -8 v16 Z"/></g>"#, x - 17.0, y - 10.0, x - 17.0, y, x + 17.0, y),
                    _ => format!(r#"<g class="sweet s{k}" style="--i:{i}"><circle cx="{x}" cy="{y}" r="13"/><rect x="{}" y="{}" width="4" height="30" rx="2"/></g>"#, x - 2.0, y + 11.0),
                }).collect();
            svg(sweets)
        }
        // สมุด: เส้นบรรทัด/เส้นขอบใช้ CSS · มุมมีรูปวาดเล่นด้วยปากกา
        "notebook" => svg(
            r#"<g class="doodle"><path d="M330 92 l6 14 l15 1 l-11 10 l4 15 l-14 -8 l-13 8 l3 -15 l-11 -10 l15 -1 Z"/><path d="M60 700 q10 -16 22 -4 q12 -12 22 4 q-4 16 -22 26 q-18 -10 -22 -26 Z"/><path d="M300 690 q30 -24 60 0" /><path d="M318 682 v-14 M342 682 v-14"/></g>"#.to_string(),
        ),
        // ฉากสีเทียนโปเกม่อน: ประกายหิ่งห้อย/ดาวระยิบเบาๆ ทับบนภาพประกอบ (ภาพจริงอยู่ใน CSS)
        "poke-totodile" | "poke-snorlax" | "poke-psyduck" => {
            let glow: String = [(64.0, 140.0, 5.5), (332.0, 190.0, 6.5), (120.0, 390.0, 4.5), (308.0, 510.0, 5.0), (88.0, 630.0, 6.0)]
                .iter().enumerate().map(|(i, (x, y, r))| spark(*x, *y, *r, i)).collect();
            svg(format!(r#"<g class="poke-sparks">{glow}</g>"#))
        }
        _ => String::new(),
    }
}

/// ชั้นพื้นหลัง (ใช้ทั้งในหน้าแชตและรูปตัวอย่างในตัวเลือก)
#[component]
pub fn ChatBg(#[prop(into)] kind: Signal<&'static str>, #[prop(optional)] mini: bool) -> impl IntoView {
    view! {
        {move || {
            let k = kind.get();
            if !mini && crate::pack::scene_video_for_key(k).is_some() {
                let sk = Signal::derive(move || kind.get());
                view! {
                    <div class=format!("chat-bg bg-{k}") aria-hidden="true">
                        <crate::pack::PokeSceneVideo class="chat-bg-vid" scene_key=sk/>
                        <div class="chat-bg-ov" inner_html=scene(k)></div>
                    </div>
                }
                .into_any()
            } else {
                view! { <div class=format!("chat-bg bg-{k}{}", if mini { " mini" } else { "" }) aria-hidden="true" inner_html=scene(k)></div> }
                    .into_any()
            }
        }}
    }
}

/// แผ่นเลือกพื้นหลัง (เลื่อนขึ้นจากล่างของหน้าแชต) — แตะแล้วเปลี่ยนทันที
#[component]
pub fn BgPicker(lang: Signal<Lang>, current: RwSignal<&'static str>, open: RwSignal<bool>) -> impl IntoView {
    let st = crate::state::use_app();
    let tile = move |i: usize, (key, th, en, icon): (&'static str, &'static str, &'static str, &'static str)| {
        view! {
            <button type="button" class="bg-tile" class:on=move || current.get() == key style=format!("--k:{i}")
                aria-pressed=move || (current.get() == key).to_string()
                on:click=move |_| { current.set(key); save(key); }>
                <span class="bg-prev"><ChatBg kind=Signal::derive(move || key) mini=true/><i class="bg-check" aria-hidden="true">"✓"</i></span>
                <span class="bg-name"><span aria-hidden="true">{icon}</span>" "{move || tr(lang.get(), th, en)}</span>
            </button>
        }
    };
    view! {
        <div class="bg-scrim" on:click=move |_| open.set(false)></div>
        <div class="bg-sheet" role="dialog" aria-label=move || tr(lang.get(), "เลือกพื้นหลังแชต", "Chat background")>
            <div class="bg-sheet-head">
                <b class="hand">{move || tr(lang.get(), "พื้นหลังแชต", "Chat background")}</b>
                <button type="button" class="bg-done" on:click=move |_| open.set(false)>{move || tr(lang.get(), "เสร็จ", "Done")}</button>
            </div>
            <div class="bg-grid">
                {move || {
                    let owns_poke = st.owns_pack(crate::pack::ThemePack::Pokemon);
                    let poke_first = st.pack.get().is_pokemon() && owns_poke;
                    let mut items: Vec<(&'static str, &'static str, &'static str, &'static str)> = ALL
                        .into_iter()
                        .filter(|(k, ..)| !is_pokemon_bg(k) || owns_poke)
                        .collect();
                    if poke_first {
                        items.sort_by_key(|(k, ..)| !is_pokemon_bg(k));
                    }
                    items
                        .into_iter()
                        .enumerate()
                        .map(|(i, item)| tile(i, item))
                        .collect_view()
                }}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_name_and_svg_is_well_formed() {
        for (k, ..) in ALL {
            assert!(!name(k, Lang::Th).is_empty());
            let s = scene(k);
            assert_eq!(s.matches("<svg").count(), s.matches("</svg>").count(), "{k}");
            assert_eq!(s.matches("<g").count(), s.matches("</g>").count(), "{k}");
        }
    }
}
