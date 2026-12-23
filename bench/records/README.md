# Recorded end-to-end runs

`bench/e2e.sh` produces a record; this is where records live, so a number in a
document can be traced to a run instead of quoted from memory.

**A record is only comparable with another record built the same way.** The
harness does not clean the store, and `target_prebuilt` alone does not say how
cold a run was - read `derivations_built` beside it. A failed run is written to
`<name>.json.failed` and never to a record here.

| file | what it is |
|---|---|
| `2026-08-30-example-nix.json` | nix 2.36.0pre built per translation unit: 345 tasks, 446 derivations, 371 s wall |
| `2026-08-30-backport-example-nix.json` | the same subject on the earlier driver, the run the async store-add work is measured against |
| `2026-08-31-head-example-nix.json` | the driver after the work: 345 tasks but 155 derivations, because most substituted |
| `2026-08-31-final-example-nix.json` | the same drive on the final revision of that day, with its `.json.log` beside it |
| `2026-08-30-example-dynamic-deps.json` | the 4-task example, kept as the small-graph comparison |
| `2026-08-30-backport-example-hello.json`, `2026-08-31-head-example-hello.json` | the 2-task example, before and after, the smallest comparison the harness holds |
| `2026-08-30-generate-bench.txt` | `cargo bench -p nix-ninja`, medians of 100 samples, so the figures quoted elsewhere trace to a run |

Three of the runs keep their full `.json.log` beside the record. A record's
`driver_line` is that log's summary line, so a reader wanting the counters can
read either; the log is what makes a disputed figure checkable rather than
merely quoted. The other four records predate the harness keeping its log.

## The comparison on four axes

`2026-12-22-compare-<axis>-<project>.json` are the readings behind the table in
[the roadmap's 0.7](../../docs/ROADMAP.md#07-the-comparison), one file for each
of the four harnesses `../compare-*.sh` on zlib, yaml-cpp and draco. Three axes
set the driver beside plain ninja; the substitution axis sets a second store
beside the first. A record names the driver's revision, the machine and its
load, the Nix version, the jobs a side and what the store held. The driver was
`ce60032`; the harnesses are those of the commit that added the records. The
machine was doing other work meanwhile, so read a time beside its load.
To take one again:

    NN_REV=ce60032 NN_JOBS=8 NN_SUBJECT=draco NN_TARGET=draco_static \
      NN_EDIT=src/draco/mesh/mesh.cc NN_KILL_AFTER=80 bench/compare-resume.sh

**One set of figures is deliberately not in this directory**, and a reader
should know which: the distinct-call store-add numbers in the changelog's 0.2.0
row, 35,435 adds of which 34,371 were cache hits, come from the same September
runs read with a later counter, and they are stated in the commit that corrected
them rather than written to a record. They are checkable against that commit and
not reproducible from here.

## What the nix run says, beyond wall clock

Read the counters rather than the total; the total is one machine on one day.

- **345 tasks, 246 plain `add_drv_to_store` calls, 99 from inside a sandbox.**
  The sandbox calls are the dynamic half - a task re-reading its own drv and
  submitting the updated one - and they cost 1.28 s against the plain calls'
  0.72 s. Per call that is 13 ms versus 2.9 ms.
- **NAR uploads: 1,157 sent of 35,569 offered.** The stamp map absorbs 96.7% of
  them, which is the figure to weigh against any claim that `nix store add` is
  the dominant cost.
- **Include scans: 1,174 parsed of 86,792 requested.** 98.6% hit the memo. The
  scan is not where the driver's time goes on this package.
- **Resolve: 897 ms for 345 tasks**, against `dyn` at 4.04 s. Derivation
  generation is not the cost here; the dynamic round trips are.
- **79 MiB RSS**, 23 MiB live against 78 MiB retained. The retention gap is
  unexplained and wants a profiler rather than a guess.

**What this run does NOT establish.** It is one package, one machine, warm
store, single run - no variance, no cold-store figure, and no comparison
against plain ninja; the section above has those. Anyone quoting a speedup from this section is quoting something that
was not measured.
