//! ISO 14230-2 frame encoding/decoding.
//!
//! Frame layout (address-information header, the only form SDS uses):
//!
//! ```text
//! [fmt] [target] [source] ([len]) [data ...] [checksum]
//! ```
//!
//! * `fmt = 0x80` → payload length follows in a separate `len` byte.
//! * `fmt = 0x80 | n` (n = 1..=63) → payload length `n` encoded in the format
//!   byte itself, no `len` byte.
//! * `checksum` = 8-bit sum of every preceding byte.
//!
//! Community captures show Suzuki tools using *both* forms (StartCommunication
//! as `81 12 F1 81 05`, data reads as `80 12 F1 02 21 08 AE`), so the encoder
//! takes a [`HeaderMode`] and the decoder accepts either.

/// Maximum payload length we handle. ISO 14230 allows up to 255 with a length
/// byte; the SDS sensor block is ~52 bytes, so 255 gives ample headroom.
pub const MAX_PAYLOAD: usize = 255;
/// Maximum total frame size: fmt + tgt + src + len + payload + checksum.
pub const MAX_FRAME: usize = MAX_PAYLOAD + 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// Payload too long for the chosen header mode / protocol.
    TooLong,
    /// Output buffer too small.
    BufferTooSmall,
    /// Checksum mismatch while decoding.
    BadChecksum { expected: u8, got: u8 },
}

/// How the payload length is encoded in the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HeaderMode {
    /// `fmt = 0x80`, explicit length byte. Matches the captured SDS data
    /// requests (`80 12 F1 02 21 08 AE`).
    ///
    /// TUNE: default because SDS captures predominantly use it; if the ECU
    /// ignores requests, try `LengthInFormat`.
    #[default]
    LengthByte,
    /// `fmt = 0x80 | len` (len <= 63), no length byte. Matches the captured
    /// StartCommunication (`81 12 F1 81 05`).
    LengthInFormat,
}

/// 8-bit additive checksum over `bytes`.
pub fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, b| acc.wrapping_add(*b))
}

/// Encode a KWP2000 frame into `out`, returning the used slice.
pub fn encode<'a>(
    mode: HeaderMode,
    target: u8,
    source: u8,
    payload: &[u8],
    out: &'a mut [u8],
) -> Result<&'a [u8], FrameError> {
    let len = payload.len();
    if len == 0 || len > MAX_PAYLOAD {
        return Err(FrameError::TooLong);
    }
    let (header_len, needs_len_byte) = match mode {
        HeaderMode::LengthInFormat if len <= 0x3F => (3, false),
        // Fall back to a length byte for long payloads even in
        // LengthInFormat mode — there is no other way to express them.
        _ => (4, true),
    };
    let total = header_len + len + 1;
    if out.len() < total {
        return Err(FrameError::BufferTooSmall);
    }
    out[0] = if needs_len_byte {
        0x80
    } else {
        0x80 | (len as u8)
    };
    out[1] = target;
    out[2] = source;
    if needs_len_byte {
        out[3] = len as u8;
    }
    out[header_len..header_len + len].copy_from_slice(payload);
    out[total - 1] = checksum(&out[..total - 1]);
    Ok(&out[..total])
}

/// A decoded frame. Borrows the decoder's internal buffer.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    pub target: u8,
    pub source: u8,
    pub payload: &'a [u8],
}

impl Frame<'_> {
    /// Service ID (first payload byte).
    pub fn sid(&self) -> u8 {
        self.payload[0]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecodeState {
    Fmt,
    Target,
    Source,
    Len,
    Data,
    Checksum,
}

/// Incremental push parser for ISO 14230 frames.
///
/// Feed it bytes one at a time with [`Decoder::push`]; it returns a complete
/// frame when the checksum matches. On checksum failure it reports the error
/// and resynchronises on the next plausible format byte.
///
/// The K-Line is a single wire: everything we transmit is also received back
/// (local echo). The firmware transport is expected to strip the echo before
/// feeding bytes here, but as defence in depth the decoder also exposes the
/// `target` address so callers can drop frames addressed to the ECU (i.e. our
/// own echoed requests) instead of treating them as responses.
pub struct Decoder {
    state: DecodeState,
    fmt: u8,
    target: u8,
    source: u8,
    len: usize,
    got: usize,
    buf: [u8; MAX_PAYLOAD],
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            state: DecodeState::Fmt,
            fmt: 0,
            target: 0,
            source: 0,
            len: 0,
            got: 0,
            buf: [0; MAX_PAYLOAD],
        }
    }

    pub fn reset(&mut self) {
        self.state = DecodeState::Fmt;
        self.got = 0;
    }

    /// Push one received byte. Returns:
    /// * `Ok(Some(frame))` — a complete, checksum-valid frame,
    /// * `Ok(None)` — need more bytes,
    /// * `Err(_)` — checksum failure (decoder has already resynchronised).
    pub fn push(&mut self, byte: u8) -> Result<Option<Frame<'_>>, FrameError> {
        match self.state {
            DecodeState::Fmt => {
                // Address-information header: 0x80..=0xBF.
                if (0x80..=0xBF).contains(&byte) {
                    self.fmt = byte;
                    self.state = DecodeState::Target;
                }
                // Anything else is line noise / mid-frame garbage: skip.
                Ok(None)
            }
            DecodeState::Target => {
                self.target = byte;
                self.state = DecodeState::Source;
                Ok(None)
            }
            DecodeState::Source => {
                self.source = byte;
                let n = (self.fmt & 0x3F) as usize;
                if n == 0 {
                    self.state = DecodeState::Len;
                } else {
                    self.len = n;
                    self.got = 0;
                    self.state = DecodeState::Data;
                }
                Ok(None)
            }
            DecodeState::Len => {
                if byte == 0 {
                    // Zero-length frames don't occur in KWP2000; resync.
                    self.reset();
                    return Ok(None);
                }
                self.len = byte as usize;
                self.got = 0;
                self.state = DecodeState::Data;
                Ok(None)
            }
            DecodeState::Data => {
                self.buf[self.got] = byte;
                self.got += 1;
                if self.got == self.len {
                    self.state = DecodeState::Checksum;
                }
                Ok(None)
            }
            DecodeState::Checksum => {
                let mut sum = self
                    .fmt
                    .wrapping_add(self.target)
                    .wrapping_add(self.source);
                if self.fmt & 0x3F == 0 {
                    sum = sum.wrapping_add(self.len as u8);
                }
                sum = sum.wrapping_add(checksum(&self.buf[..self.len]));
                self.reset();
                if sum == byte {
                    Ok(Some(Frame {
                        target: self.target,
                        source: self.source,
                        payload: &self.buf[..self.len],
                    }))
                } else {
                    Err(FrameError::BadChecksum {
                        expected: sum,
                        got: byte,
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured SDS request: ReadDataByLocalIdentifier(0x08).
    const READ_ALL: &[u8] = &[0x80, 0x12, 0xF1, 0x02, 0x21, 0x08, 0xAE];
    /// Captured SDS request: StartCommunication (fast init).
    const START_COMM: &[u8] = &[0x81, 0x12, 0xF1, 0x81, 0x05];

    #[test]
    fn checksum_matches_captures() {
        assert_eq!(checksum(&READ_ALL[..READ_ALL.len() - 1]), 0xAE);
        assert_eq!(checksum(&START_COMM[..START_COMM.len() - 1]), 0x05);
    }

    #[test]
    fn encode_length_byte_mode() {
        let mut buf = [0u8; MAX_FRAME];
        let f = encode(HeaderMode::LengthByte, 0x12, 0xF1, &[0x21, 0x08], &mut buf).unwrap();
        assert_eq!(f, READ_ALL);
    }

    #[test]
    fn encode_length_in_format_mode() {
        let mut buf = [0u8; MAX_FRAME];
        let f = encode(HeaderMode::LengthInFormat, 0x12, 0xF1, &[0x81], &mut buf).unwrap();
        assert_eq!(f, START_COMM);
    }

    #[test]
    fn long_payload_falls_back_to_length_byte() {
        let payload = [0xAA; 100];
        let mut buf = [0u8; MAX_FRAME];
        let f = encode(HeaderMode::LengthInFormat, 0x12, 0xF1, &payload, &mut buf).unwrap();
        assert_eq!(f[0], 0x80);
        assert_eq!(f[3], 100);
        assert_eq!(f.len(), 4 + 100 + 1);
    }

    fn decode_all(bytes: &[u8]) -> Option<(u8, u8, alloc_free_vec::Vec)> {
        let mut d = Decoder::new();
        for &b in bytes {
            if let Ok(Some(f)) = d.push(b) {
                let mut v = alloc_free_vec::Vec::new();
                v.extend(f.payload);
                return Some((f.target, f.source, v));
            }
        }
        None
    }

    /// Tiny fixed-capacity vec so tests stay no_std-compatible in spirit.
    mod alloc_free_vec {
        pub struct Vec {
            pub buf: [u8; 255],
            pub len: usize,
        }
        impl Vec {
            pub fn new() -> Self {
                Self { buf: [0; 255], len: 0 }
            }
            pub fn extend(&mut self, s: &[u8]) {
                self.buf[self.len..self.len + s.len()].copy_from_slice(s);
                self.len += s.len();
            }
            pub fn as_slice(&self) -> &[u8] {
                &self.buf[..self.len]
            }
        }
    }

    #[test]
    fn decode_both_header_forms() {
        let (t, s, p) = decode_all(READ_ALL).unwrap();
        assert_eq!((t, s), (0x12, 0xF1));
        assert_eq!(p.as_slice(), &[0x21, 0x08]);

        let (t, s, p) = decode_all(START_COMM).unwrap();
        assert_eq!((t, s), (0x12, 0xF1));
        assert_eq!(p.as_slice(), &[0x81]);
    }

    #[test]
    fn decoder_skips_leading_noise() {
        let mut noisy = [0u8; 3 + 7];
        noisy[..3].copy_from_slice(&[0x00, 0xFF, 0x42]);
        noisy[3..].copy_from_slice(READ_ALL);
        let (t, _, p) = decode_all(&noisy).unwrap();
        assert_eq!(t, 0x12);
        assert_eq!(p.as_slice(), &[0x21, 0x08]);
    }

    #[test]
    fn decoder_reports_bad_checksum_and_recovers() {
        let mut d = Decoder::new();
        let mut corrupted = [0u8; 7];
        corrupted.copy_from_slice(READ_ALL);
        *corrupted.last_mut().unwrap() ^= 0xFF;
        let mut saw_error = false;
        for &b in &corrupted {
            if d.push(b).is_err() {
                saw_error = true;
            }
        }
        assert!(saw_error);
        // Decoder must accept a clean frame immediately afterwards.
        let mut ok = false;
        for &b in READ_ALL {
            if let Ok(Some(_)) = d.push(b) {
                ok = true;
            }
        }
        assert!(ok);
    }

    #[test]
    fn roundtrip_synthetic_sensor_response() {
        // Simulate an ECU response: 0x61 (positive reply to 0x21), LID, 52 data bytes.
        let mut payload = [0u8; 54];
        payload[0] = 0x61;
        payload[1] = 0x08;
        for (i, b) in payload[2..].iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut buf = [0u8; MAX_FRAME];
        let encoded = encode(HeaderMode::LengthByte, 0xF1, 0x12, &payload, &mut buf).unwrap();
        let (t, s, p) = decode_all(encoded).unwrap();
        assert_eq!((t, s), (0xF1, 0x12));
        assert_eq!(p.as_slice(), &payload[..]);
    }
}
