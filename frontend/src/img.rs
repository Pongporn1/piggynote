//! เตรียมรูปก่อนอัปโหลด: ตัดเป็นสี่เหลี่ยมจัตุรัสตรงกลาง + ย่อ + บีบเป็น JPEG ในเครื่องผู้ใช้เลย
//! (รูปจากกล้องมือถือใหญ่ 3–10 MB → เหลือราว 30 KB อัปโหลดเร็ว ไม่เปลืองเน็ต)

use js_sys::Promise;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// คืนรูปเป็น data URL ("data:image/jpeg;base64,…") ขนาด `side`×`side` พิกเซล
pub async fn square_jpeg(file: &web_sys::File, side: f64, quality: f64) -> Result<String, JsValue> {
    // 1) ให้เบราว์เซอร์เปิดไฟล์เป็นรูป (รอจนโหลดเสร็จ)
    let url = web_sys::Url::create_object_url_with_blob(file)?;
    let img = web_sys::HtmlImageElement::new()?;
    let loaded = Promise::new(&mut |resolve, reject| {
        img.set_onload(Some(&resolve));
        img.set_onerror(Some(&reject));
    });
    img.set_src(&url);
    let result = JsFuture::from(loaded).await;
    web_sys::Url::revoke_object_url(&url)?;
    result?;
    // 2) หาสี่เหลี่ยมจัตุรัสที่ใหญ่ที่สุดตรงกลางรูป
    let (w, h) = (img.natural_width() as f64, img.natural_height() as f64);
    let s = w.min(h);
    if s < 1.0 {
        return Err("empty image".into());
    }
    let (sx, sy) = ((w - s) / 2.0, (h - s) / 2.0);
    let out = side.min(s).round().max(1.0); // รูปเล็กอยู่แล้วไม่ต้องขยาย
    // 3) วาดส่วนนั้นลง canvas ขนาดเล็ก แล้วส่งออกเป็น JPEG
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    canvas.set_width(out as u32);
    canvas.set_height(out as u32);
    let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d")?.dyn_into()?;
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, out, out);
    ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&img, sx, sy, s, s, 0.0, 0.0, out, out)?;
    let out_url = canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(quality));
    canvas.set_width(0);
    canvas.set_height(0);
    out_url
}

/// ย่อรูปทั้งใบ (ไม่ตัด) ให้ด้านยาวสุดไม่เกิน `max_side` แล้วบีบเป็น JPEG — ใช้กับรูปที่ส่งให้แม่หมอเหมียวดู
/// (ใบเสร็จ/ป้ายราคา ต้องเห็นครบทั้งใบ จึงไม่ตัดเป็นสี่เหลี่ยมจัตุรัส)
pub async fn fit_jpeg(file: &web_sys::File, max_side: f64, quality: f64) -> Result<String, JsValue> {
    let url = web_sys::Url::create_object_url_with_blob(file)?;
    let img = web_sys::HtmlImageElement::new()?;
    let loaded = Promise::new(&mut |resolve, reject| {
        img.set_onload(Some(&resolve));
        img.set_onerror(Some(&reject));
    });
    img.set_src(&url);
    let result = JsFuture::from(loaded).await;
    web_sys::Url::revoke_object_url(&url)?;
    result?;
    let (w, h) = (img.natural_width() as f64, img.natural_height() as f64);
    if w < 1.0 || h < 1.0 {
        return Err("empty image".into());
    }
    let k = (max_side / w.max(h)).min(1.0);
    let (ow, oh) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    canvas.set_width(ow as u32);
    canvas.set_height(oh as u32);
    let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d")?.dyn_into()?;
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, ow, oh);
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&img, 0.0, 0.0, ow, oh)?;
    let out_url = canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(quality));
    canvas.set_width(0);
    canvas.set_height(0);
    out_url
}
