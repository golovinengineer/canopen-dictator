# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Generate a CANopen object dictionary with Dictator at build time.
# Needs CMake 3.20 or newer.
#
#   dictator_add_object_dictionary(<target>
#       PROJECT  <file>          # .objdict (or .objdict.toml), .xdd, .eds, .od or .dcf
#       [FORMAT  toml|xdd|od|dcf|eds] # PROJECT's format, if not its extension's
#       [STACK   co_stack|canopennode] # default: the project's [export] stack
#       [NAME    <name>]         # <name>.c / <name>.h; ObjDict, or OD for
#                                # canopennode
#       [PREFIX  <prefix>]       # C name prefix: co_stack's <prefix>_Data
#                                # instead of the project's node name,
#                                # CANopenNode's <prefix>_RAM instead of OD_RAM
#       [LINK    <targets>...]   # the stack's headers, linked PUBLIC
#       [EDS     <file>]         # these three are built by <target>_docs;
#       [XDD     <file>]         # relative paths are in the current build
#       [MARKDOWN <file>])       # directory
#
# The tool is DICTATOR_EXECUTABLE if set, else `dictator` on PATH.

include_guard(GLOBAL)

find_program(DICTATOR_EXECUTABLE dictator)

function(dictator_add_object_dictionary target)
  cmake_parse_arguments(PARSE_ARGV 1 arg "" "PROJECT;FORMAT;STACK;NAME;PREFIX;EDS;XDD;MARKDOWN" "LINK")
  if(arg_UNPARSED_ARGUMENTS)
    message(FATAL_ERROR "dictator_add_object_dictionary: unknown arguments ${arg_UNPARSED_ARGUMENTS}")
  endif()
  if(NOT arg_PROJECT)
    message(FATAL_ERROR "dictator_add_object_dictionary: PROJECT is required")
  endif()
  get_filename_component(project "${arg_PROJECT}" ABSOLUTE)
  set(stack "${arg_STACK}")
  get_filename_component(project_ext "${project}" LAST_EXT)
  string(TOLOWER "${project_ext}" project_ext)
  if(NOT stack AND EXISTS "${project}"
     AND (arg_FORMAT STREQUAL "toml" OR (NOT DEFINED arg_FORMAT AND NOT project_ext MATCHES "^\\.(xdd|xdc|xpd|eds|od|dcf)$")))
    file(READ "${project}" project_text)
    if(project_text MATCHES "\n\\[export\\]\r?\nstack = \"([a-z_]+)\"")
      set(stack "${CMAKE_MATCH_1}")
    endif()
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${project}")
  endif()
  if(NOT stack)
    message(FATAL_ERROR "dictator_add_object_dictionary: STACK is required unless the project names a stack in [export]")
  endif()
  if(stack STREQUAL "co_stack")
    set(name ObjDict)
  elseif(stack STREQUAL "canopennode")
    set(name OD)
  elseif(stack STREQUAL "canfestival")
    message(FATAL_ERROR "dictator_add_object_dictionary: STACK canfestival (current upstream CanFestival) isn't supported yet (#51); for the co_stack fork, which STACK canfestival generated before Dictator 0.5, use STACK co_stack")
  else()
    message(FATAL_ERROR "dictator_add_object_dictionary: unknown STACK ${stack} (supported: co_stack, canopennode)")
  endif()
  if(DEFINED arg_NAME)
    set(name "${arg_NAME}")
  endif()
  if(NOT EXISTS "${DICTATOR_EXECUTABLE}")
    message(FATAL_ERROR "dictator not found: put it on PATH or set DICTATOR_EXECUTABLE")
  endif()

  set(dir "${CMAKE_CURRENT_BINARY_DIR}/${target}")
  set(format)
  if(DEFINED arg_FORMAT)
    set(format --format "${arg_FORMAT}")
  endif()
  set(prefix)
  if(DEFINED arg_PREFIX)
    set(prefix --prefix "${arg_PREFIX}")
  endif()
  add_custom_command(
    OUTPUT "${dir}/${name}.c" "${dir}/${name}.h"
    COMMAND "${DICTATOR_EXECUTABLE}" export "${project}" ${format}
            --c "${dir}/${name}.c" --stack ${stack} ${prefix} --strict
    DEPENDS "${project}" "${DICTATOR_EXECUTABLE}"
    COMMENT "Generating ${name}.c from ${arg_PROJECT}"
    VERBATIM)
  add_library(${target} STATIC "${dir}/${name}.c")
  target_include_directories(${target} PUBLIC "${dir}")
  target_link_libraries(${target} PUBLIC ${arg_LINK})

  set(docs)
  set(docs_args)
  if(arg_EDS)
    list(APPEND docs "${arg_EDS}")
    list(APPEND docs_args --eds "${arg_EDS}")
  endif()
  if(arg_XDD)
    list(APPEND docs "${arg_XDD}")
    list(APPEND docs_args --xdd "${arg_XDD}")
  endif()
  if(arg_MARKDOWN)
    list(APPEND docs "${arg_MARKDOWN}")
    list(APPEND docs_args --md "${arg_MARKDOWN}")
  endif()
  if(docs)
    add_custom_command(
      OUTPUT ${docs}
      COMMAND "${DICTATOR_EXECUTABLE}" export "${project}" ${format} ${docs_args} --strict
      DEPENDS "${project}" "${DICTATOR_EXECUTABLE}"
      COMMENT "Generating ${target} docs from ${arg_PROJECT}"
      VERBATIM)
    add_custom_target(${target}_docs DEPENDS ${docs})
  endif()
endfunction()
