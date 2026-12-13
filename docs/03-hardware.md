# Hardware — design rationale

Authoritative wiring/netlist/BOM: [`hardware/README.md`](../hardware/README.md),
[`hardware/gateway.net`](../hardware/gateway.net), [`hardware/BOM.csv`](../hardware/BOM.csv).
This file records the *why*.

## Key decisions

* **ESP32-C3-WROOM-02** — RISC-V (stable-Rust target riscv32imc), built-in
  TWAI (CAN) controller, native USB for flashing, Wi-Fi for the console,
  castellated module = hand-reworkable. C6 would offer a second TWAI, but
  one is enough and C3 support in esp-hal/embassy is the most mature.
* **L9637D at 3.3 V** — the datasheet allows VCC 3–7 V (verified: ST L9637
  datasheet, "Stabilized Voltage 3–7 V"), so the whole logic side runs on a
  single 3.3 V rail. No level shifting. VS pin takes raw (protected) 12 V.
  The 510 Ω K pull-up to +12 V is the ISO 9141 tester-side value from the
  datasheet's application circuit.
* **SN65HVD230** — 3.3 V-native CAN transceiver, no 5 V rail needed anywhere.
* **Traco TSR 1-2433 buck module** (alt: Mornsun K7803-1000R3) — integrated
  switching regulator, 6.5–36 V in, 1 A out, three THT pins. Chosen over a
  discrete buck IC because: no inductor/feedback layout to get wrong on a
  blind design, trivially hand-solderable, and unambiguous pinout
  (IN/GND/OUT printed on the part).
* **Protection** — polyfuse → SS34 reverse diode → SMBJ20A TVS → bulk C.
  Motorcycle electrics see load dump and cranking sag; the TVS stands
  off 20 V, above normal charging voltage (~14.5 V), and clamps at 32.4 V max,
  below what the 36 V-rated buck and L9637D (VS max 36 V) tolerate. (An
  SMBJ33A would clamp at 53.3 V — too late.) A 24 V jump start makes it
  conduct and trips the fuse. The fuse must be rated for the clamp voltage,
  not just 12 V: MF-LSMF185/33X is a 33 V part, common 1812 2 A polyfuses
  are 8 V parts.
* **CAN termination on a solder jumper** — the WingMan end's termination is
  unknown until measured. A 20 cm two-node bus at 500 kbit/s tolerates
  almost anything; start open, close if errors.
* **USB VBUS unconnected** — board only powers from 12 V (L9637D needs VS
  regardless), so there is no USB/12 V power-mux question at all.
* **Screw terminals + pigtails instead of PCB-mount J1962** — PCB-mount
  OBD connectors are bulky, nonstandard in KiCad, and would dictate the
  enclosure. Pigtails through cable slots keep the case small and let the
  connectors live where the cable run wants them.

## Bench rig (before the PCB exists)

* ESP32-C3-DevKitM-1
* L9637D on an SOIC-8→DIP adapter (or a ready K-line breakout)
* SN65HVD230 breakout module (ubiquitous, has the 120 Ω option onboard)
* 12 V bench supply; wire per the same net names
* GPIO map identical to the PCB (config.rs), so firmware is unchanged

## Power budget

| Rail | Consumer | Est. |
|---|---|---|
| 3.3 V | ESP32-C3 Wi-Fi peak | ~350 mA |
| 3.3 V | L9637D VCC + SN65HVD230 | ~15 mA |
| 12 V | K pull-up (K low) | ~23 mA |
| 12 V | WingMan (through J2) | per its spec, fused at 1.85 A total |

TSR 1-2433 @ 1 A leaves ~2.5× headroom on 3.3 V.
