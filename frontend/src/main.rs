//! จุดเริ่มต้นของหน้าเว็บ: Rust ถูกคอมไพล์เป็น WebAssembly แล้วรันในเบราว์เซอร์

mod api;
mod app;
mod bridge;
mod cast;
mod fx;
mod i18n;
mod img;
mod icons;
mod intro;
mod mascot;
mod pages;
mod scroll;
mod sketch;
mod skin;
mod state;
mod vital;

fn main() {
    // ถ้าโค้ด Rust พัง ให้แสดงข้อความ error สวยๆ ใน Console ของเบราว์เซอร์
    console_error_panic_hook::set_once();
    // วาดคอมโพเนนต์ App ลงใน <body>
    leptos::mount::mount_to_body(app::App);
}
