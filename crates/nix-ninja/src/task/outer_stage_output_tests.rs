use super::{outer_stage_output_path_in, outer_staged_input_pairs, rewrite_str};
use std::path::{Path, PathBuf};

const OUT: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nss-3.112.5";

fn outer() -> Vec<String> {
    vec![OUT.to_string()]
}

/// nss 3.125.1's mozpkix_gtest link tail, with its outer output, as the
/// task `i3lvkim7` ran it: both archives are inputs placed under
/// `.nn-outer`, and the command must name them there. Controls: a build
/// input outside the stage adds no pair, and an archive the command
/// names that is not an input keeps its spelling.
#[test]
fn a_staged_input_named_by_its_outer_path_is_sent_where_it_is_placed() {
    let inputs = [
        PathBuf::from(".nn-outer/lib/libmozpkix.a"),
        PathBuf::from(".nn-outer/lib/libmozpkix-testlib.a"),
        PathBuf::from("obj/gtests/common/mozpkix_gtest.gtests.o"),
    ];
    let pairs = outer_staged_input_pairs(inputs.iter().map(PathBuf::as_path), &outer());
    assert_eq!(pairs.len(), 2, "{pairs:?}");
    let cmd = format!(
            "g++ -o .nn-outer/bin/mozpkix_gtest -Wl,--start-group libnsspki.a {OUT}/lib/libmozpkix.a {OUT}/lib/libmozpkix-testlib.a {OUT}/lib/libother.a -Wl,--end-group"
        );
    assert_eq!(
            rewrite_str(&cmd, &pairs),
            format!(
                "g++ -o .nn-outer/bin/mozpkix_gtest -Wl,--start-group libnsspki.a .nn-outer/lib/libmozpkix.a .nn-outer/lib/libmozpkix-testlib.a {OUT}/lib/libother.a -Wl,--end-group"
            )
        );
    assert!(outer_staged_input_pairs([Path::new(".nn-outer")], &outer()).is_empty());
}

#[test]
fn an_output_inside_the_outer_output_is_staged() {
    assert_eq!(
        outer_stage_output_path_in(
            &PathBuf::from(format!("{OUT}/private/nss/basicutil.h")),
            &outer()
        ),
        Some(PathBuf::from(".nn-outer/private/nss/basicutil.h"))
    );
}

// THE ZERO CASE, and it is what keeps every other package's emission
// where it is: an ordinary relative output is the whole population of
// every graph that does not write into its own output.
#[test]
fn an_ordinary_output_is_not_staged() {
    assert_eq!(
        outer_stage_output_path_in(Path::new("src/main.c.o"), &outer()),
        None
    );
    assert_eq!(
        outer_stage_output_path_in(Path::new("../bin/Release/libopenfec.so.1"), &outer()),
        None
    );
}

// An absolute output OUTSIDE the outer output keeps the refusal
// normalize_build_path exists for. Staging /etc/passwd would relocate a
// path that has no business being an output at all, which is the
// behavior that guard was written to stop.
#[test]
fn an_absolute_output_elsewhere_is_not_staged() {
    assert_eq!(
        outer_stage_output_path_in(Path::new("/etc/passwd"), &outer()),
        None
    );
    assert_eq!(
        outer_stage_output_path_in(
            Path::new("/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-other/lib/x.h"),
            &outer()
        ),
        None
    );
}

// The root itself is not a member. An empty remainder names the stage
// directory, which every other staged output sits under, so a rule that
// admitted it would declare a directory against all of them.
#[test]
fn the_outer_output_itself_is_not_staged() {
    assert_eq!(outer_stage_output_path_in(Path::new(OUT), &outer()), None);
}

// A BUILD-TREE PATH THAT MERELY CONTAINS A STORE PATH IS NOT A MEMBER,
// and clang 22.1.8 is the reason this is a test rather than an
// assumption. Its resource-header edges declare
// `nix/store/<hash>-clang-22.1.8-lib/lib/clang/22/include/<h>` RELATIVE
// to the build directory, cmake having composed the install prefix onto
// a build-tree path. The file is a build-tree file that happens to carry
// a store path inside its name, so staging it would move a write that is
// already landing where the build wants it. An outer output root is
// absolute and this spelling is not, which is what separates them.
#[test]
fn a_build_tree_path_carrying_a_store_path_is_not_staged() {
    assert_eq!(
        outer_stage_output_path_in(
            Path::new("nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nss-3.112.5/private/nss/x.h"),
            &outer()
        ),
        None
    );
}

// THE TWO SITES MUST AGREE, and this arm exists because they did not.
// `new_task` decides where an output is written when the derivation is
// built; `normalized_task_outputs` decides it again from the graph's own
// names when the result comes back. Staging only the first left the
// second refusing the very path the task had written, with the guard's
// sentence, so a working fix read on configuration B exactly like an
// absent one. Both now call `staged_or_normalized_output`, and this
// asserts the second site's answer rather than the first's.
#[test]
fn the_result_side_stages_the_same_output_the_task_side_did() {
    let _env = super::OUT_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("outputs", "out");
    std::env::set_var("out", OUT);
    let name = format!("{OUT}/private/nss/basicutil.h");
    let task_side = super::staged_or_normalized_output(
        Path::new("/build/source/out/Release"),
        PathBuf::from(&name),
        true,
    )
    .expect("the task side stages rather than refusing");
    let result_side = super::normalized_task_outputs(
        Path::new("/build/source/out/Release"),
        &[name],
        &super::SingleDerivedPath::Opaque(
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz-x.drv"
                .parse()
                .expect("store path"),
        ),
        "stage",
        true,
    )
    .expect("the result side stages rather than refusing");
    std::env::remove_var("out");
    std::env::remove_var("outputs");
    assert_eq!(
        task_side,
        PathBuf::from(".nn-outer/private/nss/basicutil.h")
    );
    assert_eq!(result_side.len(), 1);
    assert_eq!(result_side[0].build_path, task_side);
}

/// nss 3.125.1's freebl link edge (B): the rspfile is `$out.rsp` for an
/// output inside the outer output. Where the task writes it must be the
/// file the staged command's `@` names; the output-derivation route and a
/// build-dir rspfile keep their spelling.
#[test]
fn an_rspfile_beside_a_staged_output_is_staged_with_it() {
    let so = format!("{OUT}/lib/libfreebl3.so");
    let rsp = PathBuf::from(format!("{so}.rsp"));
    let placed = super::rspfile_place(rsp.clone(), &outer(), true);
    let staged_so = outer_stage_output_path_in(Path::new(&so), &outer()).unwrap();
    let cmd = rewrite_str(
        &format!("g++ -shared -o {so} @{so}.rsp"),
        &[(so.clone(), staged_so.display().to_string())],
    );
    assert_eq!(placed, PathBuf::from(".nn-outer/lib/libfreebl3.so.rsp"));
    assert!(cmd.ends_with(&format!(" @{}", placed.display())), "{cmd}");
    assert_eq!(super::rspfile_place(rsp.clone(), &outer(), false), rsp);
    let local = PathBuf::from("obj/libfreebl3.so.rsp");
    assert_eq!(super::rspfile_place(local.clone(), &outer(), true), local);
}

#[test]
fn no_outer_output_means_no_staging() {
    assert_eq!(
        outer_stage_output_path_in(&PathBuf::from(format!("{OUT}/private/nss/x.h")), &[]),
        None
    );
}

// THE AGREEMENT, in the order build_task_derivation applies it: the
// declared output's own spelling reaches the stage directory, and every
// OTHER occurrence of the outer output still takes the placeholder. A
// map with the placeholder first would send the output to a store path
// that exists nowhere in the sandbox, which is the failure this class
// produces.
#[test]
fn the_output_spelling_wins_and_an_include_still_placeholders() {
    let placeholder = "/nix/store/60lhwhc2lcsbbyaqplsdaw483lv9fzc1-nss-3.112.5";
    let map = vec![
        (
            format!("{OUT}/private/nss/basicutil.h"),
            ".nn-outer/private/nss/basicutil.h".to_string(),
        ),
        (OUT.to_string(), placeholder.to_string()),
    ];
    let out = rewrite_str(
        &format!("cp x.h {OUT}/private/nss/basicutil.h -I{OUT}/private/nss"),
        &map,
    );
    assert_eq!(
        out,
        format!("cp x.h .nn-outer/private/nss/basicutil.h -I{placeholder}/private/nss")
    );
}
