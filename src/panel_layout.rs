//! All flyout coordinates are logical pixels; native painting scales once.
pub const WIDTH: i32 = 340;
pub const ROW_TOP: i32 = 68;
pub const ROW_HEIGHT: i32 = 46;
pub const MAX_ROWS: usize = 5;
pub const BOTTOM_PADDING: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarAction {
    Visibility,
    Refresh,
    Switch,
}

/// Logical bounds shared by painting and hit testing. Right and bottom are exclusive.
pub fn toolbar_bounds(action: ToolbarAction) -> (i32, i32, i32, i32) {
    match action {
        ToolbarAction::Visibility => (180, 9, 211, 39),
        ToolbarAction::Refresh => (214, 9, 245, 39),
        ToolbarAction::Switch => (250, 9, 329, 39),
    }
}

pub fn toolbar_at(x: i32, y: i32) -> Option<ToolbarAction> {
    use ToolbarAction::{Refresh, Switch, Visibility};
    [Visibility, Refresh, Switch].into_iter().find(|&action| {
        let (left, top, right, bottom) = toolbar_bounds(action);
        (left..right).contains(&x) && (top..bottom).contains(&y)
    })
}

pub fn visible_rows(count: usize, available_height: i32) -> usize {
    count
        .min(MAX_ROWS)
        .min(((available_height - ROW_TOP - BOTTOM_PADDING).max(0) / ROW_HEIGHT) as usize)
}

pub fn height(rows: usize) -> i32 {
    ROW_TOP + rows as i32 * ROW_HEIGHT + BOTTOM_PADDING
}

pub fn scroll_offset(offset: usize, count: usize, visible: usize) -> usize {
    offset.min(count.saturating_sub(visible))
}

pub fn row_at(y: i32, offset: usize, count: usize, visible: usize) -> Option<usize> {
    let relative = y.checked_sub(ROW_TOP)?;
    if relative < 0 {
        return None;
    }
    let index = relative as usize / ROW_HEIGHT as usize;
    (index < visible && index + offset < count).then_some(index + offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toolbar_hits_only_the_three_button_rectangles() {
        use ToolbarAction::{Refresh, Switch, Visibility};

        for (left, right, action) in [
            (180, 211, Visibility),
            (214, 245, Refresh),
            (250, 329, Switch),
        ] {
            assert_eq!(toolbar_at(left, 9), Some(action));
            assert_eq!(toolbar_at(right - 1, 38), Some(action));
            assert_eq!(toolbar_at(left - 1, 9), None);
            assert_eq!(toolbar_at(right, 38), None);
            assert_eq!(toolbar_at(left, 8), None);
            assert_eq!(toolbar_at(left, 39), None);
        }
    }

    #[test]
    fn viewport_and_hit_testing_exclude_hidden_rows_and_bottom_padding() {
        assert_eq!(height(3), 214);
        assert_eq!(height(5), 306);
        assert_eq!(visible_rows(1, height(1) - 1), 0);
        assert_eq!(visible_rows(1, height(1)), 1);
        assert_eq!(visible_rows(100, 1080), 5);
        assert_eq!(visible_rows(100, 280), 4);
        assert_eq!(scroll_offset(99, 8, 5), 3);
        assert_eq!(row_at(ROW_TOP, 3, 8, 5), Some(3));
        assert_eq!(row_at(ROW_TOP + ROW_HEIGHT, 3, 8, 5), Some(4));
        assert_eq!(row_at(ROW_TOP - 1, 3, 8, 5), None);
        assert_eq!(row_at(ROW_TOP + 5 * ROW_HEIGHT - 1, 3, 8, 5), Some(7));
        assert_eq!(row_at(ROW_TOP + 5 * ROW_HEIGHT, 3, 8, 5), None);
        assert_eq!(row_at(height(5) - 1, 0, 8, 5), None);
    }
}
