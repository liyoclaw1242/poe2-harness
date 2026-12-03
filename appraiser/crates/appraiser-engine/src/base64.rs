//! Base64 (RFC 4648, section 4: the standard alphabet with `=` padding), written for this repository
//! under its MIT licence. It is registered as PoB's `base64` module (`common.base64.encode` /
//! `decode`) in place of the LGPL file PoB ships, which the engine payload leaves out.
//!
//! Decoding follows the RFC's option to ignore characters outside the alphabet (section 3.3): only
//! the 64 alphabet characters carry data, so `=` (wherever it is), whitespace and any other byte
//! are skipped. The 6-bit groups are joined and every complete octet is returned; bits left over
//! that do not fill an octet are dropped. Decoding never fails.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `data`, padding the last quantum with `=` (RFC 4648 section 4).
pub fn encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let sextets = [(n >> 18) & 63, (n >> 12) & 63, (n >> 6) & 63, n & 63];
        let keep = chunk.len() + 1;
        for (i, s) in sextets.iter().enumerate() {
            out.push(if i < keep {
                ALPHABET[*s as usize]
            } else {
                b'='
            });
        }
    }
    out
}

fn value(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some(u32::from(c - b'A')),
        b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes `text`, ignoring every byte outside the alphabet (see the module comment).
pub fn decode(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for v in text.iter().filter_map(|c| value(*c)) {
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc4648_section_10_vectors() {
        let cases: [(&[u8], &[u8]); 7] = [
            (b"", b""),
            (b"f", b"Zg=="),
            (b"fo", b"Zm8="),
            (b"foo", b"Zm9v"),
            (b"foob", b"Zm9vYg=="),
            (b"fooba", b"Zm9vYmE="),
            (b"foobar", b"Zm9vYmFy"),
        ];
        for (plain, coded) in cases {
            assert_eq!(encode(plain), coded);
            assert_eq!(decode(coded), plain);
        }
    }

    #[test]
    fn non_alphabet_bytes_are_skipped() {
        assert_eq!(decode(b"Zm 9\nv"), b"foo");
        assert_eq!(decode(b"Zm=9v"), b"foo");
        assert_eq!(decode(b"Z"), b"");
        assert_eq!(decode(b"Zm9"), b"fo");
    }
}
