# Suzuki SDS (K-Line) → OBD-II/CAN Gateway for RideLink WingMan Pro

## Context

The 2017 Suzuki V-Strom DL650XAL7 exposes diagnostics only via Suzuki SDS — a KWP2000/ISO 14230 dialect over a single-wire K-Line (10,400 baud) on the 6-pin diagnostic connector. The RideLink WingMan Pro speaks only OBD-II over CAN (ISO 15765-4, 500 kbit/s). A passive adapter cable cannot bridge this; an active protocol gateway is required.

This project builds an ESP32-C3-based gateway that:
1. Acts as an SDS/KWP2000 **client** on the bike's K-Line, continuously polling live data.
2. Acts as an OBD-II **server** (emulated ECU) on CAN, answering the WingMan's standard PID requests from a cached snapshot.
3. Extras: Wi-Fi debug console, raw SDS frame logger, DTC translation (Suzuki codes → OBD-II mode 03).

**Architecture decision (user question — proactive fetching):** The gateway polls the ECU proactively and independently of the WingMan. A background task refreshes a full SDS data snapshot 6–7×/second (one poll cycle ≈ 150 ms at 10.4 kbaud, including the mandatory gap between requests). OBD requests on CAN are answered from this cache in <5 ms. The WingMan still *polls* (OBD-II is strictly request/response — an emulated ECU must not spontaneously push mode-01 responses), but it never waits on the K-Line. Latency is a non-issue for tracker telemetry.

Decisions already made with the user:
- **Firmware:** Rust, `no_std`, embassy + esp-hal.
- **PCB:** fab service (JLCPCB/Aisler), KiCad, SMD assembly by fab where possible.
- **Features:** Wi-Fi console, SDS logger, DTC readout — all in scope.

## System overview

```
Suzuki 6-pin ──(existing K-Line adapter cable)──> OBD2 male plug ┐
                                                                  │ K (pin 7), +12V (16), GND (4/5)
                                              ┌───────────────────┴──────────────────┐
                                              │  Gateway                             │
                                              │  TLIN1027 ─ UART1 ── ESP32-C3 ── TWAI ── SN65HVD230
                                              │  12V→3.3V buck, TVS, reverse-prot.   │
                                              └───────────────────┬──────────────────┘
                                                                  │ CAN-H (6), CAN-L (14), +12V, GND
                                                     OBD2 female socket ──> WingMan Pro
```

The gateway is a pass-through brick: OBD-II **male** plug toward the bike (mates with the existing Suzuki→OBD2 cable, which carries K-Line on pin 7), OBD-II **female** socket toward the WingMan (carries CAN on pins 6/14 plus switched 12 V and ground).

## Hardware (rev A)

- **MCU:** ESP32-C3-WROOM-02-N4 module. RISC-V, mature esp-hal/embassy support, built-in TWAI (CAN) controller, native USB-serial-JTAG for flashing/logs, Wi-Fi for the console. Module has castellated pads — hand-solderable, but fab assembly preferred.
- **K-Line transceiver:** TLIN1027DRQ1 (SOIC-8), an ISO 9141 capable LIN transceiver without dominant timeout. 510 Ω pull-up from K to +12 V (tester-side pull-up), TVS on the K pin.
- **CAN transceiver:** SN65HVD230 (3.3 V supply, no level shifting needed). 120 Ω split termination behind a solder jumper (the WingMan end may or may not terminate — jumper keeps options open). PESD2CAN ESD protection.
- **Power:** bike's switched 12 V → 3.3 V buck rated ≥36 V input (e.g. MP9943 or LMR51430), preceded by reverse-polarity diode (SS54) or P-FET, SMBJ20A TVS, bulk electrolytic + LC input filter. Motorcycle supply is noisy; over-spec the input stage.
- **Connectors:** PCB-mount OBD-II female (J1962) for the WingMan; short pigtail to an OBD-II male for the bike side. USB-C on board for development.
- **Misc:** status LED (WS2812 or plain), boot/reset buttons, test points on K, CAN-H/L, 3.3 V.

The KiCad project is in `hardware/kicad/`. It differs from the list above where the parts were settled later; `hardware/README.md` is the authority. Prototype first on a dev board (ESP32-C3-DevKitM-1 + SN65HVD230 breakout + TLIN1027 on an SOIC-8 adapter) — validates everything before spending on the PCB.

## Firmware architecture

Cargo workspace:

```
firmware/          # ESP32-C3 binary crate (esp-hal, embassy, esp-wifi)
crates/sds/        # no_std SDS/KWP2000 codec + session state machine — host-testable
crates/obd/        # no_std OBD-II PID encoding + minimal ISO-TP — host-testable
hardware/kicad/    # schematic + layout
case/              # enclosure model (OpenSCAD or STEP)
docs/              # protocol notes, decoded SDS byte map, WingMan sniff logs
```

Embassy tasks in `firmware/`:

1. **`sds_poller`** — owns UART1 + TLIN1027. Fast-init (25 ms low / 25 ms high on K, then StartCommunication `0x81`), target address 0x12, source 0xF1. Then loops: `ReadDataByLocalIdentifier 0x08` (full sensor block) at 6–7 Hz, which also keeps the session alive, periodic DTC read (KWP `0x18`). Writes decoded values into a shared `watch`/`mutex` cache. Handles ignition-off/bus-silence with re-init and backoff.
2. **`obd_server`** — owns TWAI @ 500 kbit/s, 11-bit IDs. Listens on functional 0x7DF + physical 0x7E0, responds as 0x7E8. Implements: mode 01 (supported-PID bitmaps + RPM 0x0C, speed 0x0D, coolant 0x05, TPS 0x11, IAT 0x0F, battery via 0x42, MAP 0x0B if available), mode 03 (translated DTCs), mode 09 (VIN — multi-frame ISO-TP; VIN can be read from SDS or configured). Single-frame responses cover almost everything; ISO-TP only needed for VIN → implement the minimal subset.
3. **`console`** — esp-wifi AP mode + embassy-net + picoserve: one page with live cached values, SDS link state, recent raw frames; endpoint to download the frame log.
4. **`logger`** — ring buffer of raw SDS frames in RAM, flushed to a flash partition (esp-storage / sequential-storage crate); used to reverse-engineer/verify byte offsets against the dash.

`crates/sds` and `crates/obd` are pure `no_std` libraries with **host unit tests** (frame checksums, init sequences, PID scaling, ISO-TP segmentation) — the bulk of the correctness lives here, testable without hardware.

Key protocol references (verify during build): ECUhacking.net SDS thread (byte offsets for Suzuki sensor block), Hackaday "K-line to CAN converter" project, ISO 14230-2/-3 timing parameters (P1–P4).

## Milestones

**M0 — Scaffolding.** Cargo workspace, esp-hal template for C3, CI running host tests, blink + defmt-over-USB log. Order dev-board parts.

**M1 — K-Line on the bench, then bike.** TLIN1027 on breadboard, 12 V bench supply. Implement fast-init + SDS session in `crates/sds`. On the bike: capture full `0x08` response, log via logger, decode fields against the dash (RPM, ECT, TPS, speed, gear). Deliverable: documented byte map in `docs/` for the DL650 L7.

**M2 — OBD-II server on the bench.** TWAI + SN65HVD230. First test against a phone ELM327 app or `can-utils` on a USB-CAN dongle. Then: power the WingMan on the bench from 12 V, connect CAN, **sniff and log every request it sends** (IDs, modes, PIDs, whether it wants VIN). This resolves the biggest unknown — what the WingMan actually requires before it reports OBD as working.

**M3 — Gateway integration.** Poller + cache + server together on the dev-board rig, full end-to-end on the bike with the WingMan. Add DTC translation (Suzuki SDS code list → nearest OBD-II P-codes; table in `crates/obd`).

**M4 — PCB rev A.** KiCad schematic/layout per hardware section, fab + assembly order, bring-up, migrate firmware (pin map only). Keep dev rig as reference.

**M5 — Enclosure + hardening.** Printed case (under-seat mount, strain relief on both cables, vibration padding); conformal coating against condensation. Brown-out/ignition-cycling robustness, watchdog, Wi-Fi console off by default after N minutes (power + security).

## Risks / unknowns

- **SDS byte offsets vary per model/year.** Mitigated by M1 logger + dash cross-check; do not trust forum tables blindly.
- **WingMan requirements unknown** (specific PIDs, VIN check, 29-bit fallback?). Mitigated by M2 bench sniff before committing to PID set.
- **K-Line init timing** is fussy (W1–W5, P1–P4 params). Byte-level UART control in esp-hal is sufficient; the break condition for fast-init is done by toggling the TX pin as GPIO.
- **Electrical environment**: load dump, cranking sag. Input protection is deliberately over-built; test ignition cycling early.

## Verification

- `cargo test` on host for `crates/sds` + `crates/obd` (checksums, framing, PID scaling, ISO-TP).
- Bench: ELM327 app / candump against the gateway confirms standards-compliant OBD before the WingMan ever sees it.
- WingMan bench sniff log committed to `docs/` (M2).
- On-bike checklist: values match dash at idle and while riding a fixed route; WingMan app shows live data; DTC test by unplugging a sensor (e.g. TPS) → code appears in mode 03, clears after repair.
