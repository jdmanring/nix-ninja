# Dynamic dependency inference

> [!IMPORTANT]
> Read [dynamic derivations] and [design notes] first. This page takes both for
> granted.

## The problem

Many builds generate source files. What such a file includes is not known until
the step that writes it has run:

```build.ninja
# Generate a C source file
build generated.c: CUSTOM_COMMAND generate.sh
  COMMAND = bash generate.sh

# Compile the generated source
build main.p/generated.c.o: CC generated.c
  ARGS = gcc -c generated.c
```

When `generate.sh` runs and produces `generated.c`, the file might contain:

```c
#include <stdio.h>
#include "config.h"

const char* get_example_name() {
    return EXAMPLE_NAME;
}
```

A derivation for `main.p/generated.c.o` that is written before `generated.c`
exists lacks `config.h`, and the compile fails with "config.h: No such file or
directory".

### Prior art

Previously, we had a temporary workaround with `$NIX_NINJA_EXTRA_INPUTS`:

```nix
nixNinjaExtraInputs = [
  "main.p/generated.c.o:config.h"
];
```

It is gone. The variable has no effect today.

## Architecture

nix-ninja discovers such dependencies in a second phase, after the generated
source is built. Where the phase runs depends on the mode: in a derivation of
its own, a **dynamic task derivation**, or in the driver.

### Two execution modes

**Derivation mode (`is_output_derivation = true`), called DRV mode elsewhere:**
- A task that needs discovery and has built inputs gets a wrapper derivation,
  known as a **dynamic task derivation**.
- The wrapper is given the task derivation as JSON, complete but for the
  discovered inputs, and the built inputs to scan.
- In the dynamic task derivation, `nix-ninja -t dynamic-task` (a subtool) is
  executed to perform dependency discovery.
- The wrapper's output is the task derivation with the discovered inputs added.

The wrapper is given more than the JSON, because discovery needs the tree the
headers come from. It carries the source tree itself (`NIX_NINJA_SCAN_SRC`, or
`src`, and an archive in that place is refused), `NIX_NINJA_SCAN_ROOT` naming
where the tree was unpacked in the build, and `NIX_NINJA_SCAN_COMMAND` when the
include flags to follow are not those of the task's own command
(`later_scan`). It sets `preferLocalBuild`, since it writes one derivation to
the store and on a remote builder that write happens there, after the sources
are copied.

**Interactive mode (`is_output_derivation = false`), called local mode elsewhere:**
- A task that needs discovery and has built inputs is scanned by the driver.
- `nix-ninja` has the daemon build these inputs, reads them at their store
  paths, and discovers dependencies.
  - This is different than derivation mode because we have no access to a
    `$src` attribute. Just like how `nix-ninja` in interactive mode has direct
    access to source files, so should dynamic dependency discovery.
- The driver adds the discovered inputs to the task derivation before it hands
  the derivation to the daemon.

### When a second phase is needed

Both have to be true:
1. The task wants discovery (`wants_dependency_discovery`), for any of three
   reasons: it carries `deps = gcc` or a declared `depfile` and either its
   outputs are not link-shaped or the command compiles; its command runs a
   C-family compiler with `-c`, whatever the edge declares; or it consumes
   preprocessed Fortran (`consumes_preprocessed_fortran`)
2. The task depends on outputs from built derivations (`SingleDerivedPath::Built`)

Static tasks with only opaque file inputs (`SingleDerivedPath::Opaque`) can perform
dependency discovery directly during derivation generation, while dynamic tasks
need the two-phase approach because their inputs are not available until build time.

## Implementation details

### Core functions

Three functions in `crates/nix-ninja/src/task.rs` do the work:

1. **`build_task_derivation`** - Generates the base task derivation with static
   dependencies and discovered dependencies for opaque inputs.
2. **`handle_derivation_result`** - Decides whether to use the derivation
   directly or wrap it with a dynamic task derivation. Its gate is
   `wants_dependency_discovery`, the same predicate the static scan uses.
3. **`build_dynamic_task_derivation`** - Builds the wrapper. Its builder is the
   driver (`nix-ninja -t dynamic-task`), it requires the `builder-rpc-v0`
   system feature, and the plain task derivation rides along as a
   `drv-<name>.json` text object in the store.

## Example walkthrough

A build graph with one generated source:

```build.ninja
# Generate source file at build-time
build generated.c: GENERATE
  command = echo '#include "config.h"' > generated.c

# Compile generated source (this will need config.h)
build main.p/generated.c.o: CC generated.c
  deps = gcc

# Link final executable
build main: LINK main.c main.p/generated.c.o
```

### Derivation mode execution (`is_output_derivation = true`)

**Step 1:** nix-ninja generates task derivations

The names below are illustrative. A plain task derivation is named
`ninja-build-` followed by the file name of its first output
(`ninja-build-generated.c`), and its dynamic wrapper adds `.drv`. The store
limits a name to 211 characters with the longest output name appended, so a
long file name keeps only the tail that fits, and with no room left the name
is `ninja-build` alone (`task_derivation_name`).

```
generated.c.drv:
  command: nix-ninja-task "echo '#include \"config.h\"' > generated.c"
  inputs: []
  outputs:
    generated.c: generated.c

generated.c.o.drv.drv: (dynamic task derivation)
  command: nix-ninja -t dynamic-task /nix/store/generated.c.o.drv.json
  inputs:
    generated.c.drv^generated.c (built input to scan)
    /nix/store/generated.c.o.drv.json
  outputs:
    out: generated.c.o.drv

main.drv: (static task - no gcc deps)
  command: nix-ninja-task "gcc -o main main.c main.p/generated.c.o"
  inputs:
    main.c
    generated.c.o.drv.drv^out^main.p-generated.c.o
  outputs:
    main: main
```

**Step 2:** Nix builds the derivation graph

1. `generated.c.drv` builds → produces `generated.c` with `#include "config.h"`
2. `generated.c.o.drv.drv` builds:
   - Scans `generated.c` → discovers dependency on `config.h`
   - Updates `generated.c.o.drv` JSON with `config.h` dependency
   - Outputs final `generated.c.o.drv` derivation
3. `generated.c.o.drv` builds → compiles `generated.c.o`
4. `main.drv` builds → links final executable

### Interactive mode execution (`is_output_derivation = false`)

**Step 1:** nix-ninja generates task derivations but handles discovery locally

```
generated.c.drv: (same as derivation mode)

generated.c.o.drv.json (same as derivation mode)
```

**Step 2:** Local dependency discovery

1. nix-ninja has the daemon build `generated.c.drv`
2. Scans `generated.c` → discovers dependency on `config.h`
3. Updates `generated.c.o.drv` JSON with `config.h` dependency
4. Submits the updated task derivation

### Key differences

- **Derivation mode** uses two-phase approach with intermediate dynamic task derivations
- **Interactive mode** performs discovery locally and updates derivations before submission
- Both modes use the same dependency discovery logic

[dynamic derivations]: ./dynamic-derivations.md
[design notes]: ./design.md
