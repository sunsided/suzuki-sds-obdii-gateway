//! Central configuration — every TUNE knob of the firmware in one file.
//!
//! Protocol-level tunables live next to the protocol code:
//! * SDS timing: crates/sds/src/timing.rs
//! * SDS byte map: crates/sds/src/data.rs (`SdsLayout::DL650A_L7`)
//! * OBD PID set: crates/obd/src/pid.rs (`SUPPORTED`, `OBD_STANDARD`)

// TUNE: GPIO assignments live in main.rs (esp-hal pins are typed
// peripherals, so they cannot be numeric constants here). Current map,
// whose firmware-driven pins avoid every ESP32-C3 pin with side effects (GPIO2/8/9 strapping,
// GPIO18/19 USB D-/D+):
//
//   GPIO4  UART1 TX → TLIN1027 pin 4 (TXD)  K-Line
//   GPIO5  UART1 RX ← TLIN1027 pin 1 (RXD)  K-Line
//   GPIO6  TWAI TX  → SN65HVD230 pin 1 (D)  CAN
//   GPIO7  TWAI RX  ← SN65HVD230 pin 4 (R)  CAN
//   GPIO3  status LED (rev A board, active high; unused on DevKitM-1)
//
// Wired on the rev A board, not used by the firmware yet:
//
//   GPIO0  I2C SDA, GPIO1 I2C SCL (LSM6DSV16X at 0x6A, MMC5983MA at 0x30)
//   GPIO2  CAN LED, GPIO8 K-Line LED (boot straps, active low)
//   GPIO10 LSM6DSV16X INT1
//   GPIO20 UART0 RX, GPIO21 UART0 TX (GNSS connector J5)
//
// Keep this table in sync with main.rs and hardware/README.md.

/// Wi-Fi debug console.
pub mod console {
    /// TUNE: AP SSID.
    pub const SSID: &str = "vstrom-gw";
    /// AP gateway / console IP. Connect and open http://192.168.4.1/
    pub const GW_IP: &str = "192.168.4.1";
    /// HTTP port.
    pub const PORT: u16 = 80;
    /// TUNE: WPA2 passphrase, 8 to 63 characters. This default is public;
    /// change it before street use (docs/05-tunables.md).
    pub const PASSWORD: &str = "vstrom-gw-sds";

    const _: () = assert!(
        PASSWORD.len() >= 8 && PASSWORD.len() <= 63,
        "WPA2 passphrases are 8 to 63 characters long"
    );
}

/// TUNE: reported VIN (mode 09 PID 02). Replace with the bike's real VIN —
/// the M2 bench sniff shows whether the WingMan validates it at all.
pub const VIN: &[u8; 17] = obd::server::DEFAULT_VIN;

/// Raw SDS frame ring buffer size (console `/log.txt`).
pub const FRAME_LOG_ENTRIES: usize = 64;
