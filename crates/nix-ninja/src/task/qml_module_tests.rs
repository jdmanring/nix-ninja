use super::*;

/// A build tree with two modules under `bin/`: `app` imports `lib`, whose
/// document imports `deep`; `deep` is in the tree and named by nothing else.
fn tree(name: &str) -> Scratch {
    let t = Scratch::new(format!("nn-qml-{name}-{}", std::process::id()));
    let put = |p: &str, s: &str| {
        let p = t.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    };
    put(
        "src/main.qml",
        "import QtQuick 2.15\nimport org.lib as L; import org.lib.gone\nItem {}\n",
    );
    put(
        "build/bin/org/app/qmldir",
        "# not/read.qml\nmodule org.app\ntypeinfo app.qmltypes\ndepends org.unread\nprefer :/qt/qml/org/app/\n",
    );
    put(
        "build/bin/org/lib/qmldir",
        "module org.lib\ntypeinfo lib.qmltypes\ndepends QtQuick\noptional import org.unread\nimport org.more\nThing 1.0 Thing.qml\nsingleton S 1.0 S.js\n",
    );
    put(
        "build/bin/org/lib/Thing.qml",
        "import \"private\" as P\nimport org.deep\n",
    );
    put(
        "build/bin/org/lib/private/qmldir",
        "module org.lib.private\ntypeinfo p.qmltypes\n",
    );
    put(
        "build/bin/org/deep/qmldir",
        "module org.deep\ntypeinfo deep.qmltypes\n",
    );
    put(
        "build/bin/org/unread/qmldir",
        "module org.unread\ntypeinfo unread.qmltypes\n",
    );
    put("build/bin/org/more/qmldir", "module org.more\n");
    put("build/a.qrc", "<RCC/>");
    put("build/applets/a.qrc", "<RCC/>");
    t
}

const CLOSURE: [&str; 11] = [
    "bin/org/app/app.qmltypes",
    "bin/org/app/qmldir",
    "bin/org/deep/deep.qmltypes",
    "bin/org/deep/qmldir",
    "bin/org/lib/S.js",
    "bin/org/lib/Thing.qml",
    "bin/org/lib/lib.qmltypes",
    "bin/org/lib/private/p.qmltypes",
    "bin/org/lib/private/qmldir",
    "bin/org/lib/qmldir",
    "bin/org/more/qmldir",
];

fn read(t: &Path, cd: &str, cmdline: &str) -> Vec<String> {
    read_with(t, cd, cmdline, &mut |_| Ok(None))
}

fn read_with(
    t: &Path,
    cd: &str,
    cmdline: &str,
    made: &mut dyn FnMut(&Path) -> Result<Option<PathBuf>>,
) -> Vec<String> {
    let args = shell_words::split(cmdline).unwrap();
    qml_module_files(&t.join("build"), Path::new(cd), &args, made)
        .unwrap()
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// The argv shape of plasma-workspace 6.8.4's clipboard applet, absolute and
/// as the driver respells it under the leading `cd`.
#[test]
fn a_qml_compile_reads_every_module_its_imports_reach() {
    let t = tree("reads");
    let abs = t.display();
    let absolute = format!(
        "cd {abs}/build/applets && cmake -E make_directory x && /q/libexec/qmlcachegen --bare --resource-path /qt/qml/main.qml -I {abs}/build/bin/ -I /q/lib/qt-6/qml -i {abs}/build/bin/org/app/qmldir --resource a.qrc -o main_qml.cpp {abs}/src/main.qml"
    );
    assert_eq!(read(&t, "applets", &absolute), CLOSURE);
    let respelled = "cd applets && /q/libexec/qmlcachegen --bare -I../bin/ -i ../bin/org/app/qmldir --resource a.qrc -o main_qml.cpp ../../src/main.qml";
    assert_eq!(read(&t, "applets", respelled), CLOSURE);
}

/// A resource file that another step writes lists documents as one on disk
/// does; the list is read from the built copy, its names from the list's place.
/// Not built yet, it is what the step has to wait for.
#[test]
fn a_resource_file_that_a_step_writes_is_read_from_its_copy() {
    let t = tree("made");
    let copy = t.join("copy-in-the-store.qrc");
    let list = "<RCC><qresource><file>../../src/Beside.qml</file></qresource></RCC>";
    std::fs::write(&copy, list).unwrap();
    std::fs::write(t.join("src/Beside.qml"), "import org.deep\n").unwrap();
    std::fs::write(t.join("src/main.qml"), "Beside {}\n").unwrap();
    let cmd = "cd gen && qmlcachegen -I ../bin --resource made.qrc -o m.cpp ../../src/main.qml";
    let mut asked = Vec::new();
    let got = read_with(&t, "gen", cmd, &mut |p| {
        asked.push(p.to_path_buf());
        Ok(Some(copy.clone()))
    });
    assert_eq!(asked, [t.join("build/gen/made.qrc")]);
    let deep = ["bin/org/deep/deep.qmltypes", "bin/org/deep/qmldir"];
    assert_eq!(got, [deep[0], deep[1], "../src/Beside.qml"]);
    assert_eq!(read(&t, "gen", cmd), ["gen/made.qrc"]);
}

/// The tool reads a module from the first root that has it, so the project's
/// second copy is not an input.
#[test]
fn the_first_import_root_holding_a_module_wins() {
    let t = tree("roots");
    std::fs::create_dir_all(t.join("build/first/org/lib")).unwrap();
    std::fs::write(t.join("build/first/org/lib/qmldir"), "module org.lib\n").unwrap();
    let cmd = "qmlcachegen -I first -I bin --resource a.qrc -o m.cpp ../src/main.qml";
    assert_eq!(read(&t, "", cmd), ["first/org/lib/qmldir"]);
}

#[test]
fn a_command_that_compiles_no_qml_reads_no_module() {
    let t = tree("other-commands");
    assert!(read(&t, "", "cp -I bin ../src/main.qml out.qml").is_empty());
    assert!(read(&t, "", "qmlcachegen -I bin -o l.cpp @list.rsp").is_empty());
}

/// A name that leaves the project is a host file, and an input is copied into
/// a store every user can read.
#[test]
fn a_qmldir_naming_a_host_file_does_not_carry_it() {
    let t = tree("climb");
    let up = "../".repeat(t.components().count() + 4);
    std::fs::write(
        t.join("build/bin/org/app/qmldir"),
        format!("module org.app\ntypeinfo {up}etc/passwd\nA 1.0 {up}etc/a.js\nB 1.0 /etc/b.qml\n"),
    )
    .unwrap();
    let cmd = "qmlcachegen -I bin -i bin/org/app/qmldir -o m.cpp";
    assert_eq!(read(&t, "", cmd), ["bin/org/app/qmldir"]);
}

/// plasma-workspace 6.8.4's notifications applet: the types of the module's
/// own documents come from the files its resource files list, and an image
/// they list is not read.
#[test]
fn the_documents_a_resource_file_lists_are_read() {
    let t = tree("resource");
    std::fs::create_dir_all(t.join("build/.qt/rcc")).unwrap();
    let doc = t.join("src/parts/Part.qml");
    std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
    std::fs::write(&doc, "import org.deep\nItem {}\n").unwrap();
    std::fs::write(
        t.join("build/.qt/rcc/raw.qrc"),
        format!(
            "<RCC><qresource><file alias=\"parts/Part.qml\">{}</file><file>a.png</file></qresource></RCC>",
            doc.display()
        ),
    )
    .unwrap();
    let cmd = "qmlcachegen -I bin --resource .qt/rcc/raw.qrc -o m.cpp";
    assert_eq!(
        read(&t, "", cmd),
        [
            "bin/org/deep/deep.qmltypes",
            "bin/org/deep/qmldir",
            "../src/parts/Part.qml"
        ]
    );
}

/// With no resource file the tool lists a document's directory, and a
/// directory import with no `qmldir` in it.
#[test]
fn a_directory_is_a_module_of_its_documents() {
    let t = tree("directory");
    std::fs::create_dir_all(t.join("src/parts")).unwrap();
    std::fs::write(t.join("src/parts/Part.qml"), "Item {}\n").unwrap();
    std::fs::write(t.join("src/parts/notes.txt"), "").unwrap();
    std::fs::write(t.join("src/main.qml"), "import \"parts\"\nPart {}\n").unwrap();
    let cmd = "qmlcachegen -I bin -o m.cpp ../src/main.qml";
    assert_eq!(
        read(&t, "", cmd),
        ["../src/main.qml", "../src/parts/Part.qml"]
    );
}
