// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft packet compression (zlib, after the Set Compression login packet).
//!
//! A compressed frame body is: `VarInt(uncompressed_len)` + payload.
//! `uncompressed_len == 0` means the rest is already uncompressed.

use std::io::{Read, Write};

use bytes::BytesMut;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::byte_message::put_var_int;

/// Wrap `payload` (packet-id + body) for the wire after Set Compression.
pub fn wrap(payload: &[u8], threshold: i32, level: u32) -> Vec<u8> {
    if threshold < 0 || payload.len() < threshold as usize {
        let mut out = Vec::with_capacity(1 + payload.len());
        put_var_int(&mut out, 0);
        out.extend_from_slice(payload);
        return out;
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::new(level.min(9)));
    let _ = enc.write_all(payload);
    let compressed = enc.finish().unwrap_or_default();
    let mut out = Vec::with_capacity(5 + compressed.len());
    put_var_int(&mut out, payload.len() as i32);
    out.extend_from_slice(&compressed);
    out
}

/// Undo [`wrap`] on a length-stripped frame. Returns the packet-id + body.
pub fn unwrap(frame: &[u8], max_uncompressed: i32) -> Result<BytesMut, String> {
    if frame.is_empty() {
        return Err("empty compressed frame".into());
    }
    let (uncompressed_len, consumed) = peek_varint(frame).ok_or("bad compression varint")?;
    if uncompressed_len < 0 {
        return Err(format!("negative uncompressed length {uncompressed_len}"));
    }
    let rest = &frame[consumed..];
    if uncompressed_len == 0 {
        return Ok(BytesMut::from(rest));
    }
    if max_uncompressed > 0 && uncompressed_len > max_uncompressed {
        return Err(format!(
            "uncompressed packet too big: {uncompressed_len} > {max_uncompressed}"
        ));
    }
    let mut dec = ZlibDecoder::new(rest);
    let mut out = Vec::with_capacity(uncompressed_len as usize);
    dec.read_to_end(&mut out)
        .map_err(|e| format!("zlib inflate: {e}"))?;
    if out.len() != uncompressed_len as usize {
        return Err(format!(
            "zlib length mismatch: got {}, expected {uncompressed_len}",
            out.len()
        ));
    }
    Ok(BytesMut::from(out.as_slice()))
}

fn peek_varint(buf: &[u8]) -> Option<(i32, usize)> {
    let mut value: i32 = 0;
    let mut i = 0usize;
    while i < 5 {
        if i >= buf.len() {
            return None;
        }
        let b = buf[i];
        value |= ((b & 0x7F) as i32) << (i * 7);
        i += 1;
        if (b & 0x80) == 0 {
            return Some((value, i));
        }
    }
    None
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
}
