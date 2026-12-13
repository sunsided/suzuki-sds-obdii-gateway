//! Shared state between the SDS poller, the OBD server and the console.

use core::ops::Range;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant};
use portable_atomic::{AtomicBool, AtomicU32, Ordering};
use sds::dtc::DtcList;
use sds::timing::SNAPSHOT_MAX_AGE_MS;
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
///
/// Every frame gets a running number, so a reader that releases the lock
/// between entries neither skips nor repeats any.
pub struct FrameLog {
    /// Frame number `n` lives at index `n % FRAME_LOG_ENTRIES`.
    entries: [Option<LogEntry>; FRAME_LOG_ENTRIES],
    /// Frames logged since boot, i.e. the number of the next frame.
    total: usize,
}

impl FrameLog {
    /// An empty log.
    pub const fn new() -> Self {
        Self {
            entries: [None; FRAME_LOG_ENTRIES],
            total: 0,
        }
    }

    /// Append a frame, overwriting the oldest one when full.
    pub fn push(&mut self, at_ms: u32, dir: Dir, bytes: &[u8]) {
        let mut data = [0u8; 64];
        let n = bytes.len().min(64);
        data[..n].copy_from_slice(&bytes[..n]);

        self.entries[self.total % FRAME_LOG_ENTRIES] = Some(LogEntry {
            at_ms,
            dir,
            len: bytes.len().min(255) as u8,
            data,
        });
        self.total += 1;
    }

    /// Numbers of the frames currently held, oldest first.
    pub fn held(&self) -> Range<usize> {
        self.total.saturating_sub(FRAME_LOG_ENTRIES)..self.total
    }

    /// Frame number `n`, or `None` if it is already overwritten.
    pub fn get(&self, n: usize) -> Option<&LogEntry> {
        if !self.held().contains(&n) {
            return None;
        }

        self.entries[n % FRAME_LOG_ENTRIES].as_ref()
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
    /// Latest snapshot and when it was read from the ECU.
    snapshot: Mutex<CriticalSectionRawMutex, (SensorSnapshot, Instant)>,
    /// Stored DTCs, `None` until the ECU has reported them in this session.
    dtcs: Mutex<CriticalSectionRawMutex, Option<DtcList>>,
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
            snapshot: Mutex::new((
                SensorSnapshot {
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
                },
                Instant::MIN,
            )),
            dtcs: Mutex::new(None),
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

    /// Publish a snapshot just read from the ECU.
    pub async fn set_snapshot(&self, s: SensorSnapshot) {
        *self.snapshot.lock().await = (s, Instant::now());
    }

    /// The latest snapshot. Its `valid` flag is cleared once it is older than
    /// [`SNAPSHOT_MAX_AGE_MS`], so an ECU that only answers "busy" cannot
    /// freeze the reported values.
    pub async fn snapshot(&self) -> SensorSnapshot {
        let (mut snapshot, read_at) = *self.snapshot.lock().await;
        snapshot.valid &= read_at.elapsed() <= Duration::from_millis(SNAPSHOT_MAX_AGE_MS);

        snapshot
    }

    /// Publish the DTC list just read from the ECU.
    pub async fn set_dtcs(&self, d: DtcList) {
        *self.dtcs.lock().await = Some(d);
    }

    /// Stored DTCs, or `None` while they are unknown.
    pub async fn dtcs(&self) -> Option<DtcList> {
        *self.dtcs.lock().await
    }

    pub fn set_link(&self, up: bool) {
        self.link_up.store(up, Ordering::Relaxed);
    }

    pub fn link_up(&self) -> bool {
        self.link_up.load(Ordering::Relaxed)
    }

    /// Forget everything tied to the ECU session (session drop / ignition
    /// off), including a clear request that can no longer be served.
    pub async fn invalidate(&self) {
        self.set_link(false);
        self.snapshot.lock().await.0.valid = false;
        *self.dtcs.lock().await = None;
        self.clear_dtcs.reset();
    }
}
