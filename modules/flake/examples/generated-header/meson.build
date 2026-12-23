project('example-generated-header', 'cpp',
  version : '0.1.0')

# THE POINT OF THIS EXAMPLE: a header that does not exist when the driver
# scans, produced by a custom target during the build.
#
# meson declares a generated header ORDER-ONLY (`||`) on every compile edge
# in the target, so `#include "version.gen.h"` resolves through `-I` to a
# path nothing has written yet. That is the shape libvmaf's `vcs_version.h`
# has, the shape cmake's FortranCInterface `VerifyFortran.h` has, and the
# shape that failed three separate ways when nix itself was first driven
# through this tool.
#
# A generated SOURCE is a different and easier case, already covered by
# example-dynamic-deps: the driver never resolves an include against a file
# that is not there yet.
#
# THE HEADER IS IN A SUBDIRECTORY ON PURPOSE, and the first version of this
# example got it wrong. With the output at the build root and `-I.`, the
# scan resolves the include as `./version.gen.h` while the graph knows it as
# `version.gen.h`; those differ as paths, the virtual lookup misses, and the
# include is never resolved at all - so the case under test never runs and
# the example passed with the fix REMOVED. In a subdirectory the include dir
# is `gen` and the spelling joins to exactly the path the graph declares,
# which is what nix's `src/nix/nix.p/...gen.hh` does.
subdir('gen')

executable('main',
  ['main.cpp', version_h],
  include_directories : include_directories('gen'))

# The same program with the header left out of its sources, so no edge says
# the compile needs it. Under ninja it builds only if the header's edge
# happens to run first. The driver finds the miss in its scan and makes the
# compile wait for that edge.
executable('undeclared', 'main.cpp',
  include_directories : include_directories('gen'))

# The same program again with its source copied into place by the build. The
# driver cannot scan a source that nothing has written, so it cannot find the
# miss; the compile waits for the generated headers in its include directories
# that the requested target needs. `shipped` needs both the program and the
# header, and no edge orders one after the other: ninja builds it only if the
# header's edge happens to run first.
#
# `late` is written after the header, so its compile runs late enough; the
# header is still no input of that compile, and a sandbox holds only inputs.
made = custom_target('made',
  output : 'made.cpp',
  input : 'main.cpp',
  command : [find_program('cp'), '@INPUT@', '@OUTPUT@'])
late = custom_target('late',
  output : 'late.cpp',
  input : 'main.cpp',
  depends : version_h,
  command : [find_program('cp'), '@INPUT@', '@OUTPUT@'])
programs = []
foreach source : [made, late]
  programs += executable('program' + programs.length().to_string(), source,
    include_directories : include_directories('gen'))
endforeach
custom_target('shipped',
  output : 'shipped',
  input : programs + [version_h],
  command : [find_program('cp'), '@INPUT0@', '@OUTPUT@'])
