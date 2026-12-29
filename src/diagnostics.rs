//! Bounded lifecycle log and separate opt-in graphics diagnostics.
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 64 * 1024;

static LIFECYCLE: OnceLock<PathBuf> = OnceLock::new();

pub fn start(home: Result<PathBuf, String>) {
    let Ok(home) = home else {
        return;
    };
    if LIFECYCLE.set(home.join("hicodex.log")).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(loc) = info.location() {
            // Never record panic payloads, account data or absolute source paths.
            let file = std::path::Path::new(loc.file())
                .file_name()
                .unwrap_or_default();
            lifecycle(format_args!(
                "panic {}:{}",
                file.to_string_lossy(),
                loc.line()
            ));
        } else {
            lifecycle(format_args!("panic"));
        }
        previous(info);
    }));
}

pub fn lifecycle(event: std::fmt::Arguments<'_>) {
    let Some(path) = LIFECYCLE.get() else { return };
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} pid={} {event}\n",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        std::process::id()
    );
    let _ = append_event(path, line.as_bytes());
}

fn append_event(path: &std::path::Path, line: &[u8]) -> std::io::Result<()> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    // Serialize writers across the meter and guardian without waiting in a callback.
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(1)
        .open(path)?;
    let len = file.seek(SeekFrom::End(0))?;
    if len.saturating_add(line.len() as u64) > MAX_BYTES {
        let tail = len.min(MAX_BYTES / 2);
        file.seek(SeekFrom::End(-(tail as i64)))?;
        let mut bytes = vec![0; tail as usize];
        file.read_exact(&mut bytes)?;
        let start = bytes
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| i + 1);
        file.rewind()?;
        file.write_all(&bytes[start..])?;
        file.set_len((bytes.len() - start) as u64)?;
    }
    file.write_all(line)
}

#[derive(Clone, Copy)]
pub enum Event {
    Render,
    Position,
    Measurement,
    NativeBand,
}

struct Log {
    path: PathBuf,
    last: [Option<u32>; 4],
}

impl Log {
    fn record(&mut self, event: Event, code: u32) -> std::io::Result<()> {
        let index = event as usize;
        if self.last[index] == Some(code) {
            return Ok(());
        }
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let line = format!("{time} event={index} code={code}\n");
        // Remember even a failed attempt: an unwritable diagnostic path must
        // not trigger a file-open storm on every paint or timer tick.
        self.last[index] = Some(code);
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&self.path)?;
        if file.metadata()?.len().saturating_add(line.len() as u64) > MAX_BYTES {
            file.set_len(0)?;
        }
        file.seek(SeekFrom::End(0))?;
        file.write_all(line.as_bytes())?;
        Ok(())
    }
}

pub fn record(event: Event, code: u32) {
    static LOG: OnceLock<Option<Mutex<Log>>> = OnceLock::new();
    let Some(log) = LOG.get_or_init(|| {
        std::env::var_os("HICODEX_DIAGNOSTIC").map(|path| {
            Mutex::new(Log {
                path: path.into(),
                last: [None; 4],
            })
        })
    }) else {
        return;
    };
    // A reentrant Windows callback must never wait for logging.
    if let Ok(mut log) = log.try_lock() {
        let _ = log.record(event, code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle_keeps_recent_complete_lines() {
        let path =
            std::env::temp_dir().join(format!("hicodex-lifecycle-{}.log", std::process::id()));
        std::fs::write(&path, b"old event\n".repeat(MAX_BYTES as usize / 10)).unwrap();
        append_event(&path, b"recent\n").unwrap();
        append_event(&path, b"exit\n").unwrap();
        let log = std::fs::read_to_string(&path).unwrap();
        assert!(log.len() <= MAX_BYTES as usize);
        assert!(log.starts_with("old event\n"));
        assert!(log.ends_with("recent\nexit\n"));
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn log_suppresses_unchanged_state_and_caps_disk_use() {
        let path =
            std::env::temp_dir().join(format!("hicodex-diagnostic-{}.log", std::process::id()));
        let mut log = Log {
            path: path.clone(),
            last: [None; 4],
        };
        std::fs::write(&path, vec![b'x'; MAX_BYTES as usize]).unwrap();
        log.record(Event::Render, 0).unwrap();
        let length = std::fs::metadata(&path).unwrap().len();
        assert!(length < 100);
        for _ in 0..100 {
            log.record(Event::Render, 0).unwrap();
        }
        assert_eq!(std::fs::metadata(&path).unwrap().len(), length);
        for code in 1..3000 {
            log.record(Event::Render, code).unwrap();
        }
        assert!(std::fs::metadata(&path).unwrap().len() <= MAX_BYTES);
        std::fs::remove_file(path).unwrap();
    }
}
