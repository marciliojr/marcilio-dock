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

pub fn load_into(uuid: String, picture: &gtk::Picture) {
    let weak = glib::SendWeakRef::from(picture.downgrade());
    let context = glib::MainContext::default();
    std::thread::Builder::new()
        .name("kwin-thumb".into())
        .spawn(move || {
            let frame = capture(&uuid);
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

    #[test]
    fn maps_the_qimage_formats_kwin_uses() {
        assert_eq!(map_qimage(6), Some(RawPixel::BgraPremultiplied));
        assert_eq!(map_qimage(17), Some(RawPixel::Rgba));
        assert_eq!(map_qimage(0), None);
    }
}
