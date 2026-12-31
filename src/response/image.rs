use std::io::Cursor;

use super::Image;

pub(super) fn png(data: &[u8]) -> Option<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 4_000_000
    {
        return None;
    }
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).ok()?;
    let length = info.buffer_size();
    let rgba = match info.color_type {
        png::ColorType::Rgba => {
            data.truncate(length);
            data
        }
        png::ColorType::Rgb => data[..length]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data[..length]
            .iter()
            .flat_map(|&p| [p, p, p, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data[..length]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Image {
        size: [info.width as usize, info.height as usize],
        rgba,
    })
}
