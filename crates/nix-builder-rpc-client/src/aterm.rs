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

/// Appends `bytes` with what an ATerm string escapes escaped. A block is
/// tested as a whole, and what lies between two blocks that hold such a byte
/// is copied at once.
fn escape(out: &mut Vec<u8>, bytes: &[u8]) {
    const BLOCK: usize = 32;
    let mut copied = 0;
    for (i, block) in bytes.chunks(BLOCK).enumerate() {
        let special = block.iter().fold(false, |found, &b| {
            found | (b == b'"') | (b == b'\\') | (b == b'\n') | (b == b'\t') | (b == b'\r')
        });
        if !special {
            continue;
        }
        out.extend_from_slice(&bytes[copied..i * BLOCK]);
        for &b in block {
            match b {
                b'"' => out.extend_from_slice(b"\\\""),
                b'\\' => out.extend_from_slice(b"\\\\"),
                b'\n' => out.extend_from_slice(b"\\n"),
                b'\t' => out.extend_from_slice(b"\\t"),
                b'\r' => out.extend_from_slice(b"\\r"),
                _ => out.push(b),
            }
        }
        copied = i * BLOCK + block.len();
    }
    out.extend_from_slice(&bytes[copied..]);
}

/// The length of a store path's hash as it is written.
const HASH_LEN: usize = 32;

/// Appends `path` without its directory, as its `Display` writes it.
///
/// The hash is written last digit first, five bits to a digit, so every five
/// bytes of it are eight digits.
fn push_base_name(out: &mut Vec<u8>, path: &StorePath) {
    const DIGITS: &[u8; 32] = b"0123456789abcdfghijklmnpqrsvwxyz";
    let hash: &[u8; 20] = path.hash().as_ref();
    let mut digits = [0u8; HASH_LEN];
    let eights = digits.as_chunks_mut::<8>().0.iter_mut().rev();
    for (five, eight) in hash.as_chunks::<5>().0.iter().zip(eights) {
        let bits = five.iter().rev().fold(0u64, |n, &b| n << 8 | u64::from(b));
        for (n, digit) in eight.iter_mut().rev().enumerate() {
            *digit = DIGITS[(bits >> (5 * n)) as usize & 31];
        }
    }
    out.extend_from_slice(&digits);
    out.push(b'-');
    out.extend_from_slice(path.name().as_ref().as_bytes());
}

#[cfg(test)]
mod tests;
