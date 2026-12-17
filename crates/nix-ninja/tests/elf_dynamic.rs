//! Which task outputs the RPATH fixer touches (`nix_ninja_task::patchelf`):
//! a dynamically linked executable or shared object only. A statically linked
//! executable has no dynamic section, and `patchelf` fails on it, so it must
//! read as not dynamic.

use nix_ninja_task::patchelf::is_elf_dynamic;
use std::path::Path;

/// A minimal 64-bit little-endian x86-64 ELF of type `e_type` with one
/// program header of type `p_type`, no section headers.
fn elf(e_type: u16, p_type: u32) -> Vec<u8> {
    let mut b = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
    b.resize(16, 0);
    b.extend(e_type.to_le_bytes());
    b.extend(0x3eu16.to_le_bytes()); // e_machine x86-64
    b.extend(1u32.to_le_bytes()); // e_version
    b.extend(0x401000u64.to_le_bytes()); // e_entry
    b.extend(64u64.to_le_bytes()); // e_phoff
    b.extend(0u64.to_le_bytes()); // e_shoff
    b.extend(0u32.to_le_bytes()); // e_flags
    b.extend(64u16.to_le_bytes()); // e_ehsize
    b.extend(56u16.to_le_bytes()); // e_phentsize
    b.extend(1u16.to_le_bytes()); // e_phnum
    b.extend(64u16.to_le_bytes()); // e_shentsize
    b.extend(0u16.to_le_bytes()); // e_shnum
    b.extend(0u16.to_le_bytes()); // e_shstrndx
    b.extend(p_type.to_le_bytes());
    b.extend(5u32.to_le_bytes()); // p_flags
    b.extend(0u64.to_le_bytes()); // p_offset
    b.extend(0x400000u64.to_le_bytes()); // p_vaddr
    b.extend(0x400000u64.to_le_bytes()); // p_paddr
    b.extend(120u64.to_le_bytes()); // p_filesz
    b.extend(120u64.to_le_bytes()); // p_memsz
    b.extend(0x1000u64.to_le_bytes()); // p_align
    b
}

const ET_EXEC: u16 = 2;
const ET_REL: u16 = 1;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

fn check(dir: &Path, name: &str, bytes: Vec<u8>) -> bool {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    is_elf_dynamic(&p).unwrap()
}

#[test]
fn a_static_executable_is_not_handed_to_patchelf() {
    let d = std::env::temp_dir().join(format!("nn-elf-dynamic-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let r = (
        check(&d, "static", elf(ET_EXEC, PT_LOAD)),
        // Control, built the same way: the same executable with a dynamic segment.
        check(&d, "dynamic", elf(ET_EXEC, PT_DYNAMIC)),
        // An object file is never dynamic, whatever its segments.
        check(&d, "object", elf(ET_REL, PT_DYNAMIC)),
        check(&d, "text", b"not an elf".to_vec()),
        // Shorter than the four magic bytes: an empty installed file.
        check(&d, "empty", Vec::new()),
    );
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(
        r,
        (false, true, false, false, false),
        "(static, dynamic, object, text, empty)"
    );
}

#[test]
fn a_real_dynamic_executable_still_is() {
    // This test binary is dynamically linked, as every Rust test is here.
    assert!(is_elf_dynamic(&std::env::current_exe().unwrap()).unwrap());
}
