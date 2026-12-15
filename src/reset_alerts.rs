//! Only successful quota reads advance the per-account reset deadlines.
use crate::account_usage::{panel_label, Row};
use crate::accounts::AccountList;
use crate::locale;
use crate::quota::{QuotaWindow, UsageSnapshot};
use std::collections::HashMap;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_SHOWTIP, NIF_TIP, NIIF_INFO,
    NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW,
    NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::LoadIconW;

#[derive(Default)]
struct Deadlines {
    five_hour: Option<i64>,
    weekly: Option<i64>,
}

// A countdown reaching zero alone is insufficient. Wait for the service to
// confirm a fresh window with usable quota. Ignore unused and stale windows.
fn recovered(deadline: &mut Option<i64>, window: Option<&QuotaWindow>, now: i64) -> bool {
    let Some(window) = window else {
        return false;
    };
    let due = deadline.is_some_and(|previous| previous <= now);
    if window.resets_at <= now {
        // Some idle accounts have no new deadline until the next request.
        if due && window.used_percent == 0.0 && *deadline == Some(window.resets_at) {
            *deadline = None;
            return true;
        }
        return false;
    }
    *deadline = (window.used_percent > 0.0).then_some(window.resets_at);
    due && window.remaining_percent() > 0
}

#[derive(Default)]
pub struct Tracker {
    accounts: HashMap<String, Deadlines>,
    pending: Vec<(String, &'static str)>,
}

impl Tracker {
    pub fn reconcile(&mut self, list: &AccountList) {
        let retained = |key: &str| {
            list.active_key.as_deref() == Some(key)
                || list.accounts.iter().any(|account| account.key == key)
        };
        self.accounts.retain(|key, _| retained(key));
        self.pending.retain(|(key, _)| retained(key));
    }

    pub fn observe(&mut self, key: &str, usage: &UsageSnapshot, now: i64) {
        let deadlines = self.accounts.entry(key.to_owned()).or_default();
        let five = recovered(&mut deadlines.five_hour, usage.five_hour.as_ref(), now);
        let week = recovered(&mut deadlines.weekly, usage.weekly.as_ref(), now);
        let windows = match (five, week) {
            (true, true) => "5h + Week",
            (true, false) => "5h",
            (false, true) => "Week",
            (false, false) => return,
        };
        self.pending.push((key.to_owned(), windows));
    }

    pub fn take_message(&mut self, rows: &[Row]) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let mut lines = Vec::new();
        let count = self.pending.len();
        for (key, windows) in self.pending.drain(..).take(4) {
            let label = account_label(rows, &key);
            lines.push(format!("{label} · {windows} {}", locale::text("restored")));
        }
        if count > lines.len() {
            lines.push(format!("+{}", count - lines.len()));
        }
        Some(lines.join("\n"))
    }
}

fn account_label(rows: &[Row], key: &str) -> String {
    let Some(index) = rows.iter().position(|row| row.account.key == key) else {
        return locale::text("Current account").to_owned();
    };
    panel_label(rows, index, false)
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..unsafe { zeroed() }
    }
}

fn wide_field<const N: usize>(value: &str) -> [u16; N] {
    let mut field = [0; N];
    for (slot, unit) in field[..N - 1].iter_mut().zip(value.encode_utf16()) {
        *slot = unit;
    }
    field
}

pub fn show(hwnd: HWND, message: &str) -> bool {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP | NIF_INFO;
    data.szTip = wide_field("HiCodex");
    data.szInfoTitle = wide_field("HiCodex");
    data.szInfo = wide_field(message);
    data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
    unsafe {
        // winres embeds a shared HiCodex icon as resource 1.
        data.hIcon = LoadIconW(
            GetModuleHandleW(std::ptr::null()),
            std::ptr::without_provenance(1),
        );
        if Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
            return true;
        }
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
    true
}

pub fn remove(hwnd: HWND) {
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::Account;
    use crate::quota::{FIVE_HOUR_MINUTES, WEEK_MINUTES};

    fn usage(reset: i64, used: f64) -> UsageSnapshot {
        let window = |minutes| QuotaWindow {
            used_percent: used,
            window_duration_minutes: minutes,
            resets_at: reset,
        };
        UsageSnapshot {
            five_hour: Some(window(FIVE_HOUR_MINUTES)),
            weekly: Some(window(WEEK_MINUTES)),
            ..Default::default()
        }
    }

    #[test]
    fn simultaneous_resets_are_combined_and_only_reported_once() {
        let mut tracker = Tracker::default();
        tracker.observe("a", &usage(100, 98.0), 90);
        assert!(tracker.take_message(&[]).is_none());
        tracker.observe("a", &usage(200, 2.0), 101);
        tracker.observe("a", &usage(200, 3.0), 102);
        assert_eq!(tracker.pending, [("a".to_owned(), "5h + Week")]);
        assert!(tracker.take_message(&[]).is_some());
        assert!(tracker.take_message(&[]).is_none());
    }

    #[test]
    fn missing_windows_stale_reads_and_reset_credits_do_not_trigger_alerts() {
        let mut tracker = Tracker::default();
        tracker.observe("a", &usage(100, 80.0), 91);
        tracker.observe("a", &usage(100, 80.0), 101);
        let mut partial = UsageSnapshot {
            reset_credits: Some(3),
            ..Default::default()
        };
        tracker.observe("a", &partial, 102);
        assert!(tracker.pending.is_empty());
        partial.weekly = usage(300, 4.0).weekly;
        tracker.observe("a", &partial, 103);
        assert_eq!(tracker.pending, [("a".to_owned(), "Week")]);
        tracker.take_message(&[]);
        tracker.observe("a", &usage(200, 0.0), 104);
        assert_eq!(tracker.pending, [("a".to_owned(), "5h")]);
    }

    #[test]
    fn idle_quota_and_deadline_corrections_do_not_repeat() {
        let mut tracker = Tracker::default();
        tracker.observe("a", &usage(100, 0.0), 80);
        tracker.observe("a", &usage(200, 4.0), 101);
        tracker.observe("a", &usage(210, 5.0), 110);
        tracker.observe("a", &usage(210, 6.0), 201);
        assert!(tracker.pending.is_empty());
        tracker.observe("a", &usage(210, 0.0), 211);
        tracker.observe("a", &usage(310, 0.0), 212);
        assert_eq!(tracker.pending.len(), 1);
    }

    #[test]
    fn follows_each_workspace_across_switches_and_removes_deleted_accounts() {
        let account = |key: &str| Account {
            key: key.to_owned(),
            email: "sample@example.invalid".to_owned(),
            alias: String::new(),
            plan: "Plus".into(),
        };
        let list = AccountList {
            accounts: vec![account("id::b"), account("id::a")],
            active_key: Some("id::b".into()),
            can_restore: false,
        };
        let mut tracker = Tracker::default();
        tracker.observe("id::a", &usage(100, 80.0), 80);
        tracker.observe("id::b", &usage(200, 10.0), 81);
        tracker.observe("removed", &usage(100, 50.0), 82);
        tracker.reconcile(&list);
        tracker.observe("removed", &usage(300, 0.0), 101);
        tracker.observe("id::b", &usage(200, 12.0), 101);
        tracker.observe("id::a", &usage(300, 1.0), 101);
        let mut rows = Vec::new();
        crate::account_usage::reconcile(&mut rows, list);
        assert_eq!(
            tracker.take_message(&rows).as_deref(),
            Some("#2 sa** · 5h + Week restored")
        );
        rows[1].account.alias = "Work".into();
        assert_eq!(account_label(&rows, "id::a"), "Wo**");
        assert_eq!(account_label(&rows, "id::b"), "sa**");
    }
}
