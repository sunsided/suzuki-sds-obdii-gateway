//! CAN task: emulated OBD-II ECU on the TWAI peripheral.
//!
//! Answers ISO 15765-4 requests (functional 0x7DF / physical 0x7E0) as ECU
//! 0x7E8, entirely from the shared snapshot the SDS poller maintains.

use embassy_time::{with_timeout, Duration, Timer};
use embedded_can::{Frame as _, Id, StandardId};
use esp_hal::twai::{EspTwaiError, EspTwaiFrame, Twai};
use esp_hal::Async;
use obd::ids;
use obd::isotp::{self, CanData, FcFlag, FlowControl, Tx};
use obd::server::{self, Inputs, Outcome, Response};
use portable_atomic::Ordering;

use crate::config;
use crate::state::SharedState;

/// How long we wait for the tester's FlowControl during a multi-frame
/// response before giving up on the transfer.
const FLOW_CONTROL_TIMEOUT_MS: u64 = 1_000;

fn response_id() -> Id {
    Id::Standard(StandardId::new(ids::OBD_RESPONSE).unwrap())
}

fn standard_id_of(frame: &EspTwaiFrame) -> Option<u16> {
    match frame.id() {
        Id::Standard(sid) => Some(sid.as_raw()),
        Id::Extended(_) => None,
    }
}

#[embassy_executor::task]
pub async fn obd_server(mut twai: Twai<'static, Async>, state: &'static SharedState) {
    loop {
        let frame = match twai.receive_async().await {
            Ok(f) => f,
            Err(e) => {
                log::warn!("twai rx error: {e:?}");
                // The controller leaves bus-off only after a restart plus
                // 128 × 11 idle bits (≈3 ms), which the pause below covers.
                if matches!(e, EspTwaiError::BusOff) {
                    twai = twai.stop().start();
                }

                // Errors return immediately: the pause lets other tasks run.
                Timer::after(Duration::from_millis(50)).await;
                continue;
            }
        };

        let Some(raw_id) = standard_id_of(&frame) else {
            // TUNE: 29-bit OBD addressing not implemented. The WingMan spec
            // says 11-bit; if the M2 sniff shows 29-bit requests
            // (0x18DB33F1), mirror this dispatch for extended IDs.
            continue;
        };
        let physical = raw_id == ids::OBD_PHYSICAL_REQ;
        if raw_id != ids::OBD_FUNCTIONAL && !physical {
            continue;
        }

        let Some(request) = isotp::parse_single_frame(frame.data()) else {
            continue; // FC frames, stray CFs, malformed — nothing to do
        };
        state.stats.obd_requests.fetch_add(1, Ordering::Relaxed);

        let snapshot = state.snapshot().await;
        let dtcs = state.dtcs().await;
        let inputs = Inputs {
            snapshot: &snapshot,
            dtcs: dtcs.as_ref(),
            vin: config::VIN,
        };
        let outcome = if physical {
            server::handle_physical(request, &inputs)
        } else {
            server::handle(request, &inputs)
        };

        let response = match outcome {
            Outcome::Silence => continue,
            Outcome::Respond(r) => r,
            Outcome::ClearDtcs(r) => {
                state.clear_dtcs.signal(());
                r
            }
        };

        if transmit(&mut twai, &response).await.is_ok() {
            state.stats.obd_responses.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Send one ISO-TP response, handling the multi-frame FlowControl dance.
async fn transmit(twai: &mut Twai<'static, Async>, response: &Response) -> Result<(), ()> {
    let mut tx = Tx::new(response.as_slice()).ok_or(())?;
    let first = tx.first();
    send_frame(twai, &first).await?;

    if !tx.is_multi_frame() {
        return Ok(());
    }

    let mut fc = wait_flow_control(twai).await?;
    let mut in_block = 0u8;
    while let Some(cf) = tx.next_cf() {
        // block_size 0 = send everything without further FlowControl.
        if fc.block_size != 0 && in_block == fc.block_size {
            fc = wait_flow_control(twai).await?;
            in_block = 0;
        }

        if fc.st_min_ms > 0 {
            Timer::after(Duration::from_millis(fc.st_min_ms as u64)).await;
        }

        send_frame(twai, &cf).await?;
        in_block = in_block.wrapping_add(1);
    }

    Ok(())
}

/// Wait for the tester's "continue to send" FlowControl on 0x7E0.
///
/// # Errors
///
/// Gives up on a timeout, on a CAN error and on FC Wait/Overflow; the tester
/// will simply re-request. CAN errors must end the wait: bus-off is reported
/// without ever suspending, so retrying here would starve every other task.
async fn wait_flow_control(twai: &mut Twai<'static, Async>) -> Result<FlowControl, ()> {
    let flow_control = async {
        loop {
            let frame = twai.receive_async().await.map_err(|_| ())?;
            if standard_id_of(&frame) != Some(ids::OBD_PHYSICAL_REQ) {
                continue;
            }

            if let Some(fc) = isotp::parse_flow_control(frame.data()) {
                return Ok(fc);
            }
        }
    };

    let fc = with_timeout(Duration::from_millis(FLOW_CONTROL_TIMEOUT_MS), flow_control)
        .await
        .map_err(|_| ())??;

    match fc.flag {
        FcFlag::ContinueToSend => Ok(fc),
        FcFlag::Wait | FcFlag::Overflow => Err(()),
    }
}

/// Send one frame as 0x7E8. The isotp module has already padded it to the
/// full 8 bytes ISO 15765-4 asks for.
async fn send_frame(twai: &mut Twai<'static, Async>, data: &CanData) -> Result<(), ()> {
    let frame = EspTwaiFrame::new(response_id(), data).ok_or(())?;
    twai.transmit_async(&frame).await.map_err(|e| {
        log::debug!("twai tx error: {e:?}");
    })
}
