//! ISO 14230-2 timing parameters, expressed in milliseconds.
//!
//! All values here drive the firmware's delays; none are used inside this
//! crate. They are grouped here so every timing TUNE knob lives in one place.

/// K-Line baud rate. SDS is fixed at 10,400 baud, 8N1.
pub const BAUD: u32 = 10_400;

/// Fast init: bus idle time required before the wake-up pattern (W5).
pub const FAST_INIT_IDLE_MS: u64 = 300;
/// Fast init: K-Line driven low for this long (TiniL, spec 25 ±1 ms).
pub const FAST_INIT_LOW_MS: u64 = 25;
/// Fast init: K-Line released high for this long (TiniH, spec 25 ±1 ms)
/// before StartCommunication is transmitted.
pub const FAST_INIT_HIGH_MS: u64 = 25;

/// P2: max time between our request and the ECU's response.
/// Spec default max is 50 ms; SDS ECUs are sometimes slower on the big
/// sensor block, so the firmware should use this as its response timeout.
///
/// TUNE: raise if the logger shows responses arriving but being discarded.
pub const RESPONSE_TIMEOUT_MS: u64 = 300;

/// P3: min time between end of ECU response and our next request.
/// Spec minimum is 55 ms.
pub const INTER_REQUEST_GAP_MS: u64 = 60;

/// How often the poller refreshes the full sensor block.
/// One request/response cycle is ≈60–80 ms at 10.4 kbaud, so 100 ms gives
/// ~10 Hz with margin.
///
/// TUNE: lower towards 80 ms for snappier data, raise if the ECU starts
/// answering with BusyRepeatRequest (NRC 0x21).
pub const POLL_INTERVAL_MS: u64 = 100;

/// The KWP session dies if the ECU hears nothing for P3max (5000 ms).
/// Continuous polling keeps it alive implicitly; this is the fallback
/// TesterPresent interval used when polling is paused.
pub const TESTER_PRESENT_INTERVAL_MS: u64 = 1_500;

/// How often the poller asks for DTCs (they change rarely).
pub const DTC_POLL_INTERVAL_MS: u64 = 5_000;

/// Back-off before re-attempting fast init after a failed / dropped session.
pub const REINIT_BACKOFF_MS: u64 = 2_000;
