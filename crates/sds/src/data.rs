//! Decoding of the SDS "all sensors" block (ReadDataByLocalIdentifier 0x08).
//!
//! ─────────────────────────────────────────────────────────────────────────
//! EVERYTHING IN THIS FILE'S DEFAULT LAYOUT IS LOW CONFIDENCE — `TUNE`.
//!
//! The response payload is `61 08 <data...>` with ~52 data bytes. Byte
//! offsets and scaling formulas below are assembled from community
//! reverse-engineering of Suzuki SDS (ECUhacking.net threads covering
//! GSX-R/SV650/DL650 K-series ECUs). They differ between models and model
//! years. Milestone M1 verifies each field on the actual DL650XAL7 by
//! comparing logged raw frames against the dash — update
//! [`SdsLayout::DL650A_L7`] as fields are confirmed and record results in
//! docs/01-sds-protocol.md.
//! ─────────────────────────────────────────────────────────────────────────
//!
//! Offsets are relative to the start of the *data* area, i.e. offset 0 is
//! the first byte after `61 08`.

/// How a raw value is extracted from the data block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raw {
    /// Single byte at `offset`.
    U8 { offset: usize },
    /// Big-endian u16 at `offset`.
    U16Be { offset: usize },
    /// `a * 255 + b` — a Suzuki oddity repeatedly reported for RPM.
    U16Base255 { offset: usize },
}

impl Raw {
    fn extract(self, data: &[u8]) -> Option<i32> {
        match self {
            Raw::U8 { offset } => data.get(offset).map(|&b| b as i32),
            Raw::U16Be { offset } => {
                let hi = *data.get(offset)? as i32;
                let lo = *data.get(offset + 1)? as i32;
                Some(hi * 256 + lo)
            }
            Raw::U16Base255 { offset } => {
                let hi = *data.get(offset)? as i32;
                let lo = *data.get(offset + 1)? as i32;
                Some(hi * 255 + lo)
            }
        }
    }
}

/// Linear scaling: `value = (raw * mul + add) / div`, integer math.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale {
    pub mul: i32,
    pub add: i32,
    pub div: i32,
}

impl Scale {
    pub const IDENTITY: Scale = Scale {
        mul: 1,
        add: 0,
        div: 1,
    };

    fn apply(self, raw: i32) -> i32 {
        (raw * self.mul + self.add) / self.div
    }
}

/// One field: where it lives and how to scale it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpec {
    pub raw: Raw,
    pub scale: Scale,
}

impl FieldSpec {
    fn decode(self, data: &[u8]) -> Option<i32> {
        self.raw.extract(data).map(|r| self.scale.apply(r))
    }
}

/// Byte map of the LID 0x08 data block. `None` = field not present / not yet
/// located; the decoder then reports 0, so also drop the matching PID from
/// `obd::pid::SUPPORTED`.
#[derive(Debug, Clone, Copy)]
pub struct SdsLayout {
    /// Engine speed, output unit: RPM.
    pub rpm: Option<FieldSpec>,
    /// Throttle position, output unit: percent (0–100).
    pub tps_pct: Option<FieldSpec>,
    /// Engine coolant temperature, output unit: °C.
    pub ect_c: Option<FieldSpec>,
    /// Intake air temperature, output unit: °C.
    pub iat_c: Option<FieldSpec>,
    /// Intake air (manifold absolute) pressure, output unit: kPa.
    pub iap_kpa: Option<FieldSpec>,
    /// Barometric pressure, output unit: kPa.
    pub baro_kpa: Option<FieldSpec>,
    /// Battery voltage, output unit: millivolts.
    pub batt_mv: Option<FieldSpec>,
    /// Vehicle speed, output unit: km/h.
    pub speed_kmh: Option<FieldSpec>,
    /// Gear position, raw (0 = neutral).
    pub gear: Option<FieldSpec>,
}

impl SdsLayout {
    /// TUNE: candidate layout for the DL650XAL7 (L7, 2017).
    ///
    /// Sources and confidence per field — verify each in M1:
    /// * `rpm`     @16..17, `a*255+b`      — widely reported for K-series SDS.
    /// * `tps_pct` @18, `(raw-55)*100/(255-55)` approximated as
    ///   `(raw*100-5500)/200` — closed/WOT raw endpoints (0x37/0xFF) vary
    ///   per throttle body; calibrate on the bike.
    /// * `ect_c`   @21, `raw/1.6 - 30` → `(raw*10-480)/16`.
    /// * `iat_c`   @22, same formula as ECT.
    /// * `iap_kpa` @19, `raw*4/3` (≈ 0–170 kPa span) — weak source.
    /// * `baro_kpa`@23, same scaling as IAP — weak source.
    /// * `batt_mv` @24, `raw*20/255` volts → `raw*20000/255` mV.
    /// * `speed`   @26, `raw*2` km/h.
    /// * `gear`    @27, raw value 0..6.
    pub const DL650A_L7: SdsLayout = SdsLayout {
        rpm: Some(FieldSpec {
            raw: Raw::U16Base255 { offset: 16 },
            scale: Scale::IDENTITY,
        }),
        tps_pct: Some(FieldSpec {
            raw: Raw::U8 { offset: 18 },
            scale: Scale {
                mul: 100,
                add: -5500,
                div: 200,
            },
        }),
        iap_kpa: Some(FieldSpec {
            raw: Raw::U8 { offset: 19 },
            scale: Scale {
                mul: 4,
                add: 0,
                div: 3,
            },
        }),
        ect_c: Some(FieldSpec {
            raw: Raw::U8 { offset: 21 },
            scale: Scale {
                mul: 10,
                add: -480,
                div: 16,
            },
        }),
        iat_c: Some(FieldSpec {
            raw: Raw::U8 { offset: 22 },
            scale: Scale {
                mul: 10,
                add: -480,
                div: 16,
            },
        }),
        baro_kpa: Some(FieldSpec {
            raw: Raw::U8 { offset: 23 },
            scale: Scale {
                mul: 4,
                add: 0,
                div: 3,
            },
        }),
        batt_mv: Some(FieldSpec {
            raw: Raw::U8 { offset: 24 },
            scale: Scale {
                mul: 20_000,
                add: 0,
                div: 255,
            },
        }),
        speed_kmh: Some(FieldSpec {
            raw: Raw::U8 { offset: 26 },
            scale: Scale {
                mul: 2,
                add: 0,
                div: 1,
            },
        }),
        gear: Some(FieldSpec {
            raw: Raw::U8 { offset: 27 },
            scale: Scale::IDENTITY,
        }),
    };
}

/// Decoded live data, in the units the OBD side wants.
///
/// `valid` is false until the first successful decode and after a session
/// drop; the OBD server should then answer with conservative defaults or
/// stop responding (see obd crate).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SensorSnapshot {
    pub valid: bool,
    pub rpm: u16,
    pub tps_pct: u8,
    pub ect_c: i16,
    pub iat_c: i16,
    pub iap_kpa: u8,
    pub baro_kpa: u8,
    pub batt_mv: u16,
    pub speed_kmh: u8,
    pub gear: u8,
}

impl SensorSnapshot {
    /// Decode from the data area of a positive LID 0x08 response
    /// (payload minus the leading `61 08`).
    ///
    /// Returns `None` if the block is too short for any field in `layout`, so
    /// a missing byte is never reported as a real zero. Fields the layout
    /// itself leaves out (`None`) decode to 0.
    pub fn decode(layout: &SdsLayout, data: &[u8]) -> Option<Self> {
        let field = |spec: Option<FieldSpec>| spec.map_or(Some(0), |f| f.decode(data));
        let byte = |spec| field(spec).map(|v| v.clamp(0, 255) as u8);
        let word = |spec| field(spec).map(|v| v.clamp(0, 65_535) as u16);
        let temperature = |spec| field(spec).map(|v| v.clamp(-40, 215) as i16);

        Some(Self {
            valid: true,
            rpm: word(layout.rpm)?,
            tps_pct: byte(layout.tps_pct)?.min(100),
            ect_c: temperature(layout.ect_c)?,
            iat_c: temperature(layout.iat_c)?,
            iap_kpa: byte(layout.iap_kpa)?,
            baro_kpa: byte(layout.baro_kpa)?,
            batt_mv: word(layout.batt_mv)?,
            speed_kmh: byte(layout.speed_kmh)?,
            gear: byte(layout.gear)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic data block exercising the default layout.
    fn synthetic() -> [u8; 52] {
        let mut d = [0u8; 52];
        // rpm = 18*255 + 30 = 4620
        d[16] = 18;
        d[17] = 30;
        // tps raw 0xFF → (255*100 - 5500)/200 = 100 (clamped anyway)
        d[18] = 0xFF;
        // iap raw 75 → 100 kPa
        d[19] = 75;
        // ect raw 128 → (1280-480)/16 = 50 °C
        d[21] = 128;
        // iat raw 80 → (800-480)/16 = 20 °C
        d[22] = 80;
        // baro raw 75 → 100 kPa
        d[23] = 75;
        // batt raw 163 → 163*20000/255 = 12784 mV
        d[24] = 163;
        // speed raw 44 → 88 km/h
        d[26] = 44;
        // gear 3
        d[27] = 3;
        d
    }

    #[test]
    fn decodes_synthetic_block() {
        let s = SensorSnapshot::decode(&SdsLayout::DL650A_L7, &synthetic()).unwrap();
        assert!(s.valid);
        assert_eq!(s.rpm, 4620);
        assert_eq!(s.tps_pct, 100);
        assert_eq!(s.iap_kpa, 100);
        assert_eq!(s.ect_c, 50);
        assert_eq!(s.iat_c, 20);
        assert_eq!(s.baro_kpa, 100);
        assert_eq!(s.batt_mv, 12_784);
        assert_eq!(s.speed_kmh, 88);
        assert_eq!(s.gear, 3);
    }

    #[test]
    fn ect_formula_spot_values() {
        // raw 48 → 0 °C, raw 208 → 100 °C per the a/1.6 - 30 formula.
        let f = SdsLayout::DL650A_L7.ect_c.unwrap();
        assert_eq!(
            f.decode(&{
                let mut d = [0u8; 30];
                d[21] = 48;
                d
            })
            .unwrap(),
            0
        );
        assert_eq!(
            f.decode(&{
                let mut d = [0u8; 30];
                d[21] = 208;
                d
            })
            .unwrap(),
            100
        );
    }

    /// Truncated data must neither panic nor turn into fake zeros.
    #[test]
    fn short_block_is_rejected() {
        let block = synthetic();
        // Gear at offset 27 is the last field of the layout.
        assert!(SensorSnapshot::decode(&SdsLayout::DL650A_L7, &block[..27]).is_none());
        assert!(SensorSnapshot::decode(&SdsLayout::DL650A_L7, &block[..28]).is_some());
    }

    /// A field the layout leaves out does not invalidate the block.
    #[test]
    fn unmapped_field_is_not_an_error() {
        let layout = SdsLayout {
            gear: None,
            ..SdsLayout::DL650A_L7
        };
        let s = SensorSnapshot::decode(&layout, &synthetic()[..27]).unwrap();
        assert_eq!((s.speed_kmh, s.gear), (88, 0));
    }
}
