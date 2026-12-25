//! Screenshots of the whole virtual screen through GDI, saved as PNG in
//! Pictures\Screenshots.

use kyra_policy::ActionResult;
use std::path::PathBuf;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

fn capture() -> Option<(u32, u32, Vec<u8>)> {
    // SAFETY: plain metric queries.
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let mut pixels = grab(x, y, w, h)?;
    // BGRA -> RGBA, opaque.
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    Some((w as u32, h as u32, pixels))
}

/// The pixels of a screen rectangle, top-down BGRA. Used for screenshots and for OCR.
pub(crate) fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 {
        return None;
    }
    // SAFETY: classic GDI capture; every DC and bitmap created here is released below.
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bitmap.into());
        let copied = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT).is_ok();

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        let rows = if copied {
            GetDIBits(
                mem,
                bitmap,
                0,
                h as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if rows == 0 {
            return None;
        }
        Some(pixels)
    }
}

fn save_png(path: &PathBuf, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer
        .write_image_data(rgba)
        .map_err(std::io::Error::other)?;
    Ok(())
}

pub fn screenshot() -> ActionResult {
    let Some((w, h, pixels)) = capture() else {
        return ActionResult::failed("I couldn't capture the screen.");
    };
    let dir = dirs::picture_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Screenshots");
    if std::fs::create_dir_all(&dir).is_err() {
        return ActionResult::failed("I couldn't create the Screenshots folder.");
    }
    let name = chrono::Local::now()
        .format("Kyra %Y-%m-%d %H-%M-%S.png")
        .to_string();
    let path = dir.join(name);
    match save_png(&path, w, h, &pixels) {
        Ok(()) => {
            tracing::info!(path = %path.display(), "screenshot saved");
            ActionResult::ok("Screenshot saved in your Screenshots folder.")
        }
        Err(e) => {
            tracing::warn!(error = %e, "screenshot save failed");
            ActionResult::failed("I took the screenshot but couldn't save it.")
        }
    }
}
