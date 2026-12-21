//! สกินของทีมกระปุกจด — เปลี่ยนเองตามสภาพการเงินจริง
//!
//! ทุกตัว (น้องหมูและเพื่อนๆ) ใส่สกินเดียวกันพร้อมกัน เหมือนทั้งออฟฟิศแต่งชุดตามบรรยากาศวันนั้น
//!
//! สกินหนึ่งชุดมี 3 ชั้น เสียบเข้าไปในไฟล์ SVG ของตัวละครตรงตำแหน่งที่เตรียมไว้:
//! - `{BACK}`  หลังสุด: ผ้าคลุม / วงเหรียญ
//! - `{HEAD}`  อยู่ในกลุ่มหัว → หมวกขยับตามหัวเวลาตัวละครเคลื่อนไหว
//! - `{FRONT}` หน้าสุด: เมฆฝน / หิมะ / กระดาษสี / หัวใจ / เหงื่อ
//!
//! ชิ้นส่วนทุกชิ้นวาดครั้งเดียวในพิกัดของตัวเอง (หมวก: ก้นหมวกอยู่ที่ y=0 กลางหมวกที่ x=0)
//! แล้วย้ายไปวางบนตัวละครแต่ละตัวด้วย `Anchor` (ตำแหน่งหัว/ตัว + ขนาด + องศา)

use crate::cast::Who;
use crate::i18n::{tr, Lang};
use crate::pages::Snapshot;
use piggy_core::{plan::Projection, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skin {
    /// ข้อมูลยังน้อย ทายไม่ได้ — เพิ่งฟักจากไข่
    Hatchling,
    /// เงินจะไม่พอแล้ว / ติดลบ — มีเมฆฝนตามหัว
    Storm,
    /// วันนี้มีเงินเข้า — ปาร์ตี้!
    Payday,
    /// อยู่ในงบติดกัน 7 วันขึ้นไป — ฮีโร่ใส่ผ้าคลุม
    Hero,
    /// เงินพอใช้ยาวเกิน 2 เดือน — มงกุฎ + วงเหรียญ
    Tycoon,
    /// วันนี้ใช้เกินงบ — กระเป๋าหนาว หมวกไหมพรม + หิมะ
    Chilly,
    /// แนวโน้มเริ่มน่าห่วง — หมวกนิรภัย โหมดประหยัด
    Hardhat,
    /// ใช้น้อย อยู่ในงบสบายๆ — มงกุฎดอกไม้
    Blossom,
    /// ปกติ ค่อยๆ เติบโต — ต้นอ่อนบนหัว
    Sprout,
}

/// ทุกสกิน (ใช้ใน test ตรวจว่าใส่ได้ทุกตัว)
#[cfg(test)]
pub const ALL: [Skin; 9] = [
    Skin::Tycoon, Skin::Hero, Skin::Payday, Skin::Blossom, Skin::Sprout,
    Skin::Hardhat, Skin::Chilly, Skin::Storm, Skin::Hatchling,
];

impl Skin {
    /// เลือกสกินจากสภาพเงินตอนนี้ — เช็กจากเรื่องสำคัญสุดก่อน
    pub fn pick(snap: &Snapshot, income_today: bool) -> Skin {
        let warn = snap.warn();
        match snap.projection {
            Projection::NeedData => return Skin::Hatchling,
            Projection::Broke => return Skin::Storm,
            _ => {}
        }
        if snap.balance < 0.0 {
            return Skin::Storm;
        }
        if income_today {
            return Skin::Payday;
        }
        if !warn && snap.streak.as_ref().is_some_and(|s| s.current >= 7) {
            return Skin::Hero;
        }
        let long_runway = match snap.projection {
            Projection::Beyond { .. } => true,
            Projection::Until { days, .. } => days >= 60,
            _ => false,
        };
        if !warn && long_runway {
            return Skin::Tycoon;
        }
        if snap.over_today() {
            return Skin::Chilly;
        }
        if warn || snap.mood == piggy_core::discipline::Mood::Worried {
            return Skin::Hardhat;
        }
        if snap.mood == piggy_core::discipline::Mood::Happy {
            return Skin::Blossom;
        }
        Skin::Sprout
    }

    pub fn id(self) -> &'static str {
        match self {
            Skin::Hatchling => "hatchling",
            Skin::Storm => "storm",
            Skin::Payday => "payday",
            Skin::Hero => "hero",
            Skin::Tycoon => "tycoon",
            Skin::Chilly => "chilly",
            Skin::Hardhat => "hardhat",
            Skin::Blossom => "blossom",
            Skin::Sprout => "sprout",
        }
    }

    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Skin::Hatchling => tr(l, "ลูกเจี๊ยบเพิ่งฟัก", "Fresh Hatchling"),
            Skin::Storm => tr(l, "เมฆฝนตามหัว", "Little Raincloud"),
            Skin::Payday => tr(l, "ปาร์ตี้เงินเข้า", "Payday Party"),
            Skin::Hero => tr(l, "ฮีโร่นักออม", "Saving Hero"),
            Skin::Tycoon => tr(l, "เศรษฐีกระปุก", "Piggy Tycoon"),
            Skin::Chilly => tr(l, "กระเป๋าหนาว", "Chilly Wallet"),
            Skin::Hardhat => tr(l, "โหมดก่อสร้างงบ", "Budget Builder"),
            Skin::Blossom => tr(l, "สวนดอกไม้บาน", "Full Bloom"),
            Skin::Sprout => tr(l, "ต้นอ่อนค่อยๆ โต", "Little Sprout"),
        }
    }

}

// ───────────────────────── ตำแหน่งบนตัวละคร ─────────────────────────

/// จุดยึด: (x, y, ขนาด, องศา) ในพิกัดของไฟล์ SVG ตัวละครนั้น
#[derive(Clone, Copy)]
struct Anchor(f32, f32, f32, f32);

impl Anchor {
    fn wrap(self, inner: &str) -> String {
        let Anchor(x, y, s, r) = self;
        format!(r#"<g data-skt transform="translate({x} {y}) rotate({r}) scale({s})">{inner}</g>"#)
    }
}

/// จุดยึด 3 จุดของแต่ละตัว: หัว (ก้นหมวก), ตัว (หลังคอ สำหรับผ้าคลุม/วงเหรียญ), คอ (ผ้าพันคอ/เข็มกลัด)
fn anchors(who: Who) -> (Anchor, Anchor, Option<Anchor>) {
    match who {
        //            หัว: x, y, ขนาด, องศา                ตัว                                   คอ
        Who::Pig => (Anchor(112.0, 88.0, 2.0, -14.0), Anchor(124.0, 132.0, 1.75, 0.0), Some(Anchor(176.0, 150.0, 1.45, -62.0))),
        Who::Cat => (Anchor(60.0, 30.0, 1.0, 0.0), Anchor(60.0, 74.0, 1.0, 0.0), Some(Anchor(60.0, 73.5, 1.0, 0.0))),
        Who::Owl => (Anchor(60.0, 31.0, 1.0, 0.0), Anchor(60.0, 66.0, 1.05, 0.0), Some(Anchor(60.0, 80.0, 0.95, 0.0))),
        Who::Shiba => (Anchor(60.0, 31.0, 1.0, -4.0), Anchor(60.0, 76.0, 1.0, 0.0), Some(Anchor(60.0, 75.0, 1.0, 0.0))),
        Who::Rabbit => (Anchor(60.0, 33.0, 0.9, 0.0), Anchor(60.0, 78.0, 1.0, 0.0), Some(Anchor(60.0, 77.5, 0.95, 0.0))),
        Who::Squirrel => (Anchor(62.0, 31.0, 1.0, 4.0), Anchor(62.0, 78.0, 1.0, 0.0), Some(Anchor(62.0, 76.5, 1.0, 0.0))),
        Who::Sloth => (Anchor(60.0, 29.0, 1.0, 0.0), Anchor(60.0, 76.0, 1.0, 0.0), Some(Anchor(60.0, 75.5, 1.0, 0.0))),
        Who::Fox => (Anchor(60.0, 30.0, 1.0, 0.0), Anchor(60.0, 76.0, 1.0, 0.0), Some(Anchor(60.0, 79.0, 0.95, 0.0))),
        Who::Turtle => (Anchor(60.0, 24.0, 0.78, 0.0), Anchor(60.0, 66.0, 1.15, 0.0), Some(Anchor(60.0, 54.0, 0.72, 0.0))),
        Who::Raccoon => (Anchor(60.0, 30.0, 1.0, 0.0), Anchor(60.0, 76.0, 1.0, 0.0), Some(Anchor(60.0, 74.5, 1.0, 0.0))),
    }
}

// ───────────────────────── ชิ้นส่วนสกิน (วาดเอง) ─────────────────────────
// เส้นหมึกเดียวกับตัวละคร (#3b3355) + สีไล่ระดับ (#sk… ใน index.html) + ไฮไลต์ขาวบางๆ ให้ดูมีมิติ

const INK: &str = r##"stroke="#3b3355" stroke-width="3" stroke-linejoin="round" stroke-linecap="round""##;
const INK2: &str = r##"stroke="#3b3355" stroke-width="2" stroke-linejoin="round" stroke-linecap="round""##;
const INK_STYLE: &str = r##"stroke="#3b3355" stroke-linejoin="round" stroke-linecap="round""##;

/// ประกายสี่แฉกเล็กๆ (ใช้หลายสกิน) — `cls` = คลาสแอนิเมชัน, `k` = เลื่อนจังหวะ
fn spark(x: f32, y: f32, r: f32, fill: &str, k: u32) -> String {
    format!(
        r##"<g transform="translate({x} {y}) scale({r})"><path class="sk-twinkle" style="--k:{k}" d="M0 -5 C.6 -1.6 1.6 -.6 5 0 C1.6 .6 .6 1.6 0 5 C-.6 1.6 -1.6 .6 -5 0 C-1.6 -.6 -.6 -1.6 0 -5 Z" fill="{fill}" stroke="#3b3355" stroke-width="1.2" stroke-linejoin="round"/></g>"##
    )
}

/// เหรียญทอง (ใช้ในวงเหรียญ / ธนบัตรบิน)
fn coin(x: f32, y: f32, r: f32) -> String {
    format!(
        r##"<g transform="translate({x:.1} {y:.1})"><circle r="{r}" fill="url(#skGold)" stroke="#3b3355" stroke-width="1.8"/><circle r="{:.1}" fill="none" stroke="#e0a21c" stroke-width="1"/><path d="M{:.1} {:.1} a{:.1} {:.1} 0 0 1 {:.1} {:.1}" fill="none" stroke="#fff" stroke-width="1.2" stroke-linecap="round" opacity=".9"/></g>"##,
        r * 0.62, -r * 0.62, -r * 0.1, r * 0.6, r * 0.6, r * 0.45, -r * 0.42
    )
}

/// 👑 มงกุฎทองฝังพลอย 3 สี ปลายแหลมมีไข่มุก + แสงวิ้ง
fn crown() -> String {
    format!(
        r##"<path d="M-17 0 L-19.5 -18.5 L-10 -9.5 L0 -24 L10 -9.5 L19.5 -18.5 L17 0 Z" fill="url(#skGold)" {INK}/>
<path d="M-14.5 -6 L-15.8 -14 M-6 -10 L-1 -18" stroke="#fff" stroke-width="2" stroke-linecap="round" opacity=".85"/>
<rect x="-17.5" y="-6" width="35" height="7" rx="2.5" fill="#f2b230" {INK2}/>
<path d="M-15 -3.6 H15" stroke="#ffe08a" stroke-width="1.2" stroke-linecap="round"/>
<circle cx="-9.5" cy="-2.5" r="2.3" fill="#8fd3f4" {INK_STYLE} stroke-width="1.4"/>
<path d="M-1 -5.6 L3 -2.5 L0 1 L-3.6 -2.5 Z" transform="translate(.4 0)" fill="#ff6b8a" {INK_STYLE} stroke-width="1.4"/>
<circle cx="9.5" cy="-2.5" r="2.3" fill="#9be38a" {INK_STYLE} stroke-width="1.4"/>
<circle cx="-19.5" cy="-19.5" r="2.7" fill="#fffaf0" {INK_STYLE} stroke-width="1.5"/><circle cx="0" cy="-25" r="3" fill="#fffaf0" {INK_STYLE} stroke-width="1.5"/><circle cx="19.5" cy="-19.5" r="2.7" fill="#fffaf0" {INK_STYLE} stroke-width="1.5"/>
<circle cx="-.9" cy="-26" r=".9" fill="#fff"/>{}"##,
        spark(13.0, -14.0, 0.9, "#fff", 0)
    )
}

/// วงเหรียญทองหมุนรอบตัว + แสงทองเรืองหลังตัว
fn coin_halo() -> String {
    let coins: String = (0..8)
        .map(|i| {
            let a = (i as f32 * 45.0 + 10.0).to_radians();
            coin(45.0 * a.cos(), 41.0 * a.sin(), 5.4)
        })
        .collect();
    format!(r##"<ellipse class="sk-pulse" rx="52" ry="48" fill="url(#skGlow)"/><ellipse rx="45" ry="41" fill="none" stroke="#f2c14e" stroke-width="1.6" stroke-dasharray="2 5" opacity=".8"/><g class="sk-spin">{coins}</g>"##)
}

/// ประกายทองระยิบรอบตัว (ชั้นหน้าของเศรษฐี)
fn gold_sparkles() -> String {
    format!("{}{}{}", spark(-30.0, 6.0, 1.0, "#ffe27a", 0), spark(30.0, -2.0, 0.8, "#fff3b0", 1), spark(-22.0, 34.0, 0.7, "#ffe27a", 2))
}

/// 🦸 ผ้าคลุมฮีโร่ สองชั้น (ด้านนอกแดงไล่สี ซับในเข้ม) ปลิวตามลม
fn cape() -> String {
    format!(
        r##"<g class="sk-cape"><path d="M-15 -2 C-31 15 -38 36 -33 47 C-24 42 -12 46 0 43 C12 46 24 42 33 47 C38 36 31 15 15 -2 Z" fill="url(#skRed)" {INK}/>
<path d="M-12 3 C-23 17 -27 33 -25 41 M0 4 V40 M12 3 C23 17 27 33 25 41" fill="none" stroke="#c93347" stroke-width="2" stroke-linecap="round" opacity=".7"/>
<path d="M-11 0 C-19 9 -24 19 -26 27" fill="none" stroke="#ffb3b3" stroke-width="2.2" stroke-linecap="round" opacity=".8"/></g>"##
    )
}

/// เข็มกลัดดาวทองที่คอ (ติดผ้าคลุม)
fn hero_clasp() -> String {
    format!(
        r##"<path d="M-13 -1 Q0 5 13 -1" fill="none" stroke="#e2475a" stroke-width="3.4" stroke-linecap="round"/>
<circle cx="0" cy="2" r="6.4" fill="url(#skGold)" {INK2}/>
<path d="M0 -2.4 L1.3 .6 L4.4 .8 L2 2.8 L2.8 5.8 L0 4.2 L-2.8 5.8 L-2 2.8 L-4.4 .8 L-1.3 .6 Z" fill="#fff6c8" stroke="#c98f12" stroke-width=".9" stroke-linejoin="round"/>"##
    )
}

/// ดาวทองติดหัว มีประกาย
fn star_clip() -> String {
    format!(
        r##"<g transform="translate(10 -7) rotate(12)"><path d="M0 -9 L2.6 -3 L9 -2.6 L4.1 1.6 L5.6 8 L0 4.6 L-5.6 8 L-4.1 1.6 L-9 -2.6 L-2.6 -3 Z" fill="url(#skGold)" {INK_STYLE} stroke-width="2.2"/>
<path d="M-2 -3 L-.8 -5.6" stroke="#fff" stroke-width="1.6" stroke-linecap="round"/></g>{}"##,
        spark(20.0, -15.0, 0.6, "#fff", 1)
    )
}

/// 🎉 หมวกปาร์ตี้ทรงกรวย ลายจุด ขอบหยัก + ปอมปอมฟู
fn party_hat() -> String {
    format!(
        r##"<g transform="rotate(14)"><path d="M-12.5 0 L0 -29 L12.5 0 Z" fill="url(#skSky)" {INK}/>
<circle cx="-4" cy="-8" r="1.8" fill="#fff"/><circle cx="4" cy="-14" r="1.6" fill="#ffe59a"/><circle cx="-1" cy="-19" r="1.4" fill="#ff8fae"/><circle cx="5" cy="-5" r="1.5" fill="#ff8fae"/><circle cx="-7.5" cy="-2.5" r="1.2" fill="#ffe59a"/>
<path d="M-4 -24 L-8.6 -6" stroke="#fff" stroke-width="2" stroke-linecap="round" opacity=".7"/>
<path d="M-13.5 1 l3.4 -4 l3.4 4 l3.4 -4 l3.4 4 l3.4 -4 l3.4 4 l3.4 -4 l2.6 4" fill="#ff8fae" {INK_STYLE} stroke-width="1.8"/>
<g class="sk-pom"><circle cx="0" cy="-30" r="4.8" fill="#ffe59a" {INK2}/><circle cx="-3.4" cy="-31" r="2.4" fill="#fff3b0"/><circle cx="2.6" cy="-28" r="2" fill="#ffd54f"/><circle cx="0" cy="-30" r="4.8" fill="none" {INK2}/></g></g>"##
    )
}

/// กระดาษสีโปรย: สี่เหลี่ยม วงกลม และริบบิ้นขด + ธนบัตรติดปีกบินขึ้น
fn confetti() -> String {
    let colors = ["#ff8fae", "#8fc3f5", "#ffd54f", "#9be38a", "#c9b6f7", "#ffb27a"];
    let bits: String = (0..12)
        .map(|i| {
            let x = -44.0 + i as f32 * 8.0;
            let c = colors[i % colors.len()];
            let shape = match i % 3 {
                0 => format!(r##"<rect x="-2" y="-3.5" width="4" height="7" rx="1" fill="{c}" stroke="#3b3355" stroke-width="1"/>"##),
                1 => format!(r##"<circle r="2.5" fill="{c}" stroke="#3b3355" stroke-width="1"/>"##),
                _ => format!(r##"<path d="M-3 -4 q3 2 0 4 q-3 2 0 4" fill="none" stroke="{c}" stroke-width="2.2" stroke-linecap="round"/>"##),
            };
            format!(r##"<g transform="translate({x:.1} -36)"><g class="sk-fall" style="--k:{i}">{shape}</g></g>"##)
        })
        .collect();
    format!(
        r##"{bits}<g transform="translate(30 16)"><g class="sk-fly"><path class="sk-wing" d="M-7 -2 C-13 -10 -18 -6 -15 -1 C-13 1 -9 0 -7 -2 Z" fill="#fff" {INK_STYLE} stroke-width="1.4"/>
<rect x="-8" y="-5" width="16" height="10" rx="1.6" fill="#bdebd3" {INK_STYLE} stroke-width="1.5"/><circle r="2.8" fill="#9bd8b6" stroke="#3b3355" stroke-width="1"/><text y="1.8" text-anchor="middle" font-size="4.6" font-weight="700" fill="#3b3355">฿</text>
<path class="sk-wing sk-wing-r" d="M7 -2 C13 -10 18 -6 15 -1 C13 1 9 0 7 -2 Z" fill="#fff" {INK_STYLE} stroke-width="1.4"/></g></g>"##
    )
}

/// 🌸 มงกุฎดอกไม้: เดซี่ ดอกห้ากลีบ ดอกตูม ใบไม้ บนเถาเขียว
fn flower_crown() -> String {
    let five = |x: f32, y: f32, c: &str, r: f32| {
        let petals: String = (0..5)
            .map(|i| {
                let a = (i as f32 * 72.0 - 90.0).to_radians();
                format!(r##"<ellipse cx="{:.1}" cy="{:.1}" rx="{:.1}" ry="{:.1}" transform="rotate({:.0} {:.1} {:.1})" fill="{c}" stroke="#3b3355" stroke-width="1.4"/>"##,
                    x + r * a.cos(), y + r * a.sin(), r * 0.8, r * 1.05, i as f32 * 72.0, x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        format!(r##"{petals}<circle cx="{x}" cy="{y}" r="{:.1}" fill="#ffd54f" stroke="#3b3355" stroke-width="1.3"/><circle cx="{:.1}" cy="{:.1}" r=".8" fill="#fff"/>"##, r * 0.7, x - r * 0.25, y - r * 0.25)
    };
    let daisy = |x: f32, y: f32| {
        let petals: String = (0..8)
            .map(|i| format!(r##"<ellipse cx="{x}" cy="{:.1}" rx="1.4" ry="3.4" transform="rotate({} {x} {y})" fill="#fff" stroke="#3b3355" stroke-width="1.1"/>"##, y - 3.4, i * 45))
            .collect();
        format!(r##"{petals}<circle cx="{x}" cy="{y}" r="2.2" fill="#ffb84d" stroke="#3b3355" stroke-width="1.2"/>"##)
    };
    let leaf = |x: f32, y: f32, r: f32| format!(r##"<path d="M0 0 C3 -4 8 -4 10 0 C8 3 3 3 0 0 Z" transform="translate({x} {y}) rotate({r})" fill="url(#skLeaf)" stroke="#3b3355" stroke-width="1.3"/>"##);
    format!(
        r##"<path d="M-23 1 Q0 -11 23 1" fill="none" stroke="#5aa66a" stroke-width="3" stroke-linecap="round"/>
{}{}{}{}
<path d="M-15 -3 q-1 -6 2 -8" fill="none" stroke="#5aa66a" stroke-width="1.6" stroke-linecap="round"/><ellipse cx="-13" cy="-11.5" rx="2" ry="3" fill="#c9b6f7" stroke="#3b3355" stroke-width="1.2"/>
{}{}{}{}"##,
        leaf(-22.0, 0.0, -150.0), leaf(14.0, -6.0, -20.0), leaf(-6.0, -7.0, -160.0), leaf(20.0, 0.0, 30.0),
        five(-17.0, -2.0, "#ffc2d1", 3.0), daisy(-5.0, -7.0), five(7.0, -7.5, "#ff8fae", 3.4), five(18.0, -1.0, "#c9b6f7", 2.8)
    )
}

/// ผีเสื้อบินวน + หัวใจลอย (ชั้นหน้าของดอกไม้บาน)
fn butterfly_hearts() -> String {
    let heart = |x: f32, y: f32, k: u32| format!(r##"<g transform="translate({x} {y})"><path class="sk-rise" style="--k:{k}" d="M0 3 C-6 -1 -6 -6 -2.6 -6 C-1 -6 0 -4.8 0 -4 C0 -4.8 1 -6 2.6 -6 C6 -6 6 -1 0 3 Z" fill="#ff8fae" stroke="#3b3355" stroke-width="1.4"/></g>"##);
    format!(
        r##"<g transform="translate(-30 -6)"><g class="sk-flutter-path"><path class="sk-wing" d="M0 0 C-7 -9 -12 -4 -9 1 C-7 4 -3 3 0 0 Z M0 0 C-5 4 -8 8 -4 9 C-1 9 0 4 0 0 Z" fill="#c9b6f7" {INK_STYLE} stroke-width="1.3"/>
<path class="sk-wing sk-wing-r" d="M0 0 C7 -9 12 -4 9 1 C7 4 3 3 0 0 Z M0 0 C5 4 8 8 4 9 C1 9 0 4 0 0 Z" fill="#ffc2d1" {INK_STYLE} stroke-width="1.3"/>
<path d="M0 -4 V6 M0 -4 l-2 -3 M0 -4 l2 -3" stroke="#3b3355" stroke-width="1.4" stroke-linecap="round"/></g></g>{}{}"##,
        heart(32.0, 16.0, 0), heart(25.0, -4.0, 1)
    )
}

/// 🌱 ต้นอ่อน: ใบคู่มีเส้นใบ หยดน้ำค้างวิ้ง ดอกตูมเล็กๆ
fn sprout() -> String {
    format!(
        r##"<g class="sk-sway"><path d="M0 0 C-1.5 -6 0 -11 1 -16" fill="none" stroke="#5aa66a" stroke-width="3.2" stroke-linecap="round"/>
<path d="M1 -12 C-6 -19 -15 -16 -15.5 -9.5 C-8 -6 -2.5 -8 1 -12 Z" fill="url(#skLeaf)" {INK_STYLE} stroke-width="2.2"/>
<path d="M1 -12 C-4 -12 -9 -11.5 -13 -10.5" fill="none" stroke="#4f9a5f" stroke-width="1.2" stroke-linecap="round"/>
<path d="M1 -15 C5 -24 15 -24 16 -16 C10 -10.5 4.5 -11.5 1 -15 Z" fill="url(#skLeaf)" {INK_STYLE} stroke-width="2.2"/>
<path d="M1 -15 C5 -16 10 -17 14 -17" fill="none" stroke="#4f9a5f" stroke-width="1.2" stroke-linecap="round"/>
<ellipse cx="1.4" cy="-18.5" rx="2.4" ry="3.2" fill="#ffc2d1" stroke="#3b3355" stroke-width="1.5"/>
<g transform="translate(-9 -12.5)"><path d="M0 -2.4 C1.4 -.4 1.6 .8 0 1.6 C-1.6 .8 -1.4 -.4 0 -2.4 Z" fill="#d4ecff" stroke="#3b3355" stroke-width=".9"/><circle cx="-.4" cy="-.3" r=".45" fill="#fff"/></g></g>
{}{}"##,
        spark(-16.0, -20.0, 0.55, "#bdebd3", 0), spark(17.0, -26.0, 0.5, "#fff3b0", 2)
    )
}

/// 🦺 หมวกนิรภัย: ไล่สีเหลือง มีสัน ไฟฉายหน้าหมวก (ไฟกะพริบ) และสติกเกอร์เหรียญ
fn hard_hat() -> String {
    format!(
        r##"<path d="M-16.5 -2 C-16.5 -20.5 16.5 -20.5 16.5 -2 Z" fill="url(#skHat)" {INK}/>
<path d="M-3.4 -18.4 C-3.4 -12 -3.4 -7 -3 -3 M3.4 -18.4 C3.4 -12 3.4 -7 3 -3" fill="none" stroke="#d9951a" stroke-width="2.2" stroke-linecap="round"/>
<path d="M-12 -12 C-10.5 -15 -8 -17 -5.5 -17.8" fill="none" stroke="#fff6c8" stroke-width="2.2" stroke-linecap="round"/>
<rect x="-22" y="-4.5" width="44" height="6.4" rx="3.2" fill="#f7b324" {INK_STYLE} stroke-width="2.4"/>
<circle cx="-10" cy="-8.5" r="3.2" fill="#fff" stroke="#3b3355" stroke-width="1.3"/><text x="-10" y="-6.9" text-anchor="middle" font-size="4.2" font-weight="700" fill="#3b3355">฿</text>
<ellipse class="sk-lamp" cx="11" cy="-4" rx="9" ry="6" fill="url(#skLamp)"/>
<rect x="7" y="-12" width="8" height="6" rx="2" fill="#5a5470" {INK_STYLE} stroke-width="1.4"/><circle cx="11" cy="-9" r="1.9" fill="#fff7c2" stroke="#3b3355" stroke-width="1"/>"##
    )
}

/// เหงื่อตก + เส้นกังวล
fn sweat() -> String {
    r##"<g transform="translate(22 5)"><path class="sk-drip" d="M0 -6 C3 -1 4 2.4 0 4.4 C-4 2.4 -3 -1 0 -6 Z" fill="#c4e1ff" stroke="#3b3355" stroke-width="1.6"/><circle class="sk-drip" cx="-1" cy="1" r=".8" fill="#fff"/></g>
<path d="M-24 4 l-4 -2 M-25 9 l-4.5 0" stroke="#3b3355" stroke-width="1.6" stroke-linecap="round" opacity=".6"/>"##
        .into()
}

/// ❄️ หมวกไหมพรมถักลายเกลียว + รอยปะ + ปอมปอมขนฟู
fn beanie() -> String {
    let ribs: String = (0..9).map(|i| format!(r##"<path d="M{:.1} -6.5 v6" stroke="#5e97d6" stroke-width="1.3" stroke-linecap="round"/>"##, -16.0 + i as f32 * 4.0)).collect();
    format!(
        r##"<path d="M-17 -4 C-17 -25.5 17 -25.5 17 -4 Z" fill="url(#skBlue)" {INK}/>
<path d="M-8 -21 C-6 -16 -10 -11 -8 -5 M0 -23 C2 -17 -2 -11 0 -5 M8 -21 C10 -16 6 -11 8 -5" fill="none" stroke="#7fb2e6" stroke-width="2" stroke-linecap="round"/>
<path d="M-12 -14 C-11 -18 -8 -21 -5 -22" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" opacity=".75"/>
<g transform="rotate(10 10 -13)"><rect x="5.5" y="-17" width="9" height="8" rx="1.6" fill="#ffc2d1" stroke="#3b3355" stroke-width="1.6"/><path d="M7 -15.5 l1.6 1 M10 -15.5 l1.6 1 M7 -11 l1.6 -1 M10 -11 l1.6 -1" stroke="#3b3355" stroke-width=".9" stroke-linecap="round"/></g>
<rect x="-19.5" y="-8" width="39" height="10" rx="5" fill="#6ea8e6" {INK}/>{ribs}
<g class="sk-pom"><circle cx="0" cy="-25" r="6" fill="#fff" {INK_STYLE} stroke-width="2.2"/><circle cx="-2.5" cy="-27" r="2" fill="#f3f7ff"/><path d="M-4 -21 l-1 1.5 M3.5 -21.5 l1.2 1.4 M5 -26 l1.6 -.4 M-5.6 -26 l-1.6 -.6" stroke="#3b3355" stroke-width="1" stroke-linecap="round"/></g>"##
    )
}

/// ผ้าพันคอลายทาง ชายห้อยมีพู่ (ชั้นคอ)
fn scarf() -> String {
    format!(
        r##"<path d="M-16 -3 C-8 3 8 3 16 -3 L16 4 C8 10 -8 10 -16 4 Z" fill="url(#skScarf)" {INK_STYLE} stroke-width="2.2"/>
<path d="M-9 1.5 v6 M0 3 v6.5 M9 1.5 v6" stroke="#fff" stroke-width="2.4" opacity=".85"/>
<g class="sk-scarf"><path d="M6 5 L13 22 L5 24 L0 7 Z" fill="url(#skScarf)" {INK2}/><path d="M4.6 13 L11 11.4 M6.4 18.6 L12.6 17" stroke="#fff" stroke-width="2.2" opacity=".85"/>
<path d="M6 24 v3.4 M8.4 23.4 v3.4 M10.8 22.8 v3.4" stroke="#e2475a" stroke-width="1.6" stroke-linecap="round"/></g>"##
    )
}

/// เกล็ดหิมะหกแฉก + ลมหายใจเย็น
fn snow() -> String {
    let flake = |x: f32, k: u32, s: f32| format!(
        r##"<g transform="translate({x} -28) scale({s})"><g class="sk-snow" style="--k:{k}"><path d="M0 -5 V5 M-4.3 -2.5 L4.3 2.5 M-4.3 2.5 L4.3 -2.5 M0 -5 l-1.4 -1.4 M0 -5 l1.4 -1.4 M0 5 l-1.4 1.4 M0 5 l1.4 1.4" stroke="#8fc3f5" stroke-width="1.8" stroke-linecap="round"/><circle r="1.2" fill="#fff" stroke="#8fc3f5" stroke-width=".8"/></g></g>"##);
    format!("{}{}{}{}{}", flake(-38.0, 0, 1.0), flake(-18.0, 3, 0.8), flake(2.0, 1, 1.1), flake(22.0, 4, 0.85), flake(38.0, 2, 1.0))
}

/// 🌧 เมฆฝนหน้ากังวล ฟ้าแลบเป็นระยะ เม็ดฝนรูปหยดน้ำ
fn raincloud() -> String {
    let drops: String = [(-10.0, 0), (-2.0, 2), (6.0, 1), (13.0, 3)]
        .iter()
        .map(|(x, k)| format!(r##"<g transform="translate({x} -21)"><path class="sk-rain" style="--k:{k}" d="M0 0 C1.6 2.2 1.8 3.6 0 4.6 C-1.8 3.6 -1.6 2.2 0 0 Z" fill="#8fc3f5" stroke="#3b3355" stroke-width=".8"/></g>"##))
        .collect();
    format!(
        r##"{drops}<path class="sk-bolt" d="M3 -24 L-2 -15 L2 -15 L-2 -7 L7 -18 L3 -18 L6 -24 Z" fill="#ffe27a" stroke="#3b3355" stroke-width="1.4" stroke-linejoin="round"/>
<g class="sk-float"><path d="M-18 -23 C-25 -23 -25 -34 -17 -34 C-16 -42 -5 -45 -1 -38 C3 -45 15 -43 15 -35 C22 -35 23 -23 16 -23 Z" fill="url(#skCloud)" {INK_STYLE} stroke-width="2.6"/>
<path d="M-15 -36 C-14 -39 -11 -40.5 -8 -40" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>
<path d="M-8 -33 l3 -1.4 M7 -33 l-3 -1.4" stroke="#3b3355" stroke-width="1.4" stroke-linecap="round"/>
<circle cx="-6" cy="-30" r="1.2" fill="#3b3355"/><circle cx="5" cy="-30" r="1.2" fill="#3b3355"/>
<path d="M-3 -26.6 q2.5 -2 5 0" fill="none" stroke="#3b3355" stroke-width="1.3" stroke-linecap="round"/></g>"##
    )
}

/// พลาสเตอร์ไขว้ มีรูระบายอากาศ
fn plaster() -> String {
    format!(
        r##"<g transform="translate(9 -4) rotate(-22)"><rect x="-10" y="-3.2" width="20" height="6.4" rx="3.2" fill="#ffd9b3" {INK_STYLE} stroke-width="1.8"/>
<rect x="-3.2" y="-10" width="6.4" height="20" rx="3.2" fill="#ffd9b3" {INK_STYLE} stroke-width="1.8"/>
<rect x="-3" y="-3" width="6" height="6" rx="1" fill="#f6c79c"/><circle cx="-1.3" cy="-1.3" r=".7" fill="#c9926a"/><circle cx="1.3" cy="1.3" r=".7" fill="#c9926a"/><circle cx="1.3" cy="-1.3" r=".7" fill="#c9926a"/><circle cx="-1.3" cy="1.3" r=".7" fill="#c9926a"/></g>"##
    )
}

/// 🐣 เปลือกไข่ครึ่งใบ ขอบแตกหยัก รอยร้าว จุดลาย + ขนเจี๊ยบโผล่
fn eggshell() -> String {
    format!(
        r##"<path class="sk-sway" d="M0 -22 C-2 -27 -5 -28 -6 -26 M0 -22 C1 -28 4 -29 5 -27 M0 -22 C0 -27 0 -29 0 -30" fill="none" stroke="#ffd54f" stroke-width="2.6" stroke-linecap="round"/>
<path d="M-16.5 2 C-17.5 -14.5 -9.5 -23.5 0 -23.5 C9.5 -23.5 17.5 -14.5 16.5 2 L12 -3.4 L8 2.6 L4 -3.6 L0 2.4 L-4 -3.6 L-8 2.6 L-12 -3.4 Z" fill="url(#skShell)" {INK}/>
<path d="M8 -18 l-3 4 l2 2.6 l-2.4 3.6" fill="none" stroke="#3b3355" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>
<path d="M-11 -14 C-10 -18 -7 -20.5 -4 -21.5" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>
<ellipse cx="-6" cy="-12" rx="2.4" ry="1.7" fill="#ffd3b0"/><ellipse cx="9" cy="-7" rx="1.7" ry="1.3" fill="#ffd3b0"/><ellipse cx="-11" cy="-5" rx="1.4" ry="1" fill="#ffd3b0"/><ellipse cx="2" cy="-17" rx="1.3" ry="1" fill="#ffd3b0"/>"##
    )
}

/// เศษเปลือกไข่ร่วง + ประกาย "เพิ่งเกิด"
fn shell_crumbs() -> String {
    format!(
        r##"<g transform="translate(-22 6)"><path class="sk-crumb" style="--k:0" d="M0 0 l3 -3 l2 2.4 l-1.6 2.6 Z" fill="url(#skShell)" stroke="#3b3355" stroke-width="1"/></g>
<g transform="translate(20 10)"><path class="sk-crumb" style="--k:1" d="M0 0 l2.6 -2.4 l2 2.8 l-2.8 1.6 Z" fill="url(#skShell)" stroke="#3b3355" stroke-width="1"/></g>{}{}"##,
        spark(-20.0, -20.0, 0.6, "#fff3b0", 0), spark(22.0, -16.0, 0.5, "#ffc2d1", 2)
    )
}

/// ชิ้นส่วนของสกิน: (หลัง, หัว, คอ, หน้า) — หลังยึดที่ตัว, คอยึดที่คอ, หัวกับหน้ายึดที่หัว
fn parts(skin: Skin) -> [String; 4] {
    let n = String::new;
    match skin {
        Skin::Tycoon => [coin_halo(), crown(), n(), gold_sparkles()],
        Skin::Hero => [cape(), star_clip(), hero_clasp(), n()],
        Skin::Payday => [n(), party_hat(), n(), confetti()],
        Skin::Blossom => [n(), flower_crown(), n(), butterfly_hearts()],
        Skin::Sprout => [n(), sprout(), n(), n()],
        Skin::Hardhat => [n(), hard_hat(), n(), sweat()],
        Skin::Chilly => [n(), beanie(), scarf(), snow()],
        Skin::Storm => [n(), plaster(), n(), raincloud()],
        Skin::Hatchling => [n(), eggshell(), n(), shell_crumbs()],
    }
}

/// เสียบสกิน + อารมณ์ตามพลังชีวิตเข้าไปใน SVG ของตัวละคร (ไม่มี = ลบตำแหน่งเสียบทิ้ง)
pub fn dress(svg: &str, who: Who, skin: Option<Skin>, vital: Option<crate::vital::Vital>) -> String {
    let (back, head, front) = match skin {
        None => (String::new(), String::new(), String::new()),
        Some(s) => {
            // ชิ้นที่มี transform ในภาพ: ติดป้าย data-skt ให้ CSS คืนจุดหมุนแบบ SVG ปกติ
            // (ไม่งั้นกฎ transform-origin: 50% 50% ของตัวละครจะหมุน/ย่อชิ้นส่วนผิดที่)
            let [b, h, n, f] = parts(s).map(|x| x.replace(" transform=\"", " data-skt transform=\""));
            let (ha, ba, na) = anchors(who);
            let wrap = |a: Anchor, x: String| if x.is_empty() { x } else { a.wrap(&x) };
            let neck = match na { Some(a) => wrap(a, n), None => String::new() };
            (format!(r#"<g class="sk sk-{}">{}</g>"#, s.id(), wrap(ba, b)), wrap(ha, h), neck + &wrap(ha, f))
        }
    };
    // อารมณ์ (ตา + เอฟเฟกต์รอบหัว) วางทับบนสุดของกลุ่มหัว ขยับตามหัว
    let mood = vital.map(|v| crate::vital::overlay(who, v)).unwrap_or_default();
    svg.replace("{BACK}", &back).replace("{HEAD}", &(head + &mood)).replace("{FRONT}", &front)
}

/// สกินตอนนี้ (แชร์ทั้งแอปผ่าน context) — None = หน้าที่ยังไม่ล็อกอิน
#[derive(Clone, Copy)]
pub struct Current(pub leptos::prelude::Memo<Skin>);

/// มีรายรับวันนี้ไหม (รวมรายรับประจำที่แอปลงให้อัตโนมัติ)
pub fn income_today(txs: &[piggy_core::Tx], today: chrono::NaiveDate) -> bool {
    txs.iter().any(|t| t.kind == Kind::Income && t.date == today)
}

// ───────────────────────── หน้าจอ ─────────────────────────
use crate::cast::Who as W;
use crate::state::use_app;
use leptos::prelude::*;

/// น้องหมูเป็นภาพประกอบขนาดเล็ก ให้ยอดเงินเป็นจุดเด่นของการ์ด
/// โหมดธีม Pokémon: วางคู่หูบนแท่นเงา (Spotlight Pedestal) พร้อมป้ายสถานะเกมแทน Skin SVG เดิม
#[component]
pub fn HomePig() -> impl IntoView {
    let st = use_app();
    let Some(skin_cur) = use_context::<Current>() else { return ().into_any() };
    let vital_cur = use_context::<crate::vital::Current>();
    let tapped = RwSignal::new(false);
    let tap_gen = StoredValue::new(0u32);
    let on_tap = move |_| {
        let n = tap_gen.get_value().wrapping_add(1);
        tap_gen.set_value(n);
        tapped.set(true);
        set_timeout(
            move || {
                if tap_gen.try_get_value() == Some(n) {
                    tapped.try_set(false);
                }
            },
            std::time::Duration::from_millis(1350),
        );
    };
    view! {
        {move || {
            let l = st.lang.get();
            if st.pack.get().is_pokemon() {
                let skin = skin_cur.0.try_get();
                let vital = vital_cur.and_then(|c| c.0.try_get());
                let (tone, code, label) = crate::pack::poke_status_badge(skin, vital, l);
                let is_tapped = tapped.get();
                let anim = is_tapped.then_some(crate::pack::PokeAnim::Hop);
                let mon_label = match st.poke_style.get() {
                    crate::pack::PokeStyle::ActionPmd => crate::pack::poke_name(st.active_pmd_who(W::Pig), l),
                    _ => crate::pokedex::display_name(st.active_poke_id(W::Pig), l),
                };
                view! {
                    <button type="button" class="home-pig poke-home-stage" class:poke-tapped=is_tapped
                        aria-label=mon_label
                        on:click=on_tap>
                        <span class="poke-pedestal" aria-hidden="true"></span>
                        {crate::cast::sticker_anim(W::Pig, l, 114, anim)}
                        {is_tapped.then(|| view! { <span class="poke-burst" aria-hidden="true"></span> })}
                        <span class=format!("poke-status-pill st-{tone}")><b>{code}</b>" "{label}</span>
                    </button>
                }
                .into_any()
            } else {
                view! {
                    <span class="home-pig" aria-hidden="true">{crate::cast::sticker(W::Pig, l, 140)}</span>
                }
                .into_any()
            }
        }}
    }
    .into_any()
}

/// สถานะเกมเป็นข้อมูลรอง กดเปิดดูสกิน พลังทีม และปุ่มจดรายรับได้เมื่อต้องการ
// ตอนนี้ไม่ได้ใช้บนหน้าหลักแล้ว (ผู้ใช้ขอเอาแถว "ทีมกระปุก" ออก) เก็บไว้เผื่อนำกลับมา
#[allow(dead_code)]
#[component]
pub fn HomeStatus() -> impl IntoView {
    let st = use_app();
    let Some(cur) = use_context::<Current>() else { return ().into_any() };
    let health = use_context::<crate::vital::Current>();
    view! {
        <details class="balance-team">
            <summary>
                <span>{move || tr(st.lang.get(), "ทีมกระปุก", "Piggy team")}</span>
                <span class="balance-team-state">{move || {
                    let l = st.lang.get();
                    health.and_then(|h| h.0.try_get()).map(|v| v.name(l)).unwrap_or_else(|| tr(l, "ดูสถานะ", "View status"))
                }}</span>
                <span class="balance-team-chevron" aria-hidden="true">"⌄"</span>
            </summary>
            <div class="balance-team-body">
                <span class="skin-chip">
                    {move || { let l = st.lang.get(); format!("{} {}", tr(l, "สกิน:", "Skin:"), cur.0.try_get().map(|s| s.name(l)).unwrap_or_default()) }}
                </span>
                <crate::vital::TeamHealth/>
            </div>
        </details>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cast::TEAM;

    /// ทุกตัว × ทุกสกิน: ต้องไม่เหลือตำแหน่งเสียบ และ SVG ต้องสมบูรณ์ (ตั้ง SKIN_DUMP=โฟลเดอร์ เพื่อเขียนไฟล์ออกมาดูด้วยตา)
    #[test]
    fn every_skin_fits_every_member() {
        let dump = std::env::var("SKIN_DUMP").ok();
        for w in TEAM {
            for s in std::iter::once(None).chain(ALL.into_iter().map(Some)) {
                let svg = w.svg(Lang::Th, s, Some(crate::vital::Vital::Fainted));
                assert!(!svg.contains("{BACK}") && !svg.contains("{HEAD}") && !svg.contains("{FRONT}"));
                assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count(), "{w:?} {s:?}");
                if let Some(d) = &dump {
                    let name = format!("{d}/{:?}_{}.svg", w, s.map(|s| s.id()).unwrap_or("none"));
                    std::fs::write(name, svg).unwrap();
                }
            }
        }
    }
}
