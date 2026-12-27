//! Harmonia's ATerm parser, and a printer that writes what harmonia's writes
//! without looking at each byte on its own.
//!
//! A step's derivation is some 50 KiB, printed once for every step, and was
//! copied a byte at a time into a buffer that grew as it went.

use harmonia_store_aterm::print_derivation_aterm;
use harmonia_store_derivation::derivation::{DerivationInputs, DerivationT};
use harmonia_store_path::{StoreDir, StorePath, StorePathSet};

pub use harmonia_store_aterm::parse_derivation_aterm;

/// What harmonia prints after the input derivations where the rest is empty.
const EMPTY_REST: &[u8] = b"[],\"\",\"\",[],[])";

/// Room for what no length says: the head, and what is escaped.
const SLACK: usize = 1024;

/// The text of `drv` as harmonia prints it, and its input sources.
///
/// Harmonia prints the outputs and the input derivations, which are few and
/// have rules of their own, and all of a derivation with structured
/// attributes, which no step has.
pub(super) fn print(
    store_dir: &StoreDir,
    drv: DerivationT<DerivationInputs>,
) -> (Vec<u8>, StorePathSet) {
    if drv.structured_attrs.is_some() {
        return (print_derivation_aterm(store_dir, &drv), drv.inputs.srcs);
    }
    let head = print_derivation_aterm(
        store_dir,
        &DerivationT {
            name: drv.name,
            outputs: drv.outputs,
            inputs: DerivationInputs {
                srcs: StorePathSet::new(),
                drvs: drv.inputs.drvs,
            },
            platform: Default::default(),
            builder: Default::default(),
            args: Vec::new(),
            env: Default::default(),
            structured_attrs: None,
        },
    );
    let head = head
        .strip_suffix(EMPTY_REST)
        .expect("a derivation ends with its sources, platform, builder, arguments and environment");

    let mut dir = Vec::new();
    escape(&mut dir, store_dir.to_str().as_bytes());
    let srcs = drv.inputs.srcs;
    let len = head.len()
        + srcs
            .iter()
            .map(|p| dir.len() + HASH_LEN + p.name().as_ref().len() + 5)
            .sum::<usize>()
        + drv.args.iter().map(|a| a.len() + 3).sum::<usize>()
        + drv
            .env
            .iter()
            .map(|(k, v)| k.len() + v.len() + 8)
            .sum::<usize>();
    let mut out = Vec::with_capacity(len + len / 32 + SLACK);
    out.extend_from_slice(head);
    list(&mut out, srcs.iter(), |out, path| {
        out.push(b'"');
        out.extend_from_slice(&dir);
        out.push(b'/');
        push_base_name(out, path);
        out.push(b'"');
    });
    out.push(b',');
    quoted(&mut out, &drv.platform);
    out.push(b',');
    quoted(&mut out, &drv.builder);
    out.push(b',');
    list(&mut out, drv.args.iter(), |out, arg| quoted(out, arg));
    out.push(b',');
    list(&mut out, drv.env.iter(), |out, (key, value)| {
        out.push(b'(');
        quoted(out, key);
        out.push(b',');
        quoted(out, value);
        out.push(b')');
    });
    out.push(b')');
    (out, srcs)
}

fn list<T>(
    out: &mut Vec<u8>,
    items: impl Iterator<Item = T>,
    mut write: impl FnMut(&mut Vec<u8>, T),
) {
    out.push(b'[');
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(b',');
        }
        write(out, item);
    }
    out.push(b']');
}

fn quoted(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(b'"');
    escape(out, bytes);
    out.push(b'"');
}

/// Appends `bytes` with what an ATerm string escapes escaped. What lies between
/// two such bytes is copied at once: the longest texts are lists with a line for
/// each input.
fn escape(out: &mut Vec<u8>, bytes: &[u8]) {
    let mut copied = 0;
    let mut write = |at: usize| {
        let spelled: &[u8] = match bytes[at] {
            b'"' => b"\\\"",
            b'\\' => b"\\\\",
            b'\n' => b"\\n",
            b'\t' => b"\\t",
            _ => b"\\r",
        };
        out.extend_from_slice(&bytes[copied..at]);
        out.extend_from_slice(spelled);
        copied = at + 1;
    };
    // One search looks for three bytes, and two of the five are rare.
    if memchr::memchr2(b'\t', b'\r', bytes).is_none() {
        memchr::memchr3_iter(b'\n', b'"', b'\\', bytes).for_each(&mut write);
    } else {
        let special = |b: &u8| b"\n\"\\\t\r".contains(b);
        let places = bytes.iter().enumerate().filter(|(_, b)| special(b));
        places.for_each(|(at, _)| write(at));
    }
    out.extend_from_slice(&bytes[copied..]);
}

/// The length of a store path's hash as it is written.
const HASH_LEN: usize = 32;

/// Appends `path` without its directory, as its `Display` writes it.
///
/// The hash is written last digit first, five bits to a digit, so every five
/// bytes of it are eight digits, spread here to a byte each by halves.
pub fn push_base_name(out: &mut Vec<u8>, path: &StorePath) {
    let hash: &[u8; 20] = path.hash().as_ref();
    let mut digits = [0u8; HASH_LEN];
    let eights = digits.as_chunks_mut::<8>().0.iter_mut().rev();
    for (&[a, b, c, d, e], eight) in hash.as_chunks::<5>().0.iter().zip(eights) {
        let mut bits = u64::from_le_bytes([a, b, c, d, e, 0, 0, 0]);
        for (low, apart) in [
            (0xf_ffff, 12),
            (0x3ff_0000_03ff, 6),
            (0x1f_001f_001f_001f, 3),
        ] {
            bits = bits & low | (bits & !low) << apart;
        }
        *eight = bits.to_be_bytes();
    }
    // The letters are those of the alphabet without `e`, `o`, `t` and `u`.
    let past = |digit: u8, from: u8, by: u8| if digit >= from { by } else { 0 };
    for d in &mut digits {
        *d += b'0' + past(*d, 10, 39) + past(*d, 14, 1) + past(*d, 23, 1) + past(*d, 27, 2);
    }
    let name = path.name().as_ref().as_bytes();
    out.reserve(HASH_LEN + 1 + name.len());
    out.extend_from_slice(&digits);
    out.push(b'-');
    out.extend_from_slice(name);
}

#[cfg(test)]
mod tests;
