//! The NAR of one regular file, written around its bytes.
//!
//! `nix_nar::Encoder` hands an archive out in pieces, for a tree of any size,
//! and asks the file system about each file twice more. Nearly every upload is
//! one small file whose bytes are wanted whole.

/// The NAR of a file of `len` bytes up to where they begin, with room for them.
pub(super) fn before(len: usize, executable: bool) -> Vec<u8> {
    let mut nar = Vec::with_capacity(len + 256);
    for word in ["nix-archive-1", "(", "type", "regular"] {
        push(&mut nar, word);
    }
    if executable {
        push(&mut nar, "executable");
        push(&mut nar, "");
    }
    push(&mut nar, "contents");
    nar.extend_from_slice(&(len as u64).to_le_bytes());
    nar
}

/// Ends the NAR `before` began, once the file's bytes are in it.
pub(super) fn after(nar: &mut Vec<u8>) {
    pad(nar);
    push(nar, ")");
}

/// The NAR of a file that holds `data`.
pub(super) fn whole(data: &[u8], executable: bool) -> Vec<u8> {
    let mut nar = before(data.len(), executable);
    nar.extend_from_slice(data);
    after(&mut nar);
    nar
}

fn push(nar: &mut Vec<u8>, word: &str) {
    nar.extend_from_slice(&(word.len() as u64).to_le_bytes());
    nar.extend_from_slice(word.as_bytes());
    pad(nar);
}

/// Everything in a NAR is a multiple of eight bytes long, so its length says
/// what is missing.
fn pad(nar: &mut Vec<u8>) {
    nar.resize(nar.len().next_multiple_of(8), 0);
}
