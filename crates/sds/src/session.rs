//! SDS session state machine — sans-io.
//!
//! The firmware owns the UART and all delays; this type only classifies
//! received frames and tracks whether the session is alive. Intended usage
//! (pseudo-code, see firmware/src/tasks/sds_poller.rs for the real thing):
//!
//! ```text
//! loop {
//!     match session.state() {
//!         Disconnected  => { wait idle; send fast-init pattern; send StartCommunication;
//!                            session.sent_init(); }
//!         Initializing | Connected => {
//!             send next request; read frames until timeout;
//!             for each decoded frame: match session.on_frame(...) { ... }
//!             on timeout: session.on_timeout();
//!         }
//!     }
//! }
//! ```

use hardware_commands::Command;

use crate::frame::Frame;
use crate::services::{
    nrc, ReadDataByLocalId, ReadDtcsByStatus, StartCommunication, POSITIVE_OFFSET,
    SID_NEGATIVE_RESPONSE,
};
use crate::{ECU_ADDR, TESTER_ADDR};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionState {
    #[default]
    Disconnected,
    /// Fast init + StartCommunication sent, waiting for key bytes.
    Initializing,
    Connected,
}

/// What a received frame means for the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent<'a> {
    /// Our own request echoed back by the single-wire bus — ignore.
    Echo,
    /// StartCommunication accepted; payload carries the key bytes.
    Connected { key_bytes: &'a [u8] },
    /// Positive response to ReadDataByLocalIdentifier: `lid`, data area.
    SensorData { lid: u8, data: &'a [u8] },
    /// Positive response to [`ReadDtcsByStatus`]: everything after the SID,
    /// ready for its `decode`.
    DtcData { data: &'a [u8] },
    /// Some other positive response (e.g. to clearDiagnosticInformation).
    OtherPositive { sid: u8, payload: &'a [u8] },
    /// ECU asks us to retry (NRC 0x21/0x23) — back off, don't tear down.
    Busy,
    /// Request accepted, the real response is still to come (NRC 0x78).
    /// Keep listening, do not send anything.
    Pending,
    /// Hard negative response — caller should treat request as failed.
    Rejected { sid: u8, nrc: u8 },
    /// Frame not addressed to us / unparseable in context.
    Ignored,
}

/// Number of consecutive response timeouts after which the session is
/// declared dead and a re-init is required.
///
/// TUNE: 3 is forgiving; drop to 1 for faster ignition-off detection at the
/// cost of resilience to single lost frames.
pub const MAX_CONSECUTIVE_TIMEOUTS: u8 = 3;

#[derive(Debug, Default)]
pub struct Session {
    state: SessionState,
    timeouts: u8,
}

impl Session {
    pub const fn new() -> Self {
        Self {
            state: SessionState::Disconnected,
            timeouts: 0,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    /// Call after transmitting fast-init + StartCommunication.
    pub fn sent_init(&mut self) {
        self.state = SessionState::Initializing;
        self.timeouts = 0;
    }

    /// Call when a request went unanswered for `RESPONSE_TIMEOUT_MS`.
    /// Returns `true` if the session should be considered dead.
    pub fn on_timeout(&mut self) -> bool {
        self.timeouts = self.timeouts.saturating_add(1);
        if self.timeouts >= MAX_CONSECUTIVE_TIMEOUTS {
            self.state = SessionState::Disconnected;
            true
        } else {
            false
        }
    }

    /// Classify a decoded frame and update state.
    pub fn on_frame<'a>(&mut self, frame: &'a Frame<'a>) -> SessionEvent<'a> {
        // Echo of our own request: addressed *to* the ECU.
        if frame.target == ECU_ADDR {
            return SessionEvent::Echo;
        }
        // Responses are addressed to the tester (or broadcast-ish; accept
        // anything from the ECU that is not an echo).
        if frame.target != TESTER_ADDR && frame.source != ECU_ADDR {
            return SessionEvent::Ignored;
        }
        self.timeouts = 0;
        let payload = frame.payload;
        let sid = payload[0];

        if sid == SID_NEGATIVE_RESPONSE {
            let req_sid = payload.get(1).copied().unwrap_or(0);
            let code = payload.get(2).copied().unwrap_or(0);
            return match code {
                nrc::BUSY_REPEAT_REQUEST | nrc::ROUTINE_NOT_COMPLETE => SessionEvent::Busy,
                nrc::RESPONSE_PENDING => SessionEvent::Pending,
                _ => SessionEvent::Rejected {
                    sid: req_sid,
                    nrc: code,
                },
            };
        }

        if sid == StartCommunication::OPCODE + POSITIVE_OFFSET {
            self.state = SessionState::Connected;
            return SessionEvent::Connected {
                key_bytes: &payload[1..],
            };
        }

        if sid == ReadDataByLocalId::OPCODE + POSITIVE_OFFSET {
            if let Some(&lid) = payload.get(1) {
                return SessionEvent::SensorData {
                    lid,
                    data: &payload[2..],
                };
            }
        }

        if sid == ReadDtcsByStatus::OPCODE + POSITIVE_OFFSET {
            return SessionEvent::DtcData {
                data: &payload[1..],
            };
        }

        SessionEvent::OtherPositive {
            sid,
            payload: &payload[1..],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    fn frame<'a>(target: u8, source: u8, payload: &'a [u8]) -> Frame<'a> {
        Frame {
            target,
            source,
            payload,
        }
    }

    #[test]
    fn init_handshake() {
        let mut s = Session::new();
        assert_eq!(s.state(), SessionState::Disconnected);
        s.sent_init();
        assert_eq!(s.state(), SessionState::Initializing);
        // ECU replies C1 EA 8F (positive StartCommunication + key bytes).
        let f = frame(TESTER_ADDR, ECU_ADDR, &[0xC1, 0xEA, 0x8F]);
        match s.on_frame(&f) {
            SessionEvent::Connected { key_bytes } => assert_eq!(key_bytes, &[0xEA, 0x8F]),
            other => panic!("unexpected: {other:?}"),
        }
        assert_eq!(s.state(), SessionState::Connected);
    }

    #[test]
    fn echo_is_recognised() {
        let mut s = Session::new();
        let f = frame(ECU_ADDR, TESTER_ADDR, &[0x21, 0x08]);
        assert_eq!(s.on_frame(&f), SessionEvent::Echo);
    }

    #[test]
    fn sensor_data_event() {
        let mut s = Session::new();
        s.sent_init();
        let payload = [0x61, 0x08, 0xAA, 0xBB, 0xCC];
        let f = frame(TESTER_ADDR, ECU_ADDR, &payload);
        match s.on_frame(&f) {
            SessionEvent::SensorData { lid, data } => {
                assert_eq!(lid, 0x08);
                assert_eq!(data, &[0xAA, 0xBB, 0xCC]);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn busy_vs_rejected() {
        let mut s = Session::new();
        let busy = frame(TESTER_ADDR, ECU_ADDR, &[0x7F, 0x21, 0x21]);
        assert_eq!(s.on_frame(&busy), SessionEvent::Busy);
        let rej = frame(TESTER_ADDR, ECU_ADDR, &[0x7F, 0x21, 0x11]);
        assert_eq!(
            s.on_frame(&rej),
            SessionEvent::Rejected {
                sid: 0x21,
                nrc: 0x11
            }
        );
    }

    /// NRC 0x78 announces a later answer, it is not a refusal.
    #[test]
    fn response_pending_is_not_a_rejection() {
        let mut s = Session::new();
        let pending = frame(TESTER_ADDR, ECU_ADDR, &[0x7F, 0x14, 0x78]);
        assert_eq!(s.on_frame(&pending), SessionEvent::Pending);
    }

    #[test]
    fn timeouts_kill_session() {
        let mut s = Session::new();
        s.sent_init();
        assert!(!s.on_timeout());
        assert!(!s.on_timeout());
        assert!(s.on_timeout());
        assert_eq!(s.state(), SessionState::Disconnected);
    }

    #[test]
    fn response_resets_timeout_counter() {
        let mut s = Session::new();
        s.sent_init();
        s.on_timeout();
        s.on_timeout();
        let f = frame(TESTER_ADDR, ECU_ADDR, &[0x54]); // clear-DTC ack
        s.on_frame(&f);
        assert!(!s.on_timeout());
        assert!(!s.on_timeout());
    }
}
