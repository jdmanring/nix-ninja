# Where this directory came from

Everything in this directory except this file is n2, by Evan Martin, with the
changes listed below. It is not original work of this repository, and `LICENSE`
(Apache-2.0) and `README.md` are n2's own.

    origin      https://github.com/evmar/n2
    taken from  https://github.com/hinshun/n2  branch feature/minimal-pub
    revision    341b5112

## Why a copy rather than a dependency

nix-ninja parses every `build.ninja` through n2, consumed as a library.
Upstream declares it as a git dependency:

    n2 = { git = "https://github.com/hinshun/n2", branch = "feature/minimal-pub" }

A branch is not a revision, so that dependency resolves to whatever the branch
points at on the day the lock is written, and n2 sits in the key of every
derivation nix-ninja emits. This fork needs changes to n2 that are not in
any published branch, and needs the thing being built to be identified by
content rather than by a moving reference, so the tree is vendored and
declared as a path dependency instead.

It is a workspace member, which is not incidental. Until it was made one, the
parser every consumer's `build.ninja` passes through was linted by nothing and
tested by nothing while still being inside the derivation key.

## The changes

Ten changes to n2's code. Each is prepared as a patch that can be offered to n2:

1. `scanner`: read the file instead of calling `set_len` on uninitialized
   bytes, which is undefined behavior whenever the read comes up short.
2. `signal`: cast the handler through a thin pointer.
3. `load`: make `Loader.pools` public, so that the driver can honor pools.
4. `load`: bind `${rspfile}` in commands.
5. `load`: give an included ninja file its parent's bindings.
6. `load`: shell-escape `$in` and `$out` when a command is evaluated.
7. `load`: make the default targets public, so that a run that names no target
   builds them.
8. `scanner`: stay inside the buffer when a file ends in the middle of a
   binding.
9. `scanner`: keep a parse error's caret on its line.
10. `scanner`: read a comment or a description in any encoding.

The manifest also differs: jemalloc is no longer on by default, and clippy's
style, complexity, perf and suspicious groups are allowed. The end-to-end tests
find the `n2` binary through Cargo. `git log -- vendor-n2` has the commits.

The patches are not in this repository. They are in the private one that
[the status page](../docs/STATUS.md#what-remains-private) describes,
and a change that n2 takes is dropped from here at the next update.
