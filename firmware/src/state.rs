//! Shared state between the SDS poller, the OBD server and the console.

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;
use portable_atomic::{AtomicBool, AtomicU32, Ordering};
use sds::dtc::DtcList;
use sds::SensorSnapshot;

use crate::config::FRAME_LOG_ENTRIES;

/// Direction tag for logged raw frames.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Tx,
    Rx,
}

/// One logged raw K-Line frame (truncated to 64 bytes — enough for the
/// sensor block; the length field keeps the true size).
#[derive(Clone, Copy)]
pub struct LogEntry {
    pub at_ms: u32,
    pub dir: Dir,
    pub len: u8,
    pub data: [u8; 64],
}

/// Fixed-size ring buffer of raw frames for the console / offline decoding.
pub struct FrameLog {
    entries: [Option<LogEntry>; FRAME_LOG_ENTRIES],
    next: usize,
}

impl FrameLog {
    pub const fn new() -> Self {
        Self {
            entries: [None; FRAME_LOG_ENTRIES],
            next: 0,
        }
    }

    pub fn push(&mut self, at_ms: u32, dir: Dir, bytes: &[u8]) {
        let mut data = [0u8; 64];
        let n = bytes.len().min(64);
        data[..n].copy_from_slice(&bytes[..n]);
        self.entries[self.next] = Some(LogEntry {
            at_ms,
            dir,
            len: bytes.len().min(255) as u8,
            data,
        });
        self.next = (self.next + 1) % FRAME_LOG_ENTRIES;
    }

    /// Iterate oldest → newest.
    pub fn iter(&self) -> impl Iterator<Item = &LogEntry> {
        let (tail, head) = self.entries.split_at(self.next);
        head.iter().chain(tail.iter()).filter_map(|e| e.as_ref())
    }
}

#[derive(Default)]
pub struct Stats {
    pub sds_polls_ok: AtomicU32,
    pub sds_errors: AtomicU32,
    pub sds_reinits: AtomicU32,
    pub obd_requests: AtomicU32,
    pub obd_responses: AtomicU32,
}

/// Everything shared between tasks. One static instance, see main.rs.
pub struct SharedState {
    snapshot: Mutex<CriticalSectionRawMutex, SensorSnapshot>,
    dtcs: Mutex<CriticalSectionRawMutex, DtcList>,
    pub frame_log: Mutex<CriticalSectionRawMutex, FrameLog>,
    /// K-Line session alive?
    link_up: AtomicBool,
    /// OBD mode 04 received → poller should clear DTCs on the K-Line.
    pub clear_dtcs: Signal<CriticalSectionRawMutex, ()>,
    pub stats: Stats,
}

impl SharedState {
    pub const fn new() -> Self {
        Self {
            snapshot: Mutex::new(SensorSnapshot {
                valid: false,
                rpm: 0,
                tps_pct: 0,
                ect_c: 0,
                iat_c: 0,
                iap_kpa: 0,
                baro_kpa: 0,
                batt_mv: 0,
                speed_kmh: 0,
                gear: 0,
            }),
            dtcs: Mutex::new(DtcList {
                dtcs: [None; sds::dtc::MAX_DTCS],
                count: 0,
            }),
            frame_log: Mutex::new(FrameLog::new()),
            link_up: AtomicBool::new(false),
            clear_dtcs: Signal::new(),
            stats: Stats {
                sds_polls_ok: AtomicU32::new(0),
                sds_errors: AtomicU32::new(0),
                sds_reinits: AtomicU32::new(0),
                obd_requests: AtomicU32::new(0),
                obd_responses: AtomicU32::new(0),
            },
        }
    }

    pub async fn set_snapshot(&self, s: SensorSnapshot) {
        *self.snapshot.lock().await = s;
    }

    pub async fn snapshot(&self) -> SensorSnapshot {
        *self.snapshot.lock().await
    }

    pub async fn set_dtcs(&self, d: DtcList) {
        *self.dtcs.lock().await = d;
    }

    pub async fn dtcs(&self) -> DtcList {
        *self.dtcs.lock().await
    }

    pub fn set_link(&self, up: bool) {
        self.link_up.store(up, Ordering::Relaxed);
    }

    pub fn link_up(&self) -> bool {
        self.link_up.load(Ordering::Relaxed)
    }

    /// Invalidate live data (session drop / ignition off).
    pub async fn invalidate(&self) {
        self.set_link(false);
        let mut s = self.snapshot.lock().await;
        s.valid = false;
    }
}
