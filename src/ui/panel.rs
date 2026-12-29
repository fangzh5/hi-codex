//! Native account flyout. Layout and hit testing share 96-DPI coordinates.
use super::*;
use crate::locale::text;
use crate::panel_layout::{self, ROW_HEIGHT, ROW_TOP, WIDTH};
use std::cell::Cell;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

const LEFT: i32 = 16;
const WEEK: i32 = 155;
const HOUR: i32 = 246;
const METER: i32 = 78;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Column {
    Name,
    Week,
    FiveHour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Toolbar(ToolbarAction),
    Row(usize, Column),
}

thread_local! {
    static SCROLL_START: Cell<Option<Instant>> = const { Cell::new(None) };
    static SCROLL_NEEDED: Cell<bool> = const { Cell::new(false) };
    static HOVER: Cell<Option<Hit>> = const { Cell::new(None) };
    static DARK: Cell<bool> = const { Cell::new(true) };
}

const THEME_KEY: &str = r"Software\HiCodex";
pub(super) fn theme() -> i32 {
    let mut value = 0u32;
    let mut size = 4;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(THEME_KEY).as_ptr(),
            wide("PanelTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    match (result, value) {
        (0, 1) => MENU_THEME_LIGHT,
        (0, 2) => MENU_THEME_SYSTEM,
        _ => MENU_THEME_DARK,
    }
}
pub(super) fn save_theme(id: i32) -> bool {
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, REG_DWORD};
    let value: u32 = match id {
        MENU_THEME_LIGHT => 1,
        MENU_THEME_SYSTEM => 2,
        _ => 0,
    };
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(THEME_KEY).as_ptr(),
            wide("PanelTheme").as_ptr(),
            REG_DWORD,
            (&value as *const u32).cast(),
            4,
        ) == 0
    }
}
pub(super) fn preferred_dark_mode() -> bool {
    match theme() {
        MENU_THEME_LIGHT => return false,
        MENU_THEME_SYSTEM => (),
        _ => return true,
    }
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut size,
        )
    };
    result != 0 || light == 0
}

pub(super) fn set_dark_mode(dark: bool) {
    DARK.set(dark);
}

pub(super) const SCROLL_TIMER: usize = 11;
pub(super) unsafe fn sync_scroll_timer(hwnd: HWND) {
    if SCROLL_NEEDED.take() {
        if SCROLL_START.get().is_none() {
            SCROLL_START.set(Some(Instant::now()));
            SetTimer(hwnd, SCROLL_TIMER, 32, None);
        }
    } else if SCROLL_START.get().is_some() {
        KillTimer(hwnd, SCROLL_TIMER);
    }
}
fn scroll_offset_ms(ms: u64, dpi: u32, overflow: i32) -> i32 {
    ((ms.saturating_sub(380) * u64::from(dpi) / 3072).min(overflow.max(0) as u64)) as i32
}

pub(super) unsafe fn set_hover(hwnd: HWND, target: Option<Hit>) {
    if HOVER.replace(target) != target {
        SCROLL_START.set(None);
        KillTimer(hwnd, SCROLL_TIMER);
        InvalidateRect(hwnd, null(), 0);
    }
}

pub(super) unsafe fn clear_hover(hwnd: HWND) {
    set_hover(hwnd, None);
}

fn first_row(count: usize) -> usize {
    panel_layout::scroll_offset(
        ACCOUNT_SCROLL.load(Ordering::Acquire),
        count,
        PANEL_ROWS.load(Ordering::Acquire),
    )
}

pub(super) fn hit_test(x: i32, y: i32, count: usize) -> Option<Hit> {
    if let Some(action) = panel_layout::toolbar_at(x, y) {
        return Some(Hit::Toolbar(action));
    }
    if !(10..WIDTH - 10).contains(&x) {
        return None;
    }
    let index = panel_layout::row_at(
        y,
        first_row(count),
        count,
        PANEL_ROWS.load(Ordering::Acquire),
    )?;
    let column = if x >= HOUR - 10 {
        Column::FiveHour
    } else if x >= WEEK - 10 {
        Column::Week
    } else {
        Column::Name
    };
    Some(Hit::Row(index, column))
}

fn local_reset_time(window: &QuotaWindow) -> Option<String> {
    let ticks = u64::try_from(window.resets_at)
        .ok()?
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)?;
    let time = windows_sys::Win32::Foundation::FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        let mut utc = zeroed();
        let mut local = zeroed();
        if FileTimeToSystemTime(&time, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0
        {
            return None;
        }
        Some(format!(
            "{:02}/{:02} {:02}:{:02}",
            local.wMonth, local.wDay, local.wHour, local.wMinute
        ))
    }
}

struct Palette {
    surface: u32,
    ink: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
    current: u32,
    hover: u32,
    track: u32,
    fill: u32,
    warning: u32,
    border: u32,
}

const DARK_COLORS: Palette = Palette {
    surface: rgb(30, 34, 41),
    ink: rgb(241, 246, 250),
    muted: rgb(172, 184, 196),
    accent: rgb(136, 228, 191),
    on_accent: rgb(15, 43, 36),
    current: rgb(37, 59, 56),
    hover: rgb(49, 56, 64),
    track: rgb(66, 77, 86),
    fill: rgb(101, 214, 175),
    warning: rgb(255, 174, 131),
    border: rgb(66, 75, 84),
};

const LIGHT_COLORS: Palette = Palette {
    surface: rgb(253, 254, 254),
    ink: rgb(22, 38, 45),
    muted: rgb(87, 103, 113),
    accent: rgb(7, 108, 88),
    on_accent: rgb(255, 255, 255),
    current: rgb(230, 245, 238),
    hover: rgb(238, 243, 245),
    track: rgb(220, 230, 229),
    fill: rgb(36, 159, 125),
    warning: rgb(172, 72, 34),
    border: rgb(205, 216, 220),
};

// SVG alpha masks are rasterized once by scripts/generate_icons.py.
// Average subpixels at the target DPI before compositing premultiplied BGRA.
type Mask = [u8; 144 * 144];
unsafe fn paint_icon(dc: HDC, mask: &Mask, x: i32, y: i32, size: i32, color: u32) {
    use windows_sys::Win32::Graphics::Gdi::AlphaBlend;
    let src = CreateCompatibleDC(dc);
    if src == 0 {
        return;
    }
    let mut bits = null_mut();
    let bitmap = create_argb_dib(dc, size, size, &mut bits);
    if bitmap != 0 && !bits.is_null() {
        let old = SelectObject(src, bitmap);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size * size) as usize);
        let sample = |n: usize| (2 * n + 1) * 144 / (8 * size as usize);
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let x0 = i % size as usize * 4;
            let y0 = i / size as usize * 4;
            let mut sum = 0u32;
            for j in y0..y0 + 4 {
                for k in x0..x0 + 4 {
                    sum += u32::from(mask[sample(j) * 144 + sample(k)]);
                }
            }
            let alpha = (sum + 8) / 16;
            let channel = |shift: u32| (((color >> shift) & 255) * alpha + 127) / 255;
            *pixel = alpha << 24 | channel(0) << 16 | channel(8) << 8 | channel(16);
        }
        AlphaBlend(
            dc,
            x,
            y,
            size,
            size,
            src,
            0,
            0,
            size,
            size,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            },
        );
        SelectObject(src, old);
    }
    if bitmap != 0 {
        DeleteObject(bitmap);
    }
    DeleteDC(src);
}

struct Panel {
    dc: HDC,
    dpi: u32,
    colors: &'static Palette,
    title: HFONT,
    body: HFONT,
    small: HFONT,
    label: HFONT,
    number: HFONT,
    hover: Option<Hit>,
    switching: bool,
    visible: bool,
}

impl Drop for Panel {
    fn drop(&mut self) {
        for font in [self.title, self.body, self.small, self.label, self.number] {
            unsafe { DeleteObject(font) };
        }
    }
}

impl Panel {
    fn scale(&self, value: i32) -> i32 {
        (value * self.dpi as i32 + 48) / 96
    }

    fn rect(&self, (x, y, width, height): (i32, i32, i32, i32)) -> RECT {
        RECT {
            left: self.scale(x),
            top: self.scale(y),
            right: self.scale(x + width),
            bottom: self.scale(y + height),
        }
    }

    unsafe fn label(
        &self,
        font: HFONT,
        color: u32,
        value: &str,
        area: (i32, i32, i32, i32),
        align: u32,
    ) {
        paint_text(
            self.dc,
            font,
            color,
            value,
            &mut self.rect(area),
            DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
        );
    }

    unsafe fn fill(&self, area: (i32, i32, i32, i32), color: u32, diameter: i32) {
        rounded_bar(self.dc, self.rect(area), color, self.scale(diameter));
    }

    unsafe fn icon(&self, svg: &Mask, x: i32, y: i32, color: u32) {
        paint_icon(
            self.dc,
            svg,
            self.scale(x),
            self.scale(y),
            self.scale(17),
            color,
        );
    }

    unsafe fn toolbar(&self, state: &AppState) {
        use ToolbarAction::{Refresh, Switch, Visibility};
        let palette = self.colors;
        paint_icon(
            self.dc,
            include_bytes!("../../assets/icons/toolbar-tile.alpha"),
            self.scale(12),
            self.scale(12),
            self.scale(24),
            palette.accent,
        );
        self.icon(
            include_bytes!("../../assets/icons/toolbar-terminal.alpha"),
            16,
            16,
            palette.on_accent,
        );
        let refreshing =
            REFRESHING.load(Ordering::Acquire) || MULTI_REFRESHING.load(Ordering::Acquire);
        let hint = match self.hover {
            Some(Hit::Toolbar(Visibility)) => text(if self.visible {
                "Mask names"
            } else {
                "Show names"
            }),
            Some(Hit::Toolbar(Refresh)) if !refreshing => text("Refresh all"),
            Some(Hit::Row(_, Column::Week | Column::FiveHour)) if !self.switching => "",
            _ if refreshing => text("Refreshing..."),
            _ => "HiCodex",
        };
        if !hint.is_empty() {
            self.label(
                if hint == "HiCodex" {
                    self.title
                } else {
                    self.label
                },
                palette.ink,
                hint,
                (43, 9, 135, 30),
                DT_LEFT,
            );
        }

        for action in [Visibility, Refresh] {
            let (left, top, right, bottom) = panel_layout::toolbar_bounds(action);
            let hover = self.hover == Some(Hit::Toolbar(action));
            if hover {
                self.fill((left, top, right - left, bottom - top), palette.hover, 14);
            }
            let svg = match action {
                Visibility if self.visible => {
                    include_bytes!("../../assets/icons/toolbar-visibility-off.alpha")
                }
                Visibility => include_bytes!("../../assets/icons/toolbar-visibility.alpha"),
                _ => include_bytes!("../../assets/icons/toolbar-refresh.alpha"),
            };
            let color = if hover || (action == Refresh && refreshing) {
                palette.accent
            } else {
                palette.muted
            };
            self.icon(svg, left + 7, top + 6, color);
        }

        let enabled = !ACCOUNT_OPERATION.load(Ordering::Acquire)
            && state.saved_accounts.iter().any(|r| !r.active);
        let (left, top, right, bottom) = panel_layout::toolbar_bounds(Switch);
        let (bg, ink) = if !enabled {
            (palette.hover, palette.muted)
        } else if self.switching || self.hover == Some(Hit::Toolbar(Switch)) {
            (palette.current, palette.accent)
        } else {
            (palette.accent, palette.on_accent)
        };
        self.fill((left, top, right - left, bottom - top), bg, 16);
        let caption = text(if self.switching { "Cancel" } else { "Switch" });
        let caption_width = text_width(self.dc, self.label, caption) * 96 / self.dpi as i32;
        let start = (left + right - 24 - caption_width) / 2;
        self.icon(
            include_bytes!("../../assets/icons/toolbar-switch.alpha"),
            start,
            top + 6,
            ink,
        );
        self.label(
            self.label,
            ink,
            caption,
            (start + 24, top, caption_width + 5, bottom - top),
            DT_LEFT,
        );
    }

    unsafe fn headings(&self, state: &AppState, count: usize, first: usize, visible: usize) {
        let palette = self.colors;
        let status = state.account_feedback.as_deref().map(text).or_else(|| {
            state
                .saved_accounts_error
                .as_ref()
                .map(|_| text("Saved accounts unavailable"))
        });
        if let Some(status) = status {
            self.label(
                self.label,
                palette.muted,
                status,
                (LEFT, 45, WIDTH - 2 * LEFT, 22),
                DT_LEFT,
            );
            return;
        }
        // Use the heading line for details without moving the other rows or
        // covering the quotas. Keep the same privacy setting as the row.
        if let Some(Hit::Row(index, Column::Name)) = self.hover {
            let row = state.saved_accounts.get(index);
            let error = match row {
                Some(row) if !row.active => row.error.as_deref(),
                _ => match &state.status {
                    Status::Error(error) => Some(error.as_str()),
                    _ => None,
                },
            };
            if let Some(message) = error.filter(|_| self.visible) {
                self.label(
                    self.small,
                    palette.warning,
                    message,
                    (LEFT, 45, WIDTH - 2 * LEFT, 22),
                    DT_LEFT,
                );
                return;
            }
        }
        let heading = text(if self.switching {
            "Switch to"
        } else {
            "Account"
        });
        self.label(
            self.label,
            palette.muted,
            heading,
            (LEFT, 45, 68, 22),
            DT_LEFT,
        );
        if count > visible {
            self.label(
                self.small,
                palette.muted,
                &format!("{}–{}/{}", first + 1, first + visible, count),
                (84, 45, 60, 22),
                DT_RIGHT,
            );
        }
        self.label(
            self.label,
            palette.muted,
            "Week",
            (WEEK, 45, METER, 22),
            DT_LEFT,
        );
        self.label(
            self.label,
            palette.muted,
            "5h",
            (HOUR, 45, METER, 22),
            DT_LEFT,
        );
    }

    unsafe fn meter(
        &self,
        x: i32,
        y: i32,
        window: Option<&QuotaWindow>,
        failed: bool,
        hover: bool,
    ) {
        let palette = self.colors;
        let Some(quota) = window else {
            self.label(
                self.number,
                palette.muted,
                "—",
                (x, y + 5, METER, 24),
                DT_LEFT,
            );
            self.fill((x, y + 30, METER, 4), palette.track, 4);
            return;
        };
        let percent = quota.remaining_percent();
        let (ink, fill) = if failed {
            (palette.muted, palette.muted)
        } else {
            let tone = quota_tone(percent);
            let color = tone.color(!DARK.get());
            (
                color,
                if tone == Tone::Good {
                    palette.fill
                } else {
                    color
                },
            )
        };
        self.label(
            self.number,
            ink,
            &format!("{percent}%"),
            (x, y + 5, 46, 24),
            DT_LEFT,
        );
        self.label(
            self.small,
            palette.muted,
            &quota_reset_compact(window),
            (x + 46, y + 8, METER - 46, 21),
            DT_RIGHT,
        );
        self.fill((x, y + 30, METER, 4), palette.track, 4);
        if percent > 0 {
            self.fill(
                (x, y + 30, (METER * i32::from(percent) + 50) / 100, 4),
                fill,
                4,
            );
        }
        if hover && !self.switching {
            if let Some(time) = local_reset_time(quota) {
                self.label(self.small, palette.accent, &time, (43, 9, 130, 30), DT_LEFT);
            }
        }
    }

    unsafe fn row(&self, state: &AppState, index: usize, y: i32) {
        let palette = self.colors;
        let rows = &state.saved_accounts;
        let saved = rows.get(index);
        let active = saved.is_none_or(|r| r.active);
        let hover = match self.hover {
            Some(Hit::Row(i, column)) if i == index => Some(column),
            _ => None,
        };
        if active {
            self.fill((8, y, WIDTH - 16, ROW_HEIGHT - 2), palette.current, 18);
        } else if self.switching && hover.is_some() {
            self.fill((8, y, WIDTH - 16, ROW_HEIGHT - 2), palette.hover, 18);
        }
        let name = if saved.is_some() {
            account_usage::panel_label(rows, index, self.visible)
        } else {
            account_display(&state.account, self.visible)
        };
        let (usage, failed, updated) = match saved {
            Some(row) if !active => (row.usage.as_ref(), row.error.is_some(), row.updated_at),
            _ => (
                Some(&state.usage),
                matches!(state.status, Status::Error(_)),
                state.updated_at,
            ),
        };
        let plan = usage
            .and_then(|u| u.plan.as_deref())
            .or_else(|| {
                if active {
                    state.account.plan_type.as_deref()
                } else {
                    None
                }
            })
            .or_else(|| saved.map(|r| r.account.plan.as_str()));
        let badge = plan.and_then(|p| {
            ["Free", "Plus", "Pro"]
                .into_iter()
                .find(|name| name.eq_ignore_ascii_case(p))
        });
        let mut right = 144;
        if let Some(name) = badge {
            let (ink, bg) = match (name, DARK.get()) {
                ("Pro", true) => (rgb(255, 209, 102), rgb(74, 61, 36)),
                ("Pro", false) => (rgb(132, 86, 0), rgb(255, 241, 199)),
                ("Plus", true) => (rgb(146, 197, 255), rgb(39, 62, 86)),
                ("Plus", false) => (rgb(25, 91, 167), rgb(222, 238, 255)),
                (_, true) => (rgb(205, 214, 223), rgb(58, 67, 77)),
                (_, false) => (rgb(75, 90, 105), rgb(230, 235, 240)),
            };
            let area = (108, y + 5, 36, 17);
            self.fill(area, bg, 9);
            self.label(
                self.small,
                ink,
                name,
                area,
                windows_sys::Win32::Graphics::Gdi::DT_CENTER,
            );
            right = 104;
        }
        let width = right - LEFT - if active || self.switching { 22 } else { 0 };
        let measured = text_width(self.dc, self.body, &name);
        let area = (LEFT, y + 3, width, 21);
        let mut rect = self.rect(area);
        let overflow = measured - (rect.right - rect.left);
        if self.visible && hover == Some(Column::Name) && overflow > 0 {
            use windows_sys::Win32::Graphics::Gdi::{IntersectClipRect, RestoreDC, SaveDC};
            let elapsed = SCROLL_START
                .get()
                .map_or(0, |t| t.elapsed().as_millis() as u64);
            let offset = scroll_offset_ms(elapsed, self.dpi, overflow);
            SCROLL_NEEDED.set(offset < overflow);
            let saved = SaveDC(self.dc);
            if saved != 0 {
                IntersectClipRect(self.dc, rect.left, rect.top, rect.right, rect.bottom);
                rect.left -= offset;
                rect.right = rect.left + measured + 2;
                paint_text(
                    self.dc,
                    self.body,
                    palette.ink,
                    &name,
                    &mut rect,
                    DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_LEFT,
                );
                RestoreDC(self.dc, saved);
            }
        } else {
            self.label(self.body, palette.ink, &name, area, DT_LEFT);
        }
        if active {
            let check_x = LEFT + (measured * 96 / self.dpi as i32).min(width) + 5;
            self.icon(
                include_bytes!("../../assets/icons/toolbar-check.alpha"),
                check_x,
                y + 5,
                palette.accent,
            );
        } else if self.switching {
            self.icon(
                include_bytes!("../../assets/icons/toolbar-arrow.alpha"),
                right - 17,
                y + 5,
                palette.accent,
            );
        }

        let reset = usage
            .and_then(|u| u.reset_credits)
            .map(|n| format!("Reset ×{n}"))
            .unwrap_or_else(|| "Reset —".into());
        if failed && usage.is_none_or(UsageSnapshot::is_empty) {
            self.label(
                self.small,
                palette.warning,
                text("Failed"),
                (LEFT, y + 23, 128, 18),
                DT_LEFT,
            );
        } else {
            self.label(
                self.small,
                palette.muted,
                &reset,
                (LEFT, y + 23, 68, 18),
                DT_LEFT,
            );
            if failed {
                self.label(
                    self.small,
                    palette.warning,
                    text("Cached"),
                    (84, y + 23, 60, 18),
                    DT_LEFT,
                );
            } else if let Some(at) = updated {
                let minutes = (now_unix() - at).max(0) / 60;
                let age = match minutes {
                    0 => "now".to_owned(),
                    1..=59 => format!("{minutes}m ago"),
                    60..=1439 => format!("{}h ago", minutes / 60),
                    _ => format!("{}d ago", minutes / 1440),
                };
                self.label(
                    self.small,
                    palette.muted,
                    &age,
                    (84, y + 23, 60, 18),
                    DT_RIGHT,
                );
            }
        }
        self.meter(
            WEEK,
            y,
            usage.and_then(|u| u.weekly.as_ref()),
            failed,
            hover == Some(Column::Week),
        );
        if !failed && usage.is_some_and(UsageSnapshot::no_hour_limit) {
            paint_icon(
                self.dc,
                include_bytes!("../../assets/icons/toolbar-infinity.alpha"),
                self.scale(HOUR),
                self.scale(y + 5),
                self.scale(24),
                Tone::Good.color(!DARK.get()),
            );
            self.fill((HOUR, y + 30, METER, 4), palette.fill, 4);
            return;
        }
        self.meter(
            HOUR,
            y,
            usage.and_then(|u| u.five_hour.as_ref()),
            failed,
            hover == Some(Column::FiveHour),
        );
    }
}

pub(super) unsafe fn paint(dc: HDC, bounds: RECT, snapshot: &AppState, dpi: u32) {
    let panel = Panel {
        dc,
        dpi,
        colors: if DARK.get() {
            &DARK_COLORS
        } else {
            &LIGHT_COLORS
        },
        title: create_font(dpi, 16, FW_SEMIBOLD),
        body: create_font(dpi, 14, FW_SEMIBOLD),
        small: create_font(dpi, 12, FW_NORMAL),
        label: create_font(dpi, 13, FW_SEMIBOLD),
        number: create_font(dpi, 16, FW_SEMIBOLD),
        hover: HOVER.get(),
        switching: SWITCH_MODE.load(Ordering::Acquire),
        visible: ACCOUNT_VISIBLE.load(Ordering::Acquire),
    };
    SetBkMode(dc, TRANSPARENT as i32);
    let background = CreateSolidBrush(panel.colors.surface);
    FillRect(dc, &bounds, background);
    DeleteObject(background);
    panel.toolbar(snapshot);
    let count = snapshot.saved_accounts.len().max(1);
    let visible = PANEL_ROWS.load(Ordering::Acquire).min(count);
    let first = first_row(count);
    panel.headings(snapshot, count, first, visible);
    for slot in 0..visible {
        panel.row(snapshot, first + slot, ROW_TOP + slot as i32 * ROW_HEIGHT);
    }

    let pen = CreatePen(PS_SOLID, 1, panel.colors.border);
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    let diameter = panel.scale(24);
    RoundRect(dc, 0, 0, bounds.right, bounds.bottom, diameter, diameter);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(pen);
}

#[test]
fn hovered_name_stops_at_the_last_character() {
    assert_eq!(scroll_offset_ms(370, 96, 40), 0);
    assert_eq!(scroll_offset_ms(700, 96, 40), 10);
    assert_eq!(scroll_offset_ms(700, 144, 60), 15);
    assert_eq!(scroll_offset_ms(5000, 96, 40), 40);
}

#[cfg(test)]
pub(super) fn test_scroll_end() {
    HOVER.set(Some(Hit::Row(1, Column::Name)));
    SCROLL_START.set(Some(Instant::now() - Duration::from_secs(12)));
}
#[cfg(test)]
pub(super) fn test_scroll_reset() {
    HOVER.set(None);
    SCROLL_START.set(None);
}
