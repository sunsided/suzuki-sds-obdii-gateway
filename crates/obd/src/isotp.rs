//! Minimal ISO-TP (ISO 15765-2) — exactly the subset OBD-II needs.
//!
//! * RX: OBD requests are always Single Frames (≤7 bytes payload).
//! * TX: responses are Single Frames when they fit, otherwise
//!   FirstFrame + ConsecutiveFrames gated by one FlowControl from the tester
//!   (only VIN and >2-DTC mode-03 responses ever need this).
//!
//! No support for: extended addressing, CAN-FD, RX of multi-frame requests,
//! multiple in-flight transfers. None of that occurs in OBD-II scan traffic.

use crate::PADDING;

/// Largest response payload we ever produce: mode 09 VIN =
/// 3 header bytes + 17 VIN chars = 20 bytes; mode 03 with 16 DTCs = 34.
pub const MAX_TP_PAYLOAD: usize = 64;

pub const PCI_SINGLE: u8 = 0x0;
pub const PCI_FIRST: u8 = 0x1;
pub const PCI_CONSECUTIVE: u8 = 0x2;
pub const PCI_FLOW_CONTROL: u8 = 0x3;

/// Decoded FlowControl frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowControl {
    pub flag: FcFlag,
    pub block_size: u8,
    /// Minimum separation time between consecutive frames, in milliseconds.
    /// (0xF1..0xF9 "100–900 µs" values are rounded up to 1 ms — more than
    /// spec-compliant, and the WingMan won't care.)
    pub st_min_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FcFlag {
    ContinueToSend,
    Wait,
    Overflow,
}

/// Parse a received CAN frame as a Single Frame request payload.
/// Returns the contained payload, or `None` if it is not a valid SF.
pub fn parse_single_frame(frame: &[u8]) -> Option<&[u8]> {
    let pci = *frame.first()?;
    if pci >> 4 != PCI_SINGLE {
        return None;
    }
    let len = (pci & 0x0F) as usize;
    if len == 0 || len > 7 || frame.len() < 1 + len {
        return None;
    }
    Some(&frame[1..1 + len])
}

/// Parse a received CAN frame as a FlowControl.
pub fn parse_flow_control(frame: &[u8]) -> Option<FlowControl> {
    let pci = *frame.first()?;
    if pci >> 4 != PCI_FLOW_CONTROL {
        return None;
    }
    let flag = match pci & 0x0F {
        0 => FcFlag::ContinueToSend,
        1 => FcFlag::Wait,
        2 => FcFlag::Overflow,
        _ => return None,
    };
    let block_size = *frame.get(1)?;
    let st_raw = *frame.get(2)?;
    let st_min_ms = match st_raw {
        0x00..=0x7F => st_raw as u32,
        0xF1..=0xF9 => 1, // 100–900 µs → round up to 1 ms
        _ => 0x7F,        // reserved → be conservative
    };
    Some(FlowControl {
        flag,
        block_size,
        st_min_ms,
    })
}

/// One 8-byte, padded CAN data payload.
pub type CanData = [u8; 8];

/// Outbound transfer: segments a payload into padded CAN frames.
///
/// Usage: call [`Tx::new`], send [`Tx::first`]. If `is_multi_frame()`,
/// wait for a FlowControl (ContinueToSend), then loop over [`Tx::next_cf`]
/// honouring `block_size`/`st_min_ms` (see firmware obd_server task).
pub struct Tx {
    buf: [u8; MAX_TP_PAYLOAD],
    len: usize,
    /// Byte offset of the next chunk to send in a CF.
    sent: usize,
    /// Sequence number of the next ConsecutiveFrame (starts at 1).
    seq: u8,
}

impl Tx {
    /// `None` if the payload exceeds MAX_TP_PAYLOAD (a bug, not a runtime
    /// condition — all our payloads are statically small).
    pub fn new(payload: &[u8]) -> Option<Tx> {
        if payload.len() > MAX_TP_PAYLOAD || payload.is_empty() {
            return None;
        }
        let mut buf = [0u8; MAX_TP_PAYLOAD];
        buf[..payload.len()].copy_from_slice(payload);
        Some(Tx {
            buf,
            len: payload.len(),
            sent: 0,
            seq: 1,
        })
    }

    pub fn is_multi_frame(&self) -> bool {
        self.len > 7
    }

    /// The SingleFrame (payload ≤7) or FirstFrame (payload >7).
    pub fn first(&mut self) -> CanData {
        let mut out = [PADDING; 8];
        if !self.is_multi_frame() {
            out[0] = (PCI_SINGLE << 4) | self.len as u8;
            out[1..1 + self.len].copy_from_slice(&self.buf[..self.len]);
            self.sent = self.len;
        } else {
            out[0] = (PCI_FIRST << 4) | ((self.len >> 8) as u8 & 0x0F);
            out[1] = self.len as u8;
            out[2..8].copy_from_slice(&self.buf[..6]);
            self.sent = 6;
        }
        out
    }

    /// Next ConsecutiveFrame, or `None` when the transfer is complete.
    pub fn next_cf(&mut self) -> Option<CanData> {
        if self.sent >= self.len {
            return None;
        }
        let mut out = [PADDING; 8];
        out[0] = (PCI_CONSECUTIVE << 4) | (self.seq & 0x0F);
        let n = (self.len - self.sent).min(7);
        out[1..1 + n].copy_from_slice(&self.buf[self.sent..self.sent + n]);
        self.sent += n;
        self.seq = (self.seq + 1) & 0x0F;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sf_roundtrip() {
        let mut tx = Tx::new(&[0x41, 0x0C, 0x17, 0x70]).unwrap();
        assert!(!tx.is_multi_frame());
        let f = tx.first();
        assert_eq!(&f[..5], &[0x04, 0x41, 0x0C, 0x17, 0x70]);
        assert_eq!(&f[5..], &[PADDING; 3]);
        assert!(tx.next_cf().is_none());
        assert_eq!(parse_single_frame(&f).unwrap(), &[0x41, 0x0C, 0x17, 0x70]);
    }

    #[test]
    fn vin_multiframe_segmentation() {
        // 0x49 0x02 0x01 + 17-char VIN = 20 bytes.
        let mut payload = [0u8; 20];
        payload[..3].copy_from_slice(&[0x49, 0x02, 0x01]);
        payload[3..].copy_from_slice(b"JS1C7331100100001");
        let mut tx = Tx::new(&payload).unwrap();
        assert!(tx.is_multi_frame());

        let ff = tx.first();
        assert_eq!(ff[0], 0x10); // FF, len 20 → high nibble 0
        assert_eq!(ff[1], 20);
        assert_eq!(&ff[2..8], &payload[..6]);

        let cf1 = tx.next_cf().unwrap();
        assert_eq!(cf1[0], 0x21);
        assert_eq!(&cf1[1..8], &payload[6..13]);

        let cf2 = tx.next_cf().unwrap();
        assert_eq!(cf2[0], 0x22);
        assert_eq!(&cf2[1..8], &payload[13..20]);

        assert!(tx.next_cf().is_none());
    }

    #[test]
    fn flow_control_parsing() {
        let fc = parse_flow_control(&[0x30, 0x00, 0x00, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(fc.flag, FcFlag::ContinueToSend);
        assert_eq!(fc.block_size, 0);
        assert_eq!(fc.st_min_ms, 0);

        let fc = parse_flow_control(&[0x31, 0x04, 0x14, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(fc.flag, FcFlag::Wait);
        assert_eq!(fc.st_min_ms, 20);

        let fc = parse_flow_control(&[0x30, 0x00, 0xF3, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(fc.st_min_ms, 1);

        assert!(parse_flow_control(&[0x21, 0, 0, 0, 0, 0, 0, 0]).is_none());
    }

    #[test]
    fn sf_rejects_garbage() {
        assert!(parse_single_frame(&[0x10, 0x08]).is_none()); // FF, not SF
        assert!(parse_single_frame(&[0x00]).is_none()); // len 0
        assert!(parse_single_frame(&[0x08, 1, 2, 3, 4, 5, 6, 7]).is_none()); // len 8 > 7
    }
}
