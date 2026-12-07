# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Builds the example's object dictionary with cmake/Dictator.cmake; run by
# run.sh. The example .objdict keeps a UNICODE_STRING object that
# CanFestival can't export, so this uses the example's CanFestival .od;
# run.sh also builds .objdict and .objdict.toml imports of it via OD_PROJECT.
# The project is generated twice, the second time with PREFIX and FORMAT, for
# two nodes in one shared module.
#
# It also generates current upstream CanFestival C from the example .dcf, and
# exports the example .objdict, which has CANopenNode's count labels, for
# CANopenNode and compiles CANopenNode's CANopen.c against it.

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

find_package(Dictator 0.4.99 REQUIRED)
dictator_add_object_dictionary(od
  PROJECT  "${OD_PROJECT}"
  STACK    co_stack
  LINK     canfestival
  EDS      example.eds
  CIA_DCF  example-cia.dcf
  XDD      example.xdd
  MARKDOWN example.md
  # Committed files in a real project; here in the build directory, so the
  # test doesn't write into the repository.
  DOCS     "${CMAKE_CURRENT_BINARY_DIR}/committed/docs/example.md"
  README   "${CMAKE_CURRENT_BINARY_DIR}/committed/README.md")

# The example .od under a name that doesn't say its format.
configure_file("${CMAKE_CURRENT_SOURCE_DIR}/../../assets/example/example.od" NodeB.project COPYONLY)
dictator_add_object_dictionary(od_b
  PROJECT  "${CMAKE_CURRENT_BINARY_DIR}/NodeB.project"
  FORMAT   od
  STACK    co_stack
  NAME     NodeB
  PREFIX   NodeB
  LINK     canfestival)

# Insert an export table before the first object, then rely on its stack.
file(READ "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/example/example.objdict" project_stack_text)
string(REPLACE "[object.0x200D]\nname = \"Demo unicode string\""
  "[object.0x200D]\nname = \"Demo unicode string\"\ndisabled = true" project_stack_text "${project_stack_text}")
# gen_cfile refuses a mapped DOMAIN without a default, and so does Dictator.
string(REPLACE "[object.0x200E]\nname = \"Demo domain\""
  "[object.0x200E]\nname = \"Demo domain\"\ndisabled = true" project_stack_text "${project_stack_text}")
string(FIND "${project_stack_text}" "\n[object." project_stack_object)
string(SUBSTRING "${project_stack_text}" 0 ${project_stack_object} project_stack_head)
math(EXPR project_stack_tail_start "${project_stack_object} + 1")
string(SUBSTRING "${project_stack_text}" ${project_stack_tail_start} -1 project_stack_tail)
file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/stack")
file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/project-stack.objdict.toml.in"
  "${project_stack_head}\n[export]\nstack = \"co_stack\"\n\n${project_stack_tail}")
configure_file(
  "${CMAKE_CURRENT_BINARY_DIR}/project-stack.objdict.toml.in"
  "${CMAKE_CURRENT_BINARY_DIR}/stack/project-stack.objdict.toml"
  COPYONLY)
dictator_add_object_dictionary(od_project_stack
  PROJECT "${CMAKE_CURRENT_BINARY_DIR}/stack/project-stack.objdict.toml"
  NAME ProjStack
  PREFIX ProjStack
  LINK canfestival)

# Both nodes in one module, so a symbol both define fails the link; a module,
# so the stack's functions, which aren't built, may stay undefined. Only
# compiled on Windows, where clang-cl turns co_stack's weak declarations into
# a definition in each object file.
if(WIN32)
  add_library(firmware OBJECT firmware.c)
else()
  add_library(firmware MODULE firmware.c)
endif()
target_link_libraries(firmware PRIVATE od od_b od_project_stack)
if(APPLE)
  target_link_options(firmware PRIVATE LINKER:-undefined,dynamic_lookup)
endif()

# Current upstream CanFestival (LGPL-2.1-or-later) at the commit the
# canfestival export follows. Only its headers are used: include/ has no
# CMakeLists.txt, and the top-level one is not added (its include paths use
# CMAKE_SOURCE_DIR). The canfestival_config.h it would generate is written
# here, with small counts.
FetchContent_Declare(cf_upstream
  URL https://github.com/beremiz/canfestival/archive/c41b9cc7224398cc8f5a3b853f3743b395d02222.tar.gz
  URL_HASH SHA256=2a438b71075ca86106f08c46c330163a05fe50734f47b4870bfd20be51efd0b1
  SOURCE_SUBDIR include)
FetchContent_MakeAvailable(cf_upstream)
file(CONFIGURE OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/cf_upstream/canfestival_config.h" CONTENT
"#define SDO_MAX_LENGTH_TRANSFER 32
#define SDO_BLOCK_SIZE 16
#define SDO_MAX_SIMULTANEOUS_TRANSFERS 1
#define NMT_MAX_NODE_ID 2
#define SDO_TIMEOUT_MS 3000
#define MAX_NB_TIMER 8
#define EMCY_MAX_ERRORS 1
#define LSS_TIMEOUT_MS 1000
#define LSS_FS_TIMEOUT_MS 100
#define REPEAT_SDO_MAX_SIMULTANEOUS_TRANSFERS_TIMES(repeat) repeat
#define REPEAT_NMT_MAX_NODE_ID_TIMES(repeat) repeat repeat
#define REPEAT_EMCY_MAX_ERRORS_TIMES(repeat) repeat
")
add_library(cf_upstream INTERFACE)
target_include_directories(cf_upstream INTERFACE
  "${cf_upstream_SOURCE_DIR}/include" "${cf_upstream_SOURCE_DIR}/include/unix"
  "${CMAKE_CURRENT_BINARY_DIR}/cf_upstream")
dictator_add_object_dictionary(od_upstream
  PROJECT "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/example/example.dcf"
  STACK   canfestival
  LINK    cf_upstream)

# A DS-401 node with DS-302, for both stacks.
set(profiles "${CMAKE_CURRENT_SOURCE_DIR}/../../crates/canopen-dictator-canfestival/tests/data/profiles/profiles.od")
dictator_add_object_dictionary(od_profiles
  PROJECT "${profiles}"
  STACK   co_stack
  LINK    canfestival)
dictator_add_object_dictionary(od_profiles_upstream
  PROJECT "${profiles}"
  STACK   canfestival
  LINK    cf_upstream)

# CANopenNode (Apache-2.0) at the commit the CANopenNode export follows. Its
# CANopen.c checks OD.h's OD_CNT_* counts with #error; compiled, not linked.
FetchContent_Declare(canopennode
  URL https://github.com/CANopenNode/CANopenNode/archive/9b8beed8367241e96ac03f916cd5a500bcb2cf23.tar.gz
  URL_HASH SHA256=2c4685768966ac61c958c9552c32ac405a35e8768af8a0764ba395d66a29f69d)
FetchContent_MakeAvailable(canopennode)
# CO_driver_target.h is in example/, next to an OD.h of its own; the generated
# OD.h, od_canopennode's own include directory, comes first.
add_library(canopennode INTERFACE)
target_include_directories(canopennode INTERFACE
  "${canopennode_SOURCE_DIR}" "${canopennode_SOURCE_DIR}/example")
# The co_stack -> CANopenNode path: the CanFestival example, imported and
# given the standard CANopenNode properties.
set(example_od "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/example/example.od")
set(migrated "${CMAKE_CURRENT_BINARY_DIR}/migrated.objdict")
add_custom_command(OUTPUT "${migrated}"
  COMMAND "${DICTATOR_EXECUTABLE}" import "${example_od}" "${migrated}"
  COMMAND "${DICTATOR_EXECUTABLE}" canopennode-defaults "${migrated}"
  DEPENDS "${example_od}" "${DICTATOR_EXECUTABLE}"
  VERBATIM)
dictator_add_object_dictionary(od_canopennode
  PROJECT "${migrated}"
  STACK   canopennode
  LINK    canopennode)
add_library(canopennode_stack OBJECT "${canopennode_SOURCE_DIR}/CANopen.c")
target_link_libraries(canopennode_stack PRIVATE od_canopennode)
