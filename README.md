# HiCodex

English · [简体中文](README.zh-CN.md)

A lightweight Windows taskbar utility for Codex usage and account switching.

## Features

- Weekly and five-hour usage for saved accounts in one compact panel.
- Reset counts, refresh status, and account visibility controls.
- Enable Switch and select an account. HiCodex quits Codex if a window is open, switches accounts, then starts Codex.
- Sign in, import/export JSON, and remove saved accounts.
- English and Simplified Chinese interface.
- Optional CPU/RAM display and taskbar centering with crash recovery.

## Download and use

Download `HiCodex.exe` from [Releases](../../releases), quit any older HiCodex instance, and launch it. Hover over the taskbar meter to view accounts; right-click the meter for account management and preferences.

See the [0.7.0 release notes](docs/releases/v0.7.0.md).

## Interface and controls

### Taskbar

See the current account's remaining usage and reset times, with optional CPU and memory usage.

![Taskbar usage](assets/screenshots/taskbar-0.6.0.png)

### Accounts panel

Hover over the meter to compare accounts. Use the eye icon to reveal names and hover over a long name to scroll it. The refresh icon updates usage. Select `Switch`, then choose the target account.

Right-click the panel to choose Dark (default), Light, or System. You can also use **Preferences → Theme** on the taskbar meter.

![Accounts panel with fictional data](assets/screenshots/accounts-0.7.0.png)

### Context menu

Right-click the HiCodex taskbar meter for quick actions.

| Entry | Action |
| --- | --- |
| Refresh all | Refresh usage for all accounts |
| Usage dashboard | Open usage details |
| Accounts | Sign in, import/export JSON, remove accounts |
| Preferences | Startup, CPU/RAM display, quota reset notifications, theme, taskbar centering, language |
| About HiCodex | View app information |
| Exit HiCodex | Quit HiCodex |

Turn on **Preferences → Notify on quota reset (all accounts)** for Windows notifications. The default is off. HiCodex tracks 5h and weekly limits for the current and saved accounts while it runs. The first refresh records reset times. Later refreshes group confirmed resets into one notification, adding account numbers only when masked names match.

## Privacy and compatibility

Saved credentials are encrypted locally with Windows DPAPI. Exported account JSON contains credentials: keep it private.

Windows x64. Taskbar integration can vary with Windows and Explorer versions.

## Development

See [Contributing](CONTRIBUTING.md) and [Security](SECURITY.md).

## License

[MIT](LICENSE)
