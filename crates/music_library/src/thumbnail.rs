use std::io::Cursor;

const SMALL_SIZE: u32 = 128;
pub const LARGE_SIZE: u32 = 320;

pub struct Thumbnails {
    pub small: Vec<u8>,
    pub large: Vec<u8>,
}

pub fn generate_thumbnails(data: &[u8]) -> crate::error::Result<Thumbnails> {
    std::panic::catch_unwind(|| render(data)).unwrap_or_else(|_| {
        Err(crate::error::LibraryError::InvalidData(
            "the image decoder crashed on this picture".into(),
        ))
    })
}

fn render(data: &[u8]) -> crate::error::Result<Thumbnails> {
    // Flatten first: JPEG has no alpha, and would keep what hides under it.
    let img = on_white(image::load_from_memory(data)?);

    let small_img =
        image::DynamicImage::ImageRgba8(image::imageops::thumbnail(&img, SMALL_SIZE, SMALL_SIZE));
    let large_img =
        image::DynamicImage::ImageRgba8(image::imageops::thumbnail(&img, LARGE_SIZE, LARGE_SIZE));

    let small = encode_jpeg(&small_img)?;
    let large = encode_jpeg(&large_img)?;

    Ok(Thumbnails { small, large })
}

/// Lays a picture with transparency over white.
pub fn on_white(img: image::DynamicImage) -> image::DynamicImage {
    if !img.color().has_alpha() {
        return img;
    }
    let mut pixels = img.into_rgba8();
    for pixel in pixels.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let over =
            |c: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a)) + 127) / 255) as u8;
        pixel.0 = [over(r), over(g), over(b), 255];
    }
    image::DynamicImage::ImageRgba8(pixels)
}

fn encode_jpeg(img: &image::DynamicImage) -> crate::error::Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Jpeg)?;
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn transparency_becomes_white() {
        let clear = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 0]));
        let flat = super::on_white(clear.into()).into_rgba8();
        assert_eq!(flat.get_pixel(0, 0).0, [255, 255, 255, 255]);
    }
}
