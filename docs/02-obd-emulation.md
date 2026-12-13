# OBD-II emulation — what the WingMan sees

Code: `crates/obd` + `firmware/src/tasks/obd_server.rs`.

## Addressing

ISO 15765-4, 11-bit, 500 kbit/s. We are ECU #1:

| Direction | CAN ID |
|---|---|
| Tester functional request | 0x7DF |
| Tester physical request | 0x7E0 |
| Our responses | 0x7E8 |

29-bit addressing (0x18DB33F1) is **not** implemented — RideLink specifies
11-bit. If the M2 sniff shows otherwise, mirror the dispatch in
`obd_server.rs` (marked TUNE there).

## Services

| Mode | Behaviour |
|---|---|
| 01 | Live data from the SDS snapshot cache (see PID table), up to six PIDs per request. Bitmaps always answered; data PIDs go silent while the K-Line session is down or the snapshot is older than 1 s, so the WingMan sees "no data" rather than fake zeros. |
| 03 | Stored DTCs, passed through from KWP 0x58 responses (same SAE encoding). While the DTCs are unknown (not read yet, or the ECU refuses the request): silence on a functional request, NRC 0x22 on a physical one; PID 0x01 stays silent too. |
| 04 | Answers `44` and signals the poller to send KWP clearDiagnosticInformation. `44` means "requested": if the ECU then refuses, the serial log says so and the codes stay in mode 03. Without live ECU data: NRC 0x22, nothing is queued. |
| 07 | Always "0 pending" (SDS gives no stored/pending distinction). |
| 09 | PID 00 (supported), PID 02 (VIN, multi-frame). VIN is `config::VIN` — TUNE: set the real one. |
| other | Functional: silence. Physical: NRC 0x11. |

## PIDs served (mode 01)

Defined in `obd::pid::SUPPORTED` — the supported-bitmaps are derived from
the list, so editing it is the only step to add/remove a PID.

| PID | Value | Source |
|---|---|---|
| 0x01 | MIL = any DTC present; DTC count; "no monitors" | dtc cache |
| 0x05 | coolant °C | `ect_c` |
| 0x0B | intake MAP kPa | `iap_kpa` |
| 0x0C | RPM | `rpm` |
| 0x0D | speed km/h | `speed_kmh` |
| 0x0F | IAT °C | `iat_c` |
| 0x11 | throttle % | `tps_pct` |
| 0x1C | OBD standard = 0x05 "not OBD compliant" (TUNE: 0x06 EOBD if the WingMan balks) |
| 0x33 | barometric kPa | `baro_kpa` |
| 0x42 | module voltage mV | `batt_mv` |

## ISO-TP

Minimal subset (`obd::isotp`): SF RX; SF/FF+CF TX with FlowControl
(block size + STmin honoured). Only VIN (20 bytes), >2-DTC mode-03
and multi-PID mode-01 responses ever go multi-frame. Padding byte 0x00 (TUNE in `obd/src/lib.rs`).

## M2 bench sniff — the critical unknown

What does the WingMan actually require before it reports OBD data?
Procedure:

1. Bench: 12 V PSU → WingMan power + gateway J1 (no bike needed).
2. CAN between WingMan OBD plug (pins 6/14) and gateway J2.
3. Watch the console stats (`obd_rx`/`obd_tx`) and add temporary logging of
   every received request in `obd_server.rs`.
4. Record: request IDs (11/29-bit?), modes, PIDs, VIN check, polling rate,
   and what the RideLink app shows.
5. Adjust `SUPPORTED` / `OBD_STANDARD` / VIN until the app is happy.
   Commit the sniff log to `docs/wingman-sniff.md`.

Before the WingMan: validate against a phone ELM327 dongle app or a laptop
with `can-utils` (`candump`, `obdtool`) — those tell you *why* something
fails, the WingMan won't.
