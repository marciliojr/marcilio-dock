//! Miniatura via `org.kde.KWin.ScreenShot2.CaptureWindow`.
//! O KWin devolve pixels crus (não PNG) e o formato do `QImage`.

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::AsRawFd;

use gtk::prelude::*;
use zbus::proxy;
use zbus::{Fd, OwnedVariant, Variant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawPixel {
    Bgra,
    BgraPremultiplied,
    Rgba,
    RgbaPremultiplied,
}

pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub pixel: RawPixel,
    pub pixels: Vec<u8>,
}

#[proxy(
    interface = "org.kde.KWin.ScreenShot2",
    default_service = "org.kde.KWin.ScreenShot2",
    default_path = "/org/kde/KWin/ScreenShot2"
)]
trait ScreenShot2 {
    #[zbus(name = "CaptureWindow")]
    fn capture_window(
        &self,
        handle: &str,
        options: HashMap<&str, Variant<'_>>,
        fd: Fd<'_>,
    ) -> zbus::Result<HashMap<String, OwnedVariant>>;
}

pub fn load_into(uuid: String, picture: &gtk::Picture, max_width: i32, max_height: i32) {
    let weak = glib::SendWeakRef::from(picture.downgrade());
    let context = glib::MainContext::default();
    std::thread::Builder::new()
        .name("kwin-thumb".into())
        .spawn(move || {
            // Reduz ainda na thread de captura: a textura que chega ao GTK
            // já tem o tamanho da miniatura, e a captura inteira é liberada aqui.
            let frame = capture(&uuid).map(|frame| downscale_to_fit(frame, max_width, max_height));
            context.invoke(move || {
                let Some(picture) = weak.upgrade() else {
                    return;
                };
                if let Some(frame) = frame {
                    if let Some(texture) = texture(frame) {
                        picture.set_paintable(Some(&texture));
                    }
                }
            });
        })
        .ok();
}

fn capture(uuid: &str) -> Option<Frame> {
    match zbus::block_on(capture_async(uuid)) {
        Ok(frame) => frame,
        Err(err) => {
            tracing::debug!(%err, %uuid, "miniatura indisponível");
            None
        }
    }
}

/// Captura a janela agora. Usado pela animação de minimizar.
pub fn grab(uuid: &str) -> Option<Frame> {
    capture(uuid)
}

async fn capture_async(uuid: &str) -> Result<Option<Frame>, zbus::Error> {
    let connection = zbus::Connection::session().await?;
    let proxy = ScreenShot2Proxy::new(&connection).await?;
    let (read, write) = std::io::pipe().map_err(|err| zbus::Error::Failure(err.to_string()))?;
    let reply = proxy
        .capture_window(uuid, shot_options(), Fd::from(&write))
        .await?;
    drop(write);
    Ok(decode_frame(&reply, read, uuid))
}

fn shot_options() -> HashMap<&'static str, Variant<'static>> {
    let mut options = HashMap::new();
    options.insert("include-decoration", Variant::from(true));
    options.insert("include-shadow", Variant::from(false));
    options.insert("include-cursor", Variant::from(false));
    options
}

fn decode_frame(
    reply: &HashMap<String, OwnedVariant>,
    mut read: std::io::PipeReader,
    uuid: &str,
) -> Option<Frame> {
    let pixel = reply.get("format").and_then(as_u32).and_then(map_qimage)?;
    let width = reply.get("width").and_then(as_u32).unwrap_or(0) as i32;
    let height = reply.get("height").and_then(as_u32).unwrap_or(0) as i32;
    let stride = reply.get("stride").and_then(as_u32).unwrap_or(0) as i32;
    if width <= 0 || height <= 0 || stride < width.saturating_mul(4) {
        tracing::debug!(?reply, %uuid, "formato de miniatura desconhecido");
        return None;
    }
    let nbytes = (stride as usize).saturating_mul(height as usize);
    if nbytes == 0 || nbytes > 64 * 1024 * 1024 {
        return None;
    }
    let mut pixels = vec![0u8; nbytes];
    if !read_exact_timeout(&mut read, &mut pixels) {
        tracing::debug!(%uuid, "leitura da miniatura incompleta");
        return None;
    }
    Some(Frame {
        width,
        height,
        stride,
        pixel,
        pixels,
    })
}

/// Tamanho que cabe em `max_width` x `max_height` mantendo a proporção.
/// Nunca aumenta a imagem. Devolve `None` se algum tamanho for inválido.
pub fn fit_size(width: i32, height: i32, max_width: i32, max_height: i32) -> Option<(i32, i32)> {
    if width <= 0 || height <= 0 || max_width <= 0 || max_height <= 0 {
        return None;
    }
    if width <= max_width && height <= max_height {
        return Some((width, height));
    }
    let scale = (f64::from(max_width) / f64::from(width)).min(f64::from(max_height) / f64::from(height));
    let w = ((f64::from(width) * scale).round() as i32).clamp(1, max_width);
    let h = ((f64::from(height) * scale).round() as i32).clamp(1, max_height);
    Some((w, h))
}

/// Reduz a captura para caber na miniatura, com média de área (cada pixel de
/// destino é a média dos pixels de origem que ele cobre). Se a captura já
/// cabe, ou se os dados não batem com o tamanho informado, devolve como está.
pub fn downscale_to_fit(frame: Frame, max_width: i32, max_height: i32) -> Frame {
    let Some((dw, dh)) = fit_size(frame.width, frame.height, max_width, max_height) else {
        return frame;
    };
    if (dw, dh) == (frame.width, frame.height) {
        return frame;
    }
    let (sw, sh, stride) = (frame.width as usize, frame.height as usize, frame.stride.max(0) as usize);
    if stride < sw * 4 || frame.pixels.len() < stride * sh {
        return frame;
    }
    let (dwu, dhu) = (dw as usize, dh as usize);
    let mut out = vec![0u8; dwu * dhu * 4];
    for dy in 0..dhu {
        let y0 = dy * sh / dhu;
        let y1 = (((dy + 1) * sh).div_ceil(dhu)).clamp(y0 + 1, sh);
        for dx in 0..dwu {
            let x0 = dx * sw / dwu;
            let x1 = (((dx + 1) * sw).div_ceil(dwu)).clamp(x0 + 1, sw);
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                let row = y * stride;
                for x in x0..x1 {
                    let i = row + x * 4;
                    for c in 0..4 {
                        sum[c] += u32::from(frame.pixels[i + c]);
                    }
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (dy * dwu + dx) * 4;
            for c in 0..4 {
                out[o + c] = ((sum[c] + count / 2) / count) as u8;
            }
        }
    }
    Frame {
        width: dw,
        height: dh,
        stride: dw * 4,
        pixel: frame.pixel,
        pixels: out,
    }
}

fn texture(frame: Frame) -> Option<gtk::gdk::MemoryTexture> {
    let format = match frame.pixel {
        RawPixel::Bgra => gtk::gdk::MemoryFormat::B8g8r8a8,
        RawPixel::BgraPremultiplied => gtk::gdk::MemoryFormat::B8g8r8a8Premultiplied,
        RawPixel::Rgba => gtk::gdk::MemoryFormat::R8g8b8a8,
        RawPixel::RgbaPremultiplied => gtk::gdk::MemoryFormat::R8g8b8a8Premultiplied,
    };
    let bytes = glib::Bytes::from_owned(frame.pixels);
    Some(gtk::gdk::MemoryTexture::new(
        frame.width,
        frame.height,
        format,
        &bytes,
        frame.stride as usize,
    ))
}

fn read_exact_timeout(file: &mut (impl Read + AsRawFd), buf: &mut [u8]) -> bool {
    let mut got = 0;
    while got < buf.len() {
        let mut pfd = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, 2000) };
        if rc <= 0 {
            return false;
        }
        match file.read(&mut buf[got..]) {
            Ok(0) => return false,
            Ok(n) => got += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
    true
}

fn as_u32(value: &OwnedVariant) -> Option<u32> {
    u32::try_from(value.clone()).ok()
}

pub(crate) fn map_qimage(format: u32) -> Option<RawPixel> {
    match format {
        4 | 5 => Some(RawPixel::Bgra),
        6 => Some(RawPixel::BgraPremultiplied),
        16 | 17 => Some(RawPixel::Rgba),
        18 => Some(RawPixel::RgbaPremultiplied),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{map_qimage, RawPixel};

    fn sample_frame(width: i32, height: i32, fill: [u8; 4]) -> super::Frame {
        let mut pixels = Vec::new();
        for _ in 0..(width * height) {
            pixels.extend_from_slice(&fill);
        }
        super::Frame {
            width,
            height,
            stride: width * 4,
            pixel: super::RawPixel::Bgra,
            pixels,
        }
    }

    #[test]
    fn fit_keeps_aspect_ratio_and_never_upscales() {
        assert_eq!(super::fit_size(1920, 1080, 400, 224), Some((398, 224)));
        assert_eq!(super::fit_size(1080, 1920, 400, 224), Some((126, 224)));
        assert_eq!(super::fit_size(100, 50, 400, 224), Some((100, 50)));
        assert_eq!(super::fit_size(0, 50, 400, 224), None);
        assert_eq!(super::fit_size(100, 50, 0, 224), None);
    }

    #[test]
    fn downscale_shrinks_buffer_and_keeps_colors() {
        let small = super::downscale_to_fit(sample_frame(1920, 1080, [10, 20, 30, 255]), 400, 224);
        assert_eq!((small.width, small.height, small.stride), (398, 224, 398 * 4));
        assert_eq!(small.pixels.len(), 398 * 224 * 4);
        assert!(small.pixels.chunks(4).all(|p| p == [10, 20, 30, 255]));
    }

    #[test]
    fn small_or_invalid_frames_are_left_alone() {
        let tiny = super::downscale_to_fit(sample_frame(64, 32, [1, 2, 3, 4]), 400, 224);
        assert_eq!((tiny.width, tiny.height), (64, 32));
        let mut broken = sample_frame(800, 600, [0, 0, 0, 255]);
        broken.pixels.truncate(10);
        let same = super::downscale_to_fit(broken, 400, 224);
        assert_eq!((same.width, same.height, same.pixels.len()), (800, 600, 10));
        let empty = super::downscale_to_fit(sample_frame(0, 0, [0; 4]), 400, 224);
        assert_eq!((empty.width, empty.height), (0, 0));
    }

    #[test]
    fn maps_the_qimage_formats_kwin_uses() {
        assert_eq!(map_qimage(6), Some(RawPixel::BgraPremultiplied));
        assert_eq!(map_qimage(17), Some(RawPixel::Rgba));
        assert_eq!(map_qimage(0), None);
    }
}
