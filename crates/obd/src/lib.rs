//! Emulated OBD-II ECU for ISO 15765-4 (OBD-II over CAN).
//!
//! The gateway answers as a single ECU with the standard addressing:
//!
//! * requests: functional 0x7DF or physical 0x7E0, 11-bit, 500 kbit/s
//! * responses: 0x7E8
//!
//! Sans-io: [`server::Server::handle`] maps a received ISO-TP payload to a
//! response payload; [`isotp`] segments payloads into CAN frames. The
//! firmware moves frames between this crate and the TWAI peripheral.

#![no_std]
#![deny(unsafe_code)]

pub mod isotp;
pub mod pid;
pub mod server;

/// 11-bit CAN IDs for ISO 15765-4 diagnostics.
pub mod ids {
    /// Functional (broadcast) request ID scanners use first.
    pub const OBD_FUNCTIONAL: u16 = 0x7DF;
    /// Physical request ID of ECU #1 (us).
    pub const OBD_PHYSICAL_REQ: u16 = 0x7E0;
    /// Our response ID (ECU #1).
    pub const OBD_RESPONSE: u16 = 0x7E8;
}

/// CAN payload padding byte. ISO 15765-4 requires all frames padded to 8
/// bytes; the fill value is unspecified.
///
/// TUNE: 0x00 here; some tools are said to prefer 0xAA/0x55. Irrelevant to
/// compliant parsers, trivial to change if the WingMan proves picky.
pub const PADDING: u8 = 0x00;
