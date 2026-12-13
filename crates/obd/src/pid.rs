//! SAE J1979 mode 01 PID encoding from an SDS sensor snapshot.

use sds::SensorSnapshot;

/// PIDs we implement. The supported-PID bitmaps (0x00/0x20/0x40) are derived
/// from this list, so adding a PID here automatically advertises it.
///
/// TUNE: after the M2 bench sniff, extend/trim this to what the WingMan
/// actually requests. Every PID it wants that we can serve — serve; PIDs we
/// can't map to SDS data are better left un-advertised than served with
/// zeros.
pub const SUPPORTED: &[u8] = &[
    0x01, // monitor status (MIL + DTC count)
    0x05, // engine coolant temperature
    0x0B, // intake manifold absolute pressure
    0x0C, // engine RPM
    0x0D, // vehicle speed
    0x0F, // intake air temperature
    0x1C, // OBD standard conformance
    0x33, // absolute barometric pressure
    0x42, // control module voltage
    0x11, // throttle position
];

/// Value reported for PID 0x1C ("OBD standards this vehicle conforms to").
///
/// TUNE: 0x05 = "Not OBD compliant" is the honest answer for a 2017 EU
/// motorcycle; if the WingMan refuses to proceed on that, 0x06 (EOBD) is the
/// pragmatic lie.
pub const OBD_STANDARD: u8 = 0x05;

/// Encoded PID data (without the leading 0x41/pid bytes).
pub struct PidData {
    pub buf: [u8; 4],
    pub len: usize,
}

impl PidData {
    fn one(a: u8) -> Self {
        Self {
            buf: [a, 0, 0, 0],
            len: 1,
        }
    }
    fn two(a: u8, b: u8) -> Self {
        Self {
            buf: [a, b, 0, 0],
            len: 2,
        }
    }
    fn four(bytes: [u8; 4]) -> Self {
        Self { buf: bytes, len: 4 }
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

/// Bitmap for the "supported PIDs" meta-PIDs 0x00, 0x20, 0x40.
/// Bit 31 (MSB of byte 0) = base+1, ..., bit 0 = base+32.
fn supported_bitmap(base: u8) -> [u8; 4] {
    let mut bits: u32 = 0;
    for &pid in SUPPORTED {
        let rel = pid as i32 - base as i32;
        if (1..=32).contains(&rel) {
            bits |= 1 << (32 - rel);
        }
    }
    // Chain bit: bit 0 of each bitmap says "the next bitmap exists",
    // i.e. some supported PID lies beyond base+0x20.
    if SUPPORTED.iter().any(|&p| p > base + 0x20) {
        bits |= 1;
    }
    bits.to_be_bytes()
}

/// Temperature to J1979 offset encoding (A = t + 40), clamped.
fn temp_byte(t_c: i16) -> u8 {
    (t_c + 40).clamp(0, 255) as u8
}

/// Encode mode 01 PID data from the snapshot.
/// Returns `None` for unsupported PIDs → the server sends no response,
/// which is the correct behaviour on a functional request.
///
/// `dtc_count` is `None` while the stored DTCs are unknown; PID 0x01 is then
/// left unanswered rather than claiming "no faults".
pub fn encode(pid: u8, snap: &SensorSnapshot, dtc_count: Option<u8>) -> Option<PidData> {
    match pid {
        0x00 | 0x20 | 0x40 => Some(PidData::four(supported_bitmap(pid))),
        0x01 => {
            // Byte A: MIL bit 7 + DTC count (0..=127). B..D: monitor
            // status — report "no monitors supported" (all zero) which is
            // legal for a non-OBD vehicle.
            let count = dtc_count?;
            let a = (u8::from(count > 0) << 7) | count.min(0x7F);
            Some(PidData::four([a, 0x00, 0x00, 0x00]))
        }
        0x05 => Some(PidData::one(temp_byte(snap.ect_c))),
        0x0B => Some(PidData::one(snap.iap_kpa)),
        0x0C => {
            // RPM: value = raw / 4.
            let v = (snap.rpm as u32 * 4).min(0xFFFF) as u16;
            let [a, b] = v.to_be_bytes();
            Some(PidData::two(a, b))
        }
        0x0D => Some(PidData::one(snap.speed_kmh)),
        0x0F => Some(PidData::one(temp_byte(snap.iat_c))),
        0x11 => {
            // Throttle: percent → A * 100/255.
            Some(PidData::one(
                ((snap.tps_pct as u32 * 255) / 100).min(255) as u8
            ))
        }
        0x1C => Some(PidData::one(OBD_STANDARD)),
        0x33 => Some(PidData::one(snap.baro_kpa)),
        0x42 => {
            // Control module voltage, mV, big-endian.
            let [a, b] = snap.batt_mv.to_be_bytes();
            Some(PidData::two(a, b))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> SensorSnapshot {
        SensorSnapshot {
            valid: true,
            rpm: 4620,
            tps_pct: 50,
            ect_c: 90,
            iat_c: 25,
            iap_kpa: 98,
            baro_kpa: 101,
            batt_mv: 14_200,
            speed_kmh: 88,
            gear: 4,
        }
    }

    #[test]
    fn bitmap_0x00_advertises_supported_pids() {
        let bits = u32::from_be_bytes(supported_bitmap(0x00));
        // PID 0x0C → bit (32 - 12) = 20.
        assert_ne!(bits & (1 << 20), 0, "rpm advertised");
        // PID 0x0D → bit 19.
        assert_ne!(bits & (1 << 19), 0, "speed advertised");
        // PID 0x02 (freeze frame) not supported.
        assert_eq!(bits & (1 << 30), 0);
        // Chain bit set (we have PIDs > 0x20).
        assert_ne!(bits & 1, 0);
    }

    #[test]
    fn bitmap_0x40_terminates_chain() {
        let bits = u32::from_be_bytes(supported_bitmap(0x40));
        // 0x42 → rel 2 → bit 30.
        assert_ne!(bits & (1 << 30), 0);
        assert_eq!(bits & 1, 0, "no PIDs above 0x60");
    }

    #[test]
    fn rpm_encoding() {
        let d = encode(0x0C, &snap(), Some(0)).unwrap();
        // 4620 rpm * 4 = 18480 = 0x4830.
        assert_eq!(d.as_slice(), &[0x48, 0x30]);
    }

    #[test]
    fn coolant_and_iat_offset() {
        assert_eq!(encode(0x05, &snap(), Some(0)).unwrap().as_slice(), &[130]);
        assert_eq!(encode(0x0F, &snap(), Some(0)).unwrap().as_slice(), &[65]);
    }

    #[test]
    fn speed_passthrough() {
        assert_eq!(encode(0x0D, &snap(), Some(0)).unwrap().as_slice(), &[88]);
    }

    #[test]
    fn mil_and_dtc_count() {
        let d = encode(0x01, &snap(), Some(2)).unwrap();
        assert_eq!(d.as_slice()[0], 0x82);
        let d = encode(0x01, &snap(), Some(0)).unwrap();
        assert_eq!(d.as_slice()[0], 0x00);
        assert!(encode(0x01, &snap(), None).is_none());
    }

    #[test]
    fn voltage_millivolts() {
        let d = encode(0x42, &snap(), Some(0)).unwrap();
        assert_eq!(d.as_slice(), &14_200u16.to_be_bytes());
    }

    #[test]
    fn unsupported_pid_is_none() {
        assert!(encode(0x0A, &snap(), Some(0)).is_none());
    }
}
