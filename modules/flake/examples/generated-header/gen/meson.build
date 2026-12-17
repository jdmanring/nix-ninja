# The header lands in THIS subdirectory, so the compile edge sees
# `-Igen` and the include spelling joins to exactly `gen/version.gen.h`.
# That detail is the whole point: see the parent meson.build.
version_h = custom_target('version_h',
  output : 'version.gen.h',
  input : 'genhdr.sh',
  command : [find_program('bash'), '@INPUT@', '@OUTPUT@'],
)

# The generated header includes this configure-time header, which meson
# writes beside it before ninja runs. No scan of main.cpp can reach it: the
# include that names it is inside a file nothing has written yet. nix's
# generated `.gen.hh` files and its `config-*.hh` have this shape.
conf = configuration_data()
conf.set_quoted('CONFIG_GREETING', 'generated header example')
configure_file(output : 'config.h', configuration : conf)
