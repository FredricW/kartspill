//! Høydene under et kart, pakket ut fra terrengfilen.

use kart_core::heights::Heights;
use kart_core::terrain::Region;

/// Høydene til et utsnitt, eller `None` når det ikke har noen.
pub fn heights(region: &Region) -> Option<Heights> {
    let map = region.heights.as_ref()?;
    let (size, steps) = decode_heights(&map.png)?;
    let meters = steps.into_iter().map(|step| f32::from(step) * map.step);
    Heights::new(map.bounds, size, meters)
}

/// Leser et gråtonebilde med 16 biter: størrelsen, og trinnene rad for rad.
pub fn decode_heights(image: &[u8]) -> Option<([u32; 2], Vec<u16>)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(image));
    let mut reader = decoder.read_info().ok()?;
    let mut bytes = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut bytes).ok()?;
    if info.color_type != png::ColorType::Grayscale || info.bit_depth != png::BitDepth::Sixteen {
        return None;
    }
    let steps = bytes[..info.buffer_size()].as_chunks::<2>().0;
    Some((
        [info.width, info.height],
        steps.iter().map(|&pair| u16::from_be_bytes(pair)).collect(),
    ))
}
