//! แพ็กธีม UI/UX (Theme Pack): Classic (ค่าเริ่มต้นในคลัง) และ Pokémon Storybook Edition (ปลดล็อกด้วยโค้ด)
//!
//! เก็บข้อมูลตัวละครโปเกม่อนทั้ง 10 ตัว ฉากสีเทียน 3 ฉาก และ Pokéball SVG ไว้ที่เดียว
//! ตัวแอปและฟีเจอร์การเงินทั้งหมดยังคงทำงานเหมือนเดิม 100%

use crate::cast::Who;
use crate::i18n::{tr, Lang};
use gloo_storage::{LocalStorage, Storage};
use piggy_core::discipline::{THEME_CLASSIC, THEME_POKEMON};

pub const PACK_KEY: &str = "piggynote.pack";

pub const SCENE_TOTODILE: &str = "/themes/pokemon/scene-totodile.webp";
pub const SCENE_SNORLAX: &str = "/themes/pokemon/scene-snorlax.webp";
pub const SCENE_PSYDUCK: &str = "/themes/pokemon/scene-psyduck.webp";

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
            ThemePack::Pokemon => tr(l, "โปเกม่อน สตอรีบุ๊ก", "Pokémon Storybook"),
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
                "เปลี่ยนทั้งแอปเป็นโลกสีเทียนโปเกม่อน: 10 คู่หู Official + Pixel, ฉากหลังเปลี่ยนตามอากาศ และปุ่ม Pokéball",
                "Full Pokémon UI/UX overhaul: 10 Artwork + Pixel buddies, dynamic storybook scenes & Pokéball controls",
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

/// ลิงก์ภาพ Pixel เคลื่อนไหว (Animated GIF จาก PokeAPI/sprites)
pub fn poke_px_url(who: Who) -> &'static str {
    match who {
        Who::Pig => "/themes/pokemon/px-pig.gif",
        Who::Cat => "/themes/pokemon/px-cat.gif",
        Who::Owl => "/themes/pokemon/px-owl.gif",
        Who::Shiba => "/themes/pokemon/px-shiba.gif",
        Who::Rabbit => "/themes/pokemon/px-rabbit.gif",
        Who::Squirrel => "/themes/pokemon/px-squirrel.gif",
        Who::Sloth => "/themes/pokemon/px-sloth.gif",
        Who::Fox => "/themes/pokemon/px-fox.gif",
        Who::Turtle => "/themes/pokemon/px-turtle.gif",
        Who::Raccoon => "/themes/pokemon/px-raccoon.gif",
    }
}

/// เลือกฉากหลังสีเทียน 3 ฉากตามสภาพเงิน + ช่วงเวลาของวัน
/// - ฝนตก/การเงินตึง (`rain`) → โกดักกลางพายุดาวตก
/// - มีเมฆ/เย็น/กลางคืน (`cloudy`, `dusk`, `night`) → คาบิกอนกลางทุ่งดอกไม้หิ่งห้อย
/// - แจ่มใส/วันเงินเข้า (`clear`/`rainbow` กลางวัน-เช้า) → วานิโนโกะริมลำธารใส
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
            assert!(poke_px_url(who).starts_with("/themes/pokemon/px-") && poke_px_url(who).ends_with(".gif"));
        }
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
}
