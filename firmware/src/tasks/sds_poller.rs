//! K-Line task: owns the UART, keeps the SDS session alive, refreshes the
//! shared snapshot at 6–7 Hz and mirrors DTCs.
//!
//! This is the "proactive fetch" half of the gateway: the WingMan's OBD
//! requests are answered from the cache this task maintains, never by
//! querying the ECU on demand.

use embassy_time::{with_deadline, Duration, Instant, Timer};
use esp_hal::uart::Uart;
use esp_hal::Async;
use hardware_commands::Query;
use portable_atomic::Ordering;
use sds::services::{
    ClearDiagnosticInformation, ReadDataByLocalId, ReadDtcsByStatus, RequestBuf, Requests,
    LID_ALL_SENSORS,
};
use sds::timing;
use sds::{Decoder, SdsLayout, SensorSnapshot, Session, SessionEvent, SessionState};

use crate::state::{Dir, SharedState};

/// TUNE: the byte map under test. Swap for a locally-adjusted layout during
/// M1 bring-up.
const LAYOUT: SdsLayout = SdsLayout::DL650A_L7;

/// The request for the live data block.
const READ_ALL_SENSORS: ReadDataByLocalId = ReadDataByLocalId {
    lid: LID_ALL_SENSORS,
};

/// Fast-init low pulse, in UART bit times: 25 ms at 10,400 baud = 260 bits.
const BREAK_BITS: u32 = (timing::BAUD as u64 * timing::FAST_INIT_LOW_MS / 1000) as u32;

fn now_ms() -> u32 {
    Instant::now().as_millis() as u32
}

/// Owned (self-contained) version of [`SessionEvent`] so responses can be
/// returned out of the decode loop without borrowing the decoder.
enum Event {
    Connected,
    SensorData {
        len: usize,
        buf: [u8; 255],
    },
    DtcData {
        len: usize,
        buf: [u8; 255],
    },
    Busy,
    /// The real response is still to come, see [`SessionEvent::Pending`].
    Pending,
    Rejected {
        sid: u8,
        nrc: u8,
    },
    /// A positive response without data of interest, e.g. to clear-DTCs.
    Other,
}

impl Event {
    fn copied(payload: &[u8], make: fn(usize, [u8; 255]) -> Event) -> Event {
        let mut buf = [0u8; 255];
        let n = payload.len().min(255);
        buf[..n].copy_from_slice(&payload[..n]);
        make(n, buf)
    }
}

#[embassy_executor::task]
pub async fn sds_poller(mut uart: Uart<'static, Async>, state: &'static SharedState) {
    let requests = Requests::default();
    let mut session = Session::new();
    let mut decoder = Decoder::new();
    let mut buf: RequestBuf = [0; sds::MAX_FRAME];
    let mut last_dtc_poll: Option<Instant> = None;

    loop {
        match session.state() {
            SessionState::Disconnected => {
                state.invalidate().await;
                state.stats.sds_reinits.fetch_add(1, Ordering::Relaxed);

                // W5: guaranteed bus idle before the wake-up pattern.
                Timer::after(Duration::from_millis(timing::FAST_INIT_IDLE_MS)).await;

                // Fast init: 25 ms low (UART break), 25 ms high (idle).
                // `send_break` blocks until the low phase is over.
                uart.send_break(BREAK_BITS);
                Timer::after(Duration::from_millis(timing::FAST_INIT_HIGH_MS)).await;

                let Ok(frame) = requests.start_communication(&mut buf) else {
                    continue;
                };
                if send(&mut uart, frame, state).await.is_err() {
                    Timer::after(Duration::from_millis(timing::REINIT_BACKOFF_MS)).await;
                    continue;
                }
                session.sent_init();

                match read_response(&mut uart, &mut decoder, &mut session, state).await {
                    Some(Event::Connected) => {
                        log::info!("SDS session established");
                        state.set_link(true);
                    }
                    _ => {
                        log::debug!("fast init: no usable answer, backing off");
                        session = Session::new(); // back to Disconnected
                        Timer::after(Duration::from_millis(timing::REINIT_BACKOFF_MS)).await;
                    }
                }
            }

            SessionState::Initializing | SessionState::Connected => {
                // Serve a pending OBD mode-04 clear first, if any.
                if state.clear_dtcs.signaled() {
                    state.clear_dtcs.reset();
                    if let Ok(frame) = requests.encode(&ClearDiagnosticInformation, &mut buf) {
                        let _ = send(&mut uart, frame, state).await;
                        let event =
                            read_response(&mut uart, &mut decoder, &mut session, state).await;
                        if !matches!(event, Some(Event::Other)) {
                            log::warn!("ECU did not confirm the DTC clear");
                            state.stats.sds_errors.fetch_add(1, Ordering::Relaxed);
                        }

                        // Re-read right away, so mode 03 shows the outcome.
                        last_dtc_poll = None;
                        Timer::after(Duration::from_millis(timing::INTER_REQUEST_GAP_MS)).await;
                    }
                }

                // Periodic DTC refresh.
                let dtcs_due = last_dtc_poll.is_none_or(|t| {
                    Instant::now() - t >= Duration::from_millis(timing::DTC_POLL_INTERVAL_MS)
                });
                if dtcs_due {
                    last_dtc_poll = Some(Instant::now());
                    if let Ok(frame) = requests.encode(&ReadDtcsByStatus, &mut buf) {
                        let _ = send(&mut uart, frame, state).await;
                        let event =
                            read_response(&mut uart, &mut decoder, &mut session, state).await;
                        let list = match event {
                            Some(Event::DtcData { len, buf: payload }) => {
                                ReadDtcsByStatus::decode(&payload[..len]).ok()
                            }
                            _ => None,
                        };

                        if let Some(list) = list {
                            state.set_dtcs(list).await;
                        } else {
                            log::warn!("no usable answer to the DTC read");
                            state.stats.sds_errors.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Timer::after(Duration::from_millis(timing::INTER_REQUEST_GAP_MS)).await;
                }

                // The main event: full sensor block.
                let cycle_started = Instant::now();
                if let Ok(frame) = requests.encode(&READ_ALL_SENSORS, &mut buf) {
                    if send(&mut uart, frame, state).await.is_ok() {
                        match read_response(&mut uart, &mut decoder, &mut session, state).await {
                            Some(Event::SensorData { len, buf: data }) => {
                                state.set_link(true);
                                if let Some(snap) = SensorSnapshot::decode(&LAYOUT, &data[..len]) {
                                    state.set_snapshot(snap).await;
                                    state.stats.sds_polls_ok.fetch_add(1, Ordering::Relaxed);
                                } else {
                                    log::warn!("sensor block too short for LAYOUT: {len} bytes");
                                    state.stats.sds_errors.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            Some(Event::Busy) => {
                                // ECU wants a breather; skip this cycle.
                            }
                            Some(Event::Rejected { sid, nrc }) => {
                                log::warn!("SDS rejected sid={sid:#04x} nrc={nrc:#04x}");
                                state.stats.sds_errors.fetch_add(1, Ordering::Relaxed);
                            }
                            _ => {
                                state.stats.sds_errors.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                }

                // Pace the loop to POLL_INTERVAL_MS per cycle, but never
                // violate P3min between requests.
                let elapsed = Instant::now() - cycle_started;
                let wait = Duration::from_millis(timing::POLL_INTERVAL_MS)
                    .checked_sub(elapsed)
                    .unwrap_or(Duration::from_millis(0))
                    .max(Duration::from_millis(timing::INTER_REQUEST_GAP_MS));
                Timer::after(wait).await;
            }
        }
    }
}

/// Transmit a frame and log it.
async fn send(
    uart: &mut Uart<'static, Async>,
    frame: &[u8],
    state: &'static SharedState,
) -> Result<(), ()> {
    state.frame_log.lock().await.push(now_ms(), Dir::Tx, frame);
    uart.write_async(frame).await.map_err(|_| ())?;
    uart.flush_async().await.map_err(|_| ())?;
    Ok(())
}

/// Read until one meaningful (non-echo) session event or timeout.
///
/// "Response pending" only extends the timeout: the request is still running
/// and sending the next one now would collide with the real response.
async fn read_response(
    uart: &mut Uart<'static, Async>,
    decoder: &mut Decoder,
    session: &mut Session,
    state: &'static SharedState,
) -> Option<Event> {
    let started = Instant::now();
    let mut deadline = started + Duration::from_millis(timing::RESPONSE_TIMEOUT_MS);

    // Leftovers of an aborted frame would swallow this response.
    decoder.reset();

    loop {
        match with_deadline(deadline, next_event(uart, decoder, session, state)).await {
            Ok(Event::Pending) => {
                deadline = started + Duration::from_millis(timing::PENDING_TIMEOUT_MS);
            }
            Ok(event) => return Some(event),
            Err(_) => {
                session.on_timeout();
                return None;
            }
        }
    }
}

/// Wait for the next non-echo session event.
///
/// The K-Line echoes our own transmission back at us; `Session::on_frame`
/// classifies those as `Echo` (they are addressed *to* the ECU) and we keep
/// reading.
async fn next_event(
    uart: &mut Uart<'static, Async>,
    decoder: &mut Decoder,
    session: &mut Session,
    state: &'static SharedState,
) -> Event {
    let mut rx = [0u8; 64];

    loop {
        let n = match uart.read_async(&mut rx).await {
            Ok(n) => n,
            Err(e) => {
                log::debug!("uart rx error: {e:?}");
                continue;
            }
        };
        for &b in &rx[..n] {
            match decoder.push(b) {
                Ok(Some(frame)) => {
                    state
                        .frame_log
                        .lock()
                        .await
                        .push(now_ms(), Dir::Rx, frame.payload);
                    match session.on_frame(&frame) {
                        SessionEvent::Echo | SessionEvent::Ignored => continue,
                        SessionEvent::Connected { .. } => return Event::Connected,
                        SessionEvent::SensorData { data, .. } => {
                            return Event::copied(data, |len, buf| Event::SensorData { len, buf })
                        }
                        SessionEvent::DtcData { data } => {
                            return Event::copied(data, |len, buf| Event::DtcData { len, buf })
                        }
                        SessionEvent::OtherPositive { .. } => return Event::Other,
                        SessionEvent::Busy => return Event::Busy,
                        SessionEvent::Pending => return Event::Pending,
                        SessionEvent::Rejected { sid, nrc } => return Event::Rejected { sid, nrc },
                    }
                }
                Ok(None) => {}
                Err(_) => log::debug!("k-line checksum error"),
            }
        }
    }
}
