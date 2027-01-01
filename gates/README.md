# The gates

Each script answers one question about this tree and prints a verdict, and
`NO ANSWER` means the question could not be asked (no daemon, a subject that did
not build): it is never a pass. Most print `PASS`, `FAIL` or `NO ANSWER`. The
pricers print a `VERDICT:` line naming what an edit costs (`FREE`, `MOVED`,
`GLOBAL RE-KEY`), and `example-arm-census.sh` a verdict about coverage. The two
runners read a verdict differently: CI matches its text, because
`duplicate-predicate-sweep.sh` exits 1 by design, and the private corpus reads the
exit status first, so a gate that prints its PASS line and then fails scores a
failure there. `daemon-gap-cpu-probe.sh` prints no `PASS` or `FAIL`, because it
is a diagnostic rather than a gate: it prints a table of samples, and `NO ANSWER`
when it cannot read the process table, so none of its output can be scored.

Most gates carry a small fixture that reproduces one defect the driver once
had. The fixture fails on the revision before the fix, which is what makes the
gate evidence about the defect rather than about the package that showed it.
A few drive a real project's own files instead and say so in their first
lines; those are evidence about that project.

Where one verdict line is fed by several checks, the gate carries a
`--self-test` that breaks a throwaway copy of its own subject once per check and
requires a refusal for each: `doc-paths.sh`, `status-contract.sh` and
`changelog-versions.sh`. Without one, a check that stopped firing reads from
outside as a gate that works, which is the defect this list exists to catch.

Configurations A, B and C, the consumer, and a drop-in are defined in
[the terms table](../docs/design.md#terms).

## Which to run

| when | what | needs | time |
|---|---|---|---|
| every push, by CI | the gates that need only a clone, the tests, format and lint | nothing beyond a clone | minutes |
| every push, by CI | the VM tests, one per example shape | `/dev/kvm`, or the time to emulate without it | tens of minutes |
| a change to one mechanism | the gates that name it | a daemon with the features in [CONTRIBUTING](../CONTRIBUTING.md) | seconds to minutes each |
| a change to what the driver emits | `emission-price.sh`, then `emission-price-b.sh` | the same | minutes |
| before a release | the whole corpus, on both configurations | the same, and the machine to itself | hours |

A name ending in `-b.sh` runs inside a derivation with `recursive-nix`, the
others outside any derivation unless their header says otherwise. A gate takes
its subject from the revision checked out, so commit first.

[CONTRIBUTING](../CONTRIBUTING.md#the-gates) has the steps for adding a gate.

## Inventory

Written by `gates/inventory.sh --write` from the scripts themselves. CI runs the
ones that need only a clone; the rest need Nix with the experimental features.

<!-- inventory -->
| gate | what it asks | needs |
|---|---|---|
| `argv0-tokenizer-repro.sh` | Which token does the driver treat as the command's binary? | Nix |
| `autogen-generated-include-repro.sh` | With mkCMakePackage, moc reads what a generated header includes | Nix |
| `bookkeeping-blanket-price.sh` | Price the bookkeeping filter on the implicit-input blanket against a real CMake configure, which no emission-price shape carries: emission-price.sh runs every shape with NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 (blanket off), and emission-price-b.sh's fixtures are hand-written ninja with no CMake files | Nix |
| `build-path-with-space-repro.sh` | An output directory whose name contains a space | Nix |
| `built-shadows-upload-repro.sh` | A task output and an upload of the same name both claim one build path | Nix |
| `cd-parent-script-b.sh` | A custom target that cd's to the source tree and runs a script there by absolute path, on configuration B | Nix |
| `cd-parent-script-repro.sh` | A custom target that cd's to the build dir's parent and runs a script there by absolute path, on configuration A | Nix |
| `changelog-citations.sh` | Does every commit a changelog row cites still resolve, and is the row dated that day? | a clone |
| `changelog-versions.sh` | Does every changelog row carry its own version, and is the sequence sound? | a clone |
| `cmake-byproducts-target-expression.sh` | Why compiler-rt's .syms byproducts declaration does not compile | a clone |
| `cmake-configure-cache-reads.sh` | mkCMakePackage's useConfigureCache, the three things it must do | Nix |
| `cmake-p-include-module-repro.sh` | A `cmake -P` script that includes a sibling module by bare name, and (second edge) a `cmake -P` script no edge declares | Nix |
| `cmake-rpath-padding-repro.sh` | CMake reserves space for its install-time rpath rewrite by padding the build-time rpath with empty entries - a run of trailing colons - sized to the install value | Nix |
| `compile-answers-drv-repro.sh` | What a compile's own text and flags are asked reaches its derivation | Nix |
| `cpack-config-blanket-repro.sh` | CMake's CPack configurations leave the input blanket; a step naming one still gets it | Nix |
| `daemon-gap-cpu-probe.sh` | Is the daemon working or stuck during a watchdog gap? | Nix |
| `declared-output-unwritten-repro.sh` | A declared output the command never writes | Nix |
| `dir-arg-no-package-repro.sh` | A directory argument over the upload cap, holding no Python package | Nix |
| `dir-link-include-repro.sh` | A compile reads its tree through links to directories and through climbs | Nix |
| `discovery-cache-added-input.sh` | An input added to an edge between two driver runs, with the discovery cache present, must change the task derivation, and a cache hit must emit the exactly equal derivation to the first run | Nix |
| `discovery-merge-two-claimants-b.sh` | One build path, two claimants, meeting in the local-mode discovery merge | Nix |
| `doc-paths.sh` | Do the documents name files that exist, parse, and stay reachable? | a clone |
| `dt-needed-alias-repro.sh` | A staged shared library's own DT_NEEDED is not an input | Nix |
| `duplicate-predicate-sweep.sh` | One question answered in two places | a clone |
| `emission-determinism-repro.sh` | Does one unchanged target emit one derivation? | Nix |
| `emission-determinism-sandbox-inner.sh` | The inner half of arm 15, kept as its own file so the Nix expression can read it verbatim | Nix |
| `emission-determinism-sandbox.sh` | Does one unchanged target emit one derivation on the route the consumer builds? | Nix |
| `emission-price-b-inner.sh` | Runs inside the derivation, on configuration B | Nix |
| `emission-price-b.sh` | What does this edit cost on the route the consumer builds? | Nix |
| `emission-price-knob.sh` | A task-binary move priced under the stable-builder knob, the consumer's key | Nix |
| `emission-price-outer-write.sh` | The sixth shape: an edge that declares an output inside the outer output | Nix |
| `emission-price.sh` | What does this edit cost? | Nix |
| `empty-build-dir-directory-repro.sh` | A generator writes a side product into a directory that exists empty in the build tree | Nix |
| `empty-include-dir-compile-repro.sh` | A compile whose -I names a directory that exists empty in the build tree | Nix |
| `empty-include-dir-source-tree-repro.sh` | A compile whose -I names an empty directory above the build directory | Nix |
| `example-arm-census.sh` | Which code path does each example actually exercise? | Nix |
| `external-project-configure-b.sh` | An ExternalProject's download step extracts into SOURCE_DIR and declares only its stamp, on configuration B (the consumer's route) | Nix |
| `external-project-shared-install-b.sh` | Several ExternalProjects install into one directory, and a later step reads all of them, on configuration B (the consumer's route) | Nix |
| `external-project-source-dir-b.sh` | An ExternalProject's download step extracts into SOURCE_DIR and declares only its stamp, on configuration B (the consumer's route) | Nix |
| `failed-command-output-b.sh` | What a failed command printed reaches a `-v` run whole, on configuration B | Nix |
| `filled-install-directory-repro.sh` | A directory the install copies has all that the step filling it wrote there | Nix |
| `forced-include-source-header-repro.sh` | A compile forced to include a source header with `-include` | Nix |
| `forwarded-env-price.sh` | What does a forwarded environment variable cost? | Nix |
| `forwarded-environment-repro.sh` | The forwarded environment travels as one reference | Nix |
| `gate-repo-lookup.sh` | Does every published gate find this repository? | a clone |
| `generated-header-includes-generated-sibling-repro.sh` | A generated header includes a generated sibling that no edge declares | Nix |
| `generated-tu-source-jumbo-repro.sh` | A generated TU source must order behind its producer as a built input | Nix |
| `generator-edge-execution-probe.sh` | Does any generator edge execute a produced artifact that links a nix-ninja intermediate? | Nix |
| `glslang-sibling-local-repro.sh` | Glslang's sibling failure, reproduced with no daemon and no sandbox | Nix |
| `gresource-manifest-b.sh` | The gresource manifest class on configuration B | Nix |
| `gresource-manifest-repro.sh` | A tool whose inputs are listed inside a data-file manifest | Nix |
| `hf-port-wiring.sh` | The call sites of the Hugging Face ports, which their unit tests cannot reach: a unit test pins `passed_env_names`, `needs_no_chroot`, `task_desc` and `command_with_prelude`, and stays green when the driver stops calling them with the right arguments or the task stops calling them at all | Nix |
| `host-path-include-drv-repro.sh` | A header that names a host file must not put it on the task | Nix |
| `install-pass-reuse-repro.sh` | An install pass must reuse the build pass | Nix |
| `installed-directory-repro.sh` | A directory that a step writes is installed as real ninja leaves it | Nix |
| `inventory.sh` | Does gates/README.md list every gate, with what each one needs? | a clone |
| `keep-going-placement-repro.sh` | One failed output must not cost the others | Nix |
| `krb5-dotdot-include-repro.sh` | krb5's include class, reduced: a quoted include resolved through a dotdot -I, compiled from a subdirectory of the build tree | Nix |
| `libssh-quoted-linker-flag-repro.sh` | A linker flag whose path arrives quoted, which is class 17 | Nix |
| `link-filter-wiring-drv-repro.sh` | A link or archive sheds the headers and sources a phony expansion reaches | Nix |
| `llvm-vcs-include-b.sh` | LLVM's VCSRevision.h edge, driven from the real 22.1.8 scripts on configuration B | Nix |
| `local-edge-repro.sh` | A local edge, on configuration B: qtwebengine's gn generator and the nested `ninja -C` over the tree it writes, run by the outer driver in the package sandbox instead of as task derivations (crates/nix-ninja/src/ local_edge.rs) | Nix |
| `logging-contract-repro.sh` | Is stdout still data? | Nix |
| `macro-named-generated-header-repro.sh` | A configure-time header named only by a -D macro value | Nix |
| `made-qml-list-repro.sh` | A Qt resource list that a step writes: the qml compiler reads the documents it lists, and the type lists of the modules those import | Nix |
| `make-dirs-pass-as-file-drv-repro.sh` | The make-dir list rides passAsFile when, and only when, a task carries one | Nix |
| `manifest-lock.sh` | Does Cargo.lock record the version every workspace member's manifest now says? | a clone |
| `mesa-macro-arm-repro.sh` | A macro defined once per arm, where the compiler takes the first and the scanner kept the last | Nix |
| `mesa-macro-include-ccshim-repro.sh` | Refuted hypothesis, published as one | Nix |
| `meson-compdb-postconf-repro.sh` | Meson's postconf scripts read the compilation database the driver writes | Nix |
| `meson-configure-cache-reads.sh` | A file Meson setup reads is empty in the cached configure tree | Nix |
| `moved-autogen-repro.sh` | A Qt project that moves CMake's autogen directory builds as ninja builds it | Nix |
| `mtime-rebuild-repro.sh` | The symlink-mtime rebuild class, end to end, with its own negative control | Nix |
| `narrow-compile-inputs-b-inner.sh` | Runs inside the derivation, on configuration B (see narrow-compile-inputs-b.sh) | Nix |
| `narrow-compile-inputs-b.sh` | Does NIX_NINJA_NARROW_COMPILE_INPUTS narrow a real compile on the consumer's route, and does the narrowed compile still build? | Nix |
| `narrow-wrapper-dirs-b-inner.sh` | Runs inside the derivation, on configuration B (see narrow-wrapper-dirs-b.sh) | Nix |
| `narrow-wrapper-dirs-b.sh` | Does narrowing look where the compiler wrapper looks? | Nix |
| `ninja-flag-surface.sh` | Every option the shipped ninja offers is accepted, or listed as refused | Nix |
| `ninja-state-dry-run-b.sh` | Real ninja asked about a driver-built tree, on configuration B (the consumer's route) | Nix |
| `ninja-state-dry-run-repro.sh` | Real ninja must read a tree this driver built as up to date, and only then | Nix |
| `object-generator-execs-cc-repro.sh` | A generator that writes an object by execing the compiler it never names | Nix |
| `onetbb-alias-consumer-repro.sh` | An alias a second edge consumes, which the openfec arm cannot see | Nix |
| `openblas-double-name-repro.sh` | openblas's install-path class: an already-materialized build product re-uploaded under a name derived from its own store path | Nix |
| `opencv-cl2cpp-header-repro.sh` | Opencv's kernel header: an undeclared output every TU of a module includes | Nix |
| `openfec-co-output-repro.sh` | An edge's other outputs, at openfec's shape and a thousandth its size | Nix |
| `openh264-bare-python-repro.sh` | openh264's class: a command naming a Python script with no directory component | Nix |
| `outer-output-header-b.sh` | A package that compiles against headers it staged into its own output | Nix |
| `outer-output-write-b.sh` | A package that declares an edge output inside its own outer output | Nix |
| `outer-rewrite-two-claimants-repro.sh` | One build path must not reach a task as both a rewritten and a raw upload | Nix |
| `output-name-collision-repro.sh` | One edge, two runs, one output name: the collapse's emission surface | Nix |
| `p11kit-xml-catalog-repro.sh` | p11-kit's class: a task that reaches for the network because the variable redirecting a URL to a local file did not cross into it | Nix |
| `phony-filter-wiring-drv-repro.sh` | The phony filter is called where a compile's inputs are collected | Nix |
| `phony-source-input-repro.sh` | A source file Meson marks as a phony output is dropped from every task that declares it | Nix |
| `placed-header-sibling-include-b.sh` | Where a declared header is materialised, under the exact /build mirror | Nix |
| `placed-header-sibling-include-repro.sh` | A placed header's quoted include of its own sibling | Nix |
| `post-build-symlink-output-repro.sh` | A post-build symlink whose cd sits in the middle of the command, on configuration A | Nix |
| `prefixed-cross-compiler-repro.sh` | A cross compiler named by store path under its target prefix | Nix |
| `python-dash-m-module-repro.sh` | `python3 -m pkg.mod` names no file, so nothing seeds the sibling closure | Nix |
| `qt-cmake-script-census.sh` | Does a Qt release run a `cmake -P` script nobody has reviewed? | Nix |
| `reader-tool-conformance.sh` | What a tool really reads, against what the driver carries for it | Nix |
| `reader-wiring-drv-repro.sh` | Does a reader's output survive the wiring and reach the emitted derivation? | Nix |
| `relative-include-base-repro.sh` | A quoted `../`-SPELLED include, where the base of the spelling decides | Nix |
| `replaced-output-repro.sh` | A built file that the package replaces between two runs is what later steps read, as it is with ninja | Nix |
| `resolve-cache-added-input.sh` | An input added to an edge between two driver runs, with the resolve cache present, must change the task derivation | Nix |
| `retry-reuse-repro.sh` | A retry reuses the killed attempt's record | Nix |
| `second-pass-placement-repro.sh` | A second driver pass over a build directory that already holds placed products | Nix |
| `shared-tree-placement-repro.sh` | Two steps fill one directory, and the build dir must hold what both wrote | Nix |
| `shim-link-include-b.sh` | The compiler drop-in's shape on configuration B: a header reached through an absolute symlink in build/include, an absolute -I, the walk off | Nix |
| `source-edit-replaces-product.sh` | A source edited between two driver passes in one build directory must replace the placed product | Nix |
| `split-placeholder-restore-repro.sh` | A placeholder the compiler split must not be placed | Nix |
| `status-contract.sh` | Does the public status page still describe this tree? | a clone |
| `stdout-contract-sweep.sh` | Every stdout write in both binaries, classified against the logging contract | a clone |
| `tablegen-include-closure-repro.sh` | Does the emitted derivation declare the .td files a tablegen run reads? | Nix |
| `task-drv-name-repro.sh` | A task derivation is named after the file it builds | Nix |
| `two-spelling-output-repro.sh` | One output, two spellings | Nix |
| `unstaged-include-dir-source-tree-repro.sh` | A compile whose -I names a populated source directory it opens nothing in | Nix |
| `upload-temp-copy-repro.sh` | Configuration A, seconds | Nix |
| `version-script-generated-b.sh` | A linker script named inside -Wl and written by another edge, on B | Nix |
| `version-script-generated-repro.sh` | A linker script named inside -Wl and written by another edge | Nix |
| `x265-symlink-repro.sh` | x265's failure class, end to end, with its own negative control | Nix |
<!-- /inventory -->

## The scripts that stay private

`local/` is a private tree beside this repository rather than part of it, and
`gates/` holds the 120 scripts it publishes. The private corpus holds 138: 116
are links to a gate published here, and the 22 below are real files.

`0.5` is met when `nix flake check` passes on a clean clone and each test
script is published or has a written reason why it is not. These are the 22
reasons, each recorded on 2027-01-01 by reading the script for the paths it
opens, so a row states what the script needs rather than what it was meant to.

| script | what it needs that a clone does not have | why it is not published |
|---|---|---|
| `local/gates/as-ninja-over-runs-repro.sh` | the fuzz generators under `local/tools/fuzz/` | the generators are private tools, and driving them is the whole script |
| `local/gates/claude-md-citations.sh` | `local/instructions/CLAUDE.md` | the file it audits is private; it measures that document, not the driver |
| `local/gates/compiler-rt-syms-byproduct-configure.sh` | a compiler-rt source in the store | it asserts about compiler-rt rather than this tree, and it names the private note its declaration lives in |
| `local/gates/emission-price-knob.sh` | this machine's lock directory for its own builds, and the consumer's pin | a fifteen-line wrapper supplying the two defaults the published `gates/emission-price-knob.sh` cannot carry |
| `local/gates/gcc-reproducibility-probe.sh` | a profile store and a built server closure | written and never run by design, because its `--run` half costs a gcc build |
| `local/gates/generator-edge-execution-b.sh` | the consumer's ninja shim, copied into a derivation | the route it drives is the consumer's |
| `local/gates/land-ready.sh` | the verification directory, the audit report, and a shellcheck outside any store | it is run by hand at landing, and a corpus has nothing to pass it |
| `local/gates/licenses-credits-b.sh` | about 4 GB of chromium source, from `qt6.qtwebengine.src` | one recursive-nix build of minutes, too heavy for a corpus pass |
| `local/gates/licenses-credits-identity.sh` | a real qtwebengine source tree as its argument | no clone has one, and a synthetic tree cannot test what it exists to test |
| `local/gates/nix-daemon-stack-mirror.sh` | the consumer's `patches/nix/build-daemon/`, and `local/pending/nix-daemon-stack-4d4c7633ab` | it compares two things that are both private |
| `local/gates/pin-floor.sh` | the consumer's `flake.lock` | it answers a question about the consumer's pin rather than about this tree |
| `local/gates/realise-at-task-repro.sh` | nothing outside this tree | it is private only because the corpus that invokes it is, and it could move as it stands |
| `local/gates/registered.sh` | the private corpus and the private records | counting the private arms is the whole of its subject |
| `local/gates/roadmap-numbers.sh` | `local/claude-md-status-table.md` | it refuses with `NO ANSWER` when that page is absent, so it cannot move as it stands |
| `local/gates/round-intercept-sweep.sh` | a round's log, given as its argument | no clone has a round log, and the log is the subject |
| `local/gates/run-all.sh` | the private arms it invokes | it is the corpus, and without them it would score an empty set |
| `local/gates/shim-forced-include-repro.sh` | a `builder-rpc-v0` daemon, and the consumer's `scripts/nn-cc-shim.sh` | the shim is the consumer's file |
| `local/gates/shim-intercept-count-repro.sh` | a retained build directory of a round, and the consumer's shim | retained directories are root-owned, and the shim is the consumer's |
| `local/gates/shim-plain-materializes-repro.sh` | the consumer's real shim | the shim is the caller meson-python actually reaches |
| `local/gates/stable-builder-mapping-read.sh` | `/etc/nix/nix.conf`, and a build for its `--daemon` half | what it asserts is a property of the machine, and that half is a build |
| `local/gates/stable-task-builder-repro.sh` | a `builder-rpc-v0` daemon | it is the precondition half of the mapping read, and its subject takes minutes on configuration A |
| `local/gates/verify-branches.sh` | the `pr/*` branches of the maintainer's clone | it iterates upstream staging, which `local/upstream/README.md` covers |

Nine of the 22 carry no entry in `local/gates/registered.sh`, the table a new
arm joins by hand, so for those the reason above comes from the script's own
header: the gap is in the registration rather than in the record.
`local/gates/realise-at-task-repro.sh` reads nothing outside this tree, so
publishing it is a move rather than a rewrite. `local/gates/roadmap-numbers.sh`
and `local/gates/compiler-rt-syms-byproduct-configure.sh` would each need a
private reference taken out of their text first.

