//! KWP2000 service IDs and request builders as used by Suzuki SDS.

use crate::frame::{encode, FrameError, HeaderMode, MAX_FRAME};
use crate::{ECU_ADDR, TESTER_ADDR};

pub const SID_START_COMMUNICATION: u8 = 0x81;
pub const SID_STOP_COMMUNICATION: u8 = 0x82;
pub const SID_TESTER_PRESENT: u8 = 0x3E;
pub const SID_READ_DATA_BY_LOCAL_ID: u8 = 0x21;
pub const SID_READ_DTC_BY_STATUS: u8 = 0x18;
pub const SID_CLEAR_DIAG_INFORMATION: u8 = 0x14;
pub const SID_NEGATIVE_RESPONSE: u8 = 0x7F;

/// Positive responses are `SID + 0x40`.
pub const POSITIVE_OFFSET: u8 = 0x40;

/// Local identifier of the "all sensors" data block.
///
/// TUNE: 0x08 is the community-documented SDS live-data block across Suzuki
/// EFI bikes. If `read_all_sensors` gets a negative response (0x7F 0x21 ..),
/// sweep LIDs 0x00..=0x10 with the logger and inspect what comes back.
pub const LID_ALL_SENSORS: u8 = 0x08;

/// KWP2000 negative response codes we care about.
pub mod nrc {
    pub const GENERAL_REJECT: u8 = 0x10;
    pub const SERVICE_NOT_SUPPORTED: u8 = 0x11;
    pub const SUBFUNCTION_NOT_SUPPORTED: u8 = 0x12;
    pub const BUSY_REPEAT_REQUEST: u8 = 0x21;
    pub const ROUTINE_NOT_COMPLETE: u8 = 0x23;
}

/// A request builder bound to the standard SDS addresses.
pub struct Requests {
    pub mode: HeaderMode,
}

impl Default for Requests {
    fn default() -> Self {
        Self {
            // TUNE: header form for *data* requests. Captures show
            // StartCommunication using length-in-format and data requests
            // using an explicit length byte, which is what these builders do.
            mode: HeaderMode::LengthByte,
        }
    }
}

impl Requests {
    fn build<'a>(&self, payload: &[u8], out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        encode(self.mode, ECU_ADDR, TESTER_ADDR, payload, out)
    }

    /// `81 12 F1 81 05` — sent right after the fast-init wake-up pattern.
    /// Always uses length-in-format to match SDS captures exactly.
    pub fn start_communication<'a>(&self, out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        encode(
            HeaderMode::LengthInFormat,
            ECU_ADDR,
            TESTER_ADDR,
            &[SID_START_COMMUNICATION],
            out,
        )
    }

    /// `80 12 F1 02 21 08 AE` — read the full live-data block.
    pub fn read_all_sensors<'a>(&self, out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        self.build(&[SID_READ_DATA_BY_LOCAL_ID, LID_ALL_SENSORS], out)
    }

    /// Read an arbitrary local identifier (for LID sweeps during bring-up).
    pub fn read_local_id<'a>(&self, lid: u8, out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        self.build(&[SID_READ_DATA_BY_LOCAL_ID, lid], out)
    }

    /// Keep-alive. `response_required = false` sets sub-function 0x02
    /// (no response), sparing K-Line bandwidth.
    ///
    /// TUNE: some KWP implementations only accept 0x01 (response required).
    /// If the session drops after ~5 s of pure TesterPresent, switch to
    /// `response_required = true`.
    pub fn tester_present<'a>(
        &self,
        response_required: bool,
        out: &'a mut [u8],
    ) -> Result<&'a [u8], FrameError> {
        let sub = if response_required { 0x01 } else { 0x02 };
        self.build(&[SID_TESTER_PRESENT, sub], out)
    }

    /// readDiagnosticTroubleCodesByStatus.
    ///
    /// TUNE: parameters are `[status, groupHigh, groupLow]`. `0x00 FF 00` =
    /// "all identified DTCs, group all" is a common KWP idiom, but Suzuki
    /// tools have been captured using plain `0x00 00 00` too. If the ECU
    /// rejects one form, try the other (`group = 0x0000`).
    pub fn read_dtcs<'a>(&self, out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        self.build(&[SID_READ_DTC_BY_STATUS, 0x00, 0xFF, 0x00], out)
    }

    /// clearDiagnosticInformation for the full DTC group.
    pub fn clear_dtcs<'a>(&self, out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        self.build(&[SID_CLEAR_DIAG_INFORMATION, 0xFF, 0x00], out)
    }
}

/// Convenience: fixed-size buffer sized for any request this module builds.
pub type RequestBuf = [u8; MAX_FRAME];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_communication_matches_capture() {
        let r = Requests::default();
        let mut buf: RequestBuf = [0; MAX_FRAME];
        assert_eq!(
            r.start_communication(&mut buf).unwrap(),
            &[0x81, 0x12, 0xF1, 0x81, 0x05]
        );
    }

    #[test]
    fn read_all_sensors_matches_capture() {
        let r = Requests::default();
        let mut buf: RequestBuf = [0; MAX_FRAME];
        assert_eq!(
            r.read_all_sensors(&mut buf).unwrap(),
            &[0x80, 0x12, 0xF1, 0x02, 0x21, 0x08, 0xAE]
        );
    }

    #[test]
    fn tester_present_subfunctions() {
        let r = Requests::default();
        let mut buf: RequestBuf = [0; MAX_FRAME];
        let f = r.tester_present(false, &mut buf).unwrap();
        assert_eq!(&f[4..6], &[0x3E, 0x02]);
        let f = r.tester_present(true, &mut buf).unwrap();
        assert_eq!(&f[4..6], &[0x3E, 0x01]);
    }
}
