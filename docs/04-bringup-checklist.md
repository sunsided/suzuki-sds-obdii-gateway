# Bring-up checklist

Work top to bottom; each stage has a hard pass condition. Never skip to the
bike with an unverified stage.

## 0. Firmware smoke test (no hardware but a DevKit)

- [ ] `cargo test` at repo root — all host tests green.
- [ ] `cd firmware && cargo build --release`.
- [ ] Flash DevKitM-1 (`cargo run --release`, needs `cargo install espflash`).
- [ ] Serial log shows `gateway up`, SDS reinit attempts cycling.
- [ ] Wi-Fi AP `vstrom-gw` visible, joins with `config::console::PASSWORD`; http://192.168.4.1/ shows dashboard
      with link **down** (expected — nothing connected).

## 1. K-Line loopback (bench, no bike)

- [ ] Wire the TLIN1027 per hardware/README.md, 12 V PSU on VSUP + pull-up.
- [ ] Scope/logic analyser on K: verify 25 ms low pulse, then
      `81 12 F1 81 05` at 10,400 baud on every reinit cycle.
- [ ] `/log.txt` shows the TX frames (and their echoes as RX — proves the
      receive path works).

## 2. On the bike, ignition on (engine off)

- [ ] Battery voltage sane at J1 (≈12.5 V).
- [ ] Ignition off: J1 drops to 0 V. If it does not, pin 16 is always live and the
      gateway drains the battery while parked.
- [ ] Console: link **up**, `polls_ok` counting.
- [ ] `/log.txt`: full `61 08` responses arriving.
- [ ] Run the M1 field-identification procedure (docs/01) and fix
      `SdsLayout::DL650A_L7`.
- [ ] Battery voltage / gear / TPS on dashboard move plausibly.
- [ ] Engine on: RPM matches tacho at idle and 4000 rpm.

## 3. OBD server (bench)

- [ ] `candump` via USB-CAN dongle, or ELM327 phone app on the J2 side.
- [ ] `01 00` answered; RPM/speed/temps read correctly against dashboard.
- [ ] Mode 09 VIN transfers (multi-frame — watch for FlowControl handling).
- [ ] Unplug K-Line: data PIDs go silent, bitmaps still answered.

## 4. WingMan (bench, then bike)

- [ ] WingMan powered from 12 V, CAN to J2. Sniff per docs/02 M2 procedure.
- [ ] RideLink app shows live data. Record which PIDs it used.
- [ ] Full chain on the bike, engine running.
- [ ] Ride test: values track; no session drops (`reinits` stays flat);
      WingMan stays happy through ignition off/on cycles.

## 5. DTC path

- [ ] Unplug a sensor (IAT is the least invasive) → dash FI light,
      mode 03 shows the code, console lists it.
- [ ] Clear via scan tool (mode 04) → code gone, ECU cleared (verify with
      dealer-mode dash check).

## Field debug notes

* LEDs (rev A board): D3, D7 and D8 are currently unused by firmware — TODO wire
  them to link state in `main.rs` once the board exists.
* The default Wi-Fi password (`firmware/src/config.rs`) is public — change it
  before street use (docs/05-tunables.md).
* Rev A board: `espflash monitor` over USB works while it runs from 12 V (USB
  VBUS is unconnected). DevKitM-1 rig: never power it from USB and the buck's
  3V3 at once — unplug the 3V3 jumper before connecting USB.
