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
