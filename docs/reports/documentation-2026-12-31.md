# Reading tests, 2026-12-31

The documentation standard the studio sets asks both reading tests to pass
before a project goes public, and the result to be written to a dated page in
the project. This is that page for nix-ninja. The second test was run on this
date and is reported below with the gaps it named. The first was read once by
this session, which is not the reader it asks for; that reading, and its
limits, are below.

## Test 2, the working reader

**Who read it.** This session did, which is the first limit on what the result
can show: it had already worked in this tree for days, so it finds a page a
stranger would miss. Nothing here was answered from memory; each answer was
read off the file it names, and two of the four were re-read against the code
afterwards, which is how the two errors below were found.

**What was asked.** Four jobs, each answered by naming the page and the step
that does it: change one named behavior and find the file that holds it; run
the tests and say what a passing run looks like; explain one flag or setting
including its default; recover from one failure the driver can have.

**Score: four of four**, each answer naming a page that exists.

**The one answer quoted here** is the third, because it is the one whose line
was re-read against the text. Asked for an option and its default, the answer
was `NIX_NINJA_IMPLICIT_INPUTS_LIMIT`: the limit on the implicit input
blanket, 512 by default, and `0` to switch the blanket off. The row is in
[the environment table](../design.md#environment-variables-the-driver-reads).

**The gap the reading named.** It said the pages do not separate what the
driver writes from what ninja writes, so a reader cannot tell which files are
the project's own. The design notes are right about the three records their
kept-state table lists: ninja's two against `ninja_state.rs`, the derivation
record against `configure_state.rs`. Beyond those three the separation was
missing, and that is what the reader hit. `made.v1`, `aside/`,
`removed-dirs`, `placing`, the resolve cache, the NAR stamps and the
discovery cache were on no page at all, so a reader asking which files are the
driver's had nowhere to find out. The failure was in the pages, not in the
reader.

## What the reading changed

Two pages were wrong, and the reading found both by going to the code rather
than to another page.

- **`-l` does throttle.** The options table described `-l N` as accepted and
  ignored. The code throttles the running jobs by it, so the row moved into the
  options with a default of `0`, and `-v` and `--allow-host-commands` gained
  the defaults they were missing. `1538cd7a`.
- **The driver's own files were on no page.** They are named now in
  [the command line page](../cli.md#where-it-reads-and-writes): the state
  directory under `.nix-ninja-state/<hash of the build directory>/` with
  `emitted.v1`, `made.v1`, `aside/`, `removed-dirs` and `placing`; then the
  resolve cache in the build directory, the NAR stamps at `NIX_BUILD_TOP`, and
  the discovery cache in the directory `NIX_NINJA_DISCOVERY_CACHE_DIR` names.
  `d7ac42bb`. The kept-state table in
  [the design notes](../design.md#the-path-of-a-build) keeps the narrower scope
  it already had, which is the module that owns each record.

## Test 1, the front page

**Read by this session, which is not the reader the test asks for.** The front
page was read alone, with no other file open and no search, and the first eight
questions were answered from it at these lines, which are those of the front
page at `3e5b3d2c`, the commit that made this reading. The page has grown
since (232 lines against 227), so the line numbers moved; the section headings
between them did not, and each heading is the stable way to find its answer.

| question | answer, and where it is |
|---|---|
| what it is | line 3: it builds C and C++ projects so that no finished work is lost. Lines 12 to 15 say how, by making each step of the plan CMake or meson writes a Nix build of its own |
| who it is for, and when not to use it | lines 33 to 45, which give three reasons not to |
| whether it works today, and what does not | line 22: under development, real packages on Linux with Nix's experimental features, not on macOS |
| what is needed first | lines 47 to 58: a CMake or meson project, Linux on x86_64 or aarch64, Nix 2.36.0 or newer, and the right to change that machine's Nix configuration |
| the first command and what it prints | steps 4 and 5, lines 113 to 134, ending in `Hello dynamic derivations!` |
| where to look when the first command fails | the table at lines 143 to 150, then the packaging guide |
| how to report a bug, and a security problem | lines 152 to 156 for the bug, the security section at line 204 for the private route |
| whether a product may be sold | line 220: yes, keeping the license text |

**Three places in it were still hard**, which is what the ninth question asks
for, and they are leads rather than findings:

- Line 12 opens "A package built with Nix" without saying what Nix is, and the
  link there goes to nixos.org rather than to a sentence. The one word the page
  depends on is the first thing an outsider meets.
- Step 1 asks for `extra-system-features = builder-rpc-v0 recursive-nix` and
  says nothing about what either name is for. It says the change is safe and how
  to undo it, which is what a person needs before editing a system file, but not
  what the two features buy.
- Line 23 says the driver does not run on macOS, and line 45 says only Linux is
  supported. A reader who needs Windows learns it from the second sentence, by
  inference, after reading a sentence about a different system.

**What was checked at the line.** The expected output on line 133 is the string
`modules/flake/examples/hello/main.cpp` writes at its line 4. The version floor
is backed by
`local/runs/2026-12-22-comparison/release-nix-examples.out`, where every 2.35.6
line reads `rc=1` and every 2.36.0 line `rc=0`. The protocol feature named on
line 54 is printed by the library this tree links rather than by this tree: no
source here carries the string.

**The test the standard describes has not run here, and cannot be run from this
repository.** The second test gives the reason, and it was measured on this date
rather than assumed: a subagent raised in this tree is refused unless its brief
carries a standing preamble, and that preamble names the code base, its layout
and its gates. A reader holding it already knows the project is a build driver,
which is the first thing these tests ask a reader to work out. Two attempts were
refused, one on a role and one on the fast tier. So the reading above is a check
by someone who had already read the tree, and none of it stands in for the cold
reading the standard asks for.

## An independent read, at HEAD

The pages were then read a second time by a reviewer that had not written them,
over sixty documentation commits touching nineteen files, and it returned
SIGN-OFF. It traced the high-consequence claims to the code and the history
rather than to other prose, ran the five text gates that need no build, and
re-derived the counts each of those pages states. Its limits are in its report,
which stays in the private tree: it sampled rather than reading all 1,071
inserted lines, and it could not check the fault table or the private scripts,
which are not in this repository.

The one claim it could not settle is the fault table's row count, because the
table lives in the private tree. Nothing else in the range was left open.

## What would be added

- **The first test, by a reader who has not seen the tree.** The front page has
  now been read alone once, by the reader that also read the second test, so the
  answers above say the page is answerable and not that it is clear. It has to
  be raised where this repository's brief rule does not apply.
- **Test 2 again, by a reader who has not worked here.** This session's reading
  is a check that the pages can be reached and are accurate. It is not a check
  that they are obvious, which is what the standard is asking for.
- **A date on the next reading.** The two tests are meant to be run again after
  a page is split or the front page is rewritten. Seven commits had already
  changed the front page on this date when this reading was made, and it has
  changed again since; no reader has seen it without help.
