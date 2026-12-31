# Reading tests, 2026-12-31

The documentation standard the studio sets asks both reading tests to pass
before a project goes public, and the result to be written to a dated page in
the project. This is that page for nix-ninja. The second test was run on this
date and is reported below with the gaps it named. The first has not been run.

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

Not run. It gives a reader the front page alone, with no other file and no
search, and asks nine questions; the first eight must be answered from that
page without a guess. It is worth running, and it is the next thing to do here
rather than a formality: the front page is the one page a reader meets before
deciding whether to install anything, and it has been edited many times since
anyone read it alone.

It needs a reader that has seen nothing else. Subagents raised from this
session are required to carry a brief that names the code base, its tools and
its gates, so a reading that used one would not be the test the standard
describes. The reading should be run by the studio, or by a reader given the
file and nothing else.

## What would be added

- **The first test, as above.** Everything else on this page rests on a reader
  that knew the tree; the front page has had no reader at all.
- **Test 2 again, by a reader who has not worked here.** This session's reading
  is a check that the pages can be reached and are accurate. It is not a check
  that they are obvious, which is what the standard is asking for.
- **A date on the next reading.** The two tests are meant to be run again after
  a page is split or the front page is rewritten. Seven commits changed the
  front page on this date alone, and no reader has seen it without help.
