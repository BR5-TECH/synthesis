//! What both sides keep of the last large bodies, so that only the difference
//! goes through the connection (RNC-FR-NDIK, RNC-FR-PSWO).

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use zstd::zstd_safe::{CParameter, DParameter};

use super::protocol::{Packing, MOST_BYTES};

const LEVEL: i32 = 3;
const MOST_KEPT: usize = 32 * 1024 * 1024;
/// A smaller body is not worth the work.
const SMALLEST: usize = 4 * 1024;
/// The reach of a difference, as a power of two. A side refuses more.
const REACH: std::ops::RangeInclusive<u32> = 17..=26;

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

pub type Body = Arc<Vec<u8>>;

/// The last large bodies, each under a name.
#[derive(Default)]
pub struct Kept {
    bodies: HashMap<String, (Body, u64)>,
    bytes: usize,
    clock: u64,
}

impl Kept {
    pub fn put(&mut self, name: String, body: Body) {
        if body.len() < SMALLEST || body.len() > MOST_KEPT / 2 {
            return;
        }
        self.clock += 1;
        self.bytes += body.len();
        if let Some((before, _)) = self.bodies.insert(name, (body, self.clock)) {
            self.bytes -= before.len();
        }
        while self.bytes > MOST_KEPT {
            let oldest = self.bodies.iter().min_by_key(|(_, (_, used))| *used);
            let Some(name) = oldest.map(|(name, _)| name.clone()) else { return };
            if let Some((body, _)) = self.bodies.remove(&name) {
                self.bytes -= body.len();
            }
        }
    }

    pub fn get(&mut self, name: &str) -> Option<Body> {
        self.clock += 1;
        let (body, used) = self.bodies.get_mut(name)?;
        *used = self.clock;
        Some(body.clone())
    }
}

/// Pack a body, as the difference from `base` where there is one. A body that does
/// not get smaller stays as it is.
pub fn pack(body: &[u8], base: Option<&[u8]>) -> (Packing, Option<Vec<u8>>) {
    let as_it_is = (None, None);
    if body.len() < SMALLEST {
        return as_it_is;
    }
    match packed(body, base.unwrap_or_default()) {
        Ok(packed) if packed.len() < body.len() / 20 * 19 => {
            (Some(base.map(digest).unwrap_or_default()), Some(packed))
        }
        _ => as_it_is,
    }
}

fn packed(body: &[u8], base: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = zstd::stream::write::Encoder::with_ref_prefix(Vec::new(), LEVEL, base)?;
    let reach = usize::BITS - (body.len() + base.len()).leading_zeros();
    encoder.set_parameter(CParameter::WindowLog(reach.clamp(*REACH.start(), *REACH.end())))?;
    encoder.set_parameter(CParameter::EnableLongDistanceMatching(!base.is_empty()))?;
    encoder.set_parameter(CParameter::ChecksumFlag(true))?;
    encoder.write_all(body)?;
    encoder.finish()
}

/// The other way. `base` gives the bytes with a digest. `None` where they are gone.
pub fn unpack(
    bytes: Vec<u8>,
    packing: &Packing,
    base: impl FnOnce(&str) -> Option<Body>,
) -> io::Result<Option<Vec<u8>>> {
    let base = match packing.as_deref() {
        None => return Ok(Some(bytes)),
        Some("") => Body::default(),
        Some(digest) => match base(digest) {
            Some(base) => base,
            None => return Ok(None),
        },
    };
    let mut decoder = zstd::stream::read::Decoder::with_ref_prefix(&bytes[..], &base)?;
    decoder.set_parameter(DParameter::WindowLogMax(*REACH.end()))?;
    let mut body = Vec::new();
    decoder.take(MOST_BYTES as u64 + 1).read_to_end(&mut body)?;
    if body.len() > MOST_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a body is too large"));
    }
    Ok(Some(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// About 1 MB of run records, as a project with some runs has.
    fn runs(changed: &str) -> Vec<u8> {
        let mut text = String::new();
        for run in 0..33 {
            let state = if run == 20 { changed } else { "completed" };
            text += &format!(r#"{{"id":"g-{run}","state":"{state}","findings":["#);
            for finding in 0..240 {
                // A digest is text that does not get smaller by itself.
                let noise = digest(format!("{run} {finding}").as_bytes());
                text += &format!(r#"{{"id":"{noise}","text":"The check {noise} says why."}},"#);
            }
            text += "]},";
        }
        text.into_bytes()
    }

    // RNC-FR-NDIK, RNC-FR-PSWO: the difference is small and gives the same bytes. A
    // base that is gone is said, and a wrong one is no answer.
    #[test]
    fn a_change_in_a_large_body_is_a_small_difference() {
        let (before, after) = (runs("working"), runs("blocked"));
        assert!(after.len() > 600_000, "{}", after.len());
        let own = |digest_: &str| (digest_ == digest(&before)).then(|| Body::new(before.clone()));
        for (name, base, most) in
            [("no base", None, after.len() / 2), ("the last answer", Some(&before[..]), 1_000)]
        {
            let (packing, packed) = pack(&after, base);
            let packed = packed.unwrap();
            assert!(packed.len() < most, "{name}: {} bytes", packed.len());
            assert_eq!(unpack(packed, &packing, own).unwrap().unwrap(), after, "{name}");
        }
        let (packing, packed) = pack(&after, Some(&before));
        let packed = packed.unwrap();
        assert_eq!(unpack(packed.clone(), &packing, |_| None).unwrap(), None);
        let other: Vec<u8> = before.iter().rev().copied().collect();
        assert!(unpack(packed, &packing, |_| Some(Body::new(other))).is_err());
        assert_eq!(pack(b"small", None), (None, None));
    }

    // RNC-FR-NDIK: what was not used for the longest time goes first.
    #[test]
    fn the_kept_bodies_have_a_limit() {
        let mut kept = Kept::default();
        let body = || Body::new(vec![1; MOST_KEPT / 3]);
        for name in ["a", "b", "c"] {
            kept.put(name.to_string(), body());
        }
        assert!(kept.get("a").is_some());
        kept.put("d".to_string(), body());
        let there = ["a", "b", "c", "d"].map(|name| kept.get(name).is_some());
        assert_eq!(there, [true, false, true, true]);
    }
}
