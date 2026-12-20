//! ไอคอนวาดมือทั้งหมดของแอป (SVG ที่ผมวาดเอง ไม่ใช้ชุดไอคอนสำเร็จรูป)
//!
//! เทคนิคให้ดูเหมือนวาดมือ:
//! 1. ระบายสีพาสเทลแบบ "เลยเส้น" เลื่อนไปทางขวาล่าง 2px เหมือนลงสีด้วยปากกาเมจิก
//! 2. เส้นขอบหัวมน (stroke-linecap: round) สีหมึกเข้ม
//! 3. ฟิลเตอร์ #wob (อยู่ใน index.html) บิดเส้นให้สั่นนิดๆ เหมือนลากด้วยมือ

struct Icon {
    /// รูปทรงหลัก: ถูกระบายสีและตีเส้นขอบ (d, สีเฉพาะชิ้นถ้ามี)
    shapes: &'static [(&'static str, Option<&'static str>)],
    /// เส้นตกแต่ง: ตีเส้นอย่างเดียว ไม่ระบาย
    lines: &'static str,
    /// จุดทึบ (cx, cy, r) เช่นตา
    dots: &'static [(f32, f32, f32)],
}

/// หมึกสีเข้ม: ใช้กับไอคอนที่ระบายสี (แบบสติกเกอร์) — เห็นชัดบนสีพาสเทลทั้งสองธีม
const INK: &str = "#3b3355";
/// ไอคอนเส้นล้วน (เมนู ลูกศร) ใช้สีตัวหนังสือ → ธีมมืดเป็นเส้นสีอ่อน
const LINE_INK: &str = "currentColor";
/// สีกระดาษของสติกเกอร์ (แทนสีขาวล้วน)
const STICKER_PAPER: &str = "#fffdf8";
/// ลำตัวหมู ใช้ร่วมกันทุกอารมณ์
const PIG_BODY: &str = "M8 27 Q8 13 24 13 Q38 13 40 24 Q45 24 45 29 Q45 33 40 33 Q37 40 31 41 L31 45 L26 45 L26 42 L19 42 L19 45 L14 45 L14 40 Q8 36 8 27Z";

fn get(name: &str) -> Icon {
    match name {
        "food" => Icon {
            shapes: &[("M7 23 Q24 27 41 23 Q40 39 24 40 Q8 39 7 23Z", None)],
            lines: "M28 4 L35 25 M34 3 L40 24 M13 18 Q11 14 14 11 Q16 9 14 6 M20 18 Q18 14 21 11",
            dots: &[],
        },
        "drink" => Icon {
            shapes: &[("M12 15 L36 15 L33 41 Q24 43 15 41 Z", None)],
            lines: "M10 15 L38 15 M26 15 L29 4 L35 5 M15 24 L33 24",
            dots: &[(20.0, 31.0, 1.6), (26.0, 35.0, 1.6), (28.0, 29.0, 1.6)],
        },
        "snack" => Icon {
            shapes: &[("M14 20 L24 43 L34 20 Z", Some("#ffe59a")), ("M13 21 Q12 8 24 8 Q36 8 35 21 Z", None)],
            lines: "M18 27 L30 27 M20 32 L28 32",
            dots: &[(24.0, 5.5, 2.2)],
        },
        "bus" => Icon {
            shapes: &[("M9 10 Q9 6 13 6 L35 6 Q39 6 39 10 L39 35 L9 35 Z", None)],
            lines: "M13 11 L35 11 L35 21 L13 21 Z M24 11 L24 21 M13 28 L17 28 M31 28 L35 28 \
                    M13 38 a3.5 3.5 0 1 0 7 0 a3.5 3.5 0 1 0 -7 0 M28 38 a3.5 3.5 0 1 0 7 0 a3.5 3.5 0 1 0 -7 0",
            dots: &[],
        },
        "bag" => Icon {
            shapes: &[("M9 16 L39 16 L37 42 L11 42 Z", None)],
            lines: "M18 20 L18 13 Q18 6 24 6 Q30 6 30 13 L30 20 \
                    M24 34 C20 31 19 28 21 26.5 C22.5 25.5 24 26.5 24 28 C24 26.5 25.5 25.5 27 26.5 C29 28 28 31 24 34Z",
            dots: &[],
        },
        "receipt" => Icon {
            shapes: &[("M12 5 L36 5 L36 43 L32 40 L28 43 L24 40 L20 43 L16 40 L12 43 Z", None)],
            lines: "M17 13 L31 13 M17 19 L31 19 M17 25 L26 25 M17 32 L22 32 M28 32 L31 32",
            dots: &[],
        },
        "phone" => Icon {
            shapes: &[("M15 5 Q15 3 17 3 L31 3 Q33 3 33 5 L33 43 Q33 45 31 45 L17 45 Q15 45 15 43 Z", None)],
            lines: "M15 9 L33 9 M15 37 L33 37 M22 41 L26 41 M19 22 Q24 17 29 22 M21 25 Q24 22 27 25",
            dots: &[(24.0, 28.0, 1.5)],
        },
        "house" => Icon {
            shapes: &[("M9 22 L24 9 L39 22 L39 41 L9 41 Z", None)],
            lines: "M5 24 L24 7 L43 24 M20 41 L20 30 L28 30 L28 41 M32 15 L32 9 L36 9 L36 18",
            dots: &[],
        },
        "heart" => Icon {
            shapes: &[("M24 40 C10 30 6 22 10 15 C14 9 21 11 24 17 C27 11 34 9 38 15 C42 22 38 30 24 40Z", None)],
            lines: "M24 20 L24 30 M19 25 L29 25",
            dots: &[],
        },
        "star" => Icon {
            shapes: &[("M24 6 L29 18 L42 19 L32 27 L35 40 L24 33 L13 40 L16 27 L6 19 L19 18 Z", None)],
            lines: "M40 5 L41 9 M43 11 L46 10 M5 36 L8 34",
            dots: &[],
        },
        "book" => Icon {
            shapes: &[
                ("M6 10 Q15 7 24 12 L24 41 Q15 36 6 39 Z", None),
                ("M42 10 Q33 7 24 12 L24 41 Q33 36 42 39 Z", Some("#ffffff")),
            ],
            lines: "M10 17 Q15 16 20 18 M10 23 Q15 22 20 24 M28 18 Q33 16 38 17 M28 24 Q33 22 38 23",
            dots: &[],
        },
        "basket" => Icon {
            shapes: &[("M7 20 L41 20 L37 42 L11 42 Z", None)],
            lines: "M14 20 L22 6 M34 20 L26 6 M5 20 L43 20 M15 27 L17 36 M24 27 L24 36 M33 27 L31 36",
            dots: &[],
        },
        "gift" => Icon {
            shapes: &[("M9 20 L39 20 L39 42 L9 42 Z", None), ("M7 13 L41 13 L41 20 L7 20 Z", Some("#ffffff"))],
            lines: "M24 13 L24 42 M24 13 Q16 3 13 8 Q12 13 24 13 Q32 3 35 8 Q36 13 24 13",
            dots: &[],
        },
        "cloud" => Icon {
            shapes: &[("M10 30 Q4 22 12 18 Q14 8 24 11 Q32 5 37 14 Q45 17 40 27 Q42 37 30 36 Q22 42 16 36 Q8 37 10 30Z", None)],
            lines: "",
            dots: &[(17.0, 24.0, 2.0), (24.0, 24.0, 2.0), (31.0, 24.0, 2.0)],
        },
        "coin" => Icon {
            shapes: &[("M24 7 A17 17 0 1 0 24.01 7 Z", None)],
            lines: "M24 12 A12 12 0 1 0 24.01 12 Z M21 17 L21 31 M21 17 L26 17 Q29.5 17 29.5 20.5 Q29.5 24 26 24 L21 24 \
                    M21 24 L26.5 24 Q30.5 24 30.5 27.5 Q30.5 31 26.5 31 L21 31 M24.5 14 L24.5 34",
            dots: &[],
        },
        "piggy" => Icon {
            shapes: &[(
                "M8 27 Q8 13 24 13 Q38 13 40 24 Q45 24 45 29 Q45 33 40 33 Q37 40 31 41 L31 45 L26 45 L26 42 L19 42 L19 45 L14 45 L14 40 Q8 36 8 27Z",
                Some("#ffc2d1"),
            )],
            lines: "M16 16 L14 8 L22 13 M20 18 L28 18 M8 25 Q3 23 5 19 Q7 17 8 21 M42 28 L42 30",
            dots: &[(33.0, 22.0, 1.6), (37.0, 30.0, 2.4)],
        },
        "flag" => Icon {
            shapes: &[("M12 8 L37 12 L29 18 L37 24 L12 22 Z", None)],
            lines: "M12 5 L12 44",
            dots: &[],
        },
        "calendar" => Icon {
            shapes: &[("M7 12 L41 12 L41 41 L7 41 Z", None), ("M7 12 L41 12 L41 20 L7 20 Z", Some("#f2788f"))],
            lines: "M15 6 L15 15 M33 6 L33 15",
            dots: &[(15.0, 27.0, 1.7), (24.0, 27.0, 1.7), (33.0, 27.0, 1.7), (15.0, 34.0, 1.7), (24.0, 34.0, 1.7)],
        },
        "warn" => Icon {
            shapes: &[("M24 6 L43 40 L5 40 Z", None)],
            lines: "M24 17 L24 29",
            dots: &[(24.0, 34.5, 2.0)],
        },
        "sparkle" => Icon {
            shapes: &[("M24 4 Q26 20 44 24 Q26 28 24 44 Q22 28 4 24 Q22 20 24 4Z", None)],
            lines: "M40 6 L40 12 M37 9 L43 9",
            dots: &[],
        },
        "wallet" => Icon {
            shapes: &[("M6 14 Q6 10 10 10 L38 10 Q42 10 42 14 L42 38 Q42 42 38 42 L10 42 Q6 42 6 38 Z", None)],
            lines: "M30 22 L43 22 L43 32 L30 32 Q27 32 27 27 Q27 22 30 22 Z M10 10 L32 4 L34 10",
            dots: &[(32.5, 27.0, 1.8)],
        },
        "key" => Icon {
            shapes: &[("M16 10 A9 9 0 1 0 16.01 10 Z", None)],
            lines: "M23 24 L42 24 M36 24 L36 31 M41 24 L41 29",
            dots: &[(16.0, 19.0, 2.4)],
        },
        // ไอคอนเมนูด้านล่าง: เส้นอย่างเดียว
        "nav-home" => Icon { shapes: &[], lines: "M7 23 L24 8 L41 23 M12 19 L12 40 L36 40 L36 19 M20 40 L20 29 L28 29 L28 40", dots: &[] },
        "nav-add" => Icon { shapes: &[], lines: "M24 9 L24 39 M9 24 L39 24", dots: &[] },
        "nav-stats" => Icon {
            shapes: &[],
            lines: "M7 41 L42 41 M11 41 L11 27 L17 27 L17 41 M21 41 L21 15 L27 15 L27 41 M31 41 L31 22 L37 22 L37 41",
            dots: &[],
        },
        "nav-list" => Icon {
            shapes: &[],
            lines: "M19 12 L39 12 M19 24 L39 24 M19 36 L39 36",
            dots: &[(11.0, 12.0, 2.4), (11.0, 24.0, 2.4), (11.0, 36.0, 2.4)],
        },
        "nav-gear" => Icon {
            shapes: &[],
            lines: "M24 16 A8 8 0 1 0 24.01 16 Z M24 5 L24 10 M24 38 L24 43 M5 24 L10 24 M38 24 L43 24 \
                    M11 11 L14.5 14.5 M33.5 33.5 L37 37 M37 11 L33.5 14.5 M14.5 33.5 L11 37",
            dots: &[],
        },
        "close" => Icon { shapes: &[], lines: "M12 12 L36 36 M36 12 L12 36", dots: &[] },
        "trash" => Icon {
            shapes: &[("M12 14 L36 14 L33 42 L15 42 Z", None)],
            lines: "M8 14 L40 14 M19 14 L20 7 L28 7 L29 14 M20 21 L21 35 M28 21 L27 35",
            dots: &[],
        },
        // ดินสอ (แก้ไข)
        "pencil" => Icon {
            shapes: &[("M30 9 L39 18 L18 39 L8 41 L10 31 Z", None)],
            lines: "M26 13 L35 22 M10 31 L18 39 M13 36 L8 41",
            dots: &[],
        },
        // หมูอารมณ์ต่างๆ (ตัวเดียวกับ piggy แต่ต่างกันที่หน้า)
        "pig-happy" => Icon {
            shapes: &[(PIG_BODY, Some("#ffc2d1"))],
            lines: "M16 16 L14 8 L22 13 M20 18 L28 18 M8 25 Q3 23 5 19 Q7 17 8 21 M42 28 L42 30 M30 22 Q33 18.5 36 22 M30 28 Q33 32 37 28",
            dots: &[(37.0, 33.0, 2.4)],
        },
        "pig-okay" => Icon {
            shapes: &[(PIG_BODY, Some("#ffc2d1"))],
            lines: "M16 16 L14 8 L22 13 M20 18 L28 18 M8 25 Q3 23 5 19 Q7 17 8 21 M42 28 L42 30 M31 29 L36 29",
            dots: &[(33.0, 22.0, 1.6), (37.0, 33.0, 2.4)],
        },
        "pig-worried" => Icon {
            shapes: &[(PIG_BODY, Some("#ffe3b0"))],
            lines: "M16 16 L14 8 L22 13 M20 18 L28 18 M8 25 Q3 23 5 19 Q7 17 8 21 M42 28 L42 30 M30 30 Q31.5 28 33 30 Q34.5 32 36 30 M30 18 L35 20 M24 8 Q22 11 24 12 Q26 11 24 8",
            dots: &[(33.0, 23.0, 1.6)],
        },
        "pig-sad" => Icon {
            shapes: &[(PIG_BODY, Some("#d6d9f5"))],
            lines: "M16 16 L14 8 L22 13 M20 18 L28 18 M8 25 Q3 23 5 19 Q7 17 8 21 M42 28 L42 30 M30 31 Q33 27.5 36 31 M30 20 L35 18 M34 25 Q33 28 34 29",
            dots: &[(33.0, 22.5, 1.6)],
        },
        "eye" => Icon {
            shapes: &[("M4 24 Q24 6 44 24 Q24 42 4 24 Z", Some("#ffffff"))],
            lines: "M24 17 A7 7 0 1 0 24.01 17 Z",
            dots: &[(24.0, 24.0, 3.0)],
        },
        "eye-off" => Icon {
            shapes: &[("M4 24 Q24 6 44 24 Q24 42 4 24 Z", Some("#e6e1d6"))],
            lines: "M8 40 L40 8 M24 17 A7 7 0 0 0 17 24",
            dots: &[],
        },
        "flame" => Icon {
            shapes: &[
                ("M24 44 Q9 42 10 28 Q11 18 19 11 Q19 19 23 21 Q22 10 30 4 Q30 14 36 21 Q41 28 38 36 Q35 43 24 44 Z", Some("#ffb27a")),
                ("M24 43 Q17 41 18 34 Q19 29 23 26 Q24 31 27 32 Q31 34 30 38 Q29 43 24 43 Z", Some("#ffe59a")),
            ],
            lines: "",
            dots: &[],
        },
        "medal" => Icon {
            shapes: &[("M15 4 L22 18 L26 18 L33 4 Z", Some("#b5dcf7")), ("M24 18 A12 12 0 1 0 24.01 18 Z", None)],
            lines: "M24 24 L26 28 L30 28.5 L27 31.5 L28 35.5 L24 33.5 L20 35.5 L21 31.5 L18 28.5 L22 28 Z",
            dots: &[],
        },
        "trophy" => Icon {
            shapes: &[("M14 6 L34 6 L34 18 Q34 30 24 30 Q14 30 14 18 Z", None), ("M17 40 L31 40 L31 44 L17 44 Z", Some("#dccdfa"))],
            lines: "M14 10 Q5 10 7 18 Q9 24 15 23 M34 10 Q43 10 41 18 Q39 24 33 23 M24 30 L24 40 M20 13 L22 20",
            dots: &[],
        },
        "jar" => Icon {
            shapes: &[("M14 14 L34 14 Q40 20 40 30 L40 40 Q40 44 36 44 L12 44 Q8 44 8 40 L8 30 Q8 20 14 14 Z", None), ("M12 6 L36 6 L36 14 L12 14 Z", Some("#ffffff"))],
            lines: "M14 30 L34 30 M20 24 A4 4 0 1 0 20.01 24 Z M30 34 A3 3 0 1 0 30.01 34 Z",
            dots: &[],
        },
        "hourglass" => Icon {
            shapes: &[("M13 6 L35 6 Q35 18 26 24 Q35 30 35 42 L13 42 Q13 30 22 24 Q13 18 13 6 Z", None)],
            lines: "M9 6 L39 6 M9 42 L39 42 M17 36 Q24 31 31 36 M19 13 L29 13",
            dots: &[(24.0, 27.0, 1.2), (24.0, 30.0, 1.2)],
        },
        "back" => Icon { shapes: &[], lines: "M30 9 L15 24 L30 39", dots: &[] },
        // ปฏิทินกับลูกศรวน = รายรับประจำ
        "repeat" => Icon {
            shapes: &[("M7 12 L41 12 L41 41 L7 41 Z", None), ("M7 12 L41 12 L41 19 L7 19 Z", Some("#bdebd3"))],
            lines: "M15 6 L15 15 M33 6 L33 15 M31 26 Q24 22 18 27 M18 27 L18 22 M18 27 L23 27 M17 34 Q24 38 30 33 M30 33 L30 38 M30 33 L25 33",
            dots: &[],
        },
        // เหรียญสองเหรียญกับลูกศรสลับ = ยืม/ให้ยืม
        "loan" => Icon {
            shapes: &[("M15 9 A9 9 0 1 0 15.01 9 Z", Some("#ffe59a")), ("M33 21 A9 9 0 1 0 33.01 21 Z", None)],
            lines: "M15 13 L15 23 M12 15 L18 15 M33 25 L33 35 M30 27 L36 27 M26 9 Q36 7 40 15 M40 15 L41 10 M40 15 L35 14 M22 39 Q12 41 8 33 M8 33 L7 38 M8 33 L13 34",
            dots: &[],
        },
        "camera" => Icon {
            shapes: &[("M6 15 L15 15 L18 9 L30 9 L33 15 L42 15 L42 39 L6 39 Z", None)],
            lines: "M24 19 A8 8 0 1 0 24.01 19 Z M24 23 A4 4 0 1 0 24.01 23 Z",
            dots: &[(37.0, 20.0, 1.6)],
        },
        "bell" => Icon {
            shapes: &[("M24 7 Q36 7 36 21 L36 30 L40 35 L8 35 L12 30 L12 21 Q12 7 24 7 Z", None)],
            lines: "M20 39 Q24 44 28 39 M24 4 L24 7 M41 10 L44 8 M7 10 L4 8",
            dots: &[],
        },
        "bolt" => Icon {
            shapes: &[("M27 5 L12 27 L23 27 L20 43 L36 21 L25 21 Z", None)],
            lines: "",
            dots: &[],
        },
        "drop" => Icon {
            shapes: &[("M24 6 Q37 21 37 30 A13 13 0 1 1 11 30 Q11 21 24 6 Z", None)],
            lines: "M18 30 Q18 36 24 38",
            dots: &[],
        },
        _ => get("cloud"),
    }
}

/// สร้าง SVG เป็นข้อความ เอาไปใส่ `inner_html=` ใน view ได้เลย
/// `color` = สีระบาย (ใช้สีของหมวด)
pub fn svg(name: &str, size: u32, color: &str) -> String {
    let ic = get(name);
    let fills: String = ic
        .shapes
        .iter()
        .map(|(d, c)| {
            let c = c.unwrap_or(color);
            let c = if c == "#fff" || c == "#ffffff" { STICKER_PAPER } else { c };
            format!(r#"<path d="{d}" fill="{c}"/>"#)
        })
        .collect();
    let outlines: String = ic.shapes.iter().map(|(d, _)| format!(r#"<path d="{d}"/>"#)).collect();
    let lines = if ic.lines.is_empty() { String::new() } else { format!(r#"<path d="{}"/>"#, ic.lines) };
    // มีพื้นระบาย = สติกเกอร์ (เส้นเข้มเสมอ), เส้นล้วน = ตามสีตัวหนังสือ
    let filled = !ic.shapes.is_empty();
    let ink = if filled { INK } else { LINE_INK };
    // ไอคอนเล็กเส้นบางจนมองไม่เห็น → เพิ่มความหนาตามขนาด
    let stroke = if size <= 28 { 3.2 } else if size <= 40 { 2.8 } else { 2.5 };
    let dots: String = ic
        .dots
        .iter()
        .map(|(x, y, r)| format!(r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{ink}" stroke="none"/>"#))
        .collect();
    let class = if filled { "ic filled" } else { "ic" };
    format!(
        r#"<svg class="{class}" width="{size}" height="{size}" viewBox="0 0 48 48" aria-hidden="true"><g filter="url(#wob)"><g transform="translate(1.8 2)" stroke="none">{fills}</g><g fill="none" stroke="{ink}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{outlines}{lines}{dots}</g></g></svg>"#
    )
}

/// เลือกไอคอนตามแพ็กธีม: ธีม Pokémon ใช้ไอคอนคอลแลปคมชัด (ไม่มี #wob), ถ้าไม่มีจะ fallback ไปของเดิม
pub fn for_pack(pack: crate::pack::ThemePack, name: &str, size: u32, color: &str) -> String {
    if pack.is_pokemon() {
        crate::pack::poke_icon_svg(name, size).unwrap_or_else(|| svg(name, size, color))
    } else {
        svg(name, size, color)
    }
}
