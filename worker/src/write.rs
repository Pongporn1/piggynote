//! ให้ AI "เขียน" จากตัวเลขที่แอปคิดมาแล้ว (ไม่มีรายการดิบ ไม่เก็บอะไรลงฐานข้อมูล)
//!
//! - POST /api/ai/lines : คำพูดประจำวันของทีมทั้ง 10 ตัว (แอปเรียกวันละครั้ง แล้วเก็บไว้ในเครื่อง)
//! - POST /api/ai/month : เรื่องเล่าประจำเดือนโดยคุณฮูก (แอปเก็บไว้ต่อเดือน)
use crate::supa::{bearer, error, json_response, Supa};
use futures_util::StreamExt;
use serde::Deserialize;
use worker::*;

const MODEL: &str = "@cf/meta/llama-4-scout-17b-16e-instruct";

#[derive(Deserialize)]
struct Body {
    #[serde(default)]
    lang: String,
    #[serde(default)]
    facts: String,
}

/// ตรวจล็อกอิน + อ่าน body (จำกัดขนาด)
async fn read(req: &mut Request, ctx: &RouteContext<()>) -> std::result::Result<Body, Result<Response>> {
    let token = match bearer(req) { Ok(t) => t, Err(r) => return Err(r) };
    let supa = Supa::from_env(&ctx.env).map_err(Err)?;
    match supa.verify_user(&token).await {
        Ok(true) => {}
        Ok(false) => return Err(error(401, "session expired")),
        Err(e) => return Err(Err(e)),
    }
    let mut bytes = Vec::new();
    let mut stream = req.stream().map_err(Err)?;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(Err)?;
        if bytes.len() + chunk.len() > 24 * 1024 { return Err(error(413, "too long")); }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| error(400, "invalid body"))
}

async fn run(ctx: &RouteContext<()>, system: String, user: String, max_tokens: u32, temperature: f32) -> Option<String> {
    let input = serde_json::json!({
        "messages": [{"role":"system","content":system},{"role":"user","content":user}],
        "max_tokens": max_tokens, "temperature": temperature
    });
    let out: serde_json::Value = crate::usage::run(&ctx.env.ai("AI").ok()?, MODEL, input).await.ok()?;
    // บางครั้งโมเดลตอบเป็น object JSON มาเลย (ไม่ใช่ข้อความ)
    match out.get("response") {
        Some(serde_json::Value::String(s)) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Some(v @ serde_json::Value::Object(_)) => Some(v.to_string()),
        _ => None,
    }
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

const WHO: [&str; 10] = ["pig", "cat", "owl", "shiba", "rabbit", "squirrel", "sloth", "fox", "turtle", "raccoon"];

/// คำพูดประจำวันของทีม: ทุกตัวพูดตามบทบาทของตัวเอง + สภาพเงินจริงวันนี้
pub async fn lines(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let b = match read(&mut req, &ctx).await { Ok(b) => b, Err(r) => return r };
    let th = b.lang != "en";
    let system = format!(
        "You write today's short speech-bubble lines for a team of cute animal characters inside PiggyNote (กระปุกจด), a personal income/expense app. \
Each character speaks in character, about the user's REAL money situation today (from FACTS), staying inside its own job:\n\
pig = Piggy, keeper of the piggy bank, loves snacks but loves saving more\n\
cat = Madam Meow, black-cat fortune-teller (forecast: how long the money lasts)\n\
owl = Mr. Hoot, accountant who files every entry (records, totals, history)\n\
shiba = Coach Shiba, energetic discipline coach (daily budget, streaks)\n\
rabbit = Bun, secretary who writes entries down (if expenses_logged_today=0 remind to log; if >0 thank/praise for logging and comment on today's entries — never say nothing was logged)\n\
squirrel = Nutty, savings keeper (savings goals, putting money aside)\n\
sloth = Slo, patience dept. (wait 24h before buying, impulse control)\n\
fox = Mr. Fox, loans desk (who owes whom)\n\
turtle = Uncle Turtle, calendar keeper (upcoming bills and paydays)\n\
raccoon = Snap, receipt photographer (scan receipts)\n\
RULES: {lang}. One line each, max 70 characters, warm and playful, different every day, no two lines alike. \
Use numbers ONLY if they appear in FACTS (Thai baht, write like ฿120). Never invent numbers. \
If team_energy is low/fainted, characters sound tired or worried but supportive; if high, cheerful. \
Address the user by user_name (Thai: 'คุณ' + name) at most in 2 lines; never call them น้อง/หนู/ลูก. No emojis except at most one per line. \
Output ONLY a JSON object with exactly these keys: {keys}. No markdown, no extra text.",
        lang = if th { "Write in natural casual Thai; female-voiced characters (cat, rabbit, squirrel) end with ค่ะ/นะคะ, male (owl, fox, turtle, shiba) with ครับ; never write ครับ/ค่ะ together" } else { "Write in English" },
        keys = WHO.join(", "),
    );
    let Some(text) = run(&ctx, system, format!("FACTS:\n{}", cut(&b.facts, 6000)), 700, 0.9).await else {
        return error(503, "AI unavailable");
    };
    // ดึง JSON ออกมา (เผื่อโมเดลห่อด้วย ```json)
    let json = text.find('{').and_then(|a| text.rfind('}').map(|z| &text[a..=z])).unwrap_or("");
    let Ok(v) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(json) else {
        return error(503, "AI returned no lines");
    };
    let mut out = serde_json::Map::new();
    for k in WHO {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            out.insert(k.into(), serde_json::Value::String(cut(s, 140)));
        }
    }
    if out.len() < 5 {
        return error(503, "AI returned too few lines");
    }
    json_response(200, serde_json::to_string(&serde_json::json!({ "lines": out }))?)
}

/// เรื่องเล่าประจำเดือน โดยคุณฮูกนักบัญชี: เล่าเรื่องเงินทั้งเดือน + นิสัยที่เปลี่ยน + เป้าเดือนหน้า 1 ข้อ
pub async fn month(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let b = match read(&mut req, &ctx).await { Ok(b) => b, Err(r) => return r };
    let th = b.lang != "en";
    let system = format!(
        "You are Mr. Hoot (คุณฮูก), a gentle owl accountant in the PiggyNote app, writing the user's monthly money story. \
FACTS were computed by the app; you only narrate them. Write {lang}.\n\
STRUCTURE (4 short paragraphs, separated by a blank line, no headings, no markdown):\n\
1) A storybook-style opening about how the month went (spent, income, saved).\n\
2) Habits: what changed vs the previous month — frequent items, categories, weekdays vs weekends. Be specific using FACTS.\n\
3) One thing done well, praised warmly.\n\
4) ONE concrete, realistic goal for next month based on the biggest opportunity in FACTS (e.g. a frequent item to cut down), with a number taken from or simply derived from FACTS (show the arithmetic briefly).\n\
RULES: every number must come from FACTS (Thai baht, write like ฿1,200); never invent numbers; if the month is in progress, say 'so far'. \
Address the user by user_name if present (Thai: 'คุณ' + name); never call them น้อง/หนู/ลูก. Max 170 words. No investment/loan/tax advice.",
        lang = if th { "in warm natural Thai, the owl is male and ends sentences with ครับ (never ครับ/ค่ะ)" } else { "in warm natural English" },
    );
    let Some(text) = run(&ctx, system, format!("FACTS:\n{}", cut(&b.facts, 6000)), 700, 0.6).await else {
        return error(503, "AI unavailable");
    };
    json_response(200, serde_json::to_string(&serde_json::json!({ "story": cut(&text, 2400) }))?)
}
