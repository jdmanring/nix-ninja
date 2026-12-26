use super::{command_is_lto, is_link_task, linked_bytes, task_admission_weight};

/// A shared-library link is one: the shape this whole change exists for.
#[test]
fn a_shared_link_is_a_link_task() {
    assert!(is_link_task(
        Some("c++ a.o b.o -o libfoo.so"),
        ["libfoo.so"].into_iter(),
    ));
    assert!(is_link_task(Some("cc a.o -o hello"), ["hello"].into_iter()));
}

/// krb5 COMPILES to a `.so` suffix, so the name half alone calls it a
/// link. The command half excludes it: this is the case the two-half
/// form exists for.
#[test]
fn a_so_suffixed_compile_is_not_a_link_task() {
    assert!(!is_link_task(
        Some("gcc -c threads.c -o threads.so"),
        ["threads.so"].into_iter(),
    ));
}

/// Meson objects under `<target>.so.p/` are objects, not links.
#[test]
fn a_meson_target_object_is_not_a_link_task() {
    assert!(!is_link_task(
        Some("cc -c word1lib.c -o libword1.so.p/word1lib.c.o"),
        ["libword1.so.p/word1lib.c.o"].into_iter(),
    ));
}

/// A `-c` directly after a shell is not evidence of a compile
/// (`command_is_compile`), so a shell-wrapped link stays a link.
#[test]
fn a_shell_wrapped_link_is_a_link_task() {
    assert!(is_link_task(
        Some("sh -c 'cc a.o -o libfoo.so'"),
        ["libfoo.so"].into_iter(),
    ));
}

/// No outputs is not a link task.
#[test]
fn no_outputs_is_not_a_link_task() {
    assert!(!is_link_task(
        Some("c++ a.o -o libfoo.so"),
        std::iter::empty()
    ));
}

fn weight(cmdline: &str, out: &str, inputs: usize, bytes: Option<u64>, per: usize) -> usize {
    task_admission_weight(Some(cmdline), [out].into_iter(), inputs, || bytes, 8, per)
}

/// A link weighs what it links: a test program one unit, a large one the
/// budget, and one whose size is unknown (LTO, inputs not built) the budget.
#[test]
fn a_link_is_weighed_by_its_bytes() {
    let link = |inputs, bytes| {
        let per = super::INPUTS_PER_WEIGHT;
        weight("c++ a.o b.o -o libfoo.so", "libfoo.so", inputs, bytes, per)
    };
    let unit = super::LINKED_BYTES_PER_WEIGHT;
    assert_eq!(link(2, Some(1 << 20)), 1);
    assert_eq!(link(2, Some(3 * unit)), 4);
    assert_eq!(link(2, Some(u64::MAX)), 8);
    assert_eq!(link(2, None), 8);
    // Never lighter than its input count makes any other task.
    assert_eq!(link(1100, Some(0)), 3);
}

/// A compile is weighed by its input count, at the size the knob says.
#[test]
fn a_compile_is_weighed_by_its_input_count() {
    let compile = |per| weight("g++ -c big.cc -o big.so", "big.so", 3000, None, per);
    assert_eq!(compile(super::INPUTS_PER_WEIGHT), 6);
    assert_eq!(compile(1600), 2);
}

/// Unset keeps the constant; zero, a sign or a word is refused rather
/// than read as unset.
#[test]
fn inputs_per_weight_parses_or_refuses() {
    use super::{inputs_per_weight, INPUTS_PER_WEIGHT};
    assert_eq!(inputs_per_weight(None), Ok(INPUTS_PER_WEIGHT));
    assert_eq!(inputs_per_weight(Some("1600")), Ok(1600));
    assert_eq!(inputs_per_weight(Some(" 1600 ")), Ok(1600));
    for bad in ["0", "-5", "", "many", "1.5"] {
        assert!(inputs_per_weight(Some(bad)).is_err(), "{bad:?} accepted");
    }
}

/// What a link weighs is read from its files, and three things are not a
/// small link: one that is link-time optimized, one with an input that is
/// not built, and one past the size that takes the whole budget.
#[test]
fn a_links_bytes_are_its_files() {
    let dir = std::env::temp_dir().join(format!("nn-linked-bytes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, len: usize| {
        let p = dir.join(name);
        std::fs::write(&p, vec![0; len]).unwrap();
        Some(p)
    };
    let (a, b) = (file("a.o", 300), file("b.a", 500));
    let both = || [a.clone(), b.clone()].into_iter();
    assert_eq!(linked_bytes(false, both(), 10_000), Some(800));
    assert_eq!(
        linked_bytes(true, both(), 10_000),
        None,
        "optimized at link"
    );
    assert_eq!(
        linked_bytes(false, both().chain([None]), 10_000),
        None,
        "an input is not built"
    );
    assert_eq!(
        linked_bytes(false, both().chain([None]), 800),
        Some(800),
        "already enough"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Meson's long link: the command names only the response file.
#[test]
fn an_lto_link_is_one_when_its_flags_are_in_the_response_file() {
    let vars = rustc_hash::FxHashMap::default();
    let cmd = "g++ @src/libgallium.so.rsp";
    assert!(command_is_lto(
        cmd,
        Some("-o src/libgallium.so a.o -flto=auto"),
        &vars
    ));
    assert!(!command_is_lto(
        cmd,
        Some("-o src/libgallium.so a.o"),
        &vars
    ));
    assert!(!command_is_lto(
        "g++ -flto @a.rsp",
        Some("-fno-lto a.o"),
        &vars
    ));
    assert!(command_is_lto("g++ -flto a.o -o a", None, &vars));
}

/// The last `-flto` or `-fno-lto` decides, whichever of the command, its
/// response file and the wrapper's flags it stands in.
#[test]
fn the_last_lto_flag_decides_across_all_three_places() {
    let flags = [
        "",
        "-flto",
        "-fno-lto",
        "x -flto=4 y",
        "-flto -fno-lto",
        "-fltox",
    ];
    let last = |all: &[&str]| {
        let line = all.join(" ");
        let on = |w: &str| w == "-flto" || w.starts_with("-flto=");
        let mut said = line
            .split_whitespace()
            .filter(|w| on(w) || *w == "-fno-lto");
        said.next_back().is_some_and(on)
    };
    for cmd in flags {
        for rsp in flags {
            for extra in flags {
                let vars = [("NIX_CFLAGS_COMPILE".to_string(), extra.to_string())]
                    .into_iter()
                    .collect();
                assert_eq!(
                    command_is_lto(cmd, Some(rsp), &vars),
                    last(&[cmd, rsp, extra])
                );
                assert_eq!(command_is_lto(cmd, None, &vars), last(&[cmd, extra]));
            }
        }
    }
}
