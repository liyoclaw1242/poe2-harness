//! PoB's `Inflate` / `Deflate` globals, from flate2, matching the harness's FFI zlib binding
//! (harness/lua/pob_headless.lua): inflate accepts a zlib or a gzip stream (zlib's window bits 47,
//! told apart here by gzip's magic bytes) and returns nothing for raw deflate, truncated or
//! corrupt input; deflate writes a zlib stream, or gzip when asked, at level 9.

use flate2::bufread::{GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use flate2::Compression;
use std::io::{Read, Write};

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// The data of the first zlib or gzip stream in `data`, or `None` where zlib's `inflate` fails.
pub fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let read = if data.starts_with(&GZIP_MAGIC) {
        GzDecoder::new(data).read_to_end(&mut out)
    } else {
        ZlibDecoder::new(data).read_to_end(&mut out)
    };
    read.ok().map(|_| out)
}

/// `data` compressed at level 9, as a zlib stream or (with `gzip`) a gzip stream.
pub fn deflate(data: &[u8], gzip: bool) -> Option<Vec<u8>> {
    let level = Compression::new(9);
    if gzip {
        let mut e = GzEncoder::new(Vec::new(), level);
        e.write_all(data).ok()?;
        e.finish().ok()
    } else {
        let mut e = ZlibEncoder::new(Vec::new(), level);
        e.write_all(data).ok()?;
        e.finish().ok()
    }
}
