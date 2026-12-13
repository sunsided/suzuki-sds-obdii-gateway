# Hardware — design rationale

Authoritative wiring/netlist/BOM: [`hardware/README.md`](../hardware/README.md),
the KiCad project [`hardware/kicad/`](../hardware/kicad/),
[`hardware/BOM.csv`](../hardware/BOM.csv) and
[`hardware/placement.csv`](../hardware/placement.csv).
This file records the *why*.

## Key decisions

* **ESP32-C3-WROOM-02** — RISC-V (stable-Rust target riscv32imc), built-in
  TWAI (CAN) controller, native USB for flashing, Wi-Fi for the console,
  castellated module = hand-reworkable. C6 would offer a second TWAI, but
  one is enough and C3 support in esp-hal/embassy is the most mature.
* **TLIN1027-Q1 for the K-Line** — a LIN transceiver made for ISO 9141: in
  production, 3.3 V logic, 4–36 V supply (45 V absolute maximum) and, unlike
  other LIN parts, no dominant timeout that would cut the 25 ms fast-init
  pulse short. The ST L9637D it replaces is obsolete under that order code but
  still made as E-L9637D; the board takes either part. The supply pin gets
  raw (protected) 12 V. The 510 Ω K pull-up to +12 V is the ISO 9141
  tester-side value.
* **SN65HVD230** — 3.3 V-native CAN transceiver, no 5 V rail needed anywhere.
* **Traco TSR 1-2433 buck module** (alt: Mornsun K7803-1000R3) — integrated
  switching regulator, 6.5–36 V in, 1 A out, three THT pins. Chosen over a
  discrete buck IC because: no inductor/feedback layout to get wrong on a
  blind design, trivially hand-solderable, and unambiguous pinout
  (IN/GND/OUT printed on the part).
* **Protection** — polyfuse → B340A reverse diode → SMBJ20A TVS → bulk C.
  Motorcycle electrics see load dump and cranking sag; the TVS stands
  off 20 V, above normal charging voltage (~14.5 V), and clamps at 32.4 V max,
  below what the 36 V-rated buck and an
  L9637D (VS max 36 V) tolerate; the TLIN1027 itself stands 45 V. (An
  SMBJ33A would clamp at 53.3 V — too late.) A 24 V jump start makes it
  conduct and trips the fuse. The fuse must be rated for the clamp voltage,
  not just 12 V: MF-LSMF185/33X is a 33 V part, common 1812 2 A polyfuses
  are 8 V parts.
* **CAN termination on a solder jumper** — the WingMan end's termination is
  unknown until measured. A 20 cm two-node bus at 500 kbit/s tolerates
  almost anything; start open, close if errors.
* **USB VBUS unconnected** — board only powers from 12 V (U2 needs it
  regardless), so there is no USB/12 V power-mux question at all.
* **Screw terminals + pigtails instead of PCB-mount J1962** — PCB-mount
  OBD connectors are bulky, nonstandard in KiCad, and would dictate the
  enclosure. Pigtails through cable holes keep the case small and let the
  connectors live where the cable run wants them.

* **LSM6DSV16X + MMC5983MA for 9-axis motion** — the WingMan has its own
  sensors, but their data is not available to the gateway. The
  LIS2MDL magnetometer was rejected because it was out of stock with a 24-week
  lead time in December 2026.
* **GNSS as a connector, not a chip** — the board sits under the seat next to the
  Wi-Fi antenna, a bad place for a GNSS antenna. J5 takes an external receiver.
* **No barometer** — the ECU already reports barometric pressure and intake
  temperature. An I²C barometer can plug into J4 if that changes.

## Bench rig (before the PCB exists)

* ESP32-C3-DevKitM-1
* TLIN1027DRQ1 on an SOIC-8→DIP adapter, with the three 10k pull-ups
* SN65HVD230 breakout module (ubiquitous, has a 120 Ω terminator onboard)
* 12 V bench supply; wire per the same net names
* GPIO map identical to the PCB (config.rs), so firmware is unchanged

## Power budget

| Rail | Consumer | Est. |
|---|---|---|
| 3.3 V | ESP32-C3 Wi-Fi peak | ~350 mA |
| 3.3 V | K-Line pull-ups + SN65HVD230 | ~15 mA |
| 3.3 V | LEDs + motion sensors | <10 mA |
| 12 V | K pull-up (K low) | ~23 mA |
| 12 V | WingMan (through J2) | per its spec, fused at 1.85 A total |

TSR 1-2433 @ 1 A leaves ~2.5× headroom on 3.3 V, before anything on J4 or J5.
