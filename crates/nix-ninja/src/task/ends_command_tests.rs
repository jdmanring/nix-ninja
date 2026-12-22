use super::{meinproc_srcdir, mojom_invocation, nasm_invocation, vapigen_invocation};

fn argv(cmdline: &str) -> Vec<String> {
    cmdline.split(' ').map(String::from).collect()
}

/// `tool ... || other ...`: the second command's words are not the tool's.
#[test]
fn a_reader_stops_where_an_or_starts_the_next_command() {
    for sep in ["&&", "||", ";", "|"] {
        let with = |tool: &str, next: &str| argv(&format!("{tool} {sep} {next}"));
        assert_eq!(
            mojom_invocation(&with("gen.py --mojoms a.mojom", "cat b.mojom")),
            mojom_invocation(&argv("gen.py --mojoms a.mojom")),
            "{sep}"
        );
        assert_eq!(
            vapigen_invocation(&with("vapigen --metadatadir d a.gir", "cat b.gir")),
            vapigen_invocation(&argv("vapigen --metadatadir d a.gir")),
            "{sep}"
        );
        assert_eq!(
            nasm_invocation(&with("nasm -Ii a.asm", "cat b.asm")),
            nasm_invocation(&argv("nasm -Ii a.asm")),
            "{sep}"
        );
        // And the next command is found where it starts.
        assert_eq!(
            meinproc_srcdir(&with("false", "meinproc6 --srcdir s x")).as_deref(),
            Some("s"),
            "{sep}"
        );
    }
}
