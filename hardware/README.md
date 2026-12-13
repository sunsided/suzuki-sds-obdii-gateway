# Gateway hardware — rev A

The circuit lives in the KiCad 9 project [`kicad/`](kicad/), with a
[PDF of the schematic](kicad/gateway-schematic.pdf). The tables below explain it
pin by pin, `BOM.csv` lists the parts and `placement.csv` their positions. If they ever disagree, stop and check
against the datasheets.

**Status: ERC and DRC clean, but not built or tested.** The tracks were placed
by an autorouter. The steps at the bottom are mandatory before ordering.

![3D rendering of the rev A board: screw terminals on the left edge, the power input along the top, the ESP32-C3 module on the right edge, and the GNSS, I2C and USB-C connectors along the bottom edge](board.jpg)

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
| 7 | IO8 | R4 10k → +3V3 (boot strap), `LED_KLINE` (D7, active low) |
| 8 | IO9 | SW1 (boot) → GND (internal pull-up) |
| 9, 19 | GND | GND (19 = thermal pad — stitch with vias) |
| 10 | IO10 | `IMU_INT` ← U5 pin 4 (INT1) |
| 11 | RXD/IO20 | TP4, J5 pin 3 (UART0, from the GNSS receiver) |
| 12 | TXD/IO21 | TP5, J5 pin 2 (UART0, to the GNSS receiver) |
| 13 | IO18 | USB D− → J3 |
| 14 | IO19 | USB D+ → J3 |
| 15 | IO3 | R8 1k → D3 LED → GND (active high) |
| 16 | IO2 | R5 10k → +3V3 (boot strap), `LED_CAN` (D8, active low) |
| 17 | IO1 | `I2C_SCL`, R17 4.7k → +3V3 |
| 18 | IO0 | `I2C_SDA`, R16 4.7k → +3V3 |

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

### U5 — LSM6DSV16X (LGA-14) — accelerometer and gyroscope

I²C address 0x6A.

| Pin | Name | Connects to |
|----:|------|-------------|
| 1 | SDO/SA0 | GND (selects 0x6A) |
| 2, 3 | SDx, SCx | GND (unused) |
| 4 | INT1 | `IMU_INT` → U1 pin 10 |
| 5 | VDDIO | +3V3, C9 100nF to GND |
| 6, 7 | GND | GND |
| 8 | VDD | +3V3, C10 100nF to GND |
| 9, 10, 11 | INT2, OCS_Aux, SDO_Aux | n.c. |
| 12 | CS | +3V3 (selects I²C) |
| 13 | SCL | `I2C_SCL` |
| 14 | SDA | `I2C_SDA` |

### U6 — MMC5983MA (LGA-16) — magnetometer

I²C address 0x30.

| Pin | Name | Connects to |
|----:|------|-------------|
| 1 | SCL | `I2C_SCL` |
| 2 | VDD | +3V3, C11 1µF to GND |
| 4 | CS | +3V3 (selects I²C) |
| 9, 11 | GND | GND |
| 10 | CAP | C13 10µF to GND |
| 13 | VDDIO | +3V3, C12 100nF to GND |
| 16 | SDA | `I2C_SDA` |
| others | SDO, INT, NC | n.c. |

The steel and the currents of the bike disturb the magnetometer. It needs a
calibration in its final mounting position.

### LEDs

| LED | Colour | Pin | On when |
|---|---|---|---|
| D6 POWER | red | +3V3 through R13 1k | 3.3 V is present |
| D3 STATUS | green | IO3 through R8 1k | IO3 is high |
| D7 K-LINE | yellow | IO8, R14 1k to +3V3 | IO8 is low |
| D8 CAN | yellow | IO2, R15 1k to +3V3 | IO2 is low |

IO2 and IO8 are boot straps that must be high at reset, which is why their LEDs
are active low. The firmware drives none of D3, D7 and D8 yet.

### J4 (I²C) and J5 (GNSS) — optional connectors

Both can stay unpopulated.

| Pin | J4: Qwiic / STEMMA QT, JST SH 1.0 mm | J5: GNSS, JST GH 1.25 mm |
|----:|---|---|
| 1 | GND | +3V3 |
| 2 | +3V3 | `U0TXD` (to the receiver's RX) |
| 3 | `I2C_SDA` | `U0RXD` (from the receiver's TX) |
| 4 | `I2C_SCL` | GND |

**Check the pin order of the receiver cable before you plug it in.** GNSS
receivers do not share one, and many of them need 5 V, which this board does not
have. The ROM bootloader prints on `U0TXD` at every boot; receivers ignore that.

The receiver is external because it needs a view of the sky, and the board sits
under the seat next to its own Wi-Fi antenna. Choose a receiver with its own
backup battery or supercapacitor. That keeps its clock and almanac while the
ignition is off, so it finds a position faster after a stop. Satellite orbit data
is only good for about four hours, so after a night the start is quicker than a
cold one but not instant. A supercapacitor on this board would not help: the four
wires of J5 carry no backup supply.

### Power input chain

```
J1.1 (+12V, ignition-switched via OBD pin 16)
 └─ F1 polyfuse 1.85A/33V (2920)
     └─ D1 B340A (reverse polarity, SMA)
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

## Layout

74 × 54 mm, 2 layers, 1 oz copper, 0.2 mm minimum track, 0.3 mm minimum drill.
Four M2.5 holes, each 4 mm from both edges. Order the gold finish (ENIG): U5 and U6
need the flat surface, and the vias are too small for AISLER's HASL boards.
Checked against [AISLER's ENIG rules](https://community.aisler.net/t/2-layer-hd-design-rules/3732). Rules to keep when you change it:

* **Antenna keep-out:** U1's antenna end must overhang the PCB edge or sit
  over a copper-free zone per the WROOM-02 datasheet — no copper on any
  layer under the antenna, module at board edge.
* No copper directly under U5 and U6 on the top layer, and keep both away from
  the 12 V path.
* Keep U3→J2 CANH/CANL as a short parallel pair.
* K-line is slow (10.4 kbaud) — routing is uncritical, but keep D4 close
  to J1.
* Power chain F1→D1→D2→C1→U4 in a straight line near J1, 1.5 mm wide; U4 needs no
  special layout (integrated module).
* GND: pour on both layers with stitching vias, stitch U1 pin 19 pad with ≥4 vias.

## Ordering

Work through the checklist below first.

| Service | Upload |
|---|---|
| AISLER | `kicad/gateway.kicad_pcb`. It contains the part numbers (`MPN` field), so a separate BOM is not needed |
| Eurocircuits | The board, then `BOM.csv`, then `placement.csv` |

After the upload:

1. Compare every part the service picks with `BOM.csv`. The voltage and power
   ratings and the warnings in the description column still apply to substitutes.
2. Check the rotation of every polarised part, IC and connector in the preview.
   Services do not agree on what 0° means.
3. J4 and J5 are optional. J1, J2 and U4 are leaded and easy to solder by hand. U5
   and U6 have pads underneath and need reflow soldering.

The part numbers also live in the schematic and the board. After a change there,
update `BOM.csv` by hand and run `./export.sh`. It exports `placement.csv`, the PDF
of the schematic and the pictures `board.jpg`, `schematic.png` and `tracks.svg`
again.

## Protection against moisture

Under the seat the board sees condensation all year round, also inside a closed
case. Coat it with a conformal coating for electronics after the bring-up, when
nothing needs to be soldered or measured any more:

1. Clean off flux residue and let the board dry.
2. Cover J1 to J5, both buttons and the antenna end of U1. Coating inside a
   connector or a button breaks the contact.
3. Coat both sides. The 12 V tracks and the pins of J1 and J2 on the bottom matter
   most.

## Verification before ordering (mandatory)

- [x] ERC and DRC in KiCad; zero errors.
- [ ] Build the whole circuit with a DevKitM-1 first and try it on the bike
      (docs/04).
- [ ] Have a second person read the schematic and the layout.
- [ ] Cross-check the pin numbers of U1, U2, U3, U5 and U6 against the datasheets.
- [ ] Confirm TSR 1-2433 (or K7803) pinout printed on the part: IN/GND/OUT.
- [ ] Print the layout at 1:1 and lay the real connectors on it.
