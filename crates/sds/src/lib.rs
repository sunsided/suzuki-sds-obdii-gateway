//! Suzuki SDS (Suzuki Diagnostic System) client codec.
//!
//! SDS is a KWP2000 (ISO 14230) dialect spoken over a single-wire K-Line at
//! 10,400 baud. This crate is `no_std`, allocation-free and sans-io: it only
//! encodes/decodes bytes and tracks session state. All actual UART I/O and
//! timing lives in the firmware crate.
//!
//! Verified reference frames from community captures (ECUhacking.net and the
//! Hackaday "K-line to CAN converter" project):
//!
//! ```text
//! StartCommunication request:  81 12 F1 81 05
//! ReadDataByLocalId(0x08):     80 12 F1 02 21 08 AE
//! ```
//!
//! Anything marked `TUNE:` is a best-effort default that must be verified
//! against the actual DL650XAL7 — see docs/05-tunables.md.

#![no_std]
#![deny(unsafe_code)]

pub mod data;
pub mod dtc;
pub mod frame;
pub mod services;
pub mod session;
pub mod timing;

pub use data::{SensorSnapshot, SdsLayout};
pub use frame::{Decoder, Frame, FrameError, HeaderMode, MAX_FRAME};
pub use session::{Session, SessionEvent, SessionState};

/// KWP2000 physical address of the Suzuki ECM.
///
/// TUNE: 0x12 is the widely reported SDS ECM address across Suzuki
/// motorcycles (GSX-R, SV650, DL650). Confirm on the bike: a wrong address
/// simply gets no response to fast-init.
pub const ECU_ADDR: u8 = 0x12;

/// KWP2000 tester (our) address. 0xF1 is the standard external test tool
/// address and what SDS itself uses.
pub const TESTER_ADDR: u8 = 0xF1;
