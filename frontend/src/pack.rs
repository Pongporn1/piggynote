//! แพ็กธีม UI/UX (Theme Pack): Classic (ค่าเริ่มต้นในคลัง) และ Pokémon Storybook Edition (ปลดล็อกด้วยโค้ด)
//!
//! เก็บข้อมูลตัวละครโปเกม่อนทั้ง 10 ตัว ฉากสีเทียน 3 ฉาก และ Pokéball SVG ไว้ที่เดียว
//! ตัวแอปและฟีเจอร์การเงินทั้งหมดยังคงทำงานเหมือนเดิม 100%

use crate::cast::Who;
use crate::i18n::{tr, Lang};
use gloo_storage::{LocalStorage, Storage};
use piggy_core::discipline::{THEME_CLASSIC, THEME_POKEMON};

pub const PACK_KEY: &str = "piggynote.pack";
pub const PACK_PENDING_KEY: &str = "piggynote.pack_pending";
pub const POKE_ANIM_KEY: &str = "piggynote.poke_anim_mode";

pub const SCENE_TOTODILE: &str = "/themes/pokemon/scene-totodile.webp";
pub const SCENE_SNORLAX: &str = "/themes/pokemon/scene-snorlax.webp";
pub const SCENE_PSYDUCK: &str = "/themes/pokemon/scene-psyduck.webp";
pub const SCENE_TOTODILE_VIDEO: &str = "/themes/pokemon/scene-totodile.mp4";
pub const SCENE_SNORLAX_VIDEO: &str = "/themes/pokemon/scene-snorlax.mp4";
pub const SCENE_PSYDUCK_VIDEO: &str = "/themes/pokemon/scene-psyduck.mp4";

/// สไตล์ตัวละครโปเกม่อน 3 แบบทั้งแอป (ใช้เหมือนกันทุกหน้า ทุกขนาด)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PokeStyle {
    /// โมเดล 3D ขยับลื่นจาก PokeAPI/Showdown + Shiny อัตโนมัติเมื่อเงินเข้า/สตรีคแรง (ค่าเริ่มต้น)
    #[default]
    Live3D,
    /// สไปรต์ 5 ท่า (Idle / Hop / Charge / Sleep / Hurt) จาก PMDCollab/SpriteCollab (CC BY-NC 4.0)
    ActionPmd,
    /// ภาพ Official Artwork คมชัดนิ่ง
    Art,
}

impl PokeStyle {
    pub fn id(self) -> &'static str {
        match self {
            PokeStyle::Live3D => "3d",
            PokeStyle::ActionPmd => "pmd",
            PokeStyle::Art => "art",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim() {
            "pmd" => PokeStyle::ActionPmd,
            "art" => PokeStyle::Art,
            _ => PokeStyle::Live3D,
        }
    }

    pub fn load_local() -> Self {
        LocalStorage::get::<String>(POKE_ANIM_KEY)
            .map(|s| Self::from_id(&s))
            .unwrap_or(PokeStyle::Live3D)
    }

    pub fn save_local(self) {
        let _ = LocalStorage::set(POKE_ANIM_KEY, self.id());
    }
}

/// ท่าอนิเมชั่นจริง 5 ท่าจาก PMDCollab/SpriteCollab
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PokeAnim {
    #[default]
    Idle,
    Hop,
    Charge,
    Sleep,
    Hurt,
}

impl PokeAnim {
    pub const ALL: [PokeAnim; 5] = [
        PokeAnim::Idle,
        PokeAnim::Hop,
        PokeAnim::Charge,
        PokeAnim::Sleep,
        PokeAnim::Hurt,
    ];

    pub fn key(self) -> &'static str {
        match self {
            PokeAnim::Idle => "idle",
            PokeAnim::Hop => "hop",
            PokeAnim::Charge => "charge",
            PokeAnim::Sleep => "sleep",
            PokeAnim::Hurt => "hurt",
        }
    }

    pub fn label(self, l: Lang) -> &'static str {
        match self {
            PokeAnim::Idle => tr(l, "พักยืน", "Idle"),
            PokeAnim::Hop => tr(l, "กระโดดดีใจ", "Hop"),
            PokeAnim::Charge => tr(l, "ชาร์จพลัง", "Charge"),
            PokeAnim::Sleep => tr(l, "หลับ", "Sleep"),
            PokeAnim::Hurt => tr(l, "ตกใจ/เจ็บ", "Hurt"),
        }
    }

    pub fn from_state(skin: Option<crate::skin::Skin>, vital: Option<crate::vital::Vital>) -> Self {
        use crate::skin::Skin;
        use crate::vital::Vital;
        match vital {
            Some(Vital::Fainted | Vital::Tired) => return PokeAnim::Sleep,
            Some(Vital::Weak) => return PokeAnim::Hurt,
            _ => {}
        }
        match skin {
            Some(Skin::Storm | Skin::Chilly) => PokeAnim::Hurt,
            Some(Skin::Payday | Skin::Hero | Skin::Blossom) => PokeAnim::Hop,
            Some(Skin::Tycoon | Skin::Hardhat) => PokeAnim::Charge,
            _ => match vital {
                Some(Vital::Thriving) => PokeAnim::Hop,
                _ => PokeAnim::Idle,
            },
        }
    }

    pub fn from_chat_mood(mood: &str) -> Self {
        match mood {
            "happy" | "proud" => PokeAnim::Hop,
            "angry" | "shocked" | "sad" => PokeAnim::Hurt,
            "thinking" | "smug" => PokeAnim::Charge,
            _ => PokeAnim::Idle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePack {
    #[default]
    Classic,
    Pokemon,
}

impl ThemePack {
    pub fn id(self) -> &'static str {
        match self {
            ThemePack::Classic => THEME_CLASSIC,
            ThemePack::Pokemon => THEME_POKEMON,
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim() {
            THEME_POKEMON => ThemePack::Pokemon,
            _ => ThemePack::Classic,
        }
    }

    pub fn is_pokemon(self) -> bool {
        self == ThemePack::Pokemon
    }

    pub fn name(self, l: Lang) -> &'static str {
        match self {
            ThemePack::Classic => tr(l, "กระปุกจด คลาสสิก", "Classic PiggyNote"),
            ThemePack::Pokemon => tr(l, "โปเกม่อน Pokédex Edition", "Pokémon Pokédex Edition"),
        }
    }

    pub fn tagline(self, l: Lang) -> &'static str {
        match self {
            ThemePack::Classic => tr(
                l,
                "ธีมดั้งเดิมวาดมือพร้อมทีมน้องหมูและแม่หมอเหมียว (ดีฟอลต์ของแอป)",
                "Original hand-drawn paper theme with Piggy & Madam Meow (default)",
            ),
            ThemePack::Pokemon => tr(
                l,
                "Rotom Phone / Pokédex OS: พื้นหลัง 3 ฉากสีเทียนสุ่มเปลี่ยน 3 เวลาต่อวัน + สุ่มเจอโปเกม่อนครบทั้ง 1,025 ตัว (3D/Artwork/5 ท่า) + หลอด HP/EXP และกล่องเข็มกลัดยิม",
                "Rotom Phone / Pokédex OS: 3 hand-painted app wallpapers rotating 3×/day + wild encounters across all 1,025 Pokémon (3D/Artwork/5-Act) + HP/EXP bars & Gym Badge Case",
            ),
        }
    }

    /// โหลดธีมที่จำไว้ในเครื่อง (ตรงกับ inline boot script ใน index.html)
    pub fn load_local() -> Self {
        LocalStorage::get::<String>(PACK_KEY)
            .map(|s| Self::from_id(&s))
            .unwrap_or(ThemePack::Classic)
    }

    /// ตั้ง `data-pack` บน `<html>` และจำลง localStorage (เพื่อให้เปิดรอบหน้าหน้าโหลดเป็นโปเกม่อนทันที)
    pub fn apply_dom(self) {
        let root = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element());
        match self {
            ThemePack::Classic => {
                LocalStorage::delete(PACK_KEY);
                if let Some(r) = root {
                    let _ = r.remove_attribute("data-pack");
                }
            }
            ThemePack::Pokemon => {
                let _ = LocalStorage::set(PACK_KEY, THEME_POKEMON);
                if let Some(r) = root {
                    let _ = r.set_attribute("data-pack", THEME_POKEMON);
                }
            }
        }
    }

    pub fn load_pending() -> Option<Self> {
        LocalStorage::get::<String>(PACK_PENDING_KEY)
            .ok()
            .map(|s| Self::from_id(&s))
    }

    pub fn set_pending(self) {
        let _ = LocalStorage::set(PACK_PENDING_KEY, self.id());
    }

    pub fn clear_pending() {
        LocalStorage::delete(PACK_PENDING_KEY);
    }
}

/// ชื่อคู่หูโปเกม่อนของแต่ละตำแหน่ง
pub fn poke_name(who: Who, l: Lang) -> &'static str {
    match who {
        Who::Pig => tr(l, "พิคาชู", "Pikachu"),
        Who::Cat => tr(l, "เอสเปียน", "Espeon"),
        Who::Owl => tr(l, "โรวเล็ต", "Rowlet"),
        Who::Shiba => tr(l, "การ์ดี", "Growlithe"),
        Who::Rabbit => tr(l, "อีวุย", "Eevee"),
        Who::Squirrel => tr(l, "เนียส", "Meowth"),
        Who::Sloth => tr(l, "คาบิกอน", "Snorlax"),
        Who::Fox => tr(l, "โรคอน", "Vulpix"),
        Who::Turtle => tr(l, "วานิโนโกะ", "Totodile"),
        Who::Raccoon => tr(l, "โกดัก", "Psyduck"),
    }
}

/// ชื่อเรียกด้วย @ ในแชตสำหรับธีม Pokémon (รองรับทั้งไทยและอังกฤษ)
pub fn poke_aliases(who: Who) -> &'static [&'static str] {
    match who {
        Who::Pig => &["พิคาชู", "ปิกาจู", "pikachu", "pika"],
        Who::Cat => &["เอสเปียน", "espeon"],
        Who::Owl => &["โรวเล็ต", "โมคุโร", "rowlet"],
        Who::Shiba => &["การ์ดี", "โกรวลิธ", "growlithe"],
        Who::Rabbit => &["อีวุย", "อีวี่", "eevee"],
        Who::Squirrel => &["เนียส", "เหมียวธ", "meowth"],
        Who::Sloth => &["คาบิกอน", "สนอร์แลกซ์", "snorlax"],
        Who::Fox => &["โรคอน", "วัลพิกซ์", "vulpix"],
        Who::Turtle => &["วานิโนโกะ", "โทโทไดล์", "totodile"],
        Who::Raccoon => &["โกดัก", "ไซดัก", "psyduck"],
    }
}

/// บทบาทของคู่หูโปเกม่อน (สื่อถึงหน้าที่เดียวกันกับทีมเดิม)
pub fn poke_role(who: Who, l: Lang) -> &'static str {
    match who {
        Who::Pig => tr(l, "คู่หูดูแลกระเป๋า", "Wallet partner"),
        Who::Cat => tr(l, "พลังจิตพยากรณ์", "Psychic forecaster"),
        Who::Owl => tr(l, "ฝ่ายบัญชี Pokédex", "Ledger keeper"),
        Who::Shiba => tr(l, "โค้ชฝึกวินัย", "Discipline trainer"),
        Who::Rabbit => tr(l, "ผู้ช่วยจดไว", "Quick-log buddy"),
        Who::Squirrel => tr(l, "นักล่าเหรียญออม", "Pay Day saver"),
        Who::Sloth => tr(l, "สายชิลพักก่อนซื้อ", "Chill patience guard"),
        Who::Fox => tr(l, "ฝ่ายจดยืม-คืน", "Loans tracker"),
        Who::Turtle => tr(l, "ผู้ดูแลปฏิทินบิล", "Bill calendar"),
        Who::Raccoon => tr(l, "สายสแกนสลิป", "Slip scanner"),
    }
}

/// คำพูดประจำตัวสไตล์โปเกม่อน (ใช้เป็น fallback เมื่อยังไม่มีคำพูดประจำวันจาก AI)
pub fn poke_line(who: Who, l: Lang) -> &'static str {
    match who {
        Who::Pig => tr(l, "ปิก้า! ชาร์จพลังเก็บเงินให้เต็มกระเป๋ากันเถอะ!", "Pika! Let's keep your wallet fully charged!"),
        Who::Cat => tr(l, "อัญมณีหน้าผากส่องแสง… อนาคตการเงินของคุณเป็นแบบนี้ค่ะ", "My forehead gem glows… here's your money forecast"),
        Who::Owl => tr(l, "ฮู~ ตัวเลขทุกบรรทัดในสมุดผมจัดเรียงไว้ครบแล้วครับ", "Hoo~ Every entry in your ledger is neatly filed"),
        Who::Shiba => tr(l, "สู้ไปด้วยกันเทรนเนอร์! รักษาวินัยวันละนิดนะ!", "You've got this, Trainer! Keep that streak burning!"),
        Who::Rabbit => tr(l, "บุย! พิมพ์มาเลย เดี๋ยวอีวุยจดให้ทันที!", "Vee! Tell me what you spent and I'll log it right away!"),
        Who::Squirrel => tr(l, "เนียส~ ใช้ท่า Pay Day เก็บทีละเหรียญเดี๋ยวก็ครบเป้า!", "Meowth~ Pay Day one coin at a time fills your goal!"),
        Who::Sloth => tr(l, "หาว… นอนคิดก่อน 24 ชั่วโมงนะ… ค่อยตัดสินใจซื้อ…", "Yawn… sleep on it for 24 hours… before buying…"),
        Who::Fox => tr(l, "ใครยืมใครไว้กี่บาท ผมจำได้แม่นไม่พลาดสักรายการ", "Every loan and repayment — remembered to the last baht"),
        Who::Turtle => tr(l, "วานิ! ถึงวันจ่ายบิลเมื่อไหร่ผมเตือนให้ทันแน่นอน!", "Toto! When bill day arrives, I'll splash a reminder!"),
        Who::Raccoon => tr(l, "กวัก? ยื่นสลิปมาสิ เดี๋ยวช่วยอ่านให้ชัดๆ เอง!", "Psy? Hand over that slip and I'll read every line!"),
    }
}

/// หมายเลข Pokédex
pub fn poke_dex(who: Who) -> &'static str {
    match who {
        Who::Pig => "#025",
        Who::Cat => "#196",
        Who::Owl => "#722",
        Who::Shiba => "#058",
        Who::Rabbit => "#133",
        Who::Squirrel => "#052",
        Who::Sloth => "#143",
        Who::Fox => "#037",
        Who::Turtle => "#158",
        Who::Raccoon => "#054",
    }
}

/// ธาตุ/สไตล์ของคู่หูแต่ละตัว: (key, label, accent_hex)
pub fn poke_type(who: Who, l: Lang) -> (&'static str, &'static str, &'static str) {
    match who {
        Who::Pig => ("electric", tr(l, "ไฟฟ้า", "ELECTRIC"), "#eab308"),
        Who::Cat => ("psychic", tr(l, "พลังจิต", "PSYCHIC"), "#c084fc"),
        Who::Owl => ("grass", tr(l, "พืช", "GRASS"), "#22c55e"),
        Who::Shiba => ("fire", tr(l, "ไฟ", "FIRE"), "#f97316"),
        Who::Rabbit => ("normal", tr(l, "ปกติ", "NORMAL"), "#a88b67"),
        Who::Squirrel => ("gold", tr(l, "เหรียญทอง", "PAY DAY"), "#f59e0b"),
        Who::Sloth => ("chill", tr(l, "พักผ่อน", "REST"), "#38bdf8"),
        Who::Fox => ("fire", tr(l, "ไฟ", "FIRE"), "#fb7185"),
        Who::Turtle => ("water", tr(l, "น้ำ", "WATER"), "#0ea5e9"),
        Who::Raccoon => ("water", tr(l, "น้ำ", "WATER"), "#3b82f6"),
    }
}

/// ป้ายสถานะคู่หูสไตล์เกมบนการ์ด Trainer Wallet: (css_tone, short_code, label)
pub fn poke_status_badge(
    skin: Option<crate::skin::Skin>,
    vital: Option<crate::vital::Vital>,
    l: Lang,
) -> (&'static str, &'static str, &'static str) {
    use crate::skin::Skin;
    use crate::vital::Vital;
    match vital {
        Some(Vital::Fainted) => return ("fnt", "FNT", tr(l, "หมดแรง", "Fainted")),
        Some(Vital::Weak) => return ("low", "LOW HP", tr(l, "HP ต่ำ", "Low HP")),
        _ => {}
    }
    match skin {
        Some(Skin::Payday) => return ("boost", "PAY DAY", tr(l, "เงินเข้า!", "Payday!")),
        Some(Skin::Hero) => return ("boost", "STREAK", tr(l, "สตรีคแรง", "On Streak")),
        Some(Skin::Tycoon) => return ("boost", "MASTER", tr(l, "การเงินแกร่ง", "Strong")),
        Some(Skin::Storm) | Some(Skin::Chilly) => return ("warn", "ALERT", tr(l, "คุมงบด่วน", "Watch Pace")),
        Some(Skin::Hardhat) => return ("warn", "GUARD", tr(l, "โหมดประหยัด", "Save Mode")),
        _ => {}
    }
    match vital {
        Some(Vital::Tired) => ("warn", "GUARD", tr(l, "โหมดประหยัด", "Save Mode")),
        Some(Vital::Thriving) => ("ok", "MAX HP", tr(l, "พลังเต็ม", "Full HP")),
        _ => match skin {
            Some(Skin::Blossom) => ("ok", "MAX HP", tr(l, "พลังเต็ม", "Full HP")),
            _ => ("ok", "READY", tr(l, "พร้อมลุย", "Ready")),
        },
    }
}

/// ลิงก์ภาพ Official Artwork (คมชัด โปร่งใส WebP)
pub fn poke_art_url(who: Who) -> &'static str {
    match who {
        Who::Pig => "/themes/pokemon/art-pig.webp",
        Who::Cat => "/themes/pokemon/art-cat.webp",
        Who::Owl => "/themes/pokemon/art-owl.webp",
        Who::Shiba => "/themes/pokemon/art-shiba.webp",
        Who::Rabbit => "/themes/pokemon/art-rabbit.webp",
        Who::Squirrel => "/themes/pokemon/art-squirrel.webp",
        Who::Sloth => "/themes/pokemon/art-sloth.webp",
        Who::Fox => "/themes/pokemon/art-fox.webp",
        Who::Turtle => "/themes/pokemon/art-turtle.webp",
        Who::Raccoon => "/themes/pokemon/art-raccoon.webp",
    }
}

/// วันเงินเข้า / สตรีคแรง / การเงินแกร่ง → แปลงร่างเป็น Shiny อัตโนมัติในโหมด 3D Live!
pub fn poke_is_shiny(skin: Option<crate::skin::Skin>) -> bool {
    matches!(
        skin,
        Some(crate::skin::Skin::Payday | crate::skin::Skin::Hero | crate::skin::Skin::Tycoon)
    )
}

/// ลิงก์ Showdown 3D Animated GIF จาก PokeAPI/sprites (ปกติหรือ Shiny)
pub fn poke_3d_url(who: Who, shiny: bool) -> &'static str {
    match (who, shiny) {
        (Who::Pig, false) => "/themes/pokemon/ani3d-pig.gif",
        (Who::Cat, false) => "/themes/pokemon/ani3d-cat.gif",
        (Who::Owl, false) => "/themes/pokemon/ani3d-owl.gif",
        (Who::Shiba, false) => "/themes/pokemon/ani3d-shiba.gif",
        (Who::Rabbit, false) => "/themes/pokemon/ani3d-rabbit.gif",
        (Who::Squirrel, false) => "/themes/pokemon/ani3d-squirrel.gif",
        (Who::Sloth, false) => "/themes/pokemon/ani3d-sloth.gif",
        (Who::Fox, false) => "/themes/pokemon/ani3d-fox.gif",
        (Who::Turtle, false) => "/themes/pokemon/ani3d-turtle.gif",
        (Who::Raccoon, false) => "/themes/pokemon/ani3d-raccoon.gif",
        (Who::Pig, true) => "/themes/pokemon/ani3d-shiny-pig.gif",
        (Who::Cat, true) => "/themes/pokemon/ani3d-shiny-cat.gif",
        (Who::Owl, true) => "/themes/pokemon/ani3d-shiny-owl.gif",
        (Who::Shiba, true) => "/themes/pokemon/ani3d-shiny-shiba.gif",
        (Who::Rabbit, true) => "/themes/pokemon/ani3d-shiny-rabbit.gif",
        (Who::Squirrel, true) => "/themes/pokemon/ani3d-shiny-squirrel.gif",
        (Who::Sloth, true) => "/themes/pokemon/ani3d-shiny-sloth.gif",
        (Who::Fox, true) => "/themes/pokemon/ani3d-shiny-fox.gif",
        (Who::Turtle, true) => "/themes/pokemon/ani3d-shiny-turtle.gif",
        (Who::Raccoon, true) => "/themes/pokemon/ani3d-shiny-raccoon.gif",
    }
}

/// ลิงก์ PNG strip แถวหน้าจาก PMDCollab/SpriteCollab (CC BY-NC 4.0)
pub fn poke_pmd_url(who: Who, anim: PokeAnim) -> String {
    format!("/themes/pokemon/pmd/{}-{}.png", who.key(), anim.key())
}

/// ข้อมูลเฟรมจริงจาก `AnimData.xml` ของ PMDCollab/SpriteCollab: `(frames, frame_w, frame_h, dur_ms)`
pub fn poke_pmd_meta(who: Who, anim: PokeAnim) -> (u16, u16, u16, u32) {
    match (who, anim) {
        (Who::Pig, PokeAnim::Idle) => (6, 40, 56, 883),
        (Who::Pig, PokeAnim::Hop) => (10, 40, 88, 400),
        (Who::Pig, PokeAnim::Charge) => (10, 40, 40, 333),
        (Who::Pig, PokeAnim::Sleep) => (2, 32, 40, 1083),
        (Who::Pig, PokeAnim::Hurt) => (2, 48, 64, 260),
        (Who::Cat, PokeAnim::Idle) => (4, 32, 48, 533),
        (Who::Cat, PokeAnim::Hop) => (10, 32, 88, 400),
        (Who::Cat, PokeAnim::Charge) => (10, 32, 40, 333),
        (Who::Cat, PokeAnim::Sleep) => (2, 32, 32, 1083),
        (Who::Cat, PokeAnim::Hurt) => (2, 48, 64, 260),
        (Who::Owl, PokeAnim::Idle) => (6, 24, 32, 933),
        (Who::Owl, PokeAnim::Hop) => (10, 32, 80, 400),
        (Who::Owl, PokeAnim::Charge) => (10, 32, 32, 333),
        (Who::Owl, PokeAnim::Sleep) => (2, 24, 24, 1083),
        (Who::Owl, PokeAnim::Hurt) => (2, 40, 56, 260),
        (Who::Shiba, PokeAnim::Idle) => (3, 40, 48, 767),
        (Who::Shiba, PokeAnim::Hop) => (10, 32, 88, 400),
        (Who::Shiba, PokeAnim::Charge) => (10, 32, 40, 333),
        (Who::Shiba, PokeAnim::Sleep) => (2, 32, 32, 1083),
        (Who::Shiba, PokeAnim::Hurt) => (2, 48, 48, 260),
        (Who::Rabbit, PokeAnim::Idle) => (2, 24, 32, 533),
        (Who::Rabbit, PokeAnim::Hop) => (10, 32, 80, 400),
        (Who::Rabbit, PokeAnim::Charge) => (10, 24, 40, 333),
        (Who::Rabbit, PokeAnim::Sleep) => (2, 32, 24, 1083),
        (Who::Rabbit, PokeAnim::Hurt) => (2, 48, 48, 260),
        (Who::Squirrel, PokeAnim::Idle) => (4, 32, 32, 800),
        (Who::Squirrel, PokeAnim::Hop) => (10, 24, 80, 400),
        (Who::Squirrel, PokeAnim::Charge) => (10, 24, 40, 333),
        (Who::Squirrel, PokeAnim::Sleep) => (2, 24, 32, 1083),
        (Who::Squirrel, PokeAnim::Hurt) => (2, 40, 56, 260),
        (Who::Sloth, PokeAnim::Idle) => (6, 32, 64, 867),
        (Who::Sloth, PokeAnim::Hop) => (10, 32, 96, 400),
        (Who::Sloth, PokeAnim::Charge) => (10, 32, 48, 333),
        (Who::Sloth, PokeAnim::Sleep) => (2, 40, 24, 1083),
        (Who::Sloth, PokeAnim::Hurt) => (2, 48, 64, 260),
        (Who::Fox, PokeAnim::Idle) => (4, 32, 32, 1400),
        (Who::Fox, PokeAnim::Hop) => (10, 24, 80, 400),
        (Who::Fox, PokeAnim::Charge) => (10, 32, 32, 333),
        (Who::Fox, PokeAnim::Sleep) => (2, 24, 24, 1083),
        (Who::Fox, PokeAnim::Hurt) => (2, 40, 56, 260),
        (Who::Turtle, PokeAnim::Idle) => (7, 32, 48, 833),
        (Who::Turtle, PokeAnim::Hop) => (10, 32, 80, 400),
        (Who::Turtle, PokeAnim::Charge) => (10, 24, 32, 333),
        (Who::Turtle, PokeAnim::Sleep) => (2, 24, 32, 1083),
        (Who::Turtle, PokeAnim::Hurt) => (2, 48, 56, 260),
        (Who::Raccoon, PokeAnim::Idle) => (4, 24, 40, 1200),
        (Who::Raccoon, PokeAnim::Hop) => (10, 32, 80, 400),
        (Who::Raccoon, PokeAnim::Charge) => (10, 24, 40, 333),
        (Who::Raccoon, PokeAnim::Sleep) => (2, 24, 40, 1167),
        (Who::Raccoon, PokeAnim::Hurt) => (2, 40, 56, 260),
    }
}

/// คำนวณขนาดกล่อง `(width_px, height_px)` แบบจำนวนเต็มสำหรับ PMD sprite strip
/// (กัน Safari/WebKit คำนวณ aspect-ratio + calc(var()) คลาดเคลื่อนเป็นรอยต่อระหว่างเฟรม
/// และรักษาระดับซูมของท่า Hop ที่เฟรมสูงกว่าปกติไม่ให้ตัวละครหดเล็กเกินไป)
pub fn poke_pmd_box(fw: u16, fh: u16, box_px: u32) -> (u32, u32) {
    let eff_dim = fw.max(fh.min(56)).max(1) as f32;
    let target = (box_px as f32 * 0.90).max(18.0);
    let mut scale = target / eff_dim;
    let max_h = (box_px as f32 * if box_px >= 72 { 1.05 } else { 0.98 }).max(18.0);
    let max_w = (box_px as f32 * 0.96).max(18.0);
    if (fh as f32 * scale) > max_h {
        scale = max_h / (fh.max(1) as f32);
    }
    if (fw as f32 * scale) > max_w {
        scale = max_w / (fw.max(1) as f32);
    }
    let w = (fw as f32 * scale).round().max(14.0) as u32;
    let h = (fh as f32 * scale).round().max(14.0) as u32;
    (w, h)
}

/// ข้อมูล 3 ฉากสีเทียนสำหรับพื้นหลังแอปทั้งหน้า: `(key, url, emoji, name_th, name_en)`
pub const WALLPAPER_SCENES: [(&str, &str, &str, &str, &str); 3] = [
    ("totodile", SCENE_TOTODILE, "🐊", "ลำธารวานิโนโกะ", "Totodile River"),
    ("snorlax", SCENE_SNORLAX, "🌿", "ทุ่งหิ่งห้อยคาบิกอน", "Snorlax Meadow"),
    ("psyduck", SCENE_PSYDUCK, "🌠", "คืนดาวตกโกดัก", "Psyduck Starfall"),
];

const WALLPAPER_PERMS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

/// ตารางสุ่มพื้นหลัง 3 ช่วงเวลาของวัน `[เช้า, บ่าย, ค่ำ]` — ครบทั้ง 3 ฉากทุกวันไม่ซ้ำกัน
/// สูตรเดียวกับ inline boot script ใน `index.html` เพื่อไม่ให้จอกระพริบสลับฉากตอนเปิดแอป
pub fn poke_wallpaper_schedule(today: chrono::NaiveDate, minute: u32) -> ([usize; 3], usize) {
    use chrono::Datelike;
    let m = minute % 1440;
    let (eff_date, slot) = if (300..720).contains(&m) {
        (today, 0usize)
    } else if (720..1080).contains(&m) {
        (today, 1usize)
    } else if m >= 1080 {
        (today, 2usize)
    } else {
        (today.pred_opt().unwrap_or(today), 2usize)
    };
    let day_key = (eff_date.year() as u32)
        .wrapping_mul(372)
        .wrapping_add(eff_date.month().wrapping_mul(31))
        .wrapping_add(eff_date.day());
    let perm_idx = (day_key.wrapping_mul(2_654_435_761) % 6) as usize;
    (WALLPAPER_PERMS[perm_idx], slot)
}

/// พื้นหลังแอปที่ใช้งานอยู่ตอนนี้: `(scene_index, slot_0_to_2, scene_key, scene_url)`
pub fn poke_wallpaper_for(today: chrono::NaiveDate, minute: u32) -> (usize, usize, &'static str, &'static str) {
    let (order, slot) = poke_wallpaper_schedule(today, minute);
    let idx = order[slot];
    let (key, url, ..) = WALLPAPER_SCENES[idx];
    (idx, slot, key, url)
}

/// พาธวิดีโอพื้นหลัง 3D Parallax 60fps (.mp4) ของแต่ละฉาก (รองรับทั้งคีย์แอปและคีย์แชต `poke-*`)
pub fn scene_video_for_key(key: &str) -> Option<&'static str> {
    match key {
        "totodile" | "poke-totodile" => Some(SCENE_TOTODILE_VIDEO),
        "snorlax" | "poke-snorlax" => Some(SCENE_SNORLAX_VIDEO),
        "psyduck" | "poke-psyduck" => Some(SCENE_PSYDUCK_VIDEO),
        _ => None,
    }
}

/// พาธภาพนิ่ง (.webp) ใช้เป็น poster กันจอกะพริบและโหมดลดการเคลื่อนไหว
pub fn scene_poster_for_key(key: &str) -> Option<&'static str> {
    match key {
        "totodile" | "poke-totodile" => Some(SCENE_TOTODILE),
        "snorlax" | "poke-snorlax" => Some(SCENE_SNORLAX),
        "psyduck" | "poke-psyduck" => Some(SCENE_PSYDUCK),
        _ => None,
    }
}

fn prefers_reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches())
}

fn safe_play_video(el: &web_sys::HtmlVideoElement) {
    let _ = el.set_attribute("playsinline", "");
    let _ = el.set_attribute("webkit-playsinline", "");
    let _ = el.set_attribute("disablepictureinpicture", "");
    let _ = el.set_attribute("disableremoteplayback", "");
    el.set_default_muted(true);
    el.set_muted(true);
    el.set_loop(true);
    el.set_autoplay(true);
    if el.paused() {
        if let Ok(promise) = el.play() {
            leptos::task::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
            });
        }
    }
}

/// ตัวเล่นวิดีโอพื้นหลัง 3D Parallax ที่ปลอดภัยบน iPhone Safari / PWA:
/// - ใช้ภาพ `.webp` เป็น `poster` โชว์ทันทีไม่กะพริบดำ + fallback อัตโนมัติเมื่อเปิด "ลดการเคลื่อนไหว"
/// - ตั้ง `muted` + `defaultMuted` + `playsinline` + `webkit-playsinline` + `on:loadeddata`/`on:canplay` ครบตามเงื่อนไข autoplay บน iOS
/// - หยุดวิดีโออัตโนมัติเมื่อสลับแอปไปเบื้องหลังเพื่อประหยัดแบต และเล่นต่อทันทีเมื่อกลับมา
#[leptos::component]
pub fn PokeSceneVideo(
    class: &'static str,
    #[prop(into)] scene_key: leptos::prelude::Signal<&'static str>,
) -> impl leptos::IntoView {
    use leptos::prelude::*;
    use wasm_bindgen::prelude::Closure;
    use wasm_bindgen::JsCast;

    if prefers_reduced_motion() {
        return view! {
            <img
                class=class
                src=move || scene_poster_for_key(scene_key.get()).unwrap_or(SCENE_TOTODILE)
                alt=""
                decoding="async"
            />
        }
        .into_any();
    }

    let vid = NodeRef::<leptos::html::Video>::new();
    let prev_src = StoredValue::new(Option::<&'static str>::None);

    Effect::new(move |_| {
        let k = scene_key.get();
        let v_url = scene_video_for_key(k).unwrap_or(SCENE_TOTODILE_VIDEO);
        if let Some(el) = vid.get() {
            let changed = prev_src.get_value().is_some_and(|p| p != v_url);
            prev_src.set_value(Some(v_url));
            if changed {
                el.load();
            }
            safe_play_video(&el);
        }
    });

    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        let vis_cb = Closure::<dyn Fn()>::new({
            let doc = doc.clone();
            move || {
                if let Some(el) = vid.try_get_untracked().flatten() {
                    if doc.hidden() {
                        let _ = el.pause();
                    } else {
                        safe_play_video(&el);
                    }
                }
            }
        });
        let tap_cb = Closure::<dyn Fn()>::new({
            let doc = doc.clone();
            move || {
                if !doc.hidden() {
                    if let Some(el) = vid.try_get_untracked().flatten() {
                        if el.paused() {
                            safe_play_video(&el);
                        }
                    }
                }
            }
        });
        let target: &web_sys::EventTarget = doc.as_ref();
        let _ = target.add_event_listener_with_callback("visibilitychange", vis_cb.as_ref().unchecked_ref());
        let _ = target.add_event_listener_with_callback("touchstart", tap_cb.as_ref().unchecked_ref());
        let _ = target.add_event_listener_with_callback("click", tap_cb.as_ref().unchecked_ref());
        let vis_store = StoredValue::new_local(vis_cb);
        let tap_store = StoredValue::new_local(tap_cb);
        on_cleanup(move || {
            let t: &web_sys::EventTarget = doc.as_ref();
            vis_store.try_with_value(|cb| {
                let _ = t.remove_event_listener_with_callback("visibilitychange", cb.as_ref().unchecked_ref());
            });
            tap_store.try_with_value(|cb| {
                let _ = t.remove_event_listener_with_callback("touchstart", cb.as_ref().unchecked_ref());
                let _ = t.remove_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
            });
        });
    }

    let try_play = move |_| {
        if let Some(el) = vid.try_get_untracked().flatten() {
            safe_play_video(&el);
        }
    };

    view! {
        <video
            node_ref=vid
            class=class
            src=move || scene_video_for_key(scene_key.get()).unwrap_or(SCENE_TOTODILE_VIDEO)
            poster=move || scene_poster_for_key(scene_key.get()).unwrap_or(SCENE_TOTODILE)
            autoplay=true
            r#loop=true
            muted=true
            prop:muted=true
            playsinline=true
            preload="auto"
            aria-hidden="true"
            tabindex="-1"
            on:loadeddata=try_play
            on:canplay=try_play
        ></video>
    }
    .into_any()
}

/// เลือกฉากหลังสีเทียน 3 ฉากตามสภาพเงิน + ช่วงเวลาของวัน
/// - ฝนตก/การเงินตึง (`rain`) → โกดักกลางพายุดาวตก
/// - มีเมฆ/เย็น/กลางคืน (`cloudy`, `dusk`, `night`) → คาบิกอนกลางทุ่งดอกไม้หิ่งห้อย
/// - แจ่มใส/วันเงินเข้า (`clear`/`rainbow` กลางวัน-เช้า) → วานิโนโกะริมลำธารใส
#[allow(dead_code)]
pub fn poke_scene_for(weather: &str, tod: &str) -> (&'static str, &'static str) {
    match weather {
        "rain" => ("psyduck", SCENE_PSYDUCK),
        "cloudy" => ("snorlax", SCENE_SNORLAX),
        "rainbow" => ("totodile", SCENE_TOTODILE),
        _ if matches!(tod, "night" | "dusk") => ("snorlax", SCENE_SNORLAX),
        _ => ("totodile", SCENE_TOTODILE),
    }
}

/// Pokéball SVG แบบลายเส้นอบอุ่น เข้ากับสไตล์การ์ดของแอป (ใช้บนปุ่ม + กลางจอ, หน้าโหลด, และหน้าร้านค้า)
pub fn pokeball_svg(size: u32) -> String {
    format!(
        r##"<svg class="pokeball-ic" width="{size}" height="{size}" viewBox="0 0 48 48" aria-hidden="true" focusable="false">
<circle cx="24" cy="24" r="20" fill="#fffdf8"/>
<path d="M4 24 A20 20 0 0 1 44 24 Z" fill="#ef5350"/>
<path d="M12 11 A15 15 0 0 1 20 8" fill="none" stroke="#ff9e9b" stroke-width="3" stroke-linecap="round"/>
<line x1="4.5" y1="24" x2="43.5" y2="24" stroke="#2c243b" stroke-width="4.2"/>
<circle cx="24" cy="24" r="20" fill="none" stroke="#2c243b" stroke-width="3.2"/>
<circle cx="24" cy="24" r="7.2" fill="#fffdf8" stroke="#2c243b" stroke-width="3.2"/>
<circle cx="24" cy="24" r="3.1" fill="#ffe066" stroke="#2c243b" stroke-width="1.8"/>
</svg>"##
    )
}

/// ไอคอนคอลแลปโปเกม่อนลายเส้นคมชัด (ไม่ผ่านฟิลเตอร์ #wob)
pub fn poke_icon_svg(name: &str, size: u32) -> Option<String> {
    let wrap = |inner: &str| {
        Some(format!(
            r##"<svg class="ic poke-ic" width="{size}" height="{size}" viewBox="0 0 48 48" aria-hidden="true" focusable="false">{inner}</svg>"##
        ))
    };
    match name {
        "piggy" => Some(pokeball_svg(size)),
        // Poké Center roof + circular Pokéball door emblem
        "nav-home" => wrap(
            r##"<path d="M6 22 Q24 8 42 22 Z" fill="#ef5350" stroke="#1e293b" stroke-width="2.8" stroke-linejoin="round"/>
<rect x="10" y="21" width="28" height="19" rx="3" fill="#ffffff" stroke="#1e293b" stroke-width="2.6"/>
<circle cx="24" cy="30" r="6" fill="#fff" stroke="#1e293b" stroke-width="2.2"/>
<path d="M18 30 A6 6 0 0 1 30 30 Z" fill="#ef5350" stroke="#1e293b" stroke-width="1.8"/>
<circle cx="24" cy="30" r="2" fill="#ffcb05" stroke="#1e293b" stroke-width="1.6"/>"##,
        ),
        // Pokédex handheld with blue camera lens + status LEDs
        "nav-stats" => wrap(
            r##"<rect x="10" y="7" width="28" height="34" rx="5" fill="#ef5350" stroke="#1e293b" stroke-width="2.6"/>
<circle cx="19" cy="15" r="4.5" fill="#38bdf8" stroke="#ffffff" stroke-width="2"/>
<circle cx="27" cy="13" r="1.5" fill="#ffcb05"/>
<circle cx="31.5" cy="13" r="1.5" fill="#4ade80"/>
<rect x="15" y="23" width="18" height="13" rx="2.5" fill="#1e293b"/>
<rect x="18" y="30" width="3" height="4" rx="1" fill="#38bdf8"/>
<rect x="22.5" y="27" width="3" height="7" rx="1" fill="#ffcb05"/>
<rect x="27" y="25" width="3" height="9" rx="1" fill="#4ade80"/>"##,
        ),
        // Adventure Log / Trainer Bag
        "nav-list" => wrap(
            r##"<rect x="10" y="8" width="28" height="32" rx="4" fill="#3b82f6" stroke="#1e293b" stroke-width="2.6"/>
<rect x="14" y="12" width="20" height="24" rx="2" fill="#ffffff" stroke="#1e293b" stroke-width="2"/>
<rect x="18" y="17" width="12" height="2.8" rx="1.4" fill="#ef5350"/>
<rect x="18" y="22.5" width="12" height="2.5" rx="1.2" fill="#3b82f6"/>
<rect x="18" y="28" width="8" height="2.5" rx="1.2" fill="#f59e0b"/>
<circle cx="24" cy="8" r="3" fill="#ffcb05" stroke="#1e293b" stroke-width="2"/>"##,
        ),
        // Trainer Pass / ID card with Pokéball badge
        "nav-gear" => wrap(
            r##"<rect x="6" y="11" width="36" height="26" rx="5" fill="#ffffff" stroke="#1e293b" stroke-width="2.6"/>
<path d="M6 16 Q6 11 11 11 H37 Q42 11 42 16 V19 H6 Z" fill="#ef5350" stroke="#1e293b" stroke-width="2.2"/>
<circle cx="17" cy="28" r="5" fill="#ffcb05" stroke="#1e293b" stroke-width="2"/>
<line x1="26" y1="25" x2="36" y2="25" stroke="#3b82f6" stroke-width="2.8" stroke-linecap="round"/>
<line x1="26" y1="30.5" x2="33" y2="30.5" stroke="#64748b" stroke-width="2.6" stroke-linecap="round"/>"##,
        ),
        // Rotom Lens viewfinder
        "camera" => wrap(
            r##"<rect x="7" y="13" width="34" height="25" rx="6" fill="#ef5350" stroke="#1e293b" stroke-width="2.6"/>
<path d="M17 13 L20 8 H28 L31 13 Z" fill="#ffcb05" stroke="#1e293b" stroke-width="2.2" stroke-linejoin="round"/>
<circle cx="24" cy="25.5" r="8" fill="#1e293b" stroke="#ffffff" stroke-width="2"/>
<circle cx="24" cy="25.5" r="4.8" fill="#38bdf8"/>
<circle cx="22.2" cy="23.7" r="1.6" fill="#ffffff"/>
<circle cx="35.5" cy="18.5" r="2" fill="#ffcb05"/>"##,
        ),
        // Link Trade twin Pokéballs
        "loan" => wrap(
            r##"<circle cx="16" cy="28" r="9" fill="#ffffff" stroke="#1e293b" stroke-width="2.5"/>
<path d="M7 28 A9 9 0 0 1 25 28 Z" fill="#ef5350" stroke="#1e293b" stroke-width="2"/>
<circle cx="16" cy="28" r="2.8" fill="#ffcb05" stroke="#1e293b" stroke-width="1.8"/>
<circle cx="32" cy="20" r="9" fill="#ffffff" stroke="#1e293b" stroke-width="2.5"/>
<path d="M23 20 A9 9 0 0 1 41 20 Z" fill="#3b82f6" stroke="#1e293b" stroke-width="2"/>
<circle cx="32" cy="20" r="2.8" fill="#ffcb05" stroke="#1e293b" stroke-width="1.8"/>
<path d="M14 14 Q20 7 26 9" fill="none" stroke="#1e293b" stroke-width="2.4" stroke-linecap="round"/>
<path d="M34 34 Q28 41 22 39" fill="none" stroke="#1e293b" stroke-width="2.4" stroke-linecap="round"/>"##,
        ),
        // Pokégear dial / calendar
        "repeat" | "calendar" => wrap(
            r##"<rect x="8" y="10" width="32" height="30" rx="6" fill="#ffffff" stroke="#1e293b" stroke-width="2.6"/>
<path d="M8 16 Q8 10 14 10 H34 Q40 10 40 16 V19 H8 Z" fill="#3b82f6" stroke="#1e293b" stroke-width="2.2"/>
<rect x="14" y="6" width="4" height="8" rx="2" fill="#ffcb05" stroke="#1e293b" stroke-width="2"/>
<rect x="30" y="6" width="4" height="8" rx="2" fill="#ffcb05" stroke="#1e293b" stroke-width="2"/>
<circle cx="24" cy="29" r="7" fill="#e0f2fe" stroke="#1e293b" stroke-width="2.2"/>
<path d="M24 25 V29 L27 31" fill="none" stroke="#ef5350" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"##,
        ),
        // Coin Case / Amulet Coin
        "jar" => wrap(
            r##"<rect x="9" y="16" width="30" height="24" rx="7" fill="#f59e0b" stroke="#1e293b" stroke-width="2.6"/>
<rect x="14" y="10" width="20" height="8" rx="3" fill="#ffcb05" stroke="#1e293b" stroke-width="2.4"/>
<circle cx="24" cy="28" r="7" fill="#fef08a" stroke="#1e293b" stroke-width="2.2"/>
<path d="M24 23.5 V32.5 M21.5 26 H26.5 M21.5 30 H26.5" stroke="#b45309" stroke-width="2" stroke-linecap="round"/>"##,
        ),
        // Oran Berry / Camp Rest shield
        "hourglass" => wrap(
            r##"<path d="M24 10 C14 10 10 18 10 26 C10 35 16 40 24 40 C32 40 38 35 38 26 C38 18 34 10 24 10 Z" fill="#38bdf8" stroke="#1e293b" stroke-width="2.6"/>
<path d="M24 10 C22 5 16 5 16 9 C20 11 22 12 24 12 C26 12 28 11 32 9 C32 5 26 5 24 10 Z" fill="#22c55e" stroke="#1e293b" stroke-width="2" stroke-linejoin="round"/>
<ellipse cx="18.5" cy="21.5" rx="3.2" ry="5" transform="rotate(-18 18.5 21.5)" fill="#e0f2fe" opacity=".8"/>"##,
        ),
        // Fire Gym Crest / Flame Badge
        "flame" => wrap(
            r##"<path d="M24 6 C30 14 38 19 38 29 C38 37 32 42 24 42 C16 42 10 37 10 29 C10 22 14 17 18 14 C17 18 19 20 21 19 C20 14 22 9 24 6 Z" fill="#f97316" stroke="#1e293b" stroke-width="2.6" stroke-linejoin="round"/>
<path d="M24 20 C27 25 31 27 31 32 C31 36 28 39 24 39 C20 39 17 36 17 32 C17 28 20 24 24 20 Z" fill="#ffcb05" stroke="#1e293b" stroke-width="1.8"/>"##,
        ),
        // Goal Pennant with Poké-dot
        "flag" => wrap(
            r##"<path d="M12 42 V8" stroke="#1e293b" stroke-width="3.2" stroke-linecap="round"/>
<path d="M12 10 H38 L32 19 L38 28 H12 Z" fill="#ef5350" stroke="#1e293b" stroke-width="2.5" stroke-linejoin="round"/>
<circle cx="22" cy="19" r="4" fill="#ffcb05" stroke="#1e293b" stroke-width="1.8"/>"##,
        ),
        // League Champion Cup
        "trophy" => wrap(
            r##"<path d="M14 8 H34 V19 C34 27 29.5 31 24 31 C18.5 31 14 27 14 19 Z" fill="#ffcb05" stroke="#1e293b" stroke-width="2.6" stroke-linejoin="round"/>
<path d="M14 12 H8 C8 19 11 22 14 22 M34 12 H40 C40 19 37 22 34 22" fill="none" stroke="#1e293b" stroke-width="2.4" stroke-linecap="round"/>
<rect x="21" y="31" width="6" height="6" fill="#f59e0b" stroke="#1e293b" stroke-width="2"/>
<rect x="15" y="37" width="18" height="5" rx="2" fill="#ef5350" stroke="#1e293b" stroke-width="2.2"/>
<path d="M24 14 L25.6 17.5 L29.4 17.9 L26.6 20.4 L27.4 24.2 L24 22.2 L20.6 24.2 L21.4 20.4 L18.6 17.9 L22.4 17.5 Z" fill="#ffffff" stroke="#1e293b" stroke-width="1.4" stroke-linejoin="round"/>"##,
        ),
        // Gym Emblem Star
        "medal" => wrap(
            r##"<polygon points="24,6 38,14 38,30 24,42 10,30 10,14" fill="#3b82f6" stroke="#1e293b" stroke-width="2.6" stroke-linejoin="round"/>
<polygon points="24,11 33,16.5 33,27.5 24,36 15,27.5 15,16.5" fill="#ffcb05" stroke="#1e293b" stroke-width="2" stroke-linejoin="round"/>
<circle cx="24" cy="23.5" r="4" fill="#ffffff"/>"##,
        ),
        // Pokédollar gold coin
        "coin" => wrap(
            r##"<circle cx="24" cy="24" r="16" fill="#ffcb05" stroke="#1e293b" stroke-width="2.6"/>
<circle cx="24" cy="24" r="11" fill="#fde047" stroke="#b45309" stroke-width="1.8"/>
<text x="24" y="29" text-anchor="middle" font-size="16" font-weight="800" fill="#78350f">฿</text>"##,
        ),
        // Shiny 4-point star
        "sparkle" => wrap(
            r##"<path d="M24 5 L28.8 19.2 L43 24 L28.8 28.8 L24 43 L19.2 28.8 L5 24 L19.2 19.2 Z" fill="#ffcb05" stroke="#1e293b" stroke-width="2.4" stroke-linejoin="round"/>
<circle cx="24" cy="24" r="3" fill="#ffffff"/>"##,
        ),
        // Crisp back chevron (zero wobble)
        "back" => wrap(
            r##"<path d="M29 10 L15 24 L29 38" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>"##,
        ),
        // Rotom Alert Warning Triangle
        "warn" => wrap(
            r##"<path d="M24 7 L43 40 H5 Z" fill="#ffcb05" stroke="#1e293b" stroke-width="2.6" stroke-linejoin="round"/>
<rect x="22" y="18" width="4" height="12" rx="2" fill="#1e293b"/>
<circle cx="24" cy="34.5" r="2.3" fill="#1e293b"/>"##,
        ),
        // Soothe Bell notification icon
        "bell" => wrap(
            r##"<path d="M24 8 C15 8 12 15 12 24 L8 34 H40 L36 24 C36 15 33 8 24 8 Z" fill="#ffcb05" stroke="#1e293b" stroke-width="2.6" stroke-linejoin="round"/>
<circle cx="24" cy="6" r="3" fill="#ef5350" stroke="#1e293b" stroke-width="2"/>
<path d="M19 35 A5 5 0 0 0 29 35" fill="#f59e0b" stroke="#1e293b" stroke-width="2.4" stroke-linecap="round"/>
<circle cx="24" cy="24" r="2.2" fill="#b45309"/>"##,
        ),
        _ => None,
    }
}

/// เข็มกลัดยิม 6 เหรียญสำหรับหน้าวินัย (ตรงกับ piggy_core::discipline::BADGES = [3, 7, 14, 30, 60, 100])
pub fn gym_badge_svg(index: usize, earned: bool, size: u32) -> String {
    let (body, stroke, op) = if earned {
        ("", "#1e293b", "1")
    } else {
        ("locked", "#64748b", "0.42")
    };
    let shape = match index % 6 {
        // 3d: Boulder Octagon
        0 => {
            let fill = if earned { "#cbd5e1" } else { "#334155" };
            let hi = if earned { "#f8fafc" } else { "#475569" };
            format!(
                r##"<polygon points="17,6 31,6 42,17 42,31 31,42 17,42 6,31 6,17" fill="{fill}" stroke="{stroke}" stroke-width="2.8" stroke-linejoin="round"/>
<polygon points="19,12 29,12 36,19 36,29 29,36 19,36 12,29 12,19" fill="{hi}" stroke="{stroke}" stroke-width="1.6"/>"##
            )
        }
        // 7d: Cascade Water Drop
        1 => {
            let fill = if earned { "#38bdf8" } else { "#334155" };
            let hi = if earned { "#bae6fd" } else { "#475569" };
            format!(
                r##"<path d="M24 5 C34 19 39 24 39 31 A15 15 0 0 1 9 31 C9 24 14 19 24 5 Z" fill="{fill}" stroke="{stroke}" stroke-width="2.8" stroke-linejoin="round"/>
<ellipse cx="19" cy="28" rx="3.4" ry="6" transform="rotate(-14 19 28)" fill="{hi}"/>"##
            )
        }
        // 14d: Thunder Sunburst
        2 => {
            let fill = if earned { "#facc15" } else { "#334155" };
            let mid = if earned { "#f97316" } else { "#475569" };
            format!(
                r##"<polygon points="24,4 28.5,14 39,9 34,19.5 44,24 34,28.5 39,39 28.5,34 24,44 19.5,34 9,39 14,28.5 4,24 14,19.5 9,9 19.5,14" fill="{fill}" stroke="{stroke}" stroke-width="2.4" stroke-linejoin="round"/>
<circle cx="24" cy="24" r="6.5" fill="{mid}" stroke="{stroke}" stroke-width="1.8"/>"##
            )
        }
        // 30d: Rainbow Bloom
        3 => {
            let c1 = if earned { "#f472b6" } else { "#334155" };
            let c2 = if earned { "#4ade80" } else { "#334155" };
            let c3 = if earned { "#60a5fa" } else { "#334155" };
            let mid = if earned { "#fde047" } else { "#475569" };
            format!(
                r##"<circle cx="24" cy="11" r="7" fill="{c1}" stroke="{stroke}" stroke-width="2.2"/>
<circle cx="35" cy="18" r="7" fill="{mid}" stroke="{stroke}" stroke-width="2.2"/>
<circle cx="35" cy="30" r="7" fill="{c2}" stroke="{stroke}" stroke-width="2.2"/>
<circle cx="24" cy="37" r="7" fill="{c3}" stroke="{stroke}" stroke-width="2.2"/>
<circle cx="13" cy="30" r="7" fill="{c1}" stroke="{stroke}" stroke-width="2.2"/>
<circle cx="13" cy="18" r="7" fill="{c2}" stroke="{stroke}" stroke-width="2.2"/>
<circle cx="24" cy="24" r="7.5" fill="{mid}" stroke="{stroke}" stroke-width="2.2"/>"##
            )
        }
        // 60d: Volcano Flame Crest
        4 => {
            let fill = if earned { "#ef4444" } else { "#334155" };
            let mid = if earned { "#fbbf24" } else { "#475569" };
            format!(
                r##"<path d="M24 5 C31 14 40 20 40 31 C40 39 33 43 24 43 C15 43 8 39 8 31 C8 22 14 16 18 12 C17 17 20 19 22 17 C21 12 22 8 24 5 Z" fill="{fill}" stroke="{stroke}" stroke-width="2.6" stroke-linejoin="round"/>
<path d="M24 19 C28 24 32 27 32 32 C32 36 28.5 39 24 39 C19.5 39 16 36 16 32 C16 27 20 23 24 19 Z" fill="{mid}" stroke="{stroke}" stroke-width="1.8"/>"##
            )
        }
        // 100d: Champion Master Star
        _ => {
            let outer = if earned { "#9333ea" } else { "#334155" };
            let star = if earned { "#ffcb05" } else { "#475569" };
            format!(
                r##"<polygon points="24,4 42,14 42,34 24,44 6,34 6,14" fill="{outer}" stroke="{stroke}" stroke-width="2.6" stroke-linejoin="round"/>
<polygon points="24,10 27.9,18.6 37.3,19.6 30.3,26 32.2,35.2 24,30.5 15.8,35.2 17.7,26 10.7,19.6 20.1,18.6" fill="{star}" stroke="{stroke}" stroke-width="1.8" stroke-linejoin="round"/>"##
            )
        }
    };
    format!(
        r##"<svg class="gym-badge-svg {body}" width="{size}" height="{size}" viewBox="0 0 48 48" opacity="{op}" aria-hidden="true" focusable="false">{shape}</svg>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cast::TEAM;

    #[test]
    fn every_team_member_has_complete_pokemon_pack_assets_and_metadata() {
        for who in TEAM {
            assert!(!poke_name(who, Lang::Th).is_empty(), "{who:?}");
            assert!(!poke_name(who, Lang::En).is_empty(), "{who:?}");
            assert!(!poke_role(who, Lang::Th).is_empty(), "{who:?}");
            assert!(!poke_role(who, Lang::En).is_empty(), "{who:?}");
            assert!(!poke_line(who, Lang::Th).is_empty(), "{who:?}");
            assert!(!poke_line(who, Lang::En).is_empty(), "{who:?}");
            assert!(!poke_aliases(who).is_empty(), "{who:?}");
            assert!(poke_dex(who).starts_with('#'), "{who:?}");
            assert!(poke_art_url(who).starts_with("/themes/pokemon/art-") && poke_art_url(who).ends_with(".webp"));
            assert!(poke_3d_url(who, false).starts_with("/themes/pokemon/ani3d-") && poke_3d_url(who, false).ends_with(".gif"));
            assert!(poke_3d_url(who, true).starts_with("/themes/pokemon/ani3d-shiny-") && poke_3d_url(who, true).ends_with(".gif"));
            for anim in PokeAnim::ALL {
                let (frames, fw, fh, dur_ms) = poke_pmd_meta(who, anim);
                assert!(frames >= 2 && fw > 0 && fh > 0 && dur_ms >= 200, "{who:?} {anim:?}");
                assert!(poke_pmd_url(who, anim).ends_with(".png"));
            }
        }
    }

    #[test]
    fn all_pokemon_animation_assets_exist_on_disk() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
        for who in TEAM {
            for rel in [
                poke_art_url(who).to_string(),
                poke_3d_url(who, false).to_string(),
                poke_3d_url(who, true).to_string(),
            ] {
                let full = base.join(rel.trim_start_matches('/'));
                let len = std::fs::metadata(&full)
                    .unwrap_or_else(|e| panic!("missing asset {}: {e}", full.display()))
                    .len();
                assert!(len > 1000, "asset too small: {} ({len} B)", full.display());
            }
            for anim in PokeAnim::ALL {
                let rel = poke_pmd_url(who, anim);
                let full = base.join(rel.trim_start_matches('/'));
                let len = std::fs::metadata(&full)
                    .unwrap_or_else(|e| panic!("missing PMD asset {}: {e}", full.display()))
                    .len();
                assert!(len > 200, "PMD asset too small: {} ({len} B)", full.display());
            }
        }
        assert!(base.join("themes/pokemon/CREDITS.txt").exists());
    }

    #[test]
    fn poke_style_and_anim_mappings_work() {
        assert_eq!(PokeStyle::from_id("3d"), PokeStyle::Live3D);
        assert_eq!(PokeStyle::from_id("pmd"), PokeStyle::ActionPmd);
        assert_eq!(PokeStyle::from_id("art"), PokeStyle::Art);
        assert_eq!(PokeStyle::from_id("unknown"), PokeStyle::Live3D);
        assert_eq!(PokeAnim::from_state(None, Some(crate::vital::Vital::Fainted)), PokeAnim::Sleep);
        assert_eq!(PokeAnim::from_state(Some(crate::skin::Skin::Storm), Some(crate::vital::Vital::Fine)), PokeAnim::Hurt);
        assert_eq!(PokeAnim::from_state(Some(crate::skin::Skin::Payday), Some(crate::vital::Vital::Fine)), PokeAnim::Hop);
        assert_eq!(PokeAnim::from_state(Some(crate::skin::Skin::Tycoon), Some(crate::vital::Vital::Fine)), PokeAnim::Charge);
        assert_eq!(PokeAnim::from_chat_mood("happy"), PokeAnim::Hop);
        assert_eq!(PokeAnim::from_chat_mood("angry"), PokeAnim::Hurt);
        assert_eq!(PokeAnim::from_chat_mood("thinking"), PokeAnim::Charge);
        assert_eq!(PokeAnim::from_chat_mood("neutral"), PokeAnim::Idle);
    }

    #[test]
    fn theme_pack_scene_mapping_and_pokeball_svg_are_valid() {
        assert_eq!(ThemePack::from_id("pokemon"), ThemePack::Pokemon);
        assert_eq!(ThemePack::from_id("classic"), ThemePack::Classic);
        assert_eq!(ThemePack::from_id("unknown"), ThemePack::Classic);

        assert_eq!(poke_scene_for("rain", "day"), ("psyduck", SCENE_PSYDUCK));
        assert_eq!(poke_scene_for("cloudy", "day"), ("snorlax", SCENE_SNORLAX));
        assert_eq!(poke_scene_for("clear", "night"), ("snorlax", SCENE_SNORLAX));
        assert_eq!(poke_scene_for("clear", "day"), ("totodile", SCENE_TOTODILE));
        assert_eq!(poke_scene_for("rainbow", "night"), ("totodile", SCENE_TOTODILE));

        let ball = pokeball_svg(34);
        assert!(ball.contains("<svg") && ball.contains("</svg>"));
    }

    #[test]
    fn poke_types_icons_badges_and_status_are_complete() {
        for who in TEAM {
            let (tk, lbl_th, hex) = poke_type(who, Lang::Th);
            assert!(!tk.is_empty() && !lbl_th.is_empty() && hex.starts_with('#'), "{who:?}");
            assert!(!poke_type(who, Lang::En).1.is_empty(), "{who:?}");
        }
        for name in [
            "piggy", "nav-home", "nav-stats", "nav-list", "nav-gear", "camera", "loan", "repeat",
            "calendar", "jar", "hourglass", "flame", "flag", "trophy", "medal", "coin", "sparkle",
            "back", "warn", "bell",
        ] {
            let s = poke_icon_svg(name, 28).unwrap_or_else(|| panic!("missing icon {name}"));
            assert!(s.contains("<svg") && s.contains("</svg>") && !s.contains("url(#wob)"), "{name}");
        }
        for i in 0..6 {
            let e = gym_badge_svg(i, true, 40);
            let l = gym_badge_svg(i, false, 40);
            assert!(e.contains("<svg") && e.contains("</svg>") && !e.contains("locked"));
            assert!(l.contains("<svg") && l.contains("</svg>") && l.contains("locked"));
        }
        assert_eq!(poke_status_badge(None, Some(crate::vital::Vital::Fainted), Lang::En).1, "FNT");
        assert_eq!(poke_status_badge(Some(crate::skin::Skin::Payday), Some(crate::vital::Vital::Fine), Lang::En).1, "PAY DAY");
        assert_eq!(poke_status_badge(None, Some(crate::vital::Vital::Thriving), Lang::En).1, "MAX HP");
    }

    #[test]
    fn wallpaper_rotates_all_3_scenes_daily_and_assets_exist() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
        for (key, url, ..) in WALLPAPER_SCENES {
            let full = base.join(url.trim_start_matches('/'));
            assert!(std::fs::metadata(&full).map(|m| m.len() > 10_000).unwrap_or(false), "missing wallpaper {url}");
            let v_url = scene_video_for_key(key).expect("missing scene video mapping");
            assert_eq!(scene_video_for_key(&format!("poke-{key}")), Some(v_url));
            assert_eq!(scene_poster_for_key(&format!("poke-{key}")), Some(url));
            let v_full = base.join(v_url.trim_start_matches('/'));
            assert!(
                std::fs::metadata(&v_full).map(|m| m.len() > 100_000).unwrap_or(false),
                "missing video wallpaper {v_url}"
            );
        }
        let d0 = chrono::NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let mut distinct_orders = std::collections::HashSet::new();
        for offset in 0..30 {
            let d = d0 + chrono::Duration::days(offset);
            let (m_idx, m_slot, ..) = poke_wallpaper_for(d, 8 * 60);
            let (a_idx, a_slot, ..) = poke_wallpaper_for(d, 14 * 60);
            let (n_idx, n_slot, ..) = poke_wallpaper_for(d, 21 * 60);
            assert_eq!((m_slot, a_slot, n_slot), (0, 1, 2));
            let set: std::collections::HashSet<usize> = [m_idx, a_idx, n_idx].into_iter().collect();
            assert_eq!(set.len(), 3, "day {d} must show all 3 scenes once");
            distinct_orders.insert([m_idx, a_idx, n_idx]);
        }
        assert!(distinct_orders.len() >= 4, "daily schedule should vary across days");
        // Post-midnight (02:30) keeps the previous evening's wallpaper without flickering at 00:00
        let d1 = d0.succ_opt().unwrap();
        assert_eq!(poke_wallpaper_for(d0, 22 * 60), poke_wallpaper_for(d1, 2 * 60 + 30));
    }

    #[test]
    fn pmd_frames_match_static_safari_css_classes() {
        let supported = [2u16, 3, 4, 6, 7, 10];
        let css = include_str!("../style.css");
        for &f in &supported {
            assert!(css.contains(&format!(".poke-pmd-strip.pf-{f}")), "missing CSS .pf-{f}");
        }
        for who in TEAM {
            for anim in PokeAnim::ALL {
                let (frames, fw, fh, _) = poke_pmd_meta(who, anim);
                assert!(supported.contains(&frames), "unsupported PMD frame count {frames} for {who:?} {anim:?}");
                let (bw, bh) = poke_pmd_box(fw, fh, 74);
                assert!(bw >= 12 && bh >= 12 && bw <= 74 && bh <= 78, "bad PMD box ({bw},{bh})");
            }
        }
    }
}
