# Release policy

One version number describes the tree, and its parts move under different rules.

The version in `Cargo.toml` has three parts. The first two name the milestone
currently in progress; they advance only after the preceding milestone's exit
criterion is met and its named gate passes on a clean tree, and before 1.0 they
say nothing about stability, so `0.3` means `0.1` and `0.2` are complete and
`0.3` is still underway. The criteria and completion state live in
[the roadmap](ROADMAP.md).

The third part is a point release counted in [CHANGELOG.md](../CHANGELOG.md): it
advances once per verified deliverable inside the milestone, so `0.3.1` is the
first `0.3` deliverable and the highest number in the table is the newest. A row
is added only after its work is verified, and it names the commit and the gate,
test or measured run that supports it.

**The manifest and the newest row carry the same number**, so a reader who opens
`Cargo.toml` learns where the tree actually is. `Cargo.{toml,lock}` sit inside
both binaries' sources, so a bump rebuilds both. Without the stable-builder knob
that is a `GLOBAL RE-KEY`: measured 2026-11-17 and 2026-11-18 by
`emission-price.sh` in configuration A, the task `drvPath` moving and all five
emission shapes byte identical. The consumer sets the knob, and under it the
`0.3.107` bump priced FREE with outputs identical (`emission-price-knob.sh`
against the consumer's pin). The bump itself therefore costs the consumer,
when it next takes the pin, a move of the stable-builder mapping with the
daemon restart that move needs and one build of each binary; it re-keys no
banked compile, though the commits a pin change carries may, and those are
priced with their own rows. Before the pin change it costs nothing. So
the bump lands on the default branch with its row as soon as the deliverable is
verified, priced under the knob each time rather than assumed from the last
reading, and is not held back for a batch. Only the consumer's pin change spends
banked work.

Tags mark intentional releases, not every version change in the working tree.
Do not tag a milestone while its criterion is open. Before a release, run the
checks required by the milestone, inspect the changelog citations and the
pushed-head CI result, then tag the reviewed commit. A consumer pin change is a
separate campaign-boundary decision; a release tag does not authorize one or
move the daemon's stable-builder mapping.
