//! Where every wallpaper of the Discover screen goes. No interface code here,
//! so the arithmetic can be tested.
//!
//! Results are cut into rows of [`ROW`]. Zoom level 0 shows one large
//! wallpaper; levels 1 to 3 show more and more of them, every row stretched to
//! fill the width while each wallpaper keeps its own shape.

/// Wallpapers in one row.
pub const ROW: usize = 9;
/// Zoom levels go from 0 to this.
pub const MAX_LEVEL: usize = 3;
/// Shape assumed when a source does not say.
pub const DEFAULT_RATIO: f32 = 16.0 / 9.0;

/// Columns, rows and gap of levels 1 to 3.
const LEVELS: [(usize, usize, f32); 3] = [(3, 2, 16.0), (5, 4, 10.0), (9, 9, 6.0)];
/// Room left on the sides for the arrows.
const MARGIN: f32 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// 1 inside the view, faded just outside it, 0 further away.
    pub opacity: f32,
}

const PEEK: f32 = 0.28;
/// Space kept above and below the rows in view.
const EDGE: f32 = 8.0;

/// Rows in view at a zoom level.
pub fn visible_rows(level: usize) -> usize {
    match level {
        0 => 1,
        n => LEVELS[n.min(MAX_LEVEL) - 1].1,
    }
}

pub fn rows(count: usize) -> usize {
    count.div_ceil(ROW)
}

/// Keeps a position inside the results.
pub fn clamp(row: usize, col: usize, count: usize) -> (usize, usize) {
    if count == 0 {
        return (0, 0);
    }
    let row = row.min(rows(count) - 1);
    let in_row = (count - row * ROW).min(ROW);
    (row, col.min(in_row - 1))
}

/// Places for all wallpapers, given their width divided by height.
pub fn layout(ratios: &[f32], level: usize, row: usize, col: usize, width: f32, height: f32) -> Vec<Place> {
    let count = ratios.len();
    let (row, col) = clamp(row, col, count);
    let ratio = |r: usize, c: usize| ratios.get(r * ROW + c).copied().unwrap_or(DEFAULT_RATIO);
    let cell = |i: usize| (i / ROW, i % ROW);

    if level == 0 {
        let size = |r: usize, c: usize| {
            let w = (0.72 * width).min(460.0 * ratio(r, c));
            (w, w / ratio(r, c))
        };
        let here = size(row, col);
        return (0..count)
            .map(|i| {
                let (r, c) = cell(i);
                let (w, h) = size(r, c);
                let dx = c as f32 - col as f32;
                let dy = r as f32 - row as f32;
                let distance = dx.abs() + dy.abs();
                Place {
                    x: (width - w) / 2.0 + dx * ((here.0 + w) / 2.0 + 16.0),
                    y: (height - h) / 2.0 + dy * ((here.1 + h) / 2.0 + 16.0),
                    w,
                    h,
                    opacity: if distance == 0.0 {
                        1.0
                    } else if distance == 1.0 {
                        PEEK
                    } else {
                        0.0
                    },
                }
            })
            .collect();
    }

    if count == 0 {
        return Vec::new();
    }
    let (cols, visible, gap) = LEVELS[level.min(MAX_LEVEL) - 1];
    let total_rows = rows(count);
    let first_col = col.saturating_sub((cols - 1) / 2).min(ROW - cols);
    // Every row is justified from the real shape of the wallpapers in view.
    let heights: Vec<f32> = (0..total_rows)
        .map(|r| {
            let sum: f32 = (first_col..first_col + cols).map(|c| ratio(r, c)).sum();
            ((width - 2.0 * MARGIN - (cols - 1) as f32 * gap) / sum).max(1.0)
        })
        .collect();
    // Tall wallpapers make rows taller than the window allows: show only as
    // many rows as really fit, keeping the chosen one in view and nothing cut.
    let room = (height - 2.0 * EDGE).max(1.0);
    let mut visible = visible.min(total_rows);
    let (first_row, total) = loop {
        let first = row.saturating_sub((visible - 1) / 2).min(total_rows - visible);
        let used: f32 = heights[first..first + visible].iter().sum::<f32>() + (visible - 1) as f32 * gap;
        if used <= room || visible == 1 {
            break (first, used);
        }
        visible -= 1;
    };
    let top = ((height - total) / 2.0).max(EDGE.min(height / 2.0));
    // Position of row `r`, counted from the first row in view.
    let row_y = |r: usize| {
        let between: f32 = heights[r.min(first_row)..r.max(first_row)]
            .iter()
            .map(|h| h + gap)
            .sum();
        if r < first_row {
            top - between
        } else {
            top + between
        }
    };

    (0..count)
        .map(|i| {
            let (r, c) = cell(i);
            let h = heights[r];
            let between: f32 = (c.min(first_col)..c.max(first_col))
                .map(|k| h * ratio(r, k) + gap)
                .sum();
            let inside = |v: usize, first: usize, len: usize| v >= first && v < first + len;
            let near = |v: usize, first: usize, len: usize| v + 1 >= first && v <= first + len;
            Place {
                x: if c < first_col {
                    MARGIN - between
                } else {
                    MARGIN + between
                },
                y: row_y(r),
                w: h * ratio(r, c),
                h,
                opacity: if inside(c, first_col, cols) && inside(r, first_row, visible) {
                    1.0
                } else if near(c, first_col, cols) && near(r, first_row, visible) {
                    PEEK
                } else {
                    0.0
                },
            }
        })
        .collect()
}

/// The four ways to lay the results out.
pub const STACK: usize = 0;
pub const VERTICAL: usize = 1;
pub const FEED: usize = 2;
pub const LIST: usize = 3;
pub const MODES: usize = 4;

/// Most columns of the feed.
pub const MAX_COLUMNS: usize = 3;
const FLOW_SIDE: f32 = 40.0;
const FLOW_GAP: f32 = 14.0;
/// Room above the first wallpaper of a feed or list, for the welcome message.
const FLOW_TOP: f32 = 112.0;
const FLOW_TAIL: f32 = 60.0;
/// Pictures this far outside the view are still placed, not drawn.
const OVERSCAN: f32 = 80.0;
/// Height of a row of the list, and the space between rows.
pub const LIST_ROW: f32 = 92.0;
const LIST_GAP: f32 = 10.0;
const LIST_SIDE: f32 = 24.0;

/// Wallpapers that scroll: the places, the scroll position kept inside the
/// content, the height of the content and the first wallpaper in view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flow {
    pub places: Vec<Place>,
    pub scroll: f32,
    pub content: f32,
    pub top: usize,
}

/// Turns raw boxes (`x, y, w, h` on the whole content) into a [`Flow`] for a
/// view `height` tall. `focus` asks to scroll that wallpaper near the top.
fn flow(raw: &[(f32, f32, f32, f32)], content: f32, scroll: f32, focus: Option<usize>, height: f32) -> Flow {
    let wanted = focus.and_then(|i| raw.get(i)).map_or(scroll, |b| b.1 - 90.0);
    let scroll = wanted.clamp(0.0, (content - height).max(0.0));
    let places = raw
        .iter()
        .map(|&(x, y, w, h)| {
            let y = y - scroll;
            let shown = y + h > -OVERSCAN && y < height + OVERSCAN;
            Place {
                x,
                y,
                w,
                h,
                opacity: if shown { 1.0 } else { 0.0 },
            }
        })
        .collect();
    // The highest wallpaper that still shows below the top edge.
    let top = raw
        .iter()
        .enumerate()
        .filter(|(_, b)| b.1 + b.3 > scroll + 10.0)
        .min_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
        .map_or(0, |(i, _)| i);
    Flow {
        places,
        scroll,
        content,
        top,
    }
}

/// A feed like Pinterest: up to [`MAX_COLUMNS`] columns, each wallpaper keeps
/// its shape and goes under the shortest column.
pub fn feed(ratios: &[f32], columns: usize, scroll: f32, focus: Option<usize>, width: f32, height: f32) -> Flow {
    let columns = columns.clamp(1, MAX_COLUMNS);
    let size = ((width - 2.0 * FLOW_SIDE - (columns - 1) as f32 * FLOW_GAP) / columns as f32).max(40.0);
    let mut bottoms = vec![FLOW_TOP; columns];
    let raw: Vec<_> = ratios
        .iter()
        .map(|ratio| {
            let column = (0..columns)
                .min_by(|&a, &b| bottoms[a].total_cmp(&bottoms[b]))
                .unwrap_or(0);
            let h = size / ratio;
            let at = (FLOW_SIDE + column as f32 * (size + FLOW_GAP), bottoms[column], size, h);
            bottoms[column] += h + FLOW_GAP;
            at
        })
        .collect();
    let content = if raw.is_empty() {
        0.0
    } else {
        bottoms.iter().copied().fold(0.0, f32::max) - FLOW_GAP + FLOW_TAIL
    };
    flow(&raw, content, scroll, focus, height)
}

/// One wallpaper per row, full width, with room for its details.
pub fn list(count: usize, scroll: f32, focus: Option<usize>, width: f32, height: f32) -> Flow {
    let raw: Vec<_> = (0..count)
        .map(|i| {
            (
                LIST_SIDE,
                FLOW_TOP + i as f32 * (LIST_ROW + LIST_GAP),
                (width - 2.0 * LIST_SIDE).max(100.0),
                LIST_ROW,
            )
        })
        .collect();
    let content = if count == 0 {
        0.0
    } else {
        FLOW_TOP + count as f32 * (LIST_ROW + LIST_GAP) - LIST_GAP + FLOW_TAIL
    };
    flow(&raw, content, scroll, focus, height)
}

/// One wallpaper in the middle, the one before it above and the next one
/// below. `index` is the position in the whole list of results.
pub fn vertical(ratios: &[f32], index: usize, width: f32, height: f32) -> Vec<Place> {
    let count = ratios.len();
    if count == 0 {
        return Vec::new();
    }
    let index = index.min(count - 1);
    let size = |i: usize| {
        let w = (0.62 * height * ratios[i]).min(0.72 * width);
        (w, w / ratios[i])
    };
    let (_, here) = size(index);
    let middle = height / 2.0;
    let gap = 16.0;
    let mut places = vec![Place::default(); count];
    for (i, place) in places.iter_mut().enumerate() {
        let (w, h) = size(i);
        place.x = (width - w) / 2.0;
        place.w = w;
        place.h = h;
        place.opacity = match i.abs_diff(index) {
            0 => 1.0,
            1 => PEEK,
            _ => 0.0,
        };
    }
    places[index].y = middle - here / 2.0;
    // Away from the middle, each one sits a gap beyond the one before it.
    let mut edge = middle + here / 2.0;
    for place in places.iter_mut().skip(index + 1) {
        place.y = edge + gap;
        edge = place.y + place.h;
    }
    let mut edge = middle - here / 2.0;
    for place in places.iter_mut().take(index).rev() {
        place.y = edge - gap - place.h;
        edge = place.y;
    }
    places
}

/// Rows of equal height for the library, each wallpaper keeping its width.
/// `order` lists indexes into `ratios` in the order to show. Returns a place
/// for every index (hidden ones stay empty) and the total height.
pub fn shelf(ratios: &[f32], order: &[usize], width: f32) -> (Vec<Place>, f32) {
    const GAP: f32 = 10.0;
    // Width, in heights, that a full row holds.
    let full = (width / 170.0).clamp(3.0, 9.0);
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut used = 0.0;
    for &i in order {
        if lines.is_empty() || used + ratios[i] > full {
            lines.push(Vec::new());
            used = 0.0;
        }
        lines.last_mut().expect("just added").push(i);
        used += ratios[i];
    }
    let mut places = vec![Place::default(); ratios.len()];
    let mut y = 0.0;
    for (n, line) in lines.iter().enumerate() {
        let sum: f32 = line.iter().map(|&i| ratios[i]).sum();
        // The last row is not stretched.
        let sum = if n + 1 == lines.len() { sum.max(full) } else { sum };
        let h = ((width - line.len().saturating_sub(1) as f32 * GAP) / sum).max(1.0);
        let mut x = 0.0;
        for &i in line {
            let w = h * ratios[i];
            places[i] = Place {
                x,
                y,
                w,
                h,
                opacity: 1.0,
            };
            x += w + GAP;
        }
        y += h + GAP;
    }
    (places, (y - GAP).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_rows_fill_the_width_and_keep_shapes() {
        let ratios = vec![16.0 / 9.0; 30];
        let places = layout(&ratios, 1, 0, 1, 1200.0, 740.0);
        let first = places[0];
        let third = places[2];
        assert!((first.x - 64.0).abs() < 0.01);
        assert!((third.x + third.w - (1200.0 - 64.0)).abs() < 0.01);
        assert!((first.w / first.h - 16.0 / 9.0).abs() < 0.001);
        assert_eq!(first.opacity, 1.0);
        assert_eq!(places[3].opacity, PEEK); // next to the view
        assert_eq!(places[5].opacity, 0.0);
    }

    #[test]
    fn far_zoom_with_tall_wallpapers_never_cuts_the_rows_in_view() {
        let ratios = vec![0.7; 90];
        for row in [0, 4, 9] {
            let places = layout(&ratios, 3, row, 4, 1200.0, 740.0);
            let shown: Vec<_> = places.iter().filter(|p| p.opacity == 1.0).collect();
            assert!(!shown.is_empty());
            for p in &shown {
                assert!(p.y >= 0.0 && p.y + p.h <= 740.0, "row {row}: {p:?}");
            }
            let me = places[row * ROW + 4];
            assert_eq!(me.opacity, 1.0, "the chosen one stays in view");
        }
    }

    #[test]
    fn the_feed_fills_the_shortest_column_and_scrolls_inside_its_content() {
        let ratios = vec![1.0, 0.5, 2.0, 1.0, 1.0, 1.0];
        let flow = feed(&ratios, 3, 99999.0, None, 1200.0, 700.0);
        // Three columns of equal width, none wider than the window.
        let widths: Vec<f32> = flow.places.iter().map(|p| p.w).collect();
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01));
        let columns: std::collections::BTreeSet<i32> = flow.places.iter().map(|p| p.x as i32).collect();
        assert_eq!(columns.len(), 3);
        // The fourth goes under the shortest column (the third one, 2:1).
        assert_eq!(flow.places[3].x, flow.places[2].x);
        // Scrolling far stops at the end of the content.
        assert!((flow.scroll - (flow.content - 700.0).max(0.0)).abs() < 0.01);
        // Hidden ones are not drawn.
        let far = feed(&vec![1.0; 60], 2, 0.0, None, 1200.0, 700.0);
        assert_eq!(far.places[0].opacity, 1.0);
        assert_eq!(far.places[59].opacity, 0.0);
        // One column when asked for more than the maximum is still three at most.
        assert_eq!(
            feed(&ratios, 9, 0.0, None, 1200.0, 700.0).places[2].x as i32,
            flow.places[2].x as i32
        );
    }

    #[test]
    fn focusing_scrolls_a_wallpaper_near_the_top() {
        let flow = list(40, 0.0, Some(20), 1000.0, 700.0);
        assert!((flow.places[20].y - 90.0).abs() < 0.01);
        assert_eq!(flow.top, 19);
    }

    #[test]
    fn the_vertical_stack_keeps_the_chosen_one_in_the_middle() {
        let ratios = vec![16.0 / 9.0, 0.7, 1.5, 2.0];
        let places = vertical(&ratios, 1, 1200.0, 700.0);
        let me = places[1];
        assert!((me.y + me.h / 2.0 - 350.0).abs() < 0.01);
        assert_eq!(me.opacity, 1.0);
        assert!(places[0].y + places[0].h < me.y);
        assert!(places[2].y > me.y + me.h);
        assert_eq!(places[2].opacity, PEEK);
        assert_eq!(places[3].opacity, 0.0);
    }

    #[test]
    fn no_results_means_no_places_at_any_zoom() {
        for level in 0..=MAX_LEVEL {
            assert!(layout(&[], level, 0, 1, 1200.0, 740.0).is_empty());
        }
    }

    #[test]
    fn every_zoom_survives_any_selection_size_and_window() {
        let shapes = [1.78, 0.56, 2.4, 1.0, 0.3, 4.0, 1.5];
        for count in 0..=40 {
            let ratios: Vec<f32> = (0..count).map(|i| shapes[i % shapes.len()]).collect();
            for level in 0..=MAX_LEVEL {
                for (row, col) in [(0, 0), (0, 1), (2, 4), (5, 8), (9, 3), (99, 99)] {
                    for (width, height) in [(1200.0, 740.0), (300.0, 200.0), (1900.0, 1000.0), (50.0, 20.0)] {
                        let places = layout(&ratios, level, row, col, width, height);
                        assert_eq!(places.len(), count);
                        assert!(places.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.h > 0.0));
                    }
                }
            }
        }
    }

    #[test]
    fn positions_stay_inside_the_results() {
        assert_eq!(clamp(9, 9, 0), (0, 0));
        assert_eq!(clamp(9, 9, 12), (1, 2));
    }

    #[test]
    fn the_shelf_places_only_what_is_shown() {
        let ratios = vec![1.5; 8];
        let (places, height) = shelf(&ratios, &[3, 1, 0], 900.0);
        assert_eq!(places[2], Place::default());
        assert_eq!(places[3].x, 0.0);
        assert!(height > 0.0);
    }
}
