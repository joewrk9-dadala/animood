use image::{
    AnimationDecoder, Delay, Frame, ImageDecoder, Limits,
    codecs::{
        gif::{GifEncoder, Repeat},
        png::PngDecoder,
    },
    metadata::LoopCount,
};
use std::io::Cursor;

// Decode composited frames so APNG subrectangles and disposal operations survive.
pub fn normalize(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("檔案超過 8 MiB".into());
    }
    if bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a") {
        return Ok(bytes.to_vec());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits).map_err(|e| e.to_string())?;
    if !decoder.is_apng().map_err(|e| e.to_string())? {
        return Ok(bytes.to_vec());
    }
    let (w, h) = decoder.dimensions();
    let animation = decoder.apng().map_err(|e| e.to_string())?;
    let mut output = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut output, 10);
    let repeat = match animation.loop_count() {
        LoopCount::Infinite => Some(Repeat::Infinite),
        LoopCount::Finite(n) if n.get() == 1 => None,
        LoopCount::Finite(n) => Some(Repeat::Finite((n.get() - 1).min(65535) as u16)),
    };
    if let Some(r) = repeat {
        encoder.set_repeat(r).map_err(|e| e.to_string())?
    }
    let mut elapsed = 0.0;
    let mut ticks = 0_u64;
    for (i, frame) in animation.into_frames().enumerate() {
        if i >= 500 || (i + 1) * w as usize * h as usize > 32_000_000 {
            return Err("動畫超出轉檔上限".into());
        }
        let frame = frame.map_err(|e| e.to_string())?;
        let (n, d) = frame.delay().numer_denom_ms();
        elapsed += n as f64 / d as f64;
        let delta = ((elapsed / 10.).round() as u64)
            .saturating_sub(ticks)
            .clamp(1, 65535);
        ticks += delta;
        let mut pixels = frame.into_buffer();
        for p in pixels.pixels_mut() {
            if p[3] < 128 {
                p.0 = [0, 0, 0, 0]
            } else {
                p[3] = 255
            }
        }
        encoder
            .encode_frame(Frame::from_parts(
                pixels,
                0,
                0,
                Delay::from_numer_denom_ms(delta as u32 * 10, 1),
            ))
            .map_err(|e| e.to_string())?;
    }
    drop(encoder);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_animation() {
        let input = include_bytes!("../../tests/mood.png");
        let output = normalize(input).unwrap();
        assert!(output.starts_with(b"GIF89a"));
        let gif = image::codecs::gif::GifDecoder::new(Cursor::new(&output)).unwrap();
        let frames = gif.into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 16);
        for frame in frames {
            assert_eq!(frame.delay().numer_denom_ms(), (80, 1));
            assert_eq!(frame.buffer().get_pixel(0, 0)[3], 0);
            assert_eq!(frame.buffer().get_pixel(80, 80)[3], 255);
        }
        assert_eq!(normalize(&output).unwrap(), output);
        let still = include_bytes!("../icons/32x32.png");
        assert_eq!(normalize(still).unwrap(), still);
    }
}
