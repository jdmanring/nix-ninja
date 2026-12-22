# Security Policy

## Reporting a vulnerability

Report suspected vulnerabilities privately, not in a public issue, and not in a
pull request. Use GitHub's [private vulnerability reporting][advisory] on this
repository, or email the maintainer at james_manring@yahoo.com if you would
rather not use GitHub.

Include what you can: the affected revision, a description, and the smallest
input that reproduces it. A `build.ninja` fragment plus the command that drives
it is ideal.

You can expect an acknowledgment within a few days. This is a
single-maintainer project, so a fix may take longer; you will be told if that is
the case rather than left waiting.

## Scope

nix-ninja reads a `build.ninja` and emits Nix derivations, then builds them
inside a sandbox. The areas worth scrutiny:

- **Task derivations do not use `stdenv.mkDerivation`.** `nix-ninja-task`
  materializes inputs and places outputs itself. A path that escapes the build
  directory, or an input placed outside the writable tree, is a defect worth
  reporting.
- **The include scanner reads the source tree**, and a reader added for a new
  file class could be made to carry a file it should not.
- **The daemon protocol client** speaks `builder-rpc-v0` to a Nix daemon. A
  malformed or hostile derivation response is in scope.

Run outside a Nix build, nix-ninja reads with your own permissions, and the
files a task reads are copied into `/nix/store`, where every local user can
read them. A symbolic link in the source tree is followed, as the compiler
follows it, so a tree that links to a private file puts a copy of that file in
the store. The variables a task receives from your environment, such as
`PYTHONPATH`, are stored there too. Each output is written where `build.ninja`
names it, also when that is outside the build directory, and the state files in
a build directory are trusted as ninja trusts its own. A few commands, a cargo
build among them, get no task: the driver runs them in the build directory, as
ninja would, with your permissions. Build a tree you do not trust inside a
derivation, where the driver sees only what the sandbox holds.

## Out of scope

- Anything requiring a hostile `nix` daemon or a hostile Nix store: the daemon is
  trusted by construction.
- Experimental Nix features. The project depends on `dynamic-derivations`,
  `ca-derivations` and `recursive-nix`, all unstable by upstream's own
  definition; a defect in them belongs to Nix, not here.
- Reports about the vendored `vendor-n2/`, which is n2 by Evan Martin and
  carries its own license. Those go to n2's own tracker; `vendor-n2/VENDORING.md`
  records the revision vendored here.

Reports are welcome by email even where the answer is that the issue is already
known.

[advisory]: https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability
