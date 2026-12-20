//! Cualquier imagen (PNG, APNG, GIF, JPEG, webp animado o no) -> webp 512x512, el formato de los stickers de WhatsApp.

use std::error::Error;
use std::io::Cursor;

use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::{imageops, AnimationDecoder, Frame, ImageFormat, ImageResult, RgbaImage};
use webp_animation::{Encoder, EncoderOptions, EncodingConfig};

pub type BoxError = Box<dyn Error + Send + Sync>;

pub const SIZE: u32 = 512;
/// Igual que la versión con ffmpeg: máximo 6 s a 15 fps, calidad 50.
const MAX_MS: u32 = 6000;
const GRID_MS: f64 = 1000.0 / 15.0;
// shortcut: calidad fija; si WhatsApp rechaza animados pesados (>~500 KB), bajar QUALITY o reintentar con menos.
const QUALITY: f32 = 50.0;

type Frames<'a> = Box<dyn Iterator<Item = ImageResult<Frame>> + 'a>;

pub fn to_webp(bytes: &[u8]) -> Result<Vec<u8>, BoxError> {
    let frames = decode(bytes)?;
    let options = EncoderOptions {
        encoding_config: Some(EncodingConfig::new_lossy(QUALITY)),
        ..Default::default()
    };
    let mut encoder = Encoder::new_with_options((SIZE, SIZE), options).map_err(|e| format!("webp: {e:?}"))?;

    // Como el filtro fps=15 de ffmpeg: cada cuadro va al punto más cercano de una grilla de 66.7 ms;
    // si dos caen en el mismo punto queda el último. Por eso se guarda uno pendiente antes de escribirlo.
    let slot_ms = |slot: u32| (slot as f64 * GRID_MS).round() as u32;
    let mut first = None::<Vec<u8>>;
    let mut add = |slot: u32, img: RgbaImage| {
        let rgba = fit(img);
        encoder.add_frame(&rgba, slot_ms(slot) as i32).map_err(|e| format!("webp: {e:?}"))?;
        first.get_or_insert(rgba);
        Ok::<_, String>(())
    };
    let (mut t, mut kept, mut pending) = (0u32, 0, None::<(u32, RgbaImage)>);
    for frame in frames {
        if t >= MAX_MS {
            break;
        }
        let frame = frame?;
        let (num, den) = frame.delay().numer_denom_ms();
        // Los navegadores muestran a 100 ms los GIF con demora 0-10 ms; hacemos lo mismo.
        let delay = match num / den.max(1) {
            0..=10 => 100,
            d => d,
        };
        let slot = (t as f64 / GRID_MS).round() as u32;
        if let Some((prev, img)) = pending.take() {
            if prev != slot {
                add(prev, img)?;
                kept += 1;
            }
        }
        pending = Some((slot, frame.into_buffer()));
        t += delay;
    }
    let end = t.min(MAX_MS);
    if let Some((slot, img)) = pending {
        // Un último cuadro que caería en el final (o después) no se vería; salvo que sea el único.
        if slot_ms(slot) < end || kept == 0 {
            add(slot, img)?;
            kept += 1;
        }
    }
    match (kept, first) {
        (0, _) | (_, None) => Err("la imagen no tiene cuadros".into()),
        // Un solo cuadro: webp fijo, como lo dejaba ffmpeg (sin marca de animación).
        (1, Some(rgba)) => encode_still(&rgba),
        _ => Ok(encoder.finalize(end as i32).map_err(|e| format!("webp: {e:?}"))?.to_vec()),
    }
}

fn encode_still(rgba: &[u8]) -> Result<Vec<u8>, BoxError> {
    let side = SIZE as i32;
    let mut out: *mut u8 = std::ptr::null_mut();
    // SAFETY: rgba trae SIZE*SIZE*4 bytes (sale de fit) y libwebp reserva `out`, que se libera con WebPFree.
    unsafe {
        let len = libwebp_sys::WebPEncodeRGBA(rgba.as_ptr(), side, side, side * 4, QUALITY, &mut out);
        if len == 0 || out.is_null() {
            return Err("webp: no se pudo codificar".into());
        }
        let webp = std::slice::from_raw_parts(out, len).to_vec();
        libwebp_sys::WebPFree(out.cast());
        Ok(webp)
    }
}

fn decode(bytes: &[u8]) -> Result<Frames<'_>, BoxError> {
    let animated: Option<Frames> = match image::guess_format(bytes)? {
        ImageFormat::Gif => Some(Box::new(GifDecoder::new(Cursor::new(bytes))?.into_frames())),
        ImageFormat::Png => {
            let d = PngDecoder::new(Cursor::new(bytes))?;
            if d.is_apng()? { Some(Box::new(d.apng()?.into_frames())) } else { None }
        }
        ImageFormat::WebP => {
            let d = WebPDecoder::new(Cursor::new(bytes))?;
            if d.has_animation() { Some(Box::new(d.into_frames())) } else { None }
        }
        _ => None,
    };
    Ok(match animated {
        Some(frames) => frames,
        None => Box::new(std::iter::once(Ok(Frame::new(image::load_from_memory(bytes)?.to_rgba8())))),
    })
}

/// Escala para que el lado mayor quede en 512 (sube o baja) y centra en un lienzo 512x512 transparente.
fn fit(img: RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let scale = SIZE as f32 / w.max(h) as f32;
    let nw = ((w as f32 * scale).round() as u32).clamp(1, SIZE);
    let nh = ((h as f32 * scale).round() as u32).clamp(1, SIZE);
    let small = imageops::resize(&img, nw, nh, imageops::FilterType::Triangle);
    let mut canvas = RgbaImage::new(SIZE, SIZE);
    imageops::overlay(&mut canvas, &small, ((SIZE - nw) / 2) as i64, ((SIZE - nh) / 2) as i64);
    canvas.into_raw()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Rgba};

    /// Cuadro de prueba: color distinto por índice, con un borde transparente.
    fn frame_img(w: u32, h: u32, i: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            if x < 4 || y < 4 { Rgba([0, 0, 0, 0]) } else { Rgba([(i * 40 % 255) as u8, (x % 255) as u8, (y % 255) as u8, 255]) }
        })
    }

    pub fn gif(w: u32, h: u32, frames: u32, delay_ms: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            enc.set_repeat(image::codecs::gif::Repeat::Infinite).unwrap();
            for i in 0..frames {
                let f = Frame::from_parts(frame_img(w, h, i), 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
                enc.encode_frame(f).unwrap();
            }
        }
        out
    }

    fn apng(w: u32, h: u32, frames: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_animated(frames, 0).unwrap();
            enc.set_frame_delay(1, 10).unwrap();
            let mut writer = enc.write_header().unwrap();
            for i in 0..frames {
                writer.write_image_data(frame_img(w, h, i).as_raw()).unwrap();
            }
        }
        out
    }

    fn webp_anim(w: u32, h: u32, frames: u32) -> Vec<u8> {
        let mut enc = Encoder::new((w, h)).unwrap();
        for i in 0..frames {
            enc.add_frame(frame_img(w, h, i).as_raw(), (i * 100) as i32).unwrap();
        }
        enc.finalize((frames * 100) as i32).unwrap().to_vec()
    }

    fn still(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let img = image::DynamicImage::ImageRgba8(frame_img(w, h, 1));
        let img = if format == ImageFormat::Jpeg { image::DynamicImage::ImageRgb8(img.to_rgb8()) } else { img };
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    /// Decodifica la salida y devuelve (cantidad de cuadros, duración total en ms), verificando 512x512.
    pub fn inspect(webp: &[u8]) -> (usize, u32) {
        assert_eq!(&webp[0..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");
        let d = WebPDecoder::new(Cursor::new(webp)).unwrap();
        let animated = d.has_animation();
        assert_eq!(animated, webp.windows(4).any(|c| c == b"ANIM"));
        if !animated {
            let img = image::load_from_memory(webp).unwrap();
            assert_eq!((img.width(), img.height()), (SIZE, SIZE));
            return (1, 0);
        }
        let frames: Vec<Frame> = d.into_frames().collect::<Result<_, _>>().unwrap();
        let mut total = 0;
        for f in &frames {
            assert_eq!(f.buffer().dimensions(), (SIZE, SIZE));
            let (n, den) = f.delay().numer_denom_ms();
            total += n / den;
        }
        (frames.len(), total)
    }

    #[test]
    fn gif_animado() {
        let (n, ms) = inspect(&to_webp(&gif(300, 200, 10, 100)).unwrap());
        assert_eq!(n, 10);
        assert_eq!(ms, 1000);
    }

    #[test]
    fn apng_animado() {
        let (n, _) = inspect(&to_webp(&apng(120, 160, 5)).unwrap());
        assert_eq!(n, 5);
    }

    #[test]
    fn webp_animado() {
        let (n, ms) = inspect(&to_webp(&webp_anim(300, 200, 4)).unwrap());
        assert_eq!(n, 4);
        assert_eq!(ms, 400);
    }

    #[test]
    fn imagenes_fijas() {
        for (w, h, f) in [(200, 100, ImageFormat::Png), (90, 300, ImageFormat::Jpeg), (1024, 768, ImageFormat::WebP)] {
            assert_eq!(inspect(&to_webp(&still(w, h, f)).unwrap()).0, 1, "{f:?}");
        }
    }

    #[test]
    fn corta_a_6_segundos() {
        let (_, ms) = inspect(&to_webp(&gif(64, 64, 100, 100)).unwrap());
        assert_eq!(ms, MAX_MS);
    }

    #[test]
    fn limita_a_15_fps() {
        // 30 cuadros a 20 ms = 600 ms; la grilla de 15 fps cae en 0, 67, ..., 533 ms: 9 cuadros.
        let (n, ms) = inspect(&to_webp(&gif(64, 64, 30, 20)).unwrap());
        assert_eq!((n, ms), (9, 600));
    }

    #[test]
    fn no_pierde_cuadros_cerca_de_15_fps() {
        // 15 cuadros de 60-70 ms (como un GIF real de Giphy) deben quedar todos, igual que con ffmpeg.
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            for i in 0..15u32 {
                let d = if i % 3 == 1 { 60 } else { 70 };
                enc.encode_frame(Frame::from_parts(frame_img(64, 64, i), 0, 0, Delay::from_numer_denom_ms(d, 1))).unwrap();
            }
        }
        let (n, _) = inspect(&to_webp(&out).unwrap());
        assert_eq!(n, 15);
    }

    #[test]
    fn demora_cero_se_muestra_a_100ms() {
        let (n, ms) = inspect(&to_webp(&gif(64, 64, 3, 0)).unwrap());
        assert_eq!((n, ms), (3, 300));
    }

    /// Archivos reales: `SB_SAMPLES=<carpeta> cargo test --release -- --ignored --nocapture`.
    /// Escribe <nombre>.rust.webp al lado de cada muestra para compararlo.
    #[test]
    #[ignore]
    fn muestras_reales() {
        let dir = std::env::var("SB_SAMPLES").expect("SB_SAMPLES");
        let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        paths.sort();
        for path in paths.iter().filter(|p| !p.to_string_lossy().ends_with(".webp") || p.to_string_lossy().ends_with(".in.webp")) {
            let input = std::fs::read(path).unwrap();
            let start = std::time::Instant::now();
            let out = to_webp(&input).unwrap();
            let took = start.elapsed().as_millis();
            let (n, ms) = inspect(&out);
            println!("{}: {} KB -> {} KB, {n} cuadros, {ms} ms, {took} ms", path.display(), input.len() / 1024, out.len() / 1024);
            std::fs::write(format!("{}.rust.webp", path.display()), out).unwrap();
        }
    }

    #[test]
    fn rechaza_basura() {
        assert!(to_webp(b"esto no es una imagen").is_err());
    }
}
