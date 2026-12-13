//! The OBD-II request handler: ISO-TP payload in → response payload out.

use crate::isotp::MAX_TP_PAYLOAD;
use crate::pid;
use sds::dtc::DtcList;
use sds::SensorSnapshot;

pub const MODE_LIVE_DATA: u8 = 0x01;
pub const MODE_STORED_DTCS: u8 = 0x03;
pub const MODE_CLEAR_DTCS: u8 = 0x04;
pub const MODE_PENDING_DTCS: u8 = 0x07;
pub const MODE_VEHICLE_INFO: u8 = 0x09;

pub const NRC_SERVICE_NOT_SUPPORTED: u8 = 0x11;
/// The ECU cannot do this right now, e.g. because the K-Line is down.
pub const NRC_CONDITIONS_NOT_CORRECT: u8 = 0x22;

/// ISO 15765-4 limit, and all that fits a Single Frame next to the mode byte.
const MAX_PIDS_PER_REQUEST: usize = 6;

/// Fallback VIN if none was read from the ECU / configured.
/// 17 chars, structurally valid, obviously synthetic ("0"-serial).
///
/// TUNE: replace with the bike's real VIN in firmware config, or wire up
/// SDS VIN readout if the M1 LID sweep finds one. The M2 sniff shows whether
/// the WingMan checks the VIN at all.
pub const DEFAULT_VIN: &[u8; 17] = b"JS1C7331100000000";

/// A response to hand to the ISO-TP TX path, or an action for the caller.
pub enum Outcome {
    /// No response (correct for unsupported PIDs on functional requests).
    Silence,
    /// Respond with this ISO-TP payload.
    Respond(Response),
    /// Respond AND ask the firmware to clear DTCs on the K-Line side.
    ClearDtcs(Response),
}

/// Fixed-buffer response payload.
pub struct Response {
    buf: [u8; MAX_TP_PAYLOAD],
    len: usize,
}

impl Response {
    fn new() -> Self {
        Self {
            buf: [0; MAX_TP_PAYLOAD],
            len: 0,
        }
    }
    /// Negative response `7F <mode> <nrc>`.
    fn negative(mode: u8, nrc: u8) -> Self {
        let mut r = Self::new();
        r.extend(&[0x7F, mode, nrc]);
        r
    }
    fn push(&mut self, b: u8) {
        self.buf[self.len] = b;
        self.len += 1;
    }
    fn extend(&mut self, s: &[u8]) {
        self.buf[self.len..self.len + s.len()].copy_from_slice(s);
        self.len += s.len();
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

/// Everything the server needs to answer requests. The firmware refreshes
/// this from the SDS poller's shared state before each dispatch.
pub struct Inputs<'a> {
    pub snapshot: &'a SensorSnapshot,
    /// `None` until the ECU has reported its stored DTCs.
    pub dtcs: Option<&'a DtcList>,
    pub vin: &'a [u8; 17],
}

/// Dispatch one received request payload.
pub fn handle(request: &[u8], inputs: &Inputs<'_>) -> Outcome {
    let Some(&mode) = request.first() else {
        return Outcome::Silence;
    };
    match mode {
        MODE_LIVE_DATA => live_data(&request[1..], inputs),
        MODE_STORED_DTCS => stored_dtcs(inputs),
        // Never promise a clear that cannot reach the ECU.
        MODE_CLEAR_DTCS if !inputs.snapshot.valid => {
            Outcome::Respond(Response::negative(mode, NRC_CONDITIONS_NOT_CORRECT))
        }
        MODE_CLEAR_DTCS => {
            let mut r = Response::new();
            r.push(0x44);
            Outcome::ClearDtcs(r)
        }
        MODE_PENDING_DTCS => {
            // SDS gives us no stored/pending distinction; report none pending.
            let mut r = Response::new();
            r.push(0x47);
            r.push(0);
            Outcome::Respond(r)
        }
        MODE_VEHICLE_INFO => {
            let Some(&info) = request.get(1) else {
                return Outcome::Silence;
            };
            match info {
                0x00 => {
                    // Supported info types: only 0x02 (VIN) → bit 31.
                    let mut r = Response::new();
                    r.extend(&[0x49, 0x00]);
                    r.extend(&(1u32 << 31).to_be_bytes());
                    Outcome::Respond(r)
                }
                0x02 => {
                    let mut r = Response::new();
                    r.extend(&[0x49, 0x02, 0x01]);
                    r.extend(inputs.vin);
                    Outcome::Respond(r)
                }
                _ => Outcome::Silence,
            }
        }
        // Unknown mode on a physical request should get a negative response;
        // on functional requests silence is fine. We can't see the CAN ID
        // here, so the firmware passes physically-addressed requests through
        // `handle_physical` below.
        _ => Outcome::Silence,
    }
}

/// Mode 01: answer every supported PID of the request in one response.
fn live_data(pids: &[u8], inputs: &Inputs<'_>) -> Outcome {
    let dtc_count = inputs.dtcs.map(|d| d.count as u8);
    let mut r = Response::new();
    r.push(0x41);

    for &pid in pids.iter().take(MAX_PIDS_PER_REQUEST) {
        // While the K-Line session is down we still answer the
        // supported-PID bitmaps (so the WingMan can enumerate us) but
        // stay silent on data PIDs rather than reporting zeros as truth.
        let is_bitmap = pid % 0x20 == 0;
        if !inputs.snapshot.valid && !is_bitmap {
            continue;
        }

        if let Some(data) = pid::encode(pid, inputs.snapshot, dtc_count) {
            r.push(pid);
            r.extend(data.as_slice());
        }
    }

    if r.len > 1 {
        Outcome::Respond(r)
    } else {
        Outcome::Silence
    }
}

/// Mode 03: list the stored DTCs, or stay silent while they are unknown.
fn stored_dtcs(inputs: &Inputs<'_>) -> Outcome {
    let Some(dtcs) = inputs.dtcs else {
        return Outcome::Silence;
    };

    let mut r = Response::new();
    r.push(0x43);
    r.push(dtcs.count as u8);
    for d in dtcs.iter() {
        r.extend(&d.code.to_be_bytes());
    }

    Outcome::Respond(r)
}

/// Like [`handle`], but for physically-addressed (0x7E0) requests where
/// a service we cannot serve must produce a negative response instead of
/// silence.
pub fn handle_physical(request: &[u8], inputs: &Inputs<'_>) -> Outcome {
    let outcome = handle(request, inputs);
    let (Outcome::Silence, Some(&mode)) = (&outcome, request.first()) else {
        return outcome;
    };

    match mode {
        MODE_LIVE_DATA | MODE_VEHICLE_INFO => Outcome::Silence, // unsupported PID: stay silent
        MODE_STORED_DTCS => Outcome::Respond(Response::negative(mode, NRC_CONDITIONS_NOT_CORRECT)),
        _ => Outcome::Respond(Response::negative(mode, NRC_SERVICE_NOT_SUPPORTED)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sds::dtc::{Dtc, DtcList};

    fn snapshot() -> SensorSnapshot {
        SensorSnapshot {
            valid: true,
            rpm: 3000,
            speed_kmh: 100,
            ect_c: 85,
            iat_c: 30,
            iap_kpa: 95,
            baro_kpa: 100,
            batt_mv: 13_900,
            tps_pct: 20,
            gear: 5,
        }
    }

    fn dtcs(codes: &[u16]) -> DtcList {
        let mut l = DtcList::default();
        for &c in codes {
            l.dtcs[l.count] = Some(Dtc {
                code: c,
                status: 0xE0,
            });
            l.count += 1;
        }
        l
    }

    fn respond(out: Outcome) -> Response {
        match out {
            Outcome::Respond(r) => r,
            _ => panic!("expected Respond"),
        }
    }

    #[test]
    fn mode01_rpm() {
        let s = snapshot();
        let d = dtcs(&[]);
        let vin = *DEFAULT_VIN;
        let r = respond(handle(
            &[0x01, 0x0C],
            &Inputs {
                snapshot: &s,
                dtcs: Some(&d),
                vin: &vin,
            },
        ));
        // 3000 rpm * 4 = 12000 = 0x2EE0.
        assert_eq!(r.as_slice(), &[0x41, 0x0C, 0x2E, 0xE0]);
    }

    #[test]
    fn mode01_invalid_snapshot_serves_bitmaps_only() {
        let s = SensorSnapshot::default(); // valid = false
        let d = dtcs(&[]);
        let vin = *DEFAULT_VIN;
        let inputs = Inputs {
            snapshot: &s,
            dtcs: Some(&d),
            vin: &vin,
        };
        assert!(matches!(handle(&[0x01, 0x0C], &inputs), Outcome::Silence));
        assert!(matches!(
            handle(&[0x01, 0x00], &inputs),
            Outcome::Respond(_)
        ));
    }

    #[test]
    fn mode03_lists_dtcs() {
        let s = snapshot();
        let d = dtcs(&[0x0113, 0x0201]);
        let vin = *DEFAULT_VIN;
        let r = respond(handle(
            &[0x03],
            &Inputs {
                snapshot: &s,
                dtcs: Some(&d),
                vin: &vin,
            },
        ));
        assert_eq!(r.as_slice(), &[0x43, 0x02, 0x01, 0x13, 0x02, 0x01]);
    }

    #[test]
    fn mode01_pid01_reports_mil_and_count() {
        let s = snapshot();
        let d = dtcs(&[0x0113]);
        let vin = *DEFAULT_VIN;
        let r = respond(handle(
            &[0x01, 0x01],
            &Inputs {
                snapshot: &s,
                dtcs: Some(&d),
                vin: &vin,
            },
        ));
        assert_eq!(r.as_slice()[0..3], [0x41, 0x01, 0x81]);
    }

    #[test]
    fn mode04_requests_clear() {
        let s = snapshot();
        let d = dtcs(&[0x0113]);
        let vin = *DEFAULT_VIN;
        match handle(
            &[0x04],
            &Inputs {
                snapshot: &s,
                dtcs: Some(&d),
                vin: &vin,
            },
        ) {
            Outcome::ClearDtcs(r) => assert_eq!(r.as_slice(), &[0x44]),
            _ => panic!("expected ClearDtcs"),
        }
    }

    #[test]
    fn mode09_vin() {
        let s = snapshot();
        let d = dtcs(&[]);
        let vin = *b"JS1C7331100123456";
        let r = respond(handle(
            &[0x09, 0x02],
            &Inputs {
                snapshot: &s,
                dtcs: Some(&d),
                vin: &vin,
            },
        ));
        assert_eq!(&r.as_slice()[..3], &[0x49, 0x02, 0x01]);
        assert_eq!(&r.as_slice()[3..], b"JS1C7331100123456");
        assert_eq!(r.as_slice().len(), 20); // needs ISO-TP multiframe
    }

    #[test]
    fn unknown_mode_functional_silent_physical_nrc() {
        let s = snapshot();
        let d = dtcs(&[]);
        let vin = *DEFAULT_VIN;
        let inputs = Inputs {
            snapshot: &s,
            dtcs: Some(&d),
            vin: &vin,
        };
        assert!(matches!(
            handle(&[0x22, 0xF1, 0x90], &inputs),
            Outcome::Silence
        ));
        let r = respond(handle_physical(&[0x22, 0xF1, 0x90], &inputs));
        assert_eq!(r.as_slice(), &[0x7F, 0x22, 0x11]);
    }

    /// One request may ask for up to six PIDs; unsupported ones are skipped.
    #[test]
    fn mode01_answers_every_requested_pid() {
        let s = snapshot();
        let inputs = Inputs {
            snapshot: &s,
            dtcs: None,
            vin: DEFAULT_VIN,
        };
        let r = respond(handle(&[0x01, 0x0C, 0x0A, 0x0D, 0x05], &inputs));
        assert_eq!(
            r.as_slice(),
            &[0x41, 0x0C, 0x2E, 0xE0, 0x0D, 100, 0x05, 125]
        );
    }

    /// Without a live ECU a clear is refused and nothing is queued.
    #[test]
    fn mode04_refused_while_link_is_down() {
        let s = SensorSnapshot::default();
        let inputs = Inputs {
            snapshot: &s,
            dtcs: None,
            vin: DEFAULT_VIN,
        };
        let r = respond(handle(&[0x04], &inputs));
        assert_eq!(r.as_slice(), &[0x7F, 0x04, 0x22]);
    }

    /// Unknown DTCs must not be reported as "no faults".
    #[test]
    fn mode03_unknown_dtcs_are_not_zero_faults() {
        let s = snapshot();
        let inputs = Inputs {
            snapshot: &s,
            dtcs: None,
            vin: DEFAULT_VIN,
        };
        assert!(matches!(handle(&[0x03], &inputs), Outcome::Silence));
        assert!(matches!(handle(&[0x01, 0x01], &inputs), Outcome::Silence));
        let r = respond(handle_physical(&[0x03], &inputs));
        assert_eq!(r.as_slice(), &[0x7F, 0x03, 0x22]);
    }

    /// A known-empty list is a positive answer, physically addressed too.
    #[test]
    fn mode03_physical_reports_no_faults() {
        let s = snapshot();
        let d = dtcs(&[]);
        let inputs = Inputs {
            snapshot: &s,
            dtcs: Some(&d),
            vin: DEFAULT_VIN,
        };
        let r = respond(handle_physical(&[0x03], &inputs));
        assert_eq!(r.as_slice(), &[0x43, 0x00]);
    }
}
