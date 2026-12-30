// Y2Linux grants the reborn holder 60 seconds. Renew even while curl or fsync blocks.
use super::{
    volumes::{card, writable},
    *,
};
use reborn_platform::client::sd_write_window;
use std::{
    sync::{Mutex, MutexGuard},
    thread,
    time::Duration,
};
static WRITER: Mutex<()> = Mutex::new(());
const ERR: &str = "Card write denied";
const ROOT: &str = "/media/internal/music";

pub(super) struct Window {
    _holder: MutexGuard<'static, ()>,
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Window {
    pub(super) fn open(expected: &str) -> Result<Self> {
        let holder = WRITER.try_lock().map_err(|_| "Card busy")?;
        if card(Path::new(ROOT), false).as_deref() != Some(expected) {
            return Err("Card changed");
        }
        sd_write_window(true).map_err(|_| ERR)?;
        let (stop, rx) = mpsc::channel();
        let mut guard = Self {
            _holder: holder,
            stop,
            worker: None,
        };
        if writable()?.as_str() != expected {
            return Err("Card changed");
        }
        let id = expected.to_owned();
        guard.worker = Some(
            thread::Builder::new()
                .spawn(move || {
                    while let Err(mpsc::RecvTimeoutError::Timeout) =
                        rx.recv_timeout(Duration::from_secs(20))
                    {
                        if card(Path::new(ROOT), false).as_ref() != Some(&id) {
                            break;
                        }
                        if sd_write_window(true).is_err() && writable().is_err() {
                            break;
                        }
                    }
                })
                .map_err(|_| ERR)?,
        );
        Ok(guard)
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = sd_write_window(false);
    }
}
