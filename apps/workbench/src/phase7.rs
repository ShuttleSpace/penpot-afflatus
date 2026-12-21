//! Performance-hardening helpers: windowed gallery rendering math and cache limits.

/// Visible slice of a virtualized gallery: only these rows are materialized/fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualWindow {
    pub start: usize,
    pub end: usize,
    pub fetched: usize,
}

/// Computes the half-open row range to render for a scroll offset. Rows are fixed-height;
/// `overscan` keeps a small buffer above/below the viewport.
pub fn visible_window(
    total: usize,
    scroll_y: f64,
    row_height: f64,
    viewport_height: f64,
    overscan: usize,
) -> VirtualWindow {
    if total == 0 || row_height <= 0.0 || viewport_height <= 0.0 {
        return VirtualWindow {
            start: 0,
            end: 0,
            fetched: 0,
        };
    }
    let first = (scroll_y.max(0.0) / row_height).floor() as usize;
    let visible_rows = (viewport_height / row_height).ceil().max(1.0) as usize;
    let start = first.saturating_sub(overscan).min(total);
    let end = first
        .saturating_add(visible_rows)
        .saturating_add(overscan)
        .min(total);
    VirtualWindow {
        start,
        end,
        fetched: end.saturating_sub(start),
    }
}
