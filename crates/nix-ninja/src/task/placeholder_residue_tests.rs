use super::{placeholder_residue_plain, rewrite_bytes};

/// The scan placement asks of a file: its bytes, then its sections inflated.
fn placeholder_residue(data: &[u8], restore: &[(String, String)]) -> Option<String> {
    placeholder_residue_plain(data, restore)
        .or_else(|| super::residue_in(&super::compressed_sections(data), restore))
}

/// THE SHAPE pkg-config 0.29.2 SHIPPED (2026-10-09): a placeholder that
/// exists only inside a zlib-compressed debug section. The fixture is
/// `tests/fixtures/zlib_debug_placeholder.rs`, a `gcc -g3 -O2 -gz=zlib`
/// build whose macro lands in `.debug_macro` and never in code or
/// data, so a raw scan cannot see it. The CONTROL is that raw scan: it
/// must MISS, or the fixture does not model the defect and the main
/// assertion proves nothing.
#[test]
fn a_placeholder_inside_a_compressed_debug_section_is_residue() {
    let obj = &crate::tests::zlib_debug_placeholder::object()[..];
    let restore = vec![(
        "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-pkg-config-0.29.2".to_string(),
        "/nix/store/32a39vx421j6s4zh3nh85a5r1jlgagqg-pkg-config-0.29.2".to_string(),
    )];
    assert_eq!(
        placeholder_residue_plain(obj, &restore),
        None,
        "control: the raw bytes must not show the placeholder"
    );
    assert_eq!(
        placeholder_residue(obj, &restore).as_deref(),
        Some(restore[0].0.as_str()),
        "the inflated debug section carries it and must be reported"
    );
    // A SECTION THAT DOES NOT INFLATE cannot be read for one, and is
    // refused as if it held one: every zlib stream's first bytes broken.
    let mut broken = obj.to_vec();
    let starts: Vec<usize> = broken
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == [0x78, 0x9c])
        .map(|(i, _)| i)
        .collect();
    for i in starts {
        broken[i + 2..i + 10].fill(0xff);
    }
    assert!(
        super::compressed_sections(&broken)
            .iter()
            .any(Option::is_none),
        "control: a section no longer inflates"
    );
    assert_eq!(
        placeholder_residue(&broken, &restore).as_deref(),
        Some(restore[0].0.as_str())
    );
    assert_eq!(
        placeholder_residue(&broken, &[]),
        None,
        "no map, nothing to find"
    );
}

const FAKE: &str = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-llvm-22.1.8";
const REAL: &str = "/nix/store/krcfz8rs35zpkrbwhsgvhlnk7r4hgvdk-llvm-22.1.8";

fn restore() -> Vec<(String, String)> {
    vec![(FAKE.to_string(), REAL.to_string())]
}

/// The bytes llvm-config shipped: two overlapping immediates with an
/// opcode between, the whole placeholder nowhere.
#[test]
fn a_split_placeholder_is_residue() {
    let mut data = b"\x48\xb8/nix/store/hjbdq8s5j5dkn2a110sy8".to_vec();
    data.extend_from_slice(b"\x48\x89\x44\x24\x08\x48\xb810sy8zlhfcs4lxsx-llvm-22.1.8/bin");
    assert!(
        rewrite_bytes(&data, &restore()).is_none(),
        "the swap must miss it"
    );
    assert_eq!(
        placeholder_residue(&data, &restore()).as_deref(),
        Some(FAKE)
    );
}

#[test]
fn a_whole_placeholder_restored_is_not_residue() {
    let data = format!("prefix={FAKE}/bin\0").into_bytes();
    let restored = rewrite_bytes(&data, &restore()).expect("a whole path is swapped");
    assert_eq!(placeholder_residue(&restored, &restore()), None);
}

#[test]
fn no_map_and_clean_bytes_are_not_residue() {
    assert_eq!(placeholder_residue(REAL.as_bytes(), &restore()), None);
    assert_eq!(placeholder_residue(FAKE.as_bytes(), &[]), None);
}

/// zziplib 0.13.80's `zzipmmapped.pc`: upstream's `sed` renamed the output
/// inside its own prefix, so only the hash is left whole. Restored, it is
/// what the plain build ships: the real hash under the renamed path.
#[test]
fn a_renamed_placeholder_path_is_restored_by_its_whole_hash() {
    let data = b"prefix=/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-zzipmmapped-0.13.80\n";
    assert!(
        rewrite_bytes(data, &restore()).is_none(),
        "control: the whole-path swap misses it"
    );
    let restored = super::restore_placed(data, &restore())
        .unwrap()
        .expect("the hash is swapped");
    assert_eq!(
        restored,
        b"prefix=/nix/store/krcfz8rs35zpkrbwhsgvhlnk7r4hgvdk-zzipmmapped-0.13.80\n"
    );
    assert_eq!(placeholder_residue(&restored, &restore()), None);
}

/// One file can carry the whole placeholder path and a renamed one; both
/// are restored, so the hash swap is not skipped when a whole path matched.
#[test]
fn a_file_with_a_whole_and_a_renamed_placeholder_restores_both() {
    let renamed = |p: &str| p.replace("-llvm-", "-zzipmmapped-");
    let data = format!("prefix={FAKE}/lib\nalias={}\n", renamed(FAKE));
    assert!(
        rewrite_bytes(data.as_bytes(), &restore()).is_some(),
        "control: the whole path matches on the first line"
    );
    let restored = super::restore_placed(data.as_bytes(), &restore())
        .unwrap()
        .expect("both are swapped");
    let want = format!("prefix={REAL}/lib\nalias={}\n", renamed(REAL));
    assert_eq!(String::from_utf8(restored.clone()).unwrap(), want);
    assert_eq!(placeholder_residue(&restored, &restore()), None);
}

/// gstreamer 1.28.9's `libgstreamer-1.0.so`: a whole placeholder that
/// exists only inside a zlib debug section is restored there, and the
/// file parses with every section inflating.
#[test]
fn a_placeholder_inside_a_compressed_debug_section_is_restored() {
    let obj = &crate::tests::zlib_debug_placeholder::object()[..];
    let fake = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-pkg-config-0.29.2";
    let real = "/nix/store/32a39vx421j6s4zh3nh85a5r1jlgagqg-pkg-config-0.29.2";
    let restore = vec![(fake.to_string(), real.to_string())];
    assert!(
        rewrite_bytes(obj, &restore).is_none(),
        "control: a byte swap over the file misses it"
    );
    let restored = super::restore_placed(obj, &restore)
        .unwrap()
        .expect("the section is restored");
    assert_eq!(placeholder_residue(&restored, &restore), None);
    let secs = super::compressed_sections(&restored);
    assert_eq!(secs.len(), super::compressed_sections(obj).len());
    assert!(secs.iter().all(Option::is_some), "every section inflates");
    assert!(secs
        .iter()
        .flatten()
        .any(|s| s.windows(real.len()).any(|w| w == real.as_bytes())));
}

/// A stream that grows is moved to the end of the file and read from
/// there; the old bytes are zeroed.
#[test]
fn a_section_that_no_longer_fits_moves_to_the_end_of_the_file() {
    let obj = &crate::tests::zlib_debug_placeholder::object()[..];
    let u = |o: usize, n: usize| {
        let mut b = [0u8; 8];
        b[..n].copy_from_slice(&obj[o..o + n]);
        u64::from_le_bytes(b) as usize
    };
    let (shoff, shentsize, shnum) = (u(0x28, 8), u(0x3a, 2), u(0x3c, 2));
    let sh = (0..shnum)
        .map(|i| shoff + i * shentsize)
        .find(|&sh| u(sh + 8, 8) & 0x800 != 0)
        .expect("the fixture has a compressed section");
    let (off, size) = (u(sh + 0x18, 8), u(sh + 0x20, 8));
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let noise: Vec<u8> = (0..size * 2)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect();
    let mut section = obj[off..off + 24].to_vec();
    section.extend(miniz_oxide::deflate::compress_to_vec_zlib(&noise, 6));
    assert!(section.len() > size, "control: the new stream does not fit");
    let moved = super::replace_section(obj, sh, off, size, 8, &section);
    assert!(moved.len() > obj.len());
    assert!(moved[off..off + size].iter().all(|&b| b == 0));
    assert!(super::compressed_sections(&moved)
        .iter()
        .any(|s| s.as_deref() == Some(&noise[..])));
}

/// The whole-hash swap does not reach a compiler's pieces: llvm-config's
/// split placeholder is still residue after it.
#[test]
fn a_split_placeholder_survives_the_whole_hash_swap() {
    let mut data = b"\x48\xb8/nix/store/hjbdq8s5j5dkn2a110sy8".to_vec();
    data.extend_from_slice(b"\x48\x89\x44\x24\x08\x48\xb810sy8zlhfcs4lxsx-llvm-22.1.8/bin");
    assert_eq!(
        super::restore_outer_bytes(&data, &restore(), None),
        (None, None)
    );
    assert_eq!(
        placeholder_residue(&data, &restore()).as_deref(),
        Some(FAKE)
    );
}

/// THE OUTER-STAGE COPY IS THE SECOND PLACEHOLDER PATH AND IT RESTORED
/// NOTHING. These pin the restore, the refusal and the file mode; the
/// first fails outright if `copy_restoring` is reverted to `fs::copy`.
mod copy_restoring_tests {
    use super::super::copy_restoring;
    use super::{restore, FAKE, REAL};
    use std::os::unix::fs::PermissionsExt as _;

    fn store_object(name: &str, bytes: &[u8]) -> (crate::task::Scratch, std::path::PathBuf) {
        let d =
            crate::task::Scratch::new(format!("nn-copy-restoring-{name}-{}", std::process::id()));
        let src = d.join("staged");
        std::fs::write(&src, bytes).unwrap();
        // A store object is read only, and the copy carries that mode into
        // the outer output.
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o444)).unwrap();
        (d, src)
    }

    /// zziplib's renamed `.pc` prefix through the outer-stage copy: the
    /// whole hash is swapped here as at placement, not refused.
    #[test]
    fn a_renamed_placeholder_path_is_restored_into_the_outer_output() {
        let (d, src) = store_object(
            "renamed",
            b"prefix=/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-zzipmmapped-0.13.80\n",
        );
        let dst = d.join("zzipmmapped.pc");
        copy_restoring(&src, &dst, &restore()).expect("restored, not refused");
        assert_eq!(
            std::fs::read_to_string(&dst).unwrap(),
            "prefix=/nix/store/krcfz8rs35zpkrbwhsgvhlnk7r4hgvdk-zzipmmapped-0.13.80\n"
        );
    }

    #[test]
    fn a_whole_placeholder_is_restored_into_the_outer_output() {
        let (d, src) = store_object("whole", format!("prefix={FAKE}/bin\n").as_bytes());
        let dst = d.join("out-header.h");
        // THE COUNTER MUST BE ABLE TO LEAVE ZERO, or a round reporting
        // `outer_stage_restored: 0` is the instrument rather than the
        // population, which is the reading this whole pair exists to
        // replace. Compared before and after rather than to a literal,
        // because the counter is process-wide and tests run in parallel.
        let before =
            super::super::OUTER_STAGE_RESTORED_N.load(std::sync::atomic::Ordering::Relaxed);
        copy_restoring(&src, &dst, &restore()).expect("copied");
        assert!(
            super::super::OUTER_STAGE_RESTORED_N.load(std::sync::atomic::Ordering::Relaxed)
                > before,
            "the restore ran but the counter did not move"
        );
        let got = std::fs::read_to_string(&dst).unwrap();
        assert!(got.contains(REAL), "the real outer path must reach $out");
        assert!(
            !got.contains(FAKE),
            "a plain copy ships the placeholder: {got}"
        );
        assert_eq!(
            std::fs::metadata(&dst).unwrap().permissions().mode() & 0o777,
            0o444,
            "a different mode in $out moves the outer derivation's output"
        );
    }

    #[test]
    fn a_split_placeholder_is_refused_rather_than_copied() {
        let mut bytes = b"\x48\xb8/nix/store/hjbdq8s5j5dkn2a110sy8".to_vec();
        bytes.extend_from_slice(b"\x48\x89\x44\x24\x08\x48\xb810sy8zlhfcs4lxsx-llvm-22.1.8/bin");
        let (d, src) = store_object("split", &bytes);
        let dst = d.join("out-split.bin");
        let err = copy_restoring(&src, &dst, &restore()).expect_err("residue is refused");
        assert!(
            err.downcast_ref::<crate::local::PlaceholderResidue>()
                .is_some(),
            "the run's refusal reads this type, got {err:?}"
        );
        assert!(!dst.exists(), "a file carrying residue must not be placed");
    }

    #[test]
    fn an_empty_map_is_a_byte_copy() {
        let (d, src) = store_object("plain", b"no outer path here\n");
        let dst = d.join("out-plain.txt");
        copy_restoring(&src, &dst, &[]).expect("copied");
        assert_eq!(std::fs::read(&dst).unwrap(), b"no outer path here\n");
        assert_eq!(
            std::fs::metadata(&dst).unwrap().permissions().mode() & 0o777,
            0o444
        );
    }
}

/// The scan steps over bytes no placeholder can hold, so it is checked
/// against the plain every-window search at each offset and at both ends,
/// with neighbours inside and outside the hash alphabet.
#[test]
fn the_stepping_scan_finds_what_every_window_would() {
    let restore = restore();
    let hash = super::store_hash(FAKE).unwrap();
    let pieces: Vec<&[u8]> = hash.windows(super::RESIDUE_WINDOW).collect();
    let naive = |d: &[u8]| {
        d.windows(super::RESIDUE_WINDOW)
            .any(|w| pieces.contains(&w))
    };
    let mut found = 0;
    for around in [&b"\0"[..], b"a", b"e", b"0a\0"] {
        for at in 0..20 {
            for len in [7, 8, 9, 32] {
                for from in 0..=hash.len() - len {
                    for after in [0, 1, 9] {
                        let pad = |n: usize| around.iter().copied().cycle().take(n);
                        let mut d: Vec<u8> = pad(at).collect();
                        d.extend(&hash[from..from + len]);
                        d.extend(pad(after));
                        let got = placeholder_residue_plain(&d, &restore).is_some();
                        assert_eq!(got, naive(&d), "{d:?}");
                        found += got as usize;
                    }
                }
            }
        }
    }
    assert!(found > 0, "control: some of the inputs hold a piece");
}

/// The three answers for a placed file: untouched, restored, refused.
#[test]
fn a_placed_file_is_left_restored_or_refused() {
    let restore = restore();
    assert_eq!(super::restore_placed(b"nothing here", &restore), Ok(None));
    assert_eq!(super::restore_placed(REAL.as_bytes(), &restore), Ok(None));
    assert_eq!(
        super::restore_placed(format!("a {FAKE} b {FAKE}").as_bytes(), &restore),
        Ok(Some(format!("a {REAL} b {REAL}").into_bytes()))
    );
    let split = format!("{FAKE}\0hjbdq8s5j5dkn2a110sy8\0");
    assert_eq!(
        super::restore_placed(split.as_bytes(), &restore),
        Err(FAKE.to_string()),
        "a piece beside a whole path is still refused"
    );
}

/// qemu 11.1.2's `util/cutils.c` compares a directory with `CONFIG_PREFIX`,
/// and gcc 16 at -O2 writes the path as 8-byte constants between opcodes.
/// The object is found by itself, before a program links it; one that holds
/// the path whole, or not at all, is not.
#[test]
fn a_built_object_with_a_split_placeholder_is_found() {
    let dir = std::env::temp_dir().join(format!("nn-split-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, data: &[u8]| {
        let p = dir.join(name);
        std::fs::write(&p, data).unwrap();
        p
    };
    let mut split = Vec::new();
    for piece in FAKE.as_bytes().chunks(8) {
        split.extend_from_slice(&[0x49, 0x33, 0x44, 0x24, 0x10, 0x48, 0xba]);
        split.extend_from_slice(piece);
    }
    let split = file("split.o", &split);
    let whole = file("whole.o", format!("a {FAKE}/bin b").as_bytes());
    let clean = file("clean.o", b"nothing here");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    let found = |f: &[&std::path::PathBuf], map: &[(String, String)]| {
        super::carries_split_placeholder(f.iter().copied(), map).unwrap()
    };
    let answers = [
        found(&[&clean, &whole, &tree, &split], &restore()),
        found(&[&clean, &whole, &tree], &restore()),
        found(&[&split], &[]),
    ];
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(answers, [true, false, false]);

    // What was found is told to placement, and the bytes of a file once.
    let take = |file| super::SEARCHED.lock().unwrap().take(file);
    let restored = format!("a {}/bin b", restore()[0].1).into_bytes();
    assert_eq!([take(&clean), take(&clean)], [Some(None), Some(None)]);
    assert_eq!([take(&whole), take(&whole)], [Some(Some(restored)), None]);
    assert_eq!([take(&split), take(&tree)], [None, None]);
}

/// Bytes past the most a run holds are left to be read again, and those given
/// away make room.
#[test]
fn restored_bytes_are_held_up_to_a_limit() {
    let mut searched = super::Searched::default();
    let [a, b, c] = ["a", "b", "c"].map(std::path::Path::new);
    let most = vec![0; super::Searched::MOST];
    searched.add(a, Some(most));
    searched.add(b, Some(vec![1]));
    searched.add(c, None);
    assert_eq!([searched.take(b), searched.take(c)], [None, Some(None)]);
    assert!(searched.take(a).is_some());
    searched.add(b, Some(vec![1]));
    assert_eq!(searched.take(b), Some(Some(vec![1])));
}

/// A header tree a step wrote with the stand-in in it is copied with the real
/// path put back; what holds none, or only pieces, is copied as it is.
#[test]
fn a_built_tree_is_copied_with_the_outer_path_put_back() {
    let dir = std::env::temp_dir().join(format!("nn-put-back-{}", std::process::id()));
    let (src, dst) = (dir.join("src"), dir.join("dst"));
    std::fs::create_dir_all(src.join("sub")).unwrap();
    let pieces = [&FAKE[..FAKE.len() / 2], " ", &FAKE[FAKE.len() / 2..]].concat();
    std::fs::write(src.join("clean.h"), "nothing").unwrap();
    std::fs::write(src.join("pieces"), &pieces).unwrap();
    std::os::unix::fs::symlink("sub/paths.h", src.join("link.h")).unwrap();
    let before = super::holds_stand_in(&src, &restore()).unwrap();
    std::fs::write(src.join("sub/paths.h"), format!("#define D \"{FAKE}/bin\"")).unwrap();
    let after = super::holds_stand_in(&src, &restore()).unwrap();
    super::copy_with_outer_paths(&src, &dst, &restore()).unwrap();
    let read = |n: &str| std::fs::read_to_string(dst.join(n)).unwrap();
    let copied = [read("sub/paths.h"), read("clean.h"), read("pieces")];
    let link = std::fs::read_link(dst.join("link.h")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!before && after);
    let real = &restore()[0].1;
    assert_eq!(
        copied,
        [
            format!("#define D \"{real}/bin\""),
            "nothing".into(),
            pieces
        ]
    );
    assert_eq!(link, std::path::Path::new("sub/paths.h"));
}

/// A run that submits its build never swaps a stand-in back, so it makes none.
#[test]
fn a_submitted_build_makes_no_stand_in() {
    use std::sync::atomic::Ordering::Relaxed;
    let _env = super::OUT_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let was = std::env::var_os("out");
    std::env::set_var("out", format!("/nix/store/{}-pkg-1.0", "a".repeat(32)));
    let placed = super::outer_rewrite_map().len();
    super::NOTHING_IS_PLACED.store(true, Relaxed);
    let submitted = super::outer_rewrite_map().len();
    super::NOTHING_IS_PLACED.store(false, Relaxed);
    match was {
        Some(v) => std::env::set_var("out", v),
        None => std::env::remove_var("out"),
    }
    assert_eq!((placed, submitted), (1, 0));
}

/// Reading a file piece by piece answers as reading it whole does, wherever a
/// piece of the stand-in lies: at each offset around the buffer's edge, at the
/// file's start and end, and inside a compressed section.
#[test]
fn a_file_read_in_pieces_answers_as_one_read_whole() {
    let path = std::env::temp_dir().join(format!("nn-pieces-{}", std::process::id()));
    let map = restore();
    let hash = super::store_hash(FAKE).unwrap();
    let found = |data: &[u8]| {
        std::fs::write(&path, data).unwrap();
        let read = super::read_if_stand_in(&path, &map).unwrap();
        assert!(read.as_deref().is_none_or(|read| read == data));
        read.is_some()
    };
    let edge = 64 << 10;
    let mut answers = Vec::new();
    for at in (0..12).chain(edge - 12..edge + 4).chain([2 * edge - 20]) {
        for piece in [&hash[..8], &hash[13..21], &hash[24..]] {
            let mut data = vec![b'a'; 2 * edge];
            data[at..at + 8].copy_from_slice(piece);
            answers.push(found(&data));
            data.truncate(at + 8);
            answers.push(found(&data));
            data.truncate(at + 7);
            answers.push(!found(&data));
        }
    }
    // The same hash, in the fixture the tests above open.
    let packed = found(&crate::tests::zlib_debug_placeholder::object()[..]);
    let empty = found(b"");
    let clean = found(&vec![b'h'; 3 * edge]);
    std::fs::remove_file(&path).unwrap();
    assert!(answers.iter().all(|a| *a), "{answers:?}");
    assert!(packed && !empty && !clean);
}

/// The scan kept for one map does not answer for another: maps asked in turn
/// answer as a scan made for each does.
#[test]
fn a_kept_scan_answers_for_its_own_map() {
    let other = format!("/nix/store/{}-pkg-1.0", "0123456789abcdfghijklmnpqrsvwxyz");
    let maps = [
        restore(),
        vec![(other.clone(), REAL.to_string())],
        vec![
            (other.clone(), REAL.to_string()),
            (FAKE.to_string(), REAL.to_string()),
        ],
        Vec::new(),
    ];
    for turn in 0..3 {
        for map in &maps {
            for data in [FAKE, &other, REAL] {
                let fresh = super::StandInScan::new(map)
                    .find(data.as_bytes())
                    .map(|at| map[at].0.clone());
                let own = map.iter().any(|(p, _)| p == data);
                assert_eq!(fresh.as_deref(), own.then_some(data), "turn {turn}");
                assert_eq!(placeholder_residue(data.as_bytes(), map), fresh);
            }
        }
    }
}

/// What the swap says is left in the sections is what a scan of its result
/// finds there: for a section that holds a whole path, a piece, both, or
/// neither, and for one that is loaded, does not inflate, or has a header cut
/// off at the end of the file.
#[test]
fn the_swap_answers_for_the_sections_it_inflated() {
    let obj = &crate::tests::zlib_debug_placeholder::object()[..];
    let u = |d: &[u8], o: usize, n: usize| {
        let mut b = [0u8; 8];
        b[..n].copy_from_slice(&d[o..o + n]);
        u64::from_le_bytes(b) as usize
    };
    let (shoff, shentsize, shnum) = (u(obj, 0x28, 8), u(obj, 0x3a, 2), u(obj, 0x3c, 2));
    let compressed: Vec<usize> = (0..shnum)
        .map(|i| shoff + i * shentsize)
        .filter(|&sh| u(obj, sh + 8, 8) & 0x800 != 0)
        .collect();
    assert!(compressed.len() > 1);
    let map = restore();
    let hash = super::store_hash(FAKE).unwrap();
    let texts = [
        b"nothing".to_vec(),
        FAKE.as_bytes().to_vec(),
        hash[3..15].to_vec(),
        [FAKE.as_bytes(), b" ", &hash[..9]].concat(),
    ];
    let with = |data: &[u8], sh: usize, text: &[u8]| {
        let (off, size) = (u(data, sh + 0x18, 8), u(data, sh + 0x20, 8));
        let mut section = data[off..off + 24].to_vec();
        section.extend(miniz_oxide::deflate::compress_to_vec_zlib(text, 6));
        super::replace_section(data, sh, off, size, 1, &section)
    };
    let (mut left, mut clean) = (0, 0);
    let mut check = |data: &[u8]| {
        let (new, in_sections) = super::restore_outer_bytes(data, &map, None);
        // Handed the sections already inflated, it answers the same.
        if placeholder_residue_plain(data, &map).is_none() {
            let sections = Some(super::compressed_sections(data));
            let again = super::restore_outer_bytes(data, &map, sections);
            assert_eq!(again, (new.clone(), in_sections.clone()));
        }
        let shown = new.as_deref().unwrap_or(data);
        let want = super::compressed_sections(shown)
            .iter()
            .find_map(|s| match s {
                Some(s) => placeholder_residue_plain(s, &map),
                None => Some(FAKE.to_string()),
            });
        assert_eq!(in_sections, want);
        *(if want.is_some() {
            &mut left
        } else {
            &mut clean
        }) += 1;
    };
    for first in &texts {
        for second in &texts {
            let data = with(&with(obj, compressed[0], first), compressed[1], second);
            check(&data);
            let mut loaded = data.clone();
            loaded[compressed[0] + 8] |= 0x2;
            check(&loaded);
            let mut broken = data.clone();
            let off = u(&data, compressed[1] + 0x18, 8);
            broken[off + 24..off + 28].fill(0xff);
            check(&broken);
            // The table moved to the end, its last header cut short.
            let mut cut = data.clone();
            cut[0x28..0x30].copy_from_slice(&(data.len() as u64).to_le_bytes());
            cut[0x3c..0x3e].copy_from_slice(&1u16.to_le_bytes());
            cut.extend_from_slice(&data[compressed[0]..compressed[0] + 0x28]);
            check(&cut);
        }
    }
    assert!(left > 0 && clean > 0, "{left} {clean}");
}

/// A section is read whole whatever its header says of its length, and one
/// that is cut short or fails its checksum is not read.
#[test]
fn a_section_is_inflated_whatever_length_it_claims() {
    let text = b"some text, some text, some text, some text".repeat(9);
    let stream = miniz_oxide::deflate::compress_to_vec_zlib(&text, 6);
    let section = |claims: u64, stream: &[u8]| {
        let mut section = vec![1, 0, 0, 0, 0, 0, 0, 0];
        section.extend(claims.to_le_bytes());
        section.extend(1u64.to_le_bytes());
        section.extend(stream);
        section
    };
    let len = text.len() as u64;
    for claims in [len, 0, 1, len - 1, len + 1, 1 << 40, u64::MAX] {
        assert_eq!(
            super::inflate(&section(claims, &stream)).as_ref(),
            Some(&text),
            "{claims}"
        );
        assert_eq!(
            super::inflate(&section(claims, &stream[..stream.len() - 6])),
            None
        );
        let mut wrong = stream.clone();
        *wrong.last_mut().unwrap() ^= 1;
        assert_eq!(super::inflate(&section(claims, &wrong)), None, "{claims}");
    }
    assert_eq!(super::inflate(&[1, 0, 0]), None);
}

/// Every compressed section of the object has a text but `.debug_aranges`, and
/// so has that one under a name that only begins or ends like it.
#[test]
fn only_a_section_of_numbers_is_passed_over() {
    let obj = &crate::tests::zlib_debug_placeholder::object()[..];
    let numbers = |obj: &[u8]| {
        let sections = super::compressed_sections(obj);
        let empty = sections.iter().filter(|s| s.as_deref() == Some(&[]));
        (empty.count(), sections.len())
    };
    let renamed = |from: &[u8], to: &[u8]| {
        assert_eq!(from.len(), to.len());
        let at = memchr::memmem::rfind(obj, from).expect("the object has the section");
        let mut obj = obj.to_vec();
        obj[at..at + to.len()].copy_from_slice(to);
        obj
    };
    assert_eq!(numbers(obj), (1, 6));
    let aranges = &b".debug_aranges\0"[..];
    let others: [&[u8]; 3] = [b".debug_arangex\0", b".debug_arangess", b"xdebug_aranges\0"];
    for other in others {
        assert_eq!(numbers(&renamed(aranges, other)), (0, 6));
    }
    let info = &b".debug_info\0"[..];
    assert_eq!(numbers(&renamed(info, b".debug_loc\0\0")), (1, 6));
    assert!(!super::holds_numbers(&obj[..64], 0));
}
