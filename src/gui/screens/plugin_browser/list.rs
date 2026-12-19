pub const BUFFER_ROWS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub first: usize,
    pub last: usize,
    pub above: f32,
    pub below: f32,
}

pub fn visible(count: usize, row: f32, offset: f32, viewport: f32) -> Window {
    if count == 0 || row <= 0.0 {
        return Window {
            first: 0,
            last: 0,
            above: 0.0,
            below: 0.0,
        };
    }
    let start = (offset.max(0.0) / row).floor() as usize;
    let end = ((offset.max(0.0) + viewport.max(0.0)) / row).ceil() as usize;
    let first = start.saturating_sub(BUFFER_ROWS).min(count);
    let last = (end + BUFFER_ROWS).min(count).max(first);
    Window {
        first,
        last,
        above: first as f32 * row,
        below: (count - last) as f32 * row,
    }
}

pub fn contain(index: usize, row: f32, offset: f32, viewport: f32) -> f32 {
    let top = index as f32 * row;
    let bottom = top + row;
    if top < offset {
        top
    } else if bottom > offset + viewport {
        (bottom - viewport).max(0.0)
    } else {
        offset
    }
}

pub fn clamp_offset(offset: f32, count: usize, row: f32, viewport: f32) -> f32 {
    offset.min((count as f32 * row - viewport).max(0.0)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_window_covers_viewport_with_buffer() {
        let w = visible(1500, 64.0, 640.0, 320.0);
        assert_eq!(w.first, 7);
        assert_eq!(w.last, 18);
        assert_eq!(w.above, 7.0 * 64.0);
        assert_eq!(w.below, (1500 - 18) as f32 * 64.0);
        let end = visible(5, 64.0, 0.0, 1000.0);
        assert_eq!((end.first, end.last, end.below), (0, 5, 0.0));
        assert_eq!(visible(0, 64.0, 0.0, 100.0).last, 0);
    }

    #[test]
    fn contain_scrolls_minimally() {
        assert_eq!(contain(0, 64.0, 128.0, 300.0), 0.0);
        assert_eq!(contain(3, 64.0, 0.0, 300.0), 0.0);
        assert_eq!(contain(5, 64.0, 0.0, 300.0), 6.0 * 64.0 - 300.0);
        assert_eq!(clamp_offset(5000.0, 10, 64.0, 300.0), 340.0);
    }
}
