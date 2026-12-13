//! KWP2000 services as used by Suzuki SDS.
//!
//! Each service is a [`Command`]: its opcode is the service ID, its
//! parameters are the bytes that follow. [`Requests`] frames them.

use hardware_commands::{Command, Parameters, Query, ToBits};

use crate::dtc::DtcList;
use crate::frame::{encode, FrameError, HeaderMode, MAX_FRAME, MAX_PAYLOAD};
use crate::{ECU_ADDR, TESTER_ADDR};

/// Service ID of a negative response: `7F <request SID> <nrc>`.
pub const SID_NEGATIVE_RESPONSE: u8 = 0x7F;

/// Positive responses are `SID + 0x40`.
pub const POSITIVE_OFFSET: u8 = 0x40;

/// Local identifier of the "all sensors" data block.
///
/// TUNE: 0x08 is the community-documented SDS live-data block across Suzuki
/// EFI bikes. If it gets a negative response (0x7F 0x21 ..),
/// sweep LIDs 0x00..=0x10 with the logger and inspect what comes back.
pub const LID_ALL_SENSORS: u8 = 0x08;

/// KWP2000 negative response codes we care about.
pub mod nrc {
    /// ECU is busy; the request was dropped and must be sent again.
    pub const BUSY_REPEAT_REQUEST: u8 = 0x21;
    /// A previously started routine is still running.
    pub const ROUTINE_NOT_COMPLETE: u8 = 0x23;
    /// Request accepted; the real response follows later, unprompted.
    pub const RESPONSE_PENDING: u8 = 0x78;
}

/// startCommunication: opens the session right after the fast-init pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartCommunication;

impl Command for StartCommunication {
    type Opcode = u8;
    const OPCODE: u8 = 0x81;
}

impl ToBits for StartCommunication {
    type Target = [u8; 0];

    fn to_bits(&self) -> [u8; 0] {
        []
    }
}

/// readDataByLocalIdentifier: read one data block.
///
/// Not a [`Query`]: decoding the sensor block takes an
/// [`SdsLayout`](crate::SdsLayout), which is only known to the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadDataByLocalId {
    /// Local identifier of the block, e.g. [`LID_ALL_SENSORS`].
    pub lid: u8,
}

impl Command for ReadDataByLocalId {
    type Opcode = u8;
    const OPCODE: u8 = 0x21;
}

impl ToBits for ReadDataByLocalId {
    type Target = [u8; 1];

    fn to_bits(&self) -> [u8; 1] {
        [self.lid]
    }
}

/// readDiagnosticTroubleCodesByStatus for all stored codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadDtcsByStatus;

impl Command for ReadDtcsByStatus {
    type Opcode = u8;
    const OPCODE: u8 = 0x18;
}

impl ToBits for ReadDtcsByStatus {
    type Target = [u8; 3];

    /// TUNE: parameters are `[status, groupHigh, groupLow]`. `0x00 FF 00` =
    /// "all identified DTCs, group all" is a common KWP idiom, but Suzuki
    /// tools have been captured using plain `0x00 00 00` too. If the ECU
    /// rejects one form, try the other (`group = 0x0000`).
    fn to_bits(&self) -> [u8; 3] {
        [0x00, 0xFF, 0x00]
    }
}

impl Query for ReadDtcsByStatus {
    type Raw = [u8];
    type Response = DtcList;
}

/// clearDiagnosticInformation for the full DTC group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearDiagnosticInformation;

impl Command for ClearDiagnosticInformation {
    type Opcode = u8;
    const OPCODE: u8 = 0x14;
}

impl ToBits for ClearDiagnosticInformation {
    type Target = [u8; 2];

    fn to_bits(&self) -> [u8; 2] {
        [0xFF, 0x00]
    }
}

/// Frames service requests for the standard SDS addresses.
pub struct Requests {
    /// Header form of every request except startCommunication.
    pub mode: HeaderMode,
}

impl Default for Requests {
    fn default() -> Self {
        Self {
            // TUNE: header form for *data* requests. Captures show
            // StartCommunication using length-in-format and data requests
            // using an explicit length byte, which is what we do.
            mode: HeaderMode::LengthByte,
        }
    }
}

impl Requests {
    /// `81 12 F1 81 05` — sent right after the fast-init wake-up pattern.
    /// Always uses length-in-format to match SDS captures exactly.
    ///
    /// # Errors
    ///
    /// [`FrameError::BufferTooSmall`] if `out` cannot hold the frame.
    pub fn start_communication<'a>(&self, out: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        frame_command(HeaderMode::LengthInFormat, &StartCommunication, out)
    }

    /// Frame any other service request into `out`, returning the used part.
    ///
    /// # Errors
    ///
    /// [`FrameError::TooLong`] if opcode and parameters exceed
    /// [`MAX_PAYLOAD`], [`FrameError::BufferTooSmall`] if `out` cannot hold
    /// the frame.
    pub fn encode<'a, C>(&self, command: &C, out: &'a mut [u8]) -> Result<&'a [u8], FrameError>
    where
        C: Command<Opcode = u8> + Parameters,
    {
        frame_command(self.mode, command, out)
    }
}

/// Frame `command` as opcode plus parameters, addressed to the ECU.
fn frame_command<'a, C>(
    mode: HeaderMode,
    command: &C,
    out: &'a mut [u8],
) -> Result<&'a [u8], FrameError>
where
    C: Command<Opcode = u8> + Parameters,
{
    let mut payload = [0u8; MAX_PAYLOAD];
    payload[0] = C::OPCODE;
    let len = command
        .encode(&mut payload[1..])
        .map_err(|_| FrameError::TooLong)?;

    encode(mode, ECU_ADDR, TESTER_ADDR, &payload[..=len], out)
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
            r.encode(
                &ReadDataByLocalId {
                    lid: LID_ALL_SENSORS
                },
                &mut buf
            )
            .unwrap(),
            &[0x80, 0x12, 0xF1, 0x02, 0x21, 0x08, 0xAE]
        );
    }

    /// Parameters follow the service ID in order.
    #[test]
    fn dtc_requests_carry_their_parameters() {
        let r = Requests::default();
        let mut buf: RequestBuf = [0; MAX_FRAME];
        let f = r.encode(&ReadDtcsByStatus, &mut buf).unwrap();
        assert_eq!(&f[3..8], &[0x04, 0x18, 0x00, 0xFF, 0x00]);
        let f = r.encode(&ClearDiagnosticInformation, &mut buf).unwrap();
        assert_eq!(&f[3..7], &[0x03, 0x14, 0xFF, 0x00]);
    }
}
