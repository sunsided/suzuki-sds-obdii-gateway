# Gateway hardware — rev A

Ground truth for the circuit. The netlist (`gateway.net`) and BOM (`BOM.csv`)
are generated from this document; if they ever disagree, this file wins.

**Status: designed blind — not yet ERC-checked in KiCad, not yet built.**
Verification steps at the bottom are mandatory before ordering.

## Block diagram

```
                bike side                                WingMan side
J1 (screw terminal, from OBD2 male pigtail)      J2 (screw terminal, to OBD2 female pigtail)
 1: +12V ──F1──D1──┬────────────────────────────────────── 1: +12V
 2: GND ───────────┼─────────────┬───────────────────────── 2: GND
 3: K ─────┐       │             │              ┌────────── 3: CAN-H
           │   D2(TVS) C1     ┌──┴───┐          │  ┌─────── 4: CAN-L
           │       │   │      │  U4  │3.3V      │  │
        R1(510Ω)   │   │      │ buck ├──┬─▶ U1 ESP32-C3-WROOM-02
           │       ▼   ▼      └──────┘  │       │  │
   +12V────┴──▶ U2 TLIN1027 ◀─ UART1 ───┘   U3 SN65HVD230
   (VS pin)        (K-line)  GPIO4/5        (CAN, GPIO6/7)
```

## Pin-accurate wiring

Pin numbers verified against: TI TLIN1027-Q1 (SLLSF58B) and ST L9637
datasheets (SO-8), Espressif
ESP32-C3-WROOM-02 datasheet v1.7, TI SN65HVD230 datasheet.

### U1 — ESP32-C3-WROOM-02-N4 (18-pin module)

| Pin | Name | Connects to |
|----:|------|-------------|
| 1 | 3V3 | +3V3 rail, C6 100nF + C3 22µF to GND |
| 2 | EN | R2 10k → +3V3, C7 1µF → GND, SW2 (reset) → GND |
| 3 | IO4 | `SDS_TX` → U2 pin 4 (TX) |
| 4 | IO5 | `SDS_RX` ← U2 pin 1 (RX) |
| 5 | IO6 | `CAN_TX` → U3 pin 1 (D) |
| 6 | IO7 | `CAN_RX` ← U3 pin 4 (R) |
| 7 | IO8 | R4 10k → +3V3 (boot strap) |
| 8 | IO9 | SW1 (boot) → GND (internal pull-up) |
| 9, 19 | GND | GND (19 = thermal pad — stitch with vias) |
| 10 | IO10 | — |
| 11 | RXD/IO20 | test point TP4 (spare UART0) |
| 12 | TXD/IO21 | test point TP5 (spare UART0) |
| 13 | IO18 | USB D− → J3 |
| 14 | IO19 | USB D+ → J3 |
| 15 | IO3 | R8 1k → D3 LED → GND |
| 16 | IO2 | R5 10k → +3V3 (boot strap, else unused) |
| 17 | IO1 | — |
| 18 | IO0 | — |

### U2 — TLIN1027DRQ1 (SOIC-8) — K-Line transceiver

Alternative without any board change: ST **E-L9637D** (tape and reel:
E-L9637D013TR). Both have RX, TX, GND, K and supply on the same pins; the
other three pins are wired so that they suit either part. The plain order code
`L9637D` is obsolete.

| Pin | TLIN1027 | L9637D | Connects to |
|----:|----------|--------|-------------|
| 1 | RXD | RX | `SDS_RX` → U1 pin 4, R7 10k → +3V3 (open-drain output) |
| 2 | EN | LO | `SDS_EN`: R11 10k → +3V3 (TLIN1027 always in normal mode) |
| 3 | NC | VCC | +3V3, C4 100nF to GND (only the L9637D uses it) |
| 4 | TXD | TX | `SDS_TX` ← U1 pin 3, R12 10k → +3V3 |
| 5 | GND | GND | GND |
| 6 | LIN | K | `KLINE`: J1 pin 3, R1 510 Ω → +12V_PROT, D4 SMAJ18CA → GND |
| 7 | VSUP | VS | +12V_PROT, C5 100nF to GND |
| 8 | NC | LI | +12V_PROT (the L9637D comparator input must not float) |

R12 matters: the TLIN1027 pulls TXD down internally, so without it K would be
held low while U1 boots. On the L9637D the three pull-ups only add to the
built-in ones.

Do not substitute a regular LIN transceiver such as the TLIN1029 or TLIN2029:
they release the bus if TXD stays low too long (TLIN2029A: 20 ms minimum), and
fast init needs 25 ms. This also rules out TI's TLIN2029EVM board as shipped.

R1 = 510 Ω is the ISO 9141 tester-side pull-up (datasheet application
circuit). Dissipation while K is low ≈ 0.28 W → 1206 size, 0.5 W rating.

### U3 — SN65HVD230 (SOIC-8) — CAN transceiver

| Pin | Name | Connects to |
|----:|------|-------------|
| 1 | D | `CAN_TX` ← U1 pin 5 |
| 2 | GND | GND |
| 3 | VCC | +3V3, C8 100nF to GND |
| 4 | R | `CAN_RX` → U1 pin 6 |
| 5 | Vref | n.c. |
| 6 | CANL | J2 pin 4, D5, R6 |
| 7 | CANH | J2 pin 3, D5, JP1 |
| 8 | RS | R3 10k → GND (slope control; low = high-speed mode) |

Termination: JP1 (solder jumper) in series with R6 120 Ω between CANH and
CANL. **TUNE:** leave JP1 open initially — a two-node bus this short usually
works with the WingMan's own termination; close JP1 if the M2 bench sniff
shows errors. D5 = PESD2CAN ESD clamp across CANH/CANL.

### Power input chain

```
J1.1 (+12V, ignition-switched via OBD pin 16)
 └─ F1 polyfuse 1.85A/33V (2920)
     └─ D1 SS34 (reverse polarity, SMA)
         └─ +12V_PROT node:
             ├─ D2 SMBJ20A TVS → GND (clamps load dump at 32.4 V)
             ├─ C1 100 µF/50 V + C2 100 nF → GND
             ├─ U4 pin 1 (Vin)
             ├─ U2 pin 7 (VSUP) + pin 8
             ├─ R1 (K-line pull-up)
             └─ J2.1 (+12V out to WingMan)
```

U4 = TSR 1-2433 (Traco, SIP-3: 1 Vin, 2 GND, 3 Vout; 6.5–36 V in, 3.3 V/1 A
out). Drop-in alternative: Mornsun K7803-1000R3. Both are complete switching
modules — no external inductor, hand-solderable, and the 36 V input rating
plus the TVS covers motorcycle transients.

### J3 — USB-C (flash/debug only)

GCT USB4105 or any USB 2.0 type-C receptacle. D+ → IO19, D− → IO18,
R9/R10 5.1 kΩ CC1/CC2 → GND, shield → GND. **VBUS is left unconnected** —
the board is always powered from the 12 V side (U2 needs it anyway);
this avoids any 5 V back-feed path. Bench flashing: 12 V PSU on, then USB.

### External pigtails (off-board)

| J1 (bike) | wire | OBD2 male plug pin |
|---|---|---|
| 1 +12V | red | 16 |
| 2 GND | black | 4 + 5 |
| 3 K | yellow | 7 |

| J2 (WingMan) | wire | OBD2 female socket pin |
|---|---|---|
| 1 +12V | red | 16 |
| 2 GND | black | 4 + 5 |
| 3 CAN-H | white | 6 |
| 4 CAN-L | green | 14 |

The bike-side OBD2 male plug mates with the existing Suzuki-6-pin→OBD2
adapter cable; the WingMan plugs into the female socket.

## Layout notes (for whoever routes the board)

* **Antenna keep-out:** U1's antenna end must overhang the PCB edge or sit
  over a copper-free zone per the WROOM-02 datasheet — no copper on any
  layer under the antenna, module at board edge.
* Keep U3→J2 CANH/CANL as a short parallel pair.
* K-line is slow (10.4 kbaud) — routing is uncritical, but keep D4 close
  to J1.
* Power chain F1→D1→D2→C1→U4 in a straight line near J1; U4 needs no
  special layout (integrated module).
* GND: single solid pour, stitch U1 pin 19 pad with ≥4 vias.
* Board fits 60 × 45 mm comfortably; 2-layer, 1 oz, 0.2 mm min trace —
  well within any fab's cheapest tier.

## Ordering (JLCPCB-style)

1. Import `gateway.net` into KiCad pcbnew (File → Import Netlist) **or**
   redraw the schematic from the tables above (~1 h) to get ERC checking —
  strongly recommended, this design has not seen ERC yet.
2. Route per notes above; export Gerbers + drill.
3. Upload to fab; for assembly, upload BOM.csv + generated CPL. Fill in the
   fab's own part numbers for each MPN at order time (deliberately not
   hard-coded here — stock rotates).
4. Hand-solder afterwards: J1/J2 terminals, U4 module, J3 if not assembled.

## Verification before ordering (mandatory)

- [ ] Redraw/ERC in KiCad; zero errors.
- [ ] Cross-check U1/U2/U3 pin numbers against the tables above.
- [ ] Confirm TSR 1-2433 (or K7803) pinout printed on the part: IN/GND/OUT.
- [ ] Breadboard the whole circuit with a DevKitM-1 first (docs/04).
