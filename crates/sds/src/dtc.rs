//! Parsing of KWP2000 readDiagnosticTroubleCodesByStatus responses.
//!
//! Positive response payload:
//!
//! ```text
//! 58 <count> [dtcHi dtcLo status] * count
//! ```
//!
//! The 2-byte DTC uses the SAE encoding also used by OBD-II mode 03: the top
//! two bits select the letter (00=P, 01=C, 10=B, 11=U), the rest are the BCD
//! digits. Suzuki's dealer tool displays "C" codes (e.g. C42) alongside the
//! P-code; the underlying bytes are standard P-codes, so they pass through to
//! OBD-II unchanged.
//!
//! TUNE: verify on the bike that the DL650 ECU really emits 3 bytes per DTC
//! (some KWP ECUs omit the status byte). Decoding copes with both by honouring
//! [`STRIDE`].

use hardware_commands::TryFromBits;

/// Bytes per DTC record in the 0x58 response. 3 = dtcHi, dtcLo, status.
///
/// TUNE: set to 2 if logged responses show no status byte.
pub const STRIDE: usize = 3;

/// Maximum DTCs we keep. The OBD mode 03 response segments fine beyond this;
/// 16 is far more than a bike ECU realistically stores.
pub const MAX_DTCS: usize = 16;

/// One stored trouble code, SAE 2-byte encoding + KWP status byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dtc {
    pub code: u16,
    pub status: u8,
}

impl Dtc {
    /// Render as the familiar "P0113"-style code.
    /// Returns (letter, four digits).
    pub fn display(&self) -> (char, [u8; 4]) {
        let letter = match self.code >> 14 {
            0 => 'P',
            1 => 'C',
            2 => 'B',
            _ => 'U',
        };
        let digits = [
            ((self.code >> 12) & 0x3) as u8,
            ((self.code >> 8) & 0xF) as u8,
            ((self.code >> 4) & 0xF) as u8,
            (self.code & 0xF) as u8,
        ];
        (letter, digits)
    }
}

/// Fixed-capacity DTC store.
#[derive(Debug, Clone, Copy, Default)]
pub struct DtcList {
    pub dtcs: [Option<Dtc>; MAX_DTCS],
    pub count: usize,
}

impl DtcList {
    pub fn iter(&self) -> impl Iterator<Item = Dtc> + '_ {
        self.dtcs.iter().take(self.count).filter_map(|d| *d)
    }
}

/// A DTC response without even the record count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingCount;

/// Decodes the part of a 0x58 response after the SID: `<count> [record]*`.
impl TryFromBits<[u8]> for DtcList {
    type Error = MissingCount;

    fn try_from_bits_ref(value: &[u8]) -> Result<Self, MissingCount> {
        let (&count, records) = value.split_first().ok_or(MissingCount)?;
        let declared = count as usize;
        let mut list = DtcList::default();
        for chunk in records
            .as_chunks::<STRIDE>()
            .0
            .iter()
            .take(declared.min(MAX_DTCS))
        {
            let code = u16::from_be_bytes([chunk[0], chunk[1]]);
            if code == 0 {
                continue; // padding / empty slot
            }
            list.dtcs[list.count] = Some(Dtc {
                code,
                status: if STRIDE >= 3 { chunk[2] } else { 0 },
            });
            list.count += 1;
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::ReadDtcsByStatus;
    use hardware_commands::Query;

    #[test]
    fn parses_two_dtcs() {
        // P0113 (IAT high) = 0x0113, C1651-ish placeholder 0x4651.
        let payload = [0x02, 0x01, 0x13, 0xE0, 0x46, 0x51, 0x20];
        let list = ReadDtcsByStatus::decode(&payload).unwrap();
        assert_eq!(list.count, 2);
        let codes: [u16; 2] = {
            let mut it = list.iter();
            [it.next().unwrap().code, it.next().unwrap().code]
        };
        assert_eq!(codes, [0x0113, 0x4651]);
    }

    #[test]
    fn empty_response() {
        let list = ReadDtcsByStatus::decode(&[0x00]).unwrap();
        assert_eq!(list.count, 0);
    }

    #[test]
    fn display_p0113() {
        let d = Dtc {
            code: 0x0113,
            status: 0,
        };
        let (letter, digits) = d.display();
        assert_eq!(letter, 'P');
        assert_eq!(digits, [0, 1, 1, 3]);
    }

    #[test]
    fn rejects_missing_count() {
        assert!(matches!(ReadDtcsByStatus::decode(&[]), Err(MissingCount)));
    }
}
