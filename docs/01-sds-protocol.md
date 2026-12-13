# Suzuki SDS over K-Line — protocol notes

Working notes for the DL650XAL7 (2017). Code: `crates/sds`.

## Physical layer

* Single-wire K-Line, ISO 9141 levels (battery-referenced, open collector,
  510 Ω tester-side pull-up), **10,400 baud, 8N1**.
* On the bike: SDS 6-pin connector under the seat; through the
  Suzuki→OBD2 adapter cable, K lands on OBD pin 7, +12 V on 16, GND on 4/5.
* Everything we transmit is echoed back (single wire). The firmware feeds
  all RX bytes through the decoder and drops frames addressed *to* the ECU
  (`Session::on_frame` → `Echo`).

## Session layer (KWP2000 / ISO 14230)

Fast init, then request/response:

```
≥300 ms bus idle (W5)
K low 25 ms, K high 25 ms          ← UART break + pause, see sds_poller.rs
TX: 81 12 F1 81 05                 ← StartCommunication
RX: 80 F1 12 03 C1 EA 8F xx       ← positive resp. + key bytes EA 8F (KWP2000)
```

Addresses: ECU = `0x12`, tester = `0xF1`. Header forms and checksum in
`crates/sds/src/frame.rs` (both captured header variants supported).

Verified reference frames (community captures — ECUhacking.net, Hackaday
K-line-to-CAN project):

| Purpose | Frame |
|---|---|
| StartCommunication | `81 12 F1 81 05` |
| Read all sensors (LID 0x08) | `80 12 F1 02 21 08 AE` |

Services used: `0x21` readDataByLocalIdentifier,
`0x18` readDTCByStatus, `0x14` clearDiagnosticInformation.

Keep-alive: continuous 6–7 Hz polling keeps the session alive (P3max = 5 s).

## LID 0x08 sensor block — byte map (LOW CONFIDENCE)

Response: `61 08 <data...>` (~52 data bytes). Offsets relative to the data
area. **Every row below is a TUNE candidate from mixed Suzuki sources
(GSX-R/SV650 K-series) — verify each against the dash in M1 and update this
table + `SdsLayout::DL650A_L7`.**

| Field | Offset | Formula (raw → value) | Confidence |
|---|---:|---|---|
| RPM | 16–17 | `a*255 + b` | medium |
| TPS % | 18 | `(raw−0x37) · 100 / (0xFF−0x37)` | low (endpoints vary) |
| IAP kPa | 19 | `raw · 4/3` | low |
| ECT °C | 21 | `raw/1.6 − 30` | medium |
| IAT °C | 22 | `raw/1.6 − 30` | medium |
| Baro kPa | 23 | `raw · 4/3` | low |
| Battery V | 24 | `raw · 20/255` | medium |
| Speed km/h | 26 | `raw · 2` | medium |
| Gear | 27 | raw (0 = N) | medium |

### M1 verification procedure

1. Flash dev rig, connect to bike, ignition on (engine off first).
   A block too short for the layout is rejected as a whole (serial log:
   `sensor block too short for LAYOUT`); set fields it lacks to `None`.
2. Watch `/log.txt` on the console: capture several full `61 08` responses
   at known conditions (cold engine, ignition-on RPM 0; idle ~1300 rpm;
   blip throttle; roll in 1st gear).
3. Diff the hex dumps: bytes that move with throttle → TPS/IAP; with revs →
   RPM; slowly upward from cold → ECT.
4. Update `SdsLayout::DL650A_L7` in `crates/sds/src/data.rs`, add a test
   with a real captured frame, replace this table with confirmed values.

If LID 0x08 is rejected (7F 21 …): sweep LIDs 0x00–0x10 with
`Requests::encode(&ReadDataByLocalId { lid }, ..)` and log everything.

## DTCs

`0x18 00 FF 00` → `58 <count> [hi lo status]*`. The 2-byte DTC is SAE-coded
(same encoding OBD-II mode 03 uses) and passes through unchanged.
TUNE: record count/stride behaviour of the real ECU (docs in
`crates/sds/src/dtc.rs`), and whether the group bytes must be `00 00`
instead of `FF 00`.
