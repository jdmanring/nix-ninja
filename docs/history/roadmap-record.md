# Roadmap record

Finished work items and closed classes, moved here from
[the roadmap](../ROADMAP.md) when it was restructured. Each section keeps its
number, which the roadmap and other documents cite. Text moved from the roadmap
is as it stood there at `93b298c`, and a section whose text stood elsewhere says
where; a section headed by a delivery number records what that delivery closed.
Nothing here is a current plan.

A version number is the name in use at the time: a delivery inside the open
milestone carried that milestone's own number, with the count in the third
field, and it appears here in parentheses and in a section heading. That
delivery is `0.2.0-dev.N` in [the changelog](../../CHANGELOG.md) with the count
unchanged, so `0.3.173` here is `0.2.0-dev.173` there. The numbers here are kept
as the moved text had them. A commit subject cannot be restated the same way, so
`git log` on a hash this page cites shows the name in use then;
[the changelog's header](../../CHANGELOG.md) has the rule and one worked example.

Each word means what [the terms
table](../../docs/design.md#terms) says it means.

## Finished work items

### 2. Closed classes

- **A macro arm.** CLOSED, and it took four axes rather than the one this item
  named. The reader now accepts the delimiter a body is spelled with
  (angle-bracket as well as double-quoted), keeps a single-arm macro when that
  arm is an angle include, resolves an arm against the directories the command
  names even when they sit above the build directory, and reads a define that
  lives in the translation unit's own text rather than only in its includes.
  Each axis was unmasked by the previous one closing, so the first three were
  landed before the package stopped failing: fixing one leaves the next fatal.
  The fixture that hid the third axis is the lesson worth carrying - it built
  two arms because its author reasoned "one arm is the ordinary case", which is
  the shape that passes rather than the shape production has. A control written
  to the passing shape asserts nothing.
- **An alias output read at its store path.** CLOSED as NOT A DRIVER DEFECT.
  All three named packages were driven on configuration B on 2026-11-06 and the
  edge never runs: libdatachannel built 81 of 81, libvpl built, and the alias
  dump was header-only, so the include scanner never made the read the row
  described. editorconfig-core-c compiles and fails on an unrelated install
  defect. A class whose only evidence is an error text, with no package that
  reaches the code, is a hypothesis rather than an open defect, and it is closed
  here rather than carried. Reopening it needs one concrete thing: a failing
  round whose kept build directory shows an edge consuming the alias.
- **An encoded entry that is not an absolute store path.** CLOSED on
  configuration B. Two mechanisms print the same text and the derivation name
  cannot tell them apart, and the raw value that would separate them is in no
  retained log, so the mechanism was read from the source: the failing task is
  gtk+3's `bloatpad` example, whose meson resource target yields a build path
  containing a space, the same shape as an earlier split already fixed, below
  the pin floor and so in every pin the consumer may take. The consumer builds
  gtk+3 with its examples disabled, which masks the edge, so the closing
  reading was a build with them enabled. The first such build reached the edge
  that produces the spaced path and stopped short of the compile that reads it,
  on a `sassc` `@import` the driver did not read. With that reader, gtk+3
  3.24.52 with examples built on B: the theme edge's derivation carries one
  input more than the failing one, the partial it imports, and the store holds
  the object compiled from bloatpad's generated resources and the linked
  example. That reading is
  about B: the consumer's route builds gtk+3 through the compiler drop-in, and
  dropping its examples override is the consumer's decision.
- **A generator that execs a tool by bare name.** CLOSED on configuration B
  for every member found. `a343cbf` carries `gcc-ar`, `gcc-nm` and
  `gcc-ranlib`; `495b77d` carries a name read from an inline `sh -c` string
  (zziplib's `tar`) or from a Python script's `subprocess` list (wayland's
  `doxygen`). Each lands on the PATH of the edge that names it and nowhere
  else, so the emitted PATH of every other task is unchanged; widening it for
  all tasks keeps its measured re-key bill and stays a batching decision.
  Driven on B from the fix, both failing edges ran. Members are found by
  driving real packages, and a new one reopens this class.
- **A generator reading data by its own location.** CLOSED on configuration
  B; the last paragraph below has the reading. The design question is
  ANSWERED, and the answer is in the code already: a symlinked input stays a
  link by design (`copy_not_link` is `!source_path.is_symlink()` first, in
  `derived_file.rs`), so a generator seeing a link where it expects a file is
  the placement rule working as written rather than a defect to route around.
  The precedence for changing that is the same class one step over: Qt's icon
  handling calls `QFileInfo::isSymLink` and treated every `.svg` placed as a
  link as an alias, so the copy rule grew a `.svg` arm rather than the
  generator being declared at fault. What remains is therefore a narrow
  decision with a precedent, not an open question: whether xkeyboard-config's
  keyboard data belongs in that list.

  MEASURED 2026-11-18, and it removes the precedent: the `.svg` arm works
  because that data carries an extension, and this data carries none. Of the
  295 files under `share/xkeyboard-config-2` in xkeyboard-config 2.49, 288 have
  no dot in the filename at all; only the rules XML does (4 `.xml`, 2 `.lst`,
  1 `.dtd`). So an extension arm cannot express this case, and adding one is
  not the change the precedent suggests. The rule's other arms are the shapes
  that could reach it: `header_like`, a `node_modules` component,
  `copy_required`, and `origin_relative_executable`. What is still NOT
  measured is the generator's own read: whether it opens the file by a path it
  resolved itself, or by a name it was handed. That is the reading that decides
  course, and it needs the failing round's build directory rather than the
  package. Until then the class is package-side, and the driver is behaving as
  designed.

  READ 2026-12-06 from the generator's source, and it reverses both readings
  above: `rules/generator/options.py` asks `is_symlink()` of every entry and
  reopens a link under its resolved name, so each placed store link misreads,
  in all five data sections, and the class is driver-side. An offline run of
  the real 2.48 generator found one layout that matches the plain tree byte
  for byte: regular files as copies, the eight upstream aliases as link text.
  Aliases uploaded as content exit 0 with 192 lines of different rules.
  `c9b06d1` places the data that way (0.3.131). The class stays open until
  xkeyboard-config is driven on configuration B and a gate arm carries an
  alias, a regular file in a second section and a file in a `*_vndr`
  subdirectory.

  DRIVEN 2026-12-10 on configuration B, and closed. The drive found two more
  members in 2.47, which has no `rules.generator`:
  `rules/compat/map-variants.py` reads `symbols/` from its own location
  (`2357c11`), and `rules/generate-options-symbols.py` reads every section
  and `rules/*.part` under `--xkb-config-root`, reopening links by their
  resolved name (`97985a6`, which also moves the copy decision into the
  driver as `NIX_NINJA_COPY_INPUTS`); 2.49 opens two compat lists 2.48 did
  not (`b4abd73`). With all three, 2.47 builds and its 293 installed data files
  equal the plain nixpkgs build's, and 2.49's generated `base` and `evdev`
  rules equal the unrestricted generator's byte for byte. Arms 37 and 38 of
  `reader-wiring-drv-repro.sh` carry the alias as link text, a second section
  and a `*_vndr` file on both tools that reopen links.

- **A command that renames the output inside its own path.** CLOSED on
  configuration B (0.3.143). zziplib 0.13.80 makes `zzipmmapped.pc` with
  `sed -e 's/zziplib/zzipmmapped/' zziplib.pc`, which also renames the
  output inside its `prefix=` line, so the whole-path restore left the
  placeholder's hash behind and placement refused the file. The restore now
  swaps each placeholder's whole 32-character hash after the whole paths; a
  repair by path fragments was withdrawn once, after it matched compiler
  output by chance, and a whole hash is not a fragment. zziplib now ships the
  same `prefix` plain nixpkgs does: the real hash with the renamed tail, a
  store path that does not exist, which is upstream's defect and not this
  driver's.
- **Undeclared writes that a later edge reads, silently.** CLOSED on
  configuration B for every member found (0.3.144). wayland 1.25.0's
  `xml-Client-doc` edge declares two outputs while doxygen writes every
  per-struct XML file beside them, and the next edge's `xsltproc` reads those
  through `document()`; the package built and its Client and Server API
  appendices came out as headers alone. zziplib 0.13.80's man page edge makes
  `man3` and declares only the `manpages.tar` it archives it into, and its
  install step failed. Both directories are now declared tree outputs that
  ride the declared files. Earlier members of this family (shaderc,
  compiler-rt) failed loudly; wayland's passed, which is why a member is
  closed by comparing the package with plain nixpkgs, not by its build
  succeeding. The reader for each member is a shape, so the next undeclared
  writer is found the same way, one package at a time.
- **A tree output loses its dotfiles.** CLOSED on configuration B in 0.3.161
  (`43373c9`).
  wayland's `-doc` lacked `book/.nojekyll`: the task binary's tree copy
  skipped every name that starts with a dot, though it was written to skip
  tools' state directories (`.syncqt_staging` excepted). Only dot
  directories are skipped now; on configuration B wayland's `-doc` carries
  the file, 1 dot file in 86 files as plain nixpkgs has. The change alters
  what a task writes, so the task ABI moves with the pin that takes it.

#### The fifteen closed in 0.3.167

Found 2026-12-20 by building, on configuration B against `0.3.166`, the
packages the consumer routes around the driver that nixpkgs carries under the
same name and that build through ninja; nixpkgs at `23bf3288`, one package at a
time. shaderc 2026.1, nss 3.125.1, mesa 26.3.2 and qemu 11.1.2 were built
together at `2e048f6`, after every fix.

- **A request for the loaded manifest runs its generator.** CLOSED,
  `dc5a0fa`. qemu 11.1.2's GNUmakefile runs `ninja build.ninja` to refresh a
  stamp. Real ninja finds the manifest current and does nothing; the driver
  built meson's regeneration edge as a task, which died, and the package
  compiled nothing.
- **A script opens files named after its arguments.** CLOSED, `a86a01a`.
  NetworkManager 1.58.1's `generate-docs-nm-property-infos.py` is handed sixty
  `nm-setting-*.c` files and opens the public header beside each.
- **A cargo build inside a ninja edge.** CLOSED, `7438429`. rutabaga_gfx
  0.1.6's `ffi/build.sh` runs `cargo build`, and what cargo reads is
  open-ended, so the edge runs in the package sandbox.
- **An undeclared `.syms` write.** CLOSED, `42bd5a3`. compiler-rt 21.1.8
  writes an export list beside its library through `gen_dynamic_list.py -o` and
  declares only a stamp, so its install failed.
- **An undeclared version header.** CLOSED, `ead7c28` and `cba99e9`.
  shaderc's `update_build_version.py` writes `build-version.inc` and declares a
  stamp; the header is now declared and handed to the compiles that depend on
  the stamp alone.
- **A toolchain program reached through a library.** CLOSED, `f20c18a`.
  mesa's `hwdb.h.py` preprocesses through pycparser, which runs `cpp` by bare
  name.
- **A quoted assignment read as the program.** CLOSED, `8eb475d`. pipewire
  1.6.12's doc edge runs behind `env`, with one value a quoted string holding
  spaces.
- **An rspfile beside a staged output.** CLOSED, `34d17fd`. nss's gyp link
  edges name `rspfile = $out.rsp` inside the outer output, and the file was
  written at the unstaged path.
- **A packed source in DRV mode.** CLOSED, `b0fa763`. `mkCMakePackage` given
  a tarball as `src` failed every dynamic task; a dynamic task now scans the
  unpacked, patched source. Found on configuration C while building c-ares.
- **A doxygen run behind `env`.** CLOSED, `3bcb10c`. pipewire's man pages
  were written and never declared.
- **A program named through an environment lookup.** CLOSED, `7b8a927`.
  nss's `certdata.py` runs `os.environ.get('PERL', 'perl')`.
- **An outer-output file uploaded beside the edge that makes it.** CLOSED,
  `dd1790b`. nss's `templates.c` arrived twice at one staged path.
- **A build-tree script whose interpreter is in the build tree.** CLOSED,
  `413aed3`. qemu's `build/pyvenv/bin/meson` names the venv's own `python3`.
- **bindgen reaches a generated header no edge declares for it.** CLOSED,
  `ff518b3`. mesa's `bindings.rs` edges now wait for the producer as a compile
  does.
- **A link a package's own build makes inside its output.** CLOSED,
  `ea7b6bc`. nixpkgs' NetworkManager links `$out/lib/libnm.so.0` before
  building, for a typelib its documentation generators load.

#### Closed in 0.3.176

- **A split output path from a header a build step wrote.** CLOSED, `16c0db1`.
  The header held the stand-in, so compiling again read it again. A step given
  the real path now gets a copy of each built input that holds the stand-in,
  with the real path written in.
- **A split output path in an object whose rule has no `deps = gcc`.** CLOSED,
  `16c0db1`. Every step that compiles a source is asked, an assembler and a
  compile-and-link among them. Both were found by reading the code; no package
  built so far has shown either. The arms `written`, `lto`, `nodeps` and
  `whole` of `split-placeholder-restore-repro.sh` hold them.

#### Closed in 0.3.175

- **An output path the compiler cut into pieces.** CLOSED in local mode,
  `f017520`. A header can define the path, so nothing on the command line
  announces it; the built object is asked instead. Placement still refuses an
  object whose header a build step wrote, since that header holds the stand-in
  and a second compile reads it again, and one whose rule has no `deps = gcc`,
  which is not asked.
- **An output path in the name of a configure-time link.** CLOSED, `bade8fd`.
  Not a failure: qemu built, and built every step again after any change to its
  package.

#### Closed in 0.3.174

- **What a failed test compile prints.** CLOSED, `92cc6a8`. A step that fails
  has no outputs, so its text came only from Nix's error, which quotes 25
  lines or none. z3 without a daemon never read its processor's name.

#### Closed in 0.3.173

- **A QML compile and the types it uses.** CLOSED, `e792057`. The step now
  gets the documents its resource files list, and the `qmldir`, the type list
  and the documents of each module its imports reach, as copies. It waits for
  a type list another step writes, which a Ninja build does not always do: of
  the 34 that plasma-workspace 6.8.4's QML steps open, 12 are opened by a step
  that does not depend on the one writing them.

#### Closed in 0.3.172

- **A file a custom target writes, declares nowhere, and the install copies.**
  CLOSED for CMake, `a099b14`. CMake's install scripts name such a file before
  anything is built, and the one command that names it now keeps it. A file two
  commands name is given to neither. A run that places everything reports each
  directory the install copies that holds no file.
- **Two steps that fill one directory.** CLOSED, `c4ccf95`. The install was
  given the files of the step that finished last.

#### Closed in 0.3.171

- **A DRV-mode compile of a generated source and a generated header no edge
  ties to it.** CLOSED, `332a33f`. Nothing has written the source when the
  driver resolves the graph, so the include is first seen by the task. The
  compile now waits for the generated headers in its include directories that
  the target needs. `example-undeclared-header-generated-source` builds the
  shape. No package is known to have failed on it.

#### Closed in 0.3.170

- **A DRV-mode compile and a generated header no edge ties to it.** CLOSED,
  `8ab316d`. Lix's `build-remote.cc` includes Cap'n Proto headers its meson
  graph does not order it after. Local mode already made such a compile wait;
  DRV mode found the producer and dropped it, because it may not realize the
  inputs the confirming preprocessor run wanted. It now confirms against its
  own tree. `example-undeclared-generated-header` builds the shape.
- **Four include forms the scan did not read.** CLOSED, `f7196f4`. gcc and
  clang take `#include_next`, a comment before the name, a directive continued
  by a backslash, and a forced header attached to its flag
  (`-includeconfig.h`). The scan passed each by, so the header was no input of
  the compile. Found by reading; no package is known to have failed on one.
- **A header clang is given behind `-Xclang`.** CLOSED, `a876cb3`. CMake writes
  a precompiled header's flags that way. The preprocessor run took the header's
  name to be `-Xclang` and failed on any macro the header defines. Found by the
  test for the item above.
- **A generator that writes another name than its rule declares.** CLOSED,
  `58b1bec`. raptor2's rule declares `turtle_parser.tab.c` and runs `bison -o
  turtle_parser.c`; flex writes `turtle_lexer.h` beside the scanner its rule
  declares; the next rules rewrite those files in place. The task failed on the
  output that was not there and kept the ones that were. Plain ninja refuses the
  released source as well, because its targets name headers no rule makes; with
  that corrected, as a distribution has to, it builds, and now so does this.
- **A cargo build meson wrapped.** CLOSED, `7f20d9e`. librsvg's meson rules run
  cargo-c through a pickled command, so the edge became a task that held neither
  `cargo-cbuild` nor the crates. It runs in the package sandbox like every other
  cargo build.
- **Four readers that read less than their tools.** CLOSED, `975d1c3`. swig
  searches the working directory first and follows nested interface files and
  `%import`; meson joins msgfmt's data directories with a colon; protoc takes
  `--proto_path=<dir>`; a document may name a prefixed XInclude before a plain
  one. Found by reading; no package is known to have failed on one.

### 3. Narrow the configure derivation's source

LANDED. The configure cache was built and did not pay because `src` was an input, so any source edit rebuilt it.
The fix introduces a content-addressed `*-configure-src` derivation (`modules/flake/pkgs/mkMesonPackage/default.nix`) that stubs non-build file contents as empty mode-preserving files while preserving build system files (`meson.build`, `meson_options.txt`, `CMakeLists.txt`, `configure.ac`, `Makefile.am`, `*.cmake`, `*.in`) verbatim, so source edits leave `meson setup` cached. A file `meson setup` reads that the stub tree empties (a version read with `fs.read`) would leave the cached configuration stale, so the configure derivation records a checksum of every source file meson lists as a build-system file and the ninja derivation refuses to build when one differs.
Priced FREE by `emission-price.sh d7357cd`, verified by `local/gates/run-all.sh`, and recorded in `CHANGELOG.md` (`dc3ec7c`).

### 4. The cost-of-a-change instruments

LANDED as instruments. The pricers are in the repository:
`gates/emission-price.sh` (configuration A, with the fileset question),
`gates/emission-price-b.sh` (configuration B, the consumer's route),
`gates/emission-price-knob.sh` (a task-binary move under the stable-builder
knob), `gates/emission-price-outer-write.sh` (an output declared inside the
outer output) and `gates/forwarded-env-price.sh` (a newly forwarded
variable). The first four run their controls before they print a price; the
last reports what the variable adds to the emitted bytes and input paths
against an emission with it unset, and asserts nothing.

What remains is their blind spots, each a shape no priced fixture carries.
The five pricers' fixtures run `gcc`, `printf`, and a `printf` generator
under `sh -c`, so no price reaches an edge whose command a reader triggers on:
swig, msgfmt, gir, nasm, flatc and sassc among them. For a reader change the
pricers say only that the shapes they carry did not move. What it adds to its
own edges is read from a gate that drives it, where one exists; a reader with
none has what it adds ungated. The other blind spot is a tool the host
resolves outside the store. The last one
found was the merge:
every shape was emitted without building, so a change to how discovery's
findings are merged read identical while it re-keyed real compiles, until
configuration B gained a shape it drives for real. A blind spot is closed by
a fixture of the shape that production has, with a control that reads
identical on the revision before.

### 10. Make an install pass reuse the build pass

A ninja-route package whose install phase runs the driver a second time
(`ninja install` over `all` with every output materialized) should find every
task it emitted in the build pass already realized. On qtbase 6.11.2 it does
not: the second pass emits a different derivation for every edge and rebuilds
the package. Read from one edge (the Xml precompiled header), three fields
differ between the passes:

- `NIX_NINJA_ALIASES` appears, because the build-dir walk reads the soname
  links the first pass placed as configure-time aliases (`read_build_dir`
  checks produced nodes for uploads only, not for aliases).
- `NIX_NINJA_INPUTS` grows from 510 to 852 entries, the bulk of them headers
  under `include/QtCore/` uploaded from the first pass's placed copies where the
  first pass bound them through the producing edges' directories.
- `NIX_NINJA_MAKE_DIRS` gains the versioned private include dirs.

Two more fields followed on the real package: an output placed over a file
configure left (a 0-byte `qt6core_metatypes.json` that syncqt's
`-binaryDir` directory upload carries), and files written into the tree
between phases.

Where it stands: met, by a qtbase 6.11.2 round on `fb8c2d7` (driver only,
priced free on the corpus's five shapes). `5de3682` onward record what
configure left, journal what placement wrote, and make a later pass set that
aside, put back configure's version of a path placement replaced, and answer
the build-dir walk, include dirs and directory listings from configure's
record; `a92cdad` onward make a later pass inside a build reuse the task
derivation each edge recorded and derive unrecorded edges, edges whose
recorded inputs changed (`87d6c6b`), and consumers of a replaced edge's
outputs (`20cde62`, the meson-python reentrant leaf: the compile re-derived
while the link reused its recorded drv).
Every later pass prints how many tasks it reused, derived fresh, fell back on
(a recorded task gone from the store) and counted stale (a hook changed what
an edge read), so a round can stop on the last two. The placeholder residue
that used to re-run the whole build is refused at placement; a repair of its
pieces in place was tried and withdrawn when real compiler output placed
files naming neither path. In the round, the build pass built its 5
configure probes and no task, and the install pass reused all 2150 of its
tasks with none derived fresh, fallen back on or stale. Not covered: a file
written between phases that a command names directly, and a pass that
places only its targets can hide a hook's edit to a file it journals.

### 11. Cache discovery outputs across retries (qtwebengine priority)

LANDED. Each retry of the outer qtwebengine derivation re-walked every
compile edge in `discover_c_includes`, with `dyn_discover` the dominant term
in the resolve breakdown. The resolve memo is off inside a build by design
and the NAR stamps die with the failed derivation, so every retry started
cold.

The fix is a fingerprint-keyed disk cache of the `Discovered` set per edge
(`crates/nix-ninja/src/discovery_cache.rs`, same `Fingerprint` family as
`resolve_cache.rs`: dir mtime, count, size sum, max mtime), in an explicit
directory (`NIX_NINJA_DISCOVERY_CACHE_DIR`) outside the walked build dir
and outside the source tree, passed by the retry loop. Entries carry the
driver stamp with whole-line equality, and a stale entry that adds or drops
an input fails loudly through the discovery-cache gate
(`discovery-cache-added-input.sh`: a hit emits the run-one derivation byte
for byte, an added input re-keys, and the re-keyed run equals the
cache-deleted run). Priced FREE by `emission-price.sh` (task `drvPath`
unmoved, five shapes identical). Passing the directory from the retry
loop is consumer-side work.

### 12. Serialize link-phase tasks (qtwebengine priority)

LANDED. Heavy final links admitted alongside compiles and exhausted the box
under a bounded floor. Admission already took the global weighted permit and
then the edge's ninja pool permit in global-then-pool order, which cannot
deadlock, but nothing isolated links deterministically.

The fix is an `is_link_task` predicate from the existing
`link_shaped_outputs` / `command_is_compile` /
`wants_dependency_discovery` family, with the ambiguous cases pinned
(krb5 `.so` compiles, meson `.so.p` objects, `.ol` / `.os`), giving link
tasks exclusive global admission weight in the same order.
Scheduling only, so emission-free by construction and proved by
`emission-price.sh` (task `drvPath` unmoved, five shapes identical).
Unit tests pin the predicate against `Readings` including every ambiguous
case plus the no-outputs and no-`.so`-output halves; the negative control
is the predicate reverted, which overlaps. Consumer wiring (governor
bounds, retry-loop classification, the fixed driver rev) stays
consumer-side. A parked exclusive waiter additionally latches light waiters
behind it, so a small-task stream cannot starve the link past the bail;
what the latch orders, the holder lines in item 15 name.

Narrowed in 0.3.171, when each step began to build under its own permit
instead of at the end: a link that ran alone then held up every other step.
Of 2,033 links in one daemon's logs, half peaked under 11 MiB of memory,
nine in ten under 186 MiB, and eight over 4 GiB, all of them clang's own
programs. A link now weighs one unit per 64 MiB of files it links; one that
optimizes at link time still runs alone.

### 13. Make a signal-9 retry resume instead of restart (qtwebengine priority)

LANDED. A cgroup kill of the outer derivation discarded the resolve and the
realized task outputs with it, so the retry paid the full discovery walk
and rebuilt what the killed attempt already banked. Items 11 and 12 are
the two halves that make a retry cheap: the discovery map replays from
cache and heavy links stop killing the box. The third half is the
later-pass reuse record (`emitted.v1`, `files.v1`, `inputs.v1`) extended
across retries through the same explicit directory as item 11: each pass
journals every edge it derives there and merges on a clean exit, and a
first pass with no local record loads the killed attempt's exactly like
an earlier pass's, so reuse, fallback and the exit stale check answer
about the attempt before. The measurement that drove it: qtwebengine
iters 1-4 each carried exactly one signal-9 kill, and each retry re-paid
~15 min of resolve plus ~25-32 GB of re-emitted derivation JSON.

### 14. Build-phase progress heartbeat for consumer spin detection

LANDED. A zero-completion spin (inner driver burning CPU with no finished
builds and a frozen client log) was invisible to the consumer's retry loop,
whose stall watch read driver CPU as progress. The fix is two process-global
atomics (`COMPLETED_BUILDS`, `LAST_COMPLETED_MS`) beside the existing
resolve-phase counters in `crates/nix-ninja/src/task.rs`, recorded on
`Runner::wait`'s success path and emitted on stderr as
`nix-ninja: progress completed=C total=T active=A idle_for_s=S` on the 1st
and every 50th completion, plus unconditionally on the 300 s `recv_timeout`
tick so a zero-completion spin prints with growing `idle_for_s`. Stderr-only
by the `report_progress` precedent (a knob would be inert inside the
sandbox); emission-free by construction and proved by `emission-price.sh
d7357cd` (task `drvPath` unmoved, five shapes identical). Unit tests pin
`progress_line` formatting and counter advancement; `logging-contract-repro.sh`
confirms the stderr prefix and untouched stdout contract.

### 15. Admit under the cgroup ceiling and name the kills (qtwebengine priority)

LANDED. The admission governor and the heap default read host meminfo while
the killer enforces the sandbox cgroup ceiling, so a cgrouped round admitted
past its limit and failures never named the kills. `NIX_NINJA_MEMORY_CGROUP`
carries the cgroup path; admission and the heap default take the min with its
ceiling, and FAILED, permit-bail and stall lines name the `oom_kill` rise
while an edge is in flight. A permit wait with zero drain re-announces every
minute as a heartbeat and bails after thirty minutes naming held, budget,
weight, the waiting edge, and the five longest-held holder edges with their
weights and ages; the drain clock resets on a released permit and, for a
local edge, on the cumulative CPU of the edge's child processes read as a
subtree. A finished build does not reset it: the completions counter moves
on the scheduler thread the waiter itself parks, so that read was dead and
was removed in `9edebbb`. Unset keeps host-only behavior. Scheduling and
stderr only, so emission-free by construction and proved by
`emission-price.sh df404f1` (task `drvPath` `sgx22gc5` unmoved, five shapes
identical). Unit tests pin the ceiling readers, the min, the bail and the
drain reset; `logging-contract-repro.sh` holds the stderr contract.

### 16. Enable a NixOS host from this flake

LANDED (`113b256`): `nixosModules.default` sets the experimental and system
features and takes the Nix this flake pins, the VM tests boot a machine
configured with it and nothing else, and [Packaging](../packaging.md) describes
the three builders.

Two additions wait until someone needs them: the stable-builder mapping (an
`extra-sandbox-paths` entry for each of the two binaries, as in
[the design notes](../design.md#keying-a-task-on-a-generation-rather-than-on-the-builder))
as an option of the module, and a Home Manager or nix-darwin form.

This section was dropped when the roadmap was shortened, in `b8a76c58`,
before any revision of this record carried it. Its text is as it stood
immediately before that commit.

## As the roadmap had it at `c8bd78c`

The sections below left the roadmap when it was shortened. The roadmap has
what is still to be done in each; here is the detail and the measurements,
counted at `c8bd78c`. A count here that no longer matches the tree is that
difference rather than a contradiction.
[The status page](../STATUS.md#public-verification-surface) carries today's
number of scripts.

### 1. Publish the wider corpus, cheapest group first

The instrument that verifies every closed class is not in this repository. A
triage over the whole corpus, measured rather than asserted, splits 132 gate
scripts three ways:

1. **Gates whose subject is a store-path literal.** 2 scripts, decided by
   the spelling in their code rather than by whether the path exists, since a
   collection changes the second and not the first; synthetic fixture paths
   (`aaaa…-fixture-1.0`) are excluded by their hash.
   `local/gates/round-intercept-sweep.sh` reads the build log of a retained round's leaf
   derivation, which is NOT derivable (resolving the same subject by
   attribute returns a different derivation). The derivation has since been
   collected, but nix keeps build logs apart from the store, so the self-test
   the corpus runs still reads it and passes; it fails loud if the log goes.
   `glslang-sibling-local-repro.sh` is published for its fixture shape rather
   than as a runnable arm, and answers NO ANSWER until given a derivation of
   the reader's own.
2. **Gates that are self-contained.** 121 scripts. A copy into the repository,
   plus the one path assumption in the runner, which resolves its own directory
   and then expects the gates beside it.
3. **Gates coupled to a private tree on the executable path.** 9 scripts,
   judged on the code rather than on a comment, since a gate that merely
   mentions a consumer path in a comment is not coupled. Each needs its subject
   turned into a fixture first. Three read a consumer shim by design and report
   NO ANSWER when it is absent, which is correct and stays.

The split is exact and exhaustive over the 132 paths: 2 + 121 + 9 = 132, and no
script falls in two
groups. The work is therefore almost entirely group 2, which is a copy and one
runner assumption, and group 3, which is the real cost.

**Publishing is a copy; running is the cost.** Measured over the same corpus,
112 of the 132 scripts invoke nix (`build`, `eval`, `develop`, `shell`, or
`nix-store --realise`). The other 20 do not invoke it themselves (`local/gates/land-ready.sh`
reaches `nix eval` through `local/gates/roadmap-numbers.sh`), though 2 of those 20 query the
store without building:
`local/gates/round-intercept-sweep.sh` reads `nix derivation show` and `nix log`, and
`qt-cmake-script-census.sh` reads `nix path-info` and `nix derivation show`, so
each needs a nix client and resident derivations. Some of the 20 still cannot
run in a public clone: several
read files that only the private development tree carries, so they fail or
answer NO ANSWER rather than proving their subject. The private reason list
records that per script in the separate `local/` repository.

6 of the 132 EXECUTE in a clean clone and are counted by the probe that derives
this number: `stdout-contract-sweep.sh`, `duplicate-predicate-sweep.sh`,
`cmake-byproducts-target-expression.sh`, `changelog-citations.sh`,
`status-contract.sh` and `changelog-versions.sh`. Two are corpus arms that
assert about this source tree: stdout behavior and duplicate predicates. Four
are public tools: the CMake target-expression check, the documentation citation
check, the status page's own contract check, and the changelog version
sequence. Five print a `PASS`-shaped verdict and CI asserts those five by
verdict text; the duplicate-predicate sweep exits non-zero on purpose because
its pairs are a candidate set to read, so it is asserted on a different pattern.

`daemon-gap-cpu-probe.sh` is NOT in that count and is not a gate: with no daemon
it answers `NO ANSWER` and exits 2, which the probe excludes, and with one it
samples live workers and prints no verdict. It is published to run by hand
during a watchdog gap.

112 of 132 development-corpus paths are symlinked to published tools under
`gates/`; the private repository holds 20 scripts of its own and those 112
symlinks. `gates/` carries 116, because `gate-repo-lookup.sh`, `doc-paths.sh` and `inventory.sh` were
written in the public tree and have no private counterpart, and `emission-price-knob.sh` is
published with a private wrapper rather than a symlink. Its `REASONS.md` has one row per
private script.

A script is published unless its code names a consumer path, a home path, a
private-run path or a store path that has been collected. Naming a package is no
reason to hold one back. `emission-price-knob.sh` is published as a copy that
requires its base revision; the private file is a wrapper that keeps this
machine's lock on Nix work and supplies the consumer's pin. The private corpus
holds a link to each of the others it runs, so there is one copy of it.

The coupled scripts that remain are about the consumer or one
machine by design, so a fixture would change their subject: two test the
consumer's own drop-ins, one drives a package through the consumer's ninja
drop-in, three read the consumer's pin or the daemon's sandbox mapping on
the machine that runs them, one checks the instructions file against
its private mirror, and one is the knob pricer's wrapper, which supplies
the consumer's pin. Those stay private.

Do them in that order: the first group proves the corpus can run outside its
original environment before the second depends on it.

### 6. Open in the inherited issue list

None of these is a milestone item, because none has a diagnosis. They are
carried here so that the inherited list is not the only record of them.

- **Local-mode derivation caching.** A driver in local mode re-derives instead
  of reading a persisted graph, so it adopts neither n2's database nor ninja's
  deps log, and the scheduler does no mtime dirtying. First action: decide
  whether the local route is worth a cache at all, since the consumer's route
  is inside a derivation and never sees it.
- **Where a campaign's wall clock goes.** In the distribution builds recorded
  in `docs/todo.md`, `dyn` read 82 percent of it and its
  instrument named none of that, because three `add_drv_to_store` call sites
  were untimed. The timers now exist and print `plain adddrv` and
  `sandbox adddrv`, and one qtwebengine round on the consumer's route has
  read them (a graph of 23,428 edges; the log is the consumer's and is not in
  this repository). The figures are summed thread time, not wall clock: of
  15,542 s of `dyn`, the three `add_drv_to_store` sites took 713 s, about 4.6
  percent, and dependency discovery took 12,474 s, 80 percent. On that build
  neither the memo nor the batch is the lever. About 5,500 s of the discovery
  time fell outside every timer that round carried. Timers for the deferral
  search, the deferral confirmation and the per-include classification were
  added after that round, so the first round that carries them is the first
  to measure that remainder; naming it comes before designing anything.
  The 0.084 s per task figure comes from the distribution builds and remains
  an elimination there.
- **Driver memory that is retained and never released.** Measured at a clean
  0.074 MiB per task, linear, on the distribution builds, which projected to
  about 2.2 GiB at 30,000 translation units. QtWebEngineCore went far past
  that projection: a live heap of 14.82 GiB at about 21,000 tasks. Profiling
  found one holder, a Python import-closure memo that walked each nested
  package once per nesting level, fixed in `15a67d4`. On the newest round one
  reading of the process's peak resident memory was 8.2 GiB at about 24,000
  resolved tasks; resident memory is not live heap, so that figure and the
  14.82 GiB above are different instruments and do not make a trend. Growth
  coincides with the discovery phase; what holds the rest is not identified. First action: a heap profile of the discovery phase, not
  another named candidate.

The 0.084 s and 0.074 MiB figures come from the distribution builds recorded
in `docs/todo.md`, which is a development note rather than a `bench/records/`
run, so they are reproducible from this repository but not from a benchmark
record. The qtwebengine figures come from the consumer's round logs, which
this repository does not hold. `bench/records/README.md` says which published
figures trace to a record and which do not.

The inherited item on aarch64 hardware is item 5 above.

### 10. What a second pass still costs

What a second pass still costs, in order of measured saving. Each is measured
before it is designed:

- Driver CPU during emission (about one core): a flat profile of the second
  pass puts 28% in lossy UTF-8 path conversion and 7% in
  `discover_c_includes`; the call graph that names the callers is owed.
- Input narrowing to what a compile reads. Measured on one qtwebengine
  round: a heavy compile carries up to 32,677 inputs and its own depfile
  lists a few hundred of them, and in end-of-run placement the daemon's cost
  per build rose with the input count (inputs up 5.1 times from one wave to
  the next, cost up 4.5 times). Two gates were run against that round's own
  derivations. The driver's include scan covered every file the compiler
  read in 1,494 of 1,494 compiles (a random 1,500 of the round's 14,491
  built tasks, 6 of them not compiles). Compiling with only what the scan
  reaches gave byte-identical objects in all 47 compiles measured, 8 chosen
  for carrying over 5,000 inputs and 39 drawn at random; those 8 kept a
  median of about one input in 24. Narrowing headers alone, keeping every
  other input, was identical in 8 more heavy compiles and kept 25 to 57
  percent of their inputs. One
  hazard the gates found: a header missing from a task can compile silently
  against a copy elsewhere on the include path (a store abseil), so a scan
  miss would not always fail loudly. It re-keys every banked compile, so it
  is decided at a boundary. Header narrowing on the local discovery route is
  implemented behind `NIX_NINJA_NARROW_COMPILE_INPUTS` (0.3.150), off by
  default; turning it on is that boundary decision. Measured on one package
  (kcoreaddons, 0.3.151), 57 of 60 compiles narrow with identical output.
  On qemu's `qemu-img` target (0.3.176, 1,032 steps on a host drive) 705 of
  705 compiles narrow, each carrying 354 inputs fewer, and the 706 objects
  are the same bytes; before that version all 705 were kept whole, for one
  include of a macro in a header every compile reaches. The step program
  then takes 28 ms around a compile's command where it took 84. The whole
  package with every target, on configuration B (0.3.180): 5,030 compiles
  narrow and five are kept whole. nss narrows 844 of its 852 compiles, where
  0.3.176 narrowed 66; kwin narrows 1,048 and keeps none whole. For those
  three and for mbedtls, libcamera and z3, every file of every output is the
  same with and without the switch apart from the output's own hash and what
  follows from it. The static route and unread non-header inputs remain.
- Materialization into the build tree: its share of a re-check, and whether
  placement can be lazy or use hard links (`copy_not_link` names what must
  stay a copy; hard links across the store are EXDEV).
- The driver's serial work and a persistent per-edge derivation cache: in
  the qtbase build pass, resolution is 6.5 s and derivation adds 36 s of
  thread time against 456 s of daemon realize, so the cache is a small win.
- A width the consumer can change while a driver runs. n2's `Runner` reads
  `parallelism` on every scheduling tick. The task binary's fileset keeps
  only n2's manifest, `src/lib.rs` and benches, so a knob in n2's `Runner`
  no longer moves the task binary, unless it touches `lib.rs`. n2 has no
  jobserver client. Measure first whether the daemon's
  `max-jobs` on the inner connection also binds.

### Entries of "What does not work today"

- **`example-nix` builds, and no pull request runs it.** Item 17 has it built on
  a schedule. It builds Nix itself per
  translation unit and is the largest example. At `0.3.162` it builds in
  configuration C and the `nix` it produces prints its version; three defects
  stood in the way, each fixed in that release: a bison grammar with its own
  location type, configure headers reached only through a produced header, and
  a library placed as a copy giving a linked binary a build-directory RPATH.
  The abort `ABORTED: submitting outer output`, a daemon refusal of a
  duplicate output named `out`, recurred in 0.3.163 under nixos-26.11: meson
  1.12 hands its ninja to the CMake it runs for a dependency lookup, and
  CMake's `cmTC_*` try-compile submitted the outer output first. That cause is
  established and fixed in 0.3.163; whether the earlier occurrence had the
  same cause is not. No VM test or flake check
  builds it.
- **DRV mode cannot read a generated file while it resolves an edge.** Inside
  `builder-rpc-v0` the driver may not build anything, so an input it could
  learn only from the content of a generated file is not declared: the headers
  a generated gir header includes, the modules of a generated Rust crate root, the members
  of a generated `.grd` or `.qrc`. The task then fails in its own sandbox,
  naming the file. Configuration B builds the generated file first and reads
  it. No package has met this in DRV mode. A compile whose source is generated
  is the exception: it waits for every generated header it could include, among
  those the target needs, in the source's directory or one its command line
  names (`332a33f`); a directory named only in a response file is not read.
- **A memory-cgroup kill can end a long recursive build with no task failed.
  CLOSED on the condition below.** One qtwebengine round ended this way: the kernel killed a daemon
  process and the client reported a daemon disconnect. What grew it was then
  measured on a later round: one placement request over a closure that was not
  yet built took a daemon worker to about six times that request's input
  derivation bytes, and the driver's watchdog re-sent the request while the
  first copy still ran. The driver now waits on a silent realize instead of
  re-sending it (`ecbe9d9`), and places outputs in waves by graph depth so
  each request covers a closure already built (`5edf8d6`). The class was held
  open until a round reached placement with both. A qtwebengine round with
  both changes in the driver has since placed all 80,267 of its outputs in
  235 waves and gone on to the final link, and none of the six newest
  qtwebengine round logs records a kill or a daemon disconnect. A round that
  ends in a kill reopens it.
