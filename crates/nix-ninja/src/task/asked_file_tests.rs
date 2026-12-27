use super::{asked_file, remember_asked};
use std::fs;
use std::path::Path;

/// A path answered for is answered again only while it leads to the file it
/// led to then. The asked path is a link, as a placed input is, and both
/// files exist at once so their inodes differ.
#[test]
fn an_asked_path_answers_only_for_the_file_it_led_to() {
    let dir = std::env::temp_dir().join(format!("nn-asked-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (first, second, link) = (
        dir.join("first.h"),
        dir.join("second.h"),
        dir.join("asked.h"),
    );
    fs::write(&first, "1").unwrap();
    fs::write(&second, "2").unwrap();
    std::os::unix::fs::symlink(&first, &link).unwrap();
    let key = Path::new("nn-asked-test/asked.h");
    assert!(asked_file(key, None).is_none(), "nothing was asked yet");

    remember_asked(
        key,
        link.to_str().unwrap(),
        &first,
        super::meta_of(&fs::metadata(&first).unwrap()),
        None,
    );
    let (asked, _) = asked_file(key, None).expect("the link still leads to the first file");
    assert_eq!(asked.canonical, first);

    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&second, &link).unwrap();
    assert!(
        asked_file(key, None).is_none(),
        "the link leads elsewhere now"
    );

    // The link leads to the first file again, but that file was moved aside
    // and another stands under its name.
    fs::remove_file(&link).unwrap();
    let aside = dir.join("aside.h");
    fs::rename(&first, &aside).unwrap();
    std::os::unix::fs::symlink(&aside, &link).unwrap();
    fs::write(&first, "3").unwrap();
    assert!(
        asked_file(key, None).is_none(),
        "the recorded name is another file"
    );

    fs::remove_file(&link).unwrap();
    assert!(asked_file(key, None).is_none(), "the path is gone");
    let _ = fs::remove_dir_all(&dir);
}

/// A file read in one period is not read again in it, and is in any other.
#[test]
fn an_asked_path_is_not_read_twice_in_a_period() {
    let dir = std::env::temp_dir().join(format!("nn-asked-period-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.h");
    fs::write(&file, "1").unwrap();
    let key = Path::new("nn-asked-period/a.h");
    let remember = |now| {
        let md = super::meta_of(&fs::metadata(&file).unwrap());
        remember_asked(key, file.to_str().unwrap(), &file, md, now);
    };
    remember(Some(7));
    fs::write(&file, "12").unwrap();
    let len = |now| asked_file(key, now).unwrap().1.len;
    assert_eq!(len(Some(7)), 1);
    assert_eq!([len(None), len(Some(8))], [2, 2]);
    // One recorded in no period is always read.
    remember(None);
    fs::write(&file, "123").unwrap();
    assert_eq!([len(None), len(Some(7))], [3, 3]);
    let _ = fs::remove_dir_all(&dir);
}
