cmake_minimum_required(VERSION 3.25)
project(named_try_compile C)
# A project-mode try_compile with a target of its own: CMake runs
# CMAKE_MAKE_PROGRAM on `probe`, not on a cmTC_* target.
try_compile(PROBE_OK PROJECT probe
  SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/probe
  BINARY_DIR ${CMAKE_CURRENT_BINARY_DIR}/probe
  TARGET probe
  OUTPUT_VARIABLE PROBE_OUT)
if(NOT PROBE_OK)
  message(FATAL_ERROR "the named-target try_compile did not build:\n${PROBE_OUT}")
endif()
add_executable(hello main.c)
