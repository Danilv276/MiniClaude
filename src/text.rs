//! Превращает строку в маску прозрачности средствами GDI, чтобы рисовать её на холсте снега.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;

pub struct Mask {
    pub w: i32,
    pub h: i32,
    pub a: Vec<u8>,
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub unsafe fn font(px: i32, weight: i32, face: &str, quality: u32) -> HFONT {
    CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, quality, 0, wide(face).as_ptr())
}

pub fn raster(text: &str, px: u32) -> Mask {
    if text.is_empty() {
        return Mask { w: 1, h: 1, a: vec![0] };
    }
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let f = font(px as i32, 600, "Segoe UI", ANTIALIASED_QUALITY as u32);
        let old_font = SelectObject(dc, f);
        let t: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
        let (w, h) = (size.cx.max(1), size.cy.max(1));
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &crate::bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut a = vec![0u8; (w * h) as usize];
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00ff_ffff as COLORREF);
            ExtTextOutW(dc, 0, 0, 0, null(), t.as_ptr(), t.len() as u32, null());
            GdiFlush();
            let px = std::slice::from_raw_parts(bits as *const u32, a.len());
            for (o, p) in a.iter_mut().zip(px) {
                *o = (p >> 8) as u8;
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        SelectObject(dc, old_font);
        DeleteObject(f);
        DeleteDC(dc);
        Mask { w, h, a }
    }
}
