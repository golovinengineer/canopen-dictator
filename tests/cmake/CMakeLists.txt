# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Builds the example's object dictionary with cmake/Dictator.cmake; run by
# run.sh. The example .objdict keeps a UNICODE_STRING object that
# CanFestival can't export, so this uses the example's CanFestival .od;
# run.sh also builds .objdict and .objdict.toml imports of it via OD_PROJECT.
# The project is generated twice, once with PREFIX, for two nodes in one
# shared module.

cmake_minimum_required(VERSION 3.20...4.5)
project(dictator_cmake_test LANGUAGES C)
# The object dictionaries go into a shared module below.
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
# The generated code must build with warnings as errors (GCC-style drivers;
# with cl and clang-cl, -Wall means /Wall).
if(NOT MSVC)
  add_compile_options(-Wall -Wextra -Werror)
endif()

# The CanFestival stack the generated C is written for (CONSTSTORE,
# DEVICE_TYPE_SLAVE), from co_objdictgen's authors. No licence file, so fetched,
# not vendored. Only its headers are used: include/ has no CMakeLists.txt, so
# the stack itself is not built.
include(FetchContent)
FetchContent_Declare(co_stack
  URL https://github.com/RoboticsHardwareSolutions/co_stack/archive/0e1892cbd9dd17ce34a164c58b4c59458bface79.tar.gz
  URL_HASH SHA256=cd31212b9acef34e9fac10d7dc663c00ca430a9fbce45d1a0f85e51adcf16552
  SOURCE_SUBDIR include)
FetchContent_MakeAvailable(co_stack)
add_library(canfestival INTERFACE)
target_include_directories(canfestival INTERFACE "${co_stack_SOURCE_DIR}/include")

set(OD_PROJECT "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/example/example.od"
  CACHE FILEPATH "Project file the object dictionary is generated from")

find_package(Dictator 0.2 REQUIRED)
dictator_add_object_dictionary(od
  PROJECT  "${OD_PROJECT}"
  STACK    canfestival
  NAME     ObjDict
  LINK     canfestival
  EDS      example.eds
  MARKDOWN example.md)

dictator_add_object_dictionary(od_b
  PROJECT  "${OD_PROJECT}"
  STACK    canfestival
  NAME     NodeB
  PREFIX   NodeB
  LINK     canfestival)

# Both nodes in one module, so a symbol both define fails the link; a module,
# so the stack's functions, which aren't built, may stay undefined. Only
# compiled on Windows, where clang-cl turns co_stack's weak declarations into
# a definition in each object file.
if(WIN32)
  add_library(firmware OBJECT firmware.c)
else()
  add_library(firmware MODULE firmware.c)
endif()
target_link_libraries(firmware PRIVATE od od_b)
if(APPLE)
  target_link_options(firmware PRIVATE LINKER:-undefined,dynamic_lookup)
endif()
