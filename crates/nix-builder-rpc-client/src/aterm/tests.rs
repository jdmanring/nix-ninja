use super::{print, print_derivation_aterm, push_base_name, quoted};
use harmonia_store_derivation::derivation::{
    Derivation, DerivationInputs, DerivationT, StructuredAttrs,
};
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::{StoreDir, StorePath, StorePathHash};
use std::sync::Arc;

/// A generator with a fixed start, so that a failure is found again.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }

    /// Text in which the escaped bytes are common, rare or absent.
    fn text(&mut self) -> Vec<u8> {
        let len = [0, 1, 31, 32, 33, 64, 200][self.below(7)] + self.below(3);
        let rarity = [2, 40, usize::MAX][self.below(3)];
        (0..len)
            .map(|_| match self.below(rarity) {
                0 => b"\"\\\n\t\r"[self.below(5)],
                _ => self.below(256) as u8,
            })
            .collect()
    }

    fn path(&mut self, suffix: &str) -> StorePath {
        let mut hash = [0u8; 20];
        hash.fill_with(|| self.below(256) as u8);
        let name = format!("n{}{suffix}", "x+-_?=.".repeat(self.below(4)));
        StorePath::from((StorePathHash::new(hash), name.parse().unwrap()))
    }

    fn input(&mut self, built: bool) -> SingleDerivedPath {
        let drv = Arc::new(SingleDerivedPath::Opaque(self.path(".drv")));
        let of = |drv_path, output: &str| SingleDerivedPath::Built {
            drv_path,
            output: output.parse().unwrap(),
        };
        match self.below(if built { 4 } else { 1 }) {
            1 => of(drv, "out"),
            2 => of(drv, "dev"),
            3 => of(Arc::new(of(drv, "out")), "lib"),
            _ => SingleDerivedPath::Opaque(self.path("")),
        }
    }

    fn derivation(&mut self) -> Derivation {
        let outputs = [
            r#"[("out","","r:sha256","")]"#,
            r#"[("dev","","r:sha256",""),("out","","text:sha256","")]"#,
            r#"[("out","/nix/store/00000000000000000000000000000000-step","","")]"#,
            "[]",
        ][self.below(4)];
        let parsed = super::parse_derivation_aterm(
            &StoreDir::default(),
            format!("Derive({outputs},[],[],\"\",\"\",[],[])").as_bytes(),
            "step".parse().unwrap(),
        )
        .unwrap();
        let built = self.below(2) == 0;
        DerivationT {
            name: parsed.name,
            outputs: parsed.outputs,
            inputs: (0..self.below(9)).map(|_| self.input(built)).collect(),
            platform: self.text().into(),
            builder: self.text().into(),
            args: (0..self.below(5)).map(|_| self.text().into()).collect(),
            env: (0..self.below(9))
                .map(|_| (self.text().into(), self.text().into()))
                .collect(),
            structured_attrs: (self.below(8) == 0).then(|| StructuredAttrs {
                attrs: Default::default(),
            }),
        }
    }
}

#[test]
fn a_derivation_is_printed_as_harmonia_prints_it() {
    let mut draw = Draw(0x9e37_79b9_7f4a_7c15);
    for dir in ["/nix/store", "/od\"d\\st\nore"] {
        let dir = StoreDir::new(dir).unwrap();
        for _ in 0..20_000 {
            let drv = draw.derivation();
            let full = DerivationT {
                inputs: DerivationInputs::from(&drv.inputs),
                name: drv.name,
                outputs: drv.outputs,
                platform: drv.platform,
                builder: drv.builder,
                args: drv.args,
                env: drv.env,
                structured_attrs: drv.structured_attrs,
            };
            let theirs = print_derivation_aterm(&dir, &full);
            let srcs = full.inputs.srcs.clone();
            assert_eq!(print(&dir, full), (theirs, srcs));
        }
    }
}

#[test]
fn every_byte_is_escaped_at_every_place_in_a_block() {
    for b in 0..=u8::MAX {
        for len in [1, 31, 32, 33, 65] {
            for at in 0..len {
                let mut text = vec![b'x'; len];
                text[at] = b;
                let mut ours = Vec::new();
                quoted(&mut ours, &text);
                let mut theirs = vec![b'"', b'"'];
                let one: &[u8] = match &b {
                    b'"' => b"\\\"",
                    b'\\' => b"\\\\",
                    b'\n' => b"\\n",
                    b'\t' => b"\\t",
                    b'\r' => b"\\r",
                    b => std::slice::from_ref(b),
                };
                let x = |n| std::iter::repeat_n(b'x', n);
                theirs.splice(
                    1..1,
                    x(at).chain(one.iter().copied()).chain(x(len - at - 1)),
                );
                assert_eq!(ours, theirs);
            }
        }
    }
}

#[test]
fn a_store_path_is_written_as_it_displays() {
    let mut draw = Draw(7);
    let ends = [[0u8; 20], [0xff; 20]].map(StorePathHash::new);
    let ends = ends.map(|h| StorePath::from((h, "a".parse().unwrap())));
    for path in ends.into_iter().chain((0..5000).map(|_| draw.path(".h"))) {
        let mut ours = Vec::new();
        push_base_name(&mut ours, &path);
        assert_eq!(String::from_utf8(ours).unwrap(), path.to_string());
    }
}
