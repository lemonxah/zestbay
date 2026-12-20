use iced::Color;

pub fn packed(color: Color) -> u32 {
    let alpha = color.a.clamp(0.0, 1.0);
    let part = |v: f32| (v.clamp(0.0, 1.0) * alpha * 255.0 + 0.5) as u32;
    part(1.0) << 24 | part(color.r) << 16 | part(color.g) << 8 | part(color.b)
}

pub fn cover(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

fn lanes(pair: u32, share: u32) -> u32 {
    let scaled = pair * share + 0x0080_0080;
    ((scaled + ((scaled >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF
}

pub fn faded(color: u32, share: u32) -> u32 {
    lanes(color & 0x00FF_00FF, share) | lanes((color >> 8) & 0x00FF_00FF, share) << 8
}

pub fn over(under: u32, color: u32) -> u32 {
    color + faded(under, 255 - (color >> 24))
}

pub fn fill(line: &mut [u32], color: u32, share: u32) {
    let color = if share == 255 { color } else { faded(color, share) };
    match color >> 24 {
        0 => {}
        255 => line.fill(color),
        _ => line.iter_mut().for_each(|pixel| *pixel = over(*pixel, color)),
    }
}

pub fn dab(pixel: &mut u32, color: u32, share: u32) {
    if share > 0 {
        *pixel = over(*pixel, faded(color, share));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_blend_like_they_should() {
        let red = packed(Color::from_rgb(1.0, 0.0, 0.0));
        assert_eq!(red, 0xFFFF_0000);
        assert_eq!(over(0xFF00_00FF, red), red);
        assert_eq!(over(0xFF12_3456, 0), 0xFF12_3456);
        assert_eq!(faded(red, 0), 0);
        assert_eq!(faded(red, 255), red);
        assert_eq!(over(0xFF00_00FF, faded(red, 128)), 0xFF80_007F);
        for share in 0..=255 {
            assert_eq!(over(0xFFFF_FFFF, faded(0xFFFF_FFFF, share)), 0xFFFF_FFFF);
        }
    }
}
