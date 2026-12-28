//! An include directory asked for many names is listed, and answers for those
//! it lacks from then on. In a file of its own: the period in which a
//! directory outside the build directory stands is the process's.

use deps_infer::c_include_parser::outside_stands;
use deps_infer::listed_dirs::{holds_file, lacks};
use deps_infer::real_path::{holds_no_link, is_link, real_dir_kept};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

#[test]
fn a_listed_directory_lacks_only_what_is_not_in_it() {
    let d = std::env::temp_dir().join(format!("nn-listed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    for dir in ["inc/sys", "build/inc", "src"] {
        fs::create_dir_all(d.join(dir)).unwrap();
    }
    for file in ["inc/a.h", "inc/sys/b.h", "build/inc/a.h"] {
        fs::write(d.join(file), "").unwrap();
    }
    symlink("a.h", d.join("inc/link.h")).unwrap();
    symlink("nowhere", d.join("inc/broken.h")).unwrap();
    symlink("inc", d.join("other")).unwrap();
    symlink("build/inc", d.join("made")).unwrap();
    // Asked often enough to be listed, whether or not it may be.
    let asked = |dir: &str| {
        let dir = d.join(dir);
        (0..40).any(|n| lacks(&dir, Path::new(&format!("no{n}.h"))))
    };
    let lacks = |dir: &str, tail: &str| lacks(&d.join(dir), Path::new(tail));
    let links = |p: &str| is_link(&d.join(p));

    // Whether it is ever said to hold no link.
    let clear = |dir: &str| (0..20).any(|_| holds_no_link(&d.join(dir)));

    assert!(!asked("inc") && !clear("src"), "nothing stands yet");
    for _ in 0..2 {
        outside_stands(Some(&d.join("build")), &[]);
        assert!(!lacks("inc", "first.h"), "not listed for one name");
        for dir in ["inc", "other"] {
            assert!(asked(dir), "{dir}");
            for held in ["a.h", "link.h", "broken.h", "sys/b.h", "sys/none.h"] {
                assert!(!lacks(dir, held), "{dir} {held}");
            }
            for absent in ["b.h", "net/b.h", "A.h", "a.hh"] {
                assert!(lacks(dir, absent), "{dir} {absent}");
            }
            // What a climb leads to is the disk's to say, and so is an
            // absolute name, which is in no directory of the search.
            for asked in ["none/../a.h", "../src", "/none.h", "./none.h", ""] {
                assert!(!lacks(dir, asked), "{dir} {asked}");
            }
        }
        let holds = |name: &str| holds_file(&d.join("inc"), name);
        assert!(holds("a.h") && holds("link.h") && holds("sys/b.h"));
        assert!(!holds("sys") && !holds("b.h") && !holds("broken.h"));

        assert!(!holds_no_link(&d.join("src")), "not listed for one file");
        assert!(clear("src") && clear("inc/sys"));
        // `inc` holds two, the build may put one in its own at any time, and
        // of one that is not there nothing is known.
        for dir in ["inc", "other", "build/inc", "made", "none"] {
            assert!(!clear(dir), "{dir}");
        }

        // A link in a directory that stands stays one; what the build
        // directory holds is asked every time.
        assert_eq!(links("made"), Some(true));
        assert_eq!(links("inc/a.h"), Some(false));
        assert_eq!(links("inc/b.h"), None);
        assert_eq!(links("build/inc/a.h"), Some(false));
        fs::remove_file(d.join("build/inc/a.h")).unwrap();
        for a in ["build/inc/a.h", "made/a.h"] {
            assert_eq!(links(a), None);
        }
        symlink("../../inc/a.h", d.join("build/inc/a.h")).unwrap();
        for a in ["build/inc/a.h", "made/a.h"] {
            assert_eq!(links(a), Some(true));
        }
        fs::remove_file(d.join("build/inc/a.h")).unwrap();
        fs::write(d.join("build/inc/a.h"), "").unwrap();

        // A step's link takes the place of the one configure left there.
        for to in ["inc", "src"] {
            let link = d.join("build/link");
            let _ = fs::remove_file(&link);
            symlink(d.join(to), &link).unwrap();
            assert_eq!(real_dir_kept(&link).unwrap(), d.join(to));
            assert_eq!(real_dir_kept(&d.join("other")).unwrap(), d.join("inc"));
        }

        // A step may write here, by either name, and these say nothing.
        for dir in ["build/inc", "made", "inc/../build/inc", "inc/a.h", "none"] {
            assert!(!asked(dir), "{dir}");
        }
        outside_stands(None, &[]);
        assert!(!lacks("inc", "b.h"), "what was kept is dropped");
        fs::write(d.join("inc/b.h"), "").unwrap();
        outside_stands(Some(&d.join("build")), &[]);
        assert!(asked("inc") && !lacks("inc", "b.h"), "listed anew");
        fs::remove_file(d.join("inc/b.h")).unwrap();
        outside_stands(None, &[]);
    }
    fs::remove_dir_all(&d).unwrap();
}
