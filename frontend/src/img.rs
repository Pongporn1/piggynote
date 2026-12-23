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

/// เข้ารหัสจากภาพลง canvas เป็น JPEG data URL พร้อมลดขนาดอัตโนมัติถ้ารูปใหญ่เกิน ~500KB (ส่งเร็วและไม่ชนเพดาน Vision AI)
fn encode_fit_jpeg(
    canvas: &web_sys::HtmlCanvasElement,
    img: &web_sys::HtmlImageElement,
    w: f64,
    h: f64,
    max_side: f64,
    quality: f64,
) -> Result<String, JsValue> {
    let draw = |side: f64, q: f64| -> Result<String, JsValue> {
        let k = (side / w.max(h)).min(1.0);
        let (ow, oh) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
        canvas.set_width(ow as u32);
        canvas.set_height(oh as u32);
        let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d")?.dyn_into()?;
        ctx.set_fill_style_str("#ffffff");
        ctx.fill_rect(0.0, 0.0, ow, oh);
        ctx.draw_image_with_html_image_element_and_dw_and_dh(img, 0.0, 0.0, ow, oh)?;
        canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(q))
    };
    let mut out = draw(max_side, quality)?;
    if out.len() <= 680_000 || max_side <= 896.0 {
        return Ok(out);
    }
    out = draw((max_side * 0.82).max(896.0), (quality - 0.08).max(0.70))?;
    if out.len() <= 1_200_000 {
        return Ok(out);
    }
    draw(896.0, 0.68)
}

/// ถอดรหัส MiniQR บนสลิปโอนเงินไทยจากพื้นที่ส่วนหนึ่งของภาพ (pure Rust WASM — ทำงานในเครื่องทั้ง iOS/Android/Desktop)
fn scan_qr_region(
    canvas: &web_sys::HtmlCanvasElement,
    img: &web_sys::HtmlImageElement,
    sx: f64,
    sy: f64,
    sw: f64,
    sh: f64,
    max_side: f64,
) -> Option<piggy_core::plan::MiniQr> {
    if sw < 24.0 || sh < 24.0 {
        return None;
    }
    let k = (max_side / sw.max(sh)).min(1.0);
    let (cw, ch) = ((sw * k).round().max(1.0) as u32, (sh * k).round().max(1.0) as u32);
    canvas.set_width(cw);
    canvas.set_height(ch);
    let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, cw as f64, ch as f64);
    ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        img, sx, sy, sw, sh, 0.0, 0.0, cw as f64, ch as f64,
    )
    .ok()?;
    let data = ctx.get_image_data(0.0, 0.0, cw as f64, ch as f64).ok()?.data();
    let stride = (cw as usize) * 4;
    if data.len() < stride.saturating_mul(ch as usize) {
        return None;
    }
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(cw as usize, ch as usize, |x, y| {
        let idx = y * stride + x * 4;
        let r = u32::from(data[idx]);
        let g = u32::from(data[idx + 1]);
        let b = u32::from(data[idx + 2]);
        ((r * 77 + g * 150 + b * 29) >> 8) as u8
    });
    for grid in prepared.detect_grids() {
        if let Ok((_meta, content)) = grid.decode() {
            if let Some(qr) = piggy_core::plan::parse_thai_slip_qr(&content) {
                return Some(qr);
            }
        }
    }
    None
}

/// หา MiniQR สลิปไทย: ลองครึ่งล่างของสลิปก่อน (ความละเอียดสูงกว่าและเร็วกว่า) แล้วค่อยลองเต็มใบ
fn detect_thai_slip_qr(
    canvas: &web_sys::HtmlCanvasElement,
    img: &web_sys::HtmlImageElement,
    w: f64,
    h: f64,
) -> Option<piggy_core::plan::MiniQr> {
    if h >= w {
        let sy = (h * 0.42).floor();
        if let Some(qr) = scan_qr_region(canvas, img, 0.0, sy, w, h - sy, 920.0) {
            return Some(qr);
        }
    }
    scan_qr_region(canvas, img, 0.0, 0.0, w, h, 960.0)
}

/// ผลเตรียมรูปสลิป: `(รูปคมชัดส่ง AI, รูปย่อแสดงบนการ์ด, ข้อมูล MiniQR ถ้าถอดได้ในเครื่อง)`
pub struct PreparedScan {
    pub full: String,
    pub thumb: String,
    pub qr: Option<piggy_core::plan::MiniQr>,
}

/// ถอดรหัสรูปครั้งเดียวแล้วสร้างทั้งรูปคมชัด (1440px) + รูปย่อ + ถอดรหัส MiniQR บนสลิปไทยในเครื่อง
pub async fn prepare_scan(
    file: &web_sys::File,
    full_side: f64,
    full_q: f64,
    thumb_side: f64,
    thumb_q: f64,
) -> Result<PreparedScan, JsValue> {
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
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    let qr = detect_thai_slip_qr(&canvas, &img, w, h);
    let full = encode_fit_jpeg(&canvas, &img, w, h, full_side, full_q)?;
    let thumb = encode_fit_jpeg(&canvas, &img, w, h, thumb_side, thumb_q)?;
    canvas.set_width(0);
    canvas.set_height(0);
    Ok(PreparedScan { full, thumb, qr })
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
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    let out_url = encode_fit_jpeg(&canvas, &img, w, h, max_side, quality);
    canvas.set_width(0);
    canvas.set_height(0);
    out_url
}
