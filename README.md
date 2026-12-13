# suzuki-canbus

K-Line → CAN gateway: makes a 2017 Suzuki V-Strom DL650 (SDS diagnostics,
ISO 14230 over K-Line) speak OBD-II over CAN (ISO 15765-4) so a RideLink
WingMan Pro can read live data from it.

```
Suzuki ECU ── K-Line/SDS ── [ESP32-C3 gateway] ── CAN/OBD-II ── WingMan Pro
                             continuous 6–7 Hz      answered from cache
                             background polling      in <5 ms
```

## Layout

| Path | What |
|---|---|
| `crates/sds` | SDS/KWP2000 codec + session state machine (`no_std`, host-tested) |
| `crates/obd` | OBD-II server logic + minimal ISO-TP (`no_std`, host-tested) |
| `firmware/` | ESP32-C3 binary — embassy tasks: K-Line poller, OBD server, Wi-Fi console (own workspace, cross-compiles) |
| `hardware/` | KiCad schematic and layout, BOM, wiring ground truth for the rev A PCB |
| `case/` | Parametric OpenSCAD enclosure |
| `docs/` | Plan, protocol notes, tunables index, bring-up checklist |

## Prototype

![Illustration of the bench prototype on perfboard: an ESP32-C3-DevKitM-1 wired to a TLIN1027 K-Line transceiver and an SN65HVD230 CAN module, powered from the bike's 12 V through a fuse, a diode and a 3.3 V buck converter, with screw terminals to the bike and WingMan OBD2 connectors](hardware/prototype.svg)

This layout is illustrative and not verified hardware; [hardware/README.md](hardware/README.md) is the authority for wiring.

## PCB

The rev A board has the same circuit on one PCB, plus motion sensors, LEDs and two
optional connectors. It has not been built yet.

![3D rendering of the rev A board: screw terminals on the left edge, the power input along the top, the ESP32-C3 module on the right edge, and the GNSS, I2C and USB-C connectors along the bottom edge](hardware/board.jpg)

The wiring between the parts as a schematic. Click it for the PDF:

[![Schematic of the rev A board in seven blocks: power input, K-Line transceiver, CAN transceiver, ESP32-C3 module, motion sensors, USB-C, and LEDs with test points and expansion connectors](hardware/schematic.png)](hardware/kicad/gateway-schematic.pdf)

The same wiring as copper tracks, red on the top side and blue on the bottom. The
ground areas that fill both sides are left out:

![Routed tracks of the rev A board: wide 12 V tracks run from the bike terminal along the top edge to the voltage converter, thin signal tracks connect the transceivers and sensors to the ESP32-C3 module](hardware/tracks.svg)

## Getting the hardware

Build the prototype first and try it on the bike. Order the PCB afterwards.
Prices and stock below are from December 2026.

### Building it from breakouts

| Function | Part | Notes |
|---|---|---|
| Controller | ESP32-C3-DevKitM-1, about $8 ([Mouser](https://www.mouser.com/ProductDetail/Espressif-Systems/ESP32-C3-DevKitM-1-N4X?qs=olJun0bQHM8KNNDD%2BFT48A%3D%3D), [DigiKey](https://www.digikey.com/en/products/detail/espressif-systems/ESP32-C3-DEVKITM-1-N4X/25587617)) | The shops now sell the N4X variant; the firmware has not been tried on it |
| CAN | [Waveshare SN65HVD230 board](https://botland.store/can-bus-modules/6960-sn65hvd230-can-board-waveshare-3945-5904422300715.html), €4.90 | Has a fixed 120 Ω terminator, R2 in its [schematic](https://files.waveshare.com/upload/c/c5/SN65HVD230-CAN-Board-Schematic.pdf). Unsolder it if the bus must stay unterminated |
| K-Line | [TLIN1027DRQ1](https://www.digikey.ee/en/products/detail/texas-instruments/TLIN1027DRQ1/13563166), €0.85, on a [SOIC-8 to DIP adapter](https://www.artekit.eu/products/breakout-boards/bbadapters/soic-to-dip/soic-8-to-dip-adapter/) | No ready-made module fits. TI's TLIN2029EVM does not work: its chip cuts the fast-init pulse short |
| 3.3 V supply | [Traco TSR 1-2433](https://www.buerklin.com/en/dc-dc-converter-3-3v-3-3w-78/p/26k2076) | Three leaded pins, fits perfboard directly |
| Accelerometer, gyroscope | [SparkFun LSM6DSV16X, Qwiic](https://www.sparkfun.com/sparkfun-6dof-imu-breakout-lsm6dsv16x-qwiic.html) ([micro version](https://www.berrybase.de/en/sparkfun-qwiic-micro-6dof-imu-breakout-lsm6dsv16x)) | Optional. The default address can differ from the PCB's 0x6A |
| Magnetometer | [SparkFun MMC5983MA, Qwiic](https://www.digikey.com/en/products/detail/sparkfun-electronics/SEN-19921/16653188), about $18.50 | Optional |

Leaded substitutes for the surface-mount protection parts:

| PCB part | Leaded part |
|---|---|
| F1 | [Bourns MF-RX185/72](https://www.digikey.co.uk/en/products/detail/bourns-inc/MF-RX185-72-0/1232768) |
| D1 | 1N5822 |
| D2 | [P6KE22A](https://www.digikey.ca/en/products/detail/taiwan-semiconductor-corporation/P6KE22A/1050351), clamps at 30.6 V |
| D4 | [P6KE22CA](https://www.digikey.at/en/products/detail/littelfuse-inc/P6KE22CA/688080) |
| R1 | Any 510 Ω resistor rated 0.5 W or more |

A breadboard is fine on the bench. On the bike, use soldered perfboard:
vibration loosens breadboard contacts.

### Ordering an assembled board in Europe

| Service | Fit |
|---|---|
| [AISLER](https://aisler.net/en/products/assembly) (Germany) | Recommended. Assembles from one board, mixes surface-mount and leaded parts, buys the parts itself and reads KiCad files directly. 6 to 9 working days. [Pricing overview](https://community.aisler.net/t/our-simple-pricing/102); the real price appears after the upload |
| [Eurocircuits](https://www.eurocircuits.com/services/pcb-assembly-capabilities/) (Belgium) | Also assembles from one board. Ask first whether they accept private customers |
| [Beta LAYOUT](https://eu.beta-layout.com/pcb/layout/general/) (Germany) | Also draws layouts, but [sells to businesses only](https://de.beta-layout.com/agb/) |

A parts list alone is not enough for any of them; they need the layout in
`hardware/kicad/`. Work through the checklist in
[hardware/README.md](hardware/README.md) before you order.

### Printing the case

Send [case/base.stl](case/base.stl), [case/lid.stl](case/lid.stl) and
[case/usb_plug.stl](case/usb_plug.stl) to a printer or a print service. After
changing anything in `case/gateway_case.scad`, export all three again:

```sh
cd case
openscad -D 'part="base"' -o base.stl gateway_case.scad
openscad -D 'part="lid"'  -o lid.stl  gateway_case.scad
openscad -D 'part="usb_plug"' -o usb_plug.stl gateway_case.scad
```

- **Material:** ASA for the base and the lid; PETG also works. PLA softens in the
  heat under the seat. The USB plug needs a soft material, TPU.
- **Print setup:** no supports, orientation as exported.

Parts to buy for the case:

| Part | Quantity | Use |
|---|---|---|
| Cable gland M12 × 1.5 with lock nut, for example LAPP SKINTOP ST-M 12 and GMP-GL-M 12 | 2 | Seals the cables and holds them against a pull |
| Soft silicone sponge cord, 2 mm | 35 cm | Seal in the groove under the lid |
| Screw for plastic, M2.5 × 6, pan head | 4 | Board |
| Screw for plastic, M2.5 × 12, countersunk | 4 | Lid |

- **Cables:** the glands fit round cables of 3.5 to 7 mm. Measure yours before you
  order the print.
- **GNSS and I²C connectors:** both sit behind thin panels in the side wall. Cut a
  panel out with a knife before you install the board, and seal the gap around the
  cable with silicone.
- **Mounting:** under the seat with the cables pointing down. Water then runs off,
  and the drain hole between the glands is the lowest point. Keep that hole open.
- **Coating:** the case keeps splashes out, but not condensation. Coat the board as
  described in [hardware/README.md](hardware/README.md#protection-against-moisture).

The case is splash-proof at best, not waterproof, and nobody has tested it yet.
Closed, it is 110 × 63 × 29 mm; the glands add about 22 mm on the cable side.

## Build

```sh
cargo test                      # host tests for the protocol crates
cd firmware && cargo build --release   # needs: rustup target add riscv32imc-unknown-none-elf
cargo run --release             # flash + monitor (needs: cargo install espflash)
```

## Status

Code-complete for the bench, **nothing verified against the bike yet**.
Every assumption made blind is indexed in [docs/05-tunables.md](docs/05-tunables.md);
start at [docs/04-bringup-checklist.md](docs/04-bringup-checklist.md).

## License

Licensed under the [European Union Public Licence 1.2](LICENSE) (EUPL-1.2).
This covers the firmware, the crates, the hardware design, the case and the
documentation.

One exception: `hardware/kicad/gateway.pretty/` is a modified footprint from the
KiCad library and stays under that library's
[CC-BY-SA 4.0 licence](https://www.kicad.org/libraries/license/).
