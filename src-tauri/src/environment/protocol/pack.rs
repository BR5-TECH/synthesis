//! The compressed stream of one direction (RNC-FR-ZCFM). Each part ends with a
//! flush, so the other side can read it at once.

use std::io;

use zstd::stream::raw::{Decoder, Encoder, InBuffer, Operation, OutBuffer};
use zstd::zstd_safe::{CParameter, DParameter};

use super::{broken, PART};

const LEVEL: i32 = 3;
/// The memory of a stream, as a power of two. A side refuses more.
const REACH: u32 = 20;

pub struct Packer(Encoder<'static>);

impl Packer {
    pub fn new() -> io::Result<Self> {
        let mut encoder = Encoder::new(LEVEL)?;
        encoder.set_parameter(CParameter::WindowLog(REACH))?;
        Ok(Self(encoder))
    }

    pub fn pack(&mut self, bytes: &[u8]) -> io::Result<Vec<u8>> {
        let mut packed = Vec::with_capacity(zstd::zstd_safe::compress_bound(bytes.len()) + 64);
        let mut input = InBuffer::around(bytes);
        loop {
            let at = packed.len();
            let mut output = OutBuffer::around_pos(&mut packed, at);
            if input.pos() < bytes.len() {
                self.0.run(&mut input, &mut output)?;
            } else if self.0.flush(&mut output)? == 0 {
                return Ok(packed);
            }
            if packed.len() == packed.capacity() {
                packed.reserve(1024);
            }
        }
    }
}

pub struct Unpacker(Decoder<'static>);

impl Unpacker {
    pub fn new() -> io::Result<Self> {
        let mut decoder = Decoder::new()?;
        decoder.set_parameter(DParameter::WindowLogMax(REACH))?;
        Ok(Self(decoder))
    }

    /// The bytes of one part. A part that grows past its limit ends the
    /// connection.
    pub fn unpack(&mut self, packed: &[u8]) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(PART + 1);
        let mut input = InBuffer::around(packed);
        loop {
            let at = bytes.len();
            let mut output = OutBuffer::around_pos(&mut bytes, at);
            self.0.run(&mut input, &mut output)?;
            if bytes.len() > PART {
                return Err(broken("a part is too large"));
            }
            if input.pos() == packed.len() {
                return Ok(bytes);
            }
        }
    }
}
