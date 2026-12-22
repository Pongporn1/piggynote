//! จุดเริ่มต้นของหน้าเว็บ: Rust ถูกคอมไพล์เป็น WebAssembly แล้วรันในเบราว์เซอร์

mod agent;
mod agent_log;
mod api;
mod app;
mod bridge;
mod cast;
mod chatbg;
mod film;
mod fonts;
mod fx;
mod i18n;
mod img;
mod icons;
mod intro;
mod lines;
mod living;
mod mascot;
mod orb;
mod pack;
mod pages;
mod pokedex;
mod proactive;
mod scroll;
mod sketch;
mod smart;
mod skin;
mod sky;
mod state;
mod vital;

fn main() {
    // ถ้าโค้ด Rust พัง ให้แสดงข้อความ error สวยๆ ใน Console ของเบราว์เซอร์
    console_error_panic_hook::set_once();
    // ลบหน้าจอระหว่างโหลด (อยู่ใน index.html) — ทำในงานเดียวกับการวาดแอป จอจึงไม่กระพริบว่าง
    if let Some(boot) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("boot")) {
        boot.remove();
    }
    // วาดคอมโพเนนต์ App ลงใน <body>
    leptos::mount::mount_to_body(app::App);
}
