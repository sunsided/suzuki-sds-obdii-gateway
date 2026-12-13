# Tunables — every blind assumption in one list

Everything below was decided without the bike/WingMan on the bench.
Grep for `TUNE` to find them all in-source; this is the curated index,
ordered by how likely they are to need touching.

## Almost certainly needs on-bike verification

| # | What | Where | Default | Fix when |
|--:|---|---|---|---|
| 1 | LID 0x08 byte offsets + scaling | `crates/sds/src/data.rs` `SdsLayout::DL650A_L7` | community K-series map | M1: values don't match dash |
| 2 | WingMan's required PID set / VIN check / addressing | `crates/obd/src/pid.rs` `SUPPORTED`, `firmware config::VIN` | common PIDs, synthetic VIN | M2 sniff |
| 3 | TPS calibration endpoints | `data.rs` tps scale | raw 0x37..0xFF | M1: closed/WOT ≠ 0/100 % |

## Plausible defaults, may need touching

| # | What | Where | Default | Fix when |
|--:|---|---|---|---|
| 4 | ECM address | `crates/sds/src/lib.rs` `ECU_ADDR` | 0x12 | no fast-init answer |
| 5 | Sensor-block LID | `services.rs` `LID_ALL_SENSORS` | 0x08 | 7F 21 xx → LID sweep |
| 6 | Header form for data requests | `services.rs` `Requests::mode` | length byte (`0x80` + len) | ECU ignores requests |
| 7 | DTC request group bytes | `services.rs` `ReadDtcsByStatus` | `00 FF 00` | 7F 18 xx → try `00 00 00` |
| 8 | DTC record stride (status byte present?) | `dtc.rs` `STRIDE` | 3 | no DTCs, log says "no usable answer to the DTC read" |
| 9 | Response timeout | `timing.rs` `RESPONSE_TIMEOUT_MS` | 300 ms | responses discarded / slow reconnect |
| 10 | Poll interval | `timing.rs` `POLL_INTERVAL_MS` | 100 ms | NRC 0x21 Busy → raise |
| 11 | OBD standard byte (PID 0x1C) | `pid.rs` `OBD_STANDARD` | 0x05 not-compliant | WingMan refuses → 0x06 EOBD |
| 12 | 29-bit OBD addressing | `obd_server.rs` | not implemented | sniff shows 18DB33F1 |
| 13 | CAN termination | JP1 on board / breakout jumper | open | CAN errors on bench |
| 14 | ISO-TP padding byte | `obd/src/lib.rs` `PADDING` | 0x00 | pedantic tester |

## Deliberate simplifications (revisit later)

| # | What | Notes |
|--:|---|---|
| 15 | Wi-Fi AP always on, public default password | Set your own `config::console::PASSWORD`; consider an auto-off timer before street use. WPA2 itself still needs checking on hardware. `firmware/src/config.rs` |
| 16 | Frame log is RAM-only (64 entries) | Flash persistence (`sequential-storage`) deferred; enough for interactive M1 work via `/log.txt` |
| 17 | LEDs, motion sensors and GNSS connector unused | The firmware drives none of them yet; wire the LEDs to link state once the rev A board exists |
| 18 | Mode 07 always "none pending" | SDS has no pending concept |
| 19 | FC-Wait / Overflow abort the transfer | Tester will simply re-request |
| 20 | Case not printed yet | `case/gateway_case.scad` matches the routed board; the glands take 3.5 to 7 mm cables, measure yours. Print-dependent: `gland_d`, `nut_w`, `screw_d`, `usb_plug_fit` |

## Hardware verification gates (from hardware/README.md)

* ERC and DRC are clean in KiCad, but nobody has reviewed the autorouted layout.
* Pin tables verified against datasheets: ESP32-C3-WROOM-02 v1.7,
  TI TLIN1027-Q1 and ST L9637 (SO-8), TI SN65HVD230. Re-verify on the physical
  parts before power-on.
