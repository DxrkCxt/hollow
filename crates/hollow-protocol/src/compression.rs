// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft packet compression (zlib, after the Set Compression login packet).
//!
//! A compressed frame body is: `VarInt(uncompressed_len)` + payload.
//! `uncompressed_len == 0` means the rest is already uncompressed.

use std::io::Write;

use bytes::{Buf, Bytes, BytesMut};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Decompress, FlushDecompress, Status};

use crate::ByteMessage;
use crate::byte_message::{peek_var_int, put_var_int};

const LENGTH_PREFIX_MAX: usize = 5;
const DEFAULT_MAX_UNCOMPRESSED: usize = 16 * 1024 * 1024;
const INFLATE_CHUNK_MIN: usize = 4096;

/// Encode a dynamic packet over space reserved for its frame and compression headers.
pub fn encode_frame(threshold: i32, level: u32, encode: impl FnOnce(&mut ByteMessage)) -> Bytes {
    const HEADROOM: usize = LENGTH_PREFIX_MAX + 1;

    let mut message = ByteMessage::with_prefix_capacity(HEADROOM, 64);
    encode(&mut message);
    let mut buf = message.into_buf();
    let payload_len = buf.len() - HEADROOM;
    if threshold >= 0 && payload_len >= threshold as usize {
        return frame(&buf[HEADROOM..], threshold, level).into();
    }

    let compression_field = usize::from(threshold >= 0);
    let body_len = (payload_len + compression_field) as u32;
    let prefix_len = (u32::BITS - body_len.leading_zeros()).max(1).div_ceil(7) as usize;
    let prefix_end = HEADROOM - compression_field;
    let start = prefix_end - prefix_len;
    put_var_int(&mut &mut buf[start..prefix_end], body_len as i32);
    buf.advance(start);
    buf.freeze()
}

/// Frame a packet-id and body with the outer length and optional compression.
pub fn frame(payload: &[u8], threshold: i32, level: u32) -> Vec<u8> {
    if threshold < 0 || payload.len() < threshold as usize {
        let compression_field = usize::from(threshold >= 0);
        let body_len = payload.len() + compression_field;
        let mut out = Vec::with_capacity(LENGTH_PREFIX_MAX + body_len);
        put_var_int(&mut out, body_len as i32);
        if threshold >= 0 {
            out.push(0);
        }
        out.extend_from_slice(payload);
        return out;
    }

    let mut out = Vec::with_capacity(LENGTH_PREFIX_MAX + payload.len().min(256));
    out.resize(LENGTH_PREFIX_MAX, 0);
    let mut out = compress(payload, level, out);
    if out.is_empty() {
        return out;
    }
    let body_len = out.len() - LENGTH_PREFIX_MAX;
    let mut prefix = &mut out[..LENGTH_PREFIX_MAX];
    put_var_int(&mut prefix, body_len as i32);
    let prefix_len = LENGTH_PREFIX_MAX - prefix.len();
    out.copy_within(LENGTH_PREFIX_MAX.., prefix_len);
    out.truncate(prefix_len + body_len);
    out
}

/// Wrap `payload` (packet-id + body) for the wire after Set Compression.
pub fn wrap(payload: &[u8], threshold: i32, level: u32) -> Vec<u8> {
    if threshold < 0 || payload.len() < threshold as usize {
        let mut out = Vec::with_capacity(1 + payload.len());
        put_var_int(&mut out, 0);
        out.extend_from_slice(payload);
        return out;
    }
    compress(payload, level, Vec::with_capacity(payload.len().min(256)))
}

fn compress(payload: &[u8], level: u32, mut out: Vec<u8>) -> Vec<u8> {
    put_var_int(&mut out, payload.len() as i32);
    let mut encoder = ZlibEncoder::new(out, Compression::new(level.min(9)));
    if encoder.write_all(payload).is_err() {
        return Vec::new();
    }
    encoder.finish().unwrap_or_default()
}

/// Undo [`wrap`] on a length-stripped frame. Returns the packet-id + body.
pub fn unwrap(frame: &[u8], max_uncompressed: i32) -> Result<BytesMut, String> {
    let (expected, consumed) = read_header(frame, max_uncompressed)?;
    if expected == 0 {
        return Ok(BytesMut::from(&frame[consumed..]));
    }
    inflate(&frame[consumed..], expected)
}

/// Decode an owned frame, reusing its buffer when the packet is uncompressed.
pub fn unwrap_frame(mut frame: BytesMut, max_uncompressed: i32) -> Result<BytesMut, String> {
    let (expected, consumed) = read_header(&frame, max_uncompressed)?;
    if expected == 0 {
        frame.advance(consumed);
        return Ok(frame);
    }
    inflate(&frame[consumed..], expected)
}

fn read_header(frame: &[u8], max_uncompressed: i32) -> Result<(usize, usize), String> {
    let (declared, consumed) = peek_var_int(frame)?.ok_or("incomplete compression length")?;
    let expected = usize::try_from(declared).map_err(|_| "negative uncompressed length")?;
    let wire_len = frame.len() - consumed;
    if wire_len == 0 {
        return Err("empty compression payload".into());
    }
    let payload_len = if expected == 0 { wire_len } else { expected };
    let limit = if max_uncompressed > 0 {
        max_uncompressed as usize
    } else {
        DEFAULT_MAX_UNCOMPRESSED
    };
    if payload_len > limit {
        return Err(format!(
            "uncompressed packet too big: {payload_len} > {limit}"
        ));
    }
    Ok((expected, consumed))
}

fn inflate(input: &[u8], expected: usize) -> Result<BytesMut, String> {
    let mut decoder = Decompress::new(true);
    let mut out = Vec::with_capacity(expected.min(INFLATE_CHUNK_MIN));
    let mut consumed = 0usize;
    loop {
        let remaining = expected - out.len();
        if remaining > 0 {
            let grow = remaining.min(INFLATE_CHUNK_MIN.max(out.len().min(65_536)));
            out.reserve(grow);
            let before_in = decoder.total_in();
            let before_out = decoder.total_out();
            let status = decoder
                .decompress_vec(&input[consumed..], &mut out, FlushDecompress::None)
                .map_err(|error| format!("zlib inflate: {error}"))?;
            consumed = decoder.total_in() as usize;
            if out.len() > expected {
                return Err(format!(
                    "zlib length mismatch: got {}, expected {expected}",
                    out.len()
                ));
            }
            if status == Status::StreamEnd {
                break;
            }
            if decoder.total_in() == before_in && decoder.total_out() == before_out {
                return Err(format!(
                    "zlib length mismatch: got {}, expected {expected}",
                    decoder.total_out()
                ));
            }
        } else {
            // Probe for trailing inflated bytes or zlib Adler32 trailer without allocating.
            let mut extra = [0u8; 1];
            let before_in = decoder.total_in();
            let status = decoder
                .decompress(&input[consumed..], &mut extra, FlushDecompress::None)
                .map_err(|error| format!("zlib inflate: {error}"))?;
            consumed = decoder.total_in() as usize;
            if decoder.total_out() != expected as u64 {
                return Err(format!(
                    "zlib length mismatch: got >{expected}, expected {expected}"
                ));
            }
            if status == Status::StreamEnd {
                break;
            }
            if decoder.total_in() == before_in {
                return Err(format!(
                    "zlib length mismatch: incomplete stream at {expected} bytes"
                ));
            }
        }
    }
    let actual = decoder.total_out();
    if actual != expected as u64 {
        return Err(format!(
            "zlib length mismatch: got {actual}, expected {expected}"
        ));
    }
    if decoder.total_in() != input.len() as u64 {
        return Err("trailing bytes after zlib stream".into());
    }
    Ok(BytesMut::from(out.as_slice()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_threshold_is_uncompressed() {
        let payload = b"\x00hello";
        let wrapped = wrap(payload, 256, 6);
        assert_eq!(wrapped[0], 0);
        assert_eq!(&wrapped[1..], payload);
        let back = unwrap(&wrapped, 1 << 20).unwrap();
        assert_eq!(&back[..], payload);
    }

    #[test]
    fn above_threshold_roundtrips() {
        let payload = vec![7u8; 512];
        let wrapped = wrap(&payload, 256, 6);
        assert_ne!(wrapped[0], 0);
        let back = unwrap(&wrapped, 1 << 20).unwrap();
        assert_eq!(&back[..], payload.as_slice());
    }

    #[test]
    fn level_is_honored() {
        let payload = vec![b'A'; 2048];
        let fast = wrap(&payload, 64, 1);
        let best = wrap(&payload, 64, 9);
        assert_eq!(unwrap(&fast, 1 << 20).unwrap().as_ref(), payload.as_slice());
        assert_eq!(unwrap(&best, 1 << 20).unwrap().as_ref(), payload.as_slice());
        assert_ne!(fast, best);
    }

    #[test]
    fn framing_matches_minecraft_lengths() {
        let payload = [0x45; 2048];
        for (threshold, data) in [
            (-1, &payload[..]),
            (256, &payload[..12]),
            (256, &payload[..]),
        ] {
            let mut framed = crate::ByteMessage::from_bytes(&frame(data, threshold, 1));
            assert_eq!(
                framed.read_var_int().unwrap() as usize,
                framed.readable_bytes()
            );
            if threshold < 0 {
                assert_eq!(framed.as_read_slice(), data);
            } else {
                assert_eq!(framed.as_read_slice(), wrap(data, threshold, 1).as_slice());
                let back = unwrap_frame(BytesMut::from(framed.as_read_slice()), data.len() as i32);
                assert_eq!(back.unwrap().as_ref(), data);
            }
        }
    }

    #[test]
    fn negotiated_uncompressed_frame_reuses_the_input_buffer() {
        let input = BytesMut::from(&b"\0hello"[..]);
        let payload = input[1..].as_ptr();
        let output = unwrap_frame(input, 5).unwrap();
        assert_eq!(output.as_ref(), b"hello");
        assert_eq!(output.as_ptr(), payload);
    }

    #[test]
    fn dynamic_framing_matches_slice_framing() {
        let payload = [0x25; 1024];
        for (threshold, data) in [
            (-1, &payload[..]),
            (256, &payload[..9]),
            (256, &payload[..127]),
            (256, &payload[..256]),
            (256, &payload[..]),
        ] {
            let encoded = encode_frame(threshold, 1, |message| {
                assert!(message.as_read_slice().is_empty());
                message.write_bytes(data);
            });
            assert_eq!(encoded.as_ref(), frame(data, threshold, 1).as_slice());
        }
    }

    #[test]
    fn large_compressed_payload_inflates_incrementally_and_rejects_deceptive_header() {
        let payload: Vec<u8> = (0..100_000).map(|i| (i * 31 % 251) as u8).collect();
        let wrapped = wrap(&payload, 256, 6);
        let back = unwrap(&wrapped, 1 << 20).unwrap();
        assert_eq!(back.as_ref(), payload.as_slice());

        // Deceptive header claiming 16 MiB with 2 bytes of garbage must error quickly without OOM.
        let mut fake = Vec::new();
        put_var_int(&mut fake, 16 * 1024 * 1024);
        fake.extend_from_slice(&[0x78, 0x9C, 0xFF, 0xFF]);
        assert!(unwrap(&fake, 16 * 1024 * 1024).is_err());
    }
}
