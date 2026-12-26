//! A name the compiler wrapper's own flags hold is one the walk cannot
//! settle. The wrapper reads `NIX_CFLAGS_COMPILE` and its per-target forms
//! after the command line, so a macro an `#include` names may have a value
//! there that no file of the walk and no word of the command shows.
//!
//! One test in a file of its own: it sets a variable of the whole process.

use deps_infer::c_include_parser::{retrieve_c_includes_checked, Scan};

#[test]
fn a_name_in_the_wrappers_flags_is_not_settled_by_the_walk() {
    let dir = std::env::temp_dir().join(format!("nn-wrapper-flags-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    file("a.h", "");
    let dead = file("dead.c", "#ifdef CONFIG_H\n#include CONFIG_H\n#endif\n");
    let set = file("set.c", "#define BODY_H \"a.h\"\n#include BODY_H\n");
    let scan = |source: &std::path::Path| -> Scan {
        let cmd = format!("cc -c {}", source.display());
        retrieve_c_includes_checked(&cmd, vec![source.to_path_buf()], None).unwrap()
    };
    let used = [("BODY_H".to_string(), "a.h".to_string())];

    std::env::set_var("NIX_CFLAGS_COMPILE", "-isystem /somewhere/include");
    assert!(!scan(&dead).incomplete, "nothing defines the name");
    assert_eq!(scan(&set).path_uses, used);

    for var in ["NIX_CFLAGS_COMPILE", "NIX_CFLAGS_COMPILE_x86_64_unknown"] {
        std::env::remove_var("NIX_CFLAGS_COMPILE");
        std::env::set_var(var, "-DCONFIG_H=<b.h> -DBODY_H=<b.h>");
        assert!(scan(&dead).incomplete, "{var} defines the name");
        assert!(scan(&set).path_uses.is_empty(), "{var} may turn the name");
        std::env::remove_var(var);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
