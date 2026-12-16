# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Builds fpga-as (fpga-assembler, Apache-2.0) without Bazel, for MinGW cross-compilation. UPSTREAM_SRC is the upstream source root.
cmake_minimum_required(VERSION 3.20)
project(fpga-as-win CXX)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -fno-rtti -fno-exceptions")
find_package(absl REQUIRED)
find_path(RAPIDJSON_INCLUDE_DIR rapidjson/document.h REQUIRED)

set(U ${UPSTREAM_SRC}/fpga)
add_executable(fpga-as
  ${U}/assembler.cc ${U}/database.cc ${U}/database-parsers.cc ${U}/injected-features.cc
  ${CMAKE_SOURCE_DIR}/memory-mapped-file-portable.cc
  ${U}/xilinx/arch-xc7-frame.cc ${U}/xilinx/bitstream-writer.cc ${U}/xilinx/arch-xc7-part.cc
  ${U}/xilinx/arch-xc7-configuration-packet.cc ${U}/xilinx/configuration.cc)
target_include_directories(fpga-as PRIVATE ${UPSTREAM_SRC} ${RAPIDJSON_INCLUDE_DIR})
target_link_libraries(fpga-as PRIVATE
  absl::status absl::statusor absl::strings absl::str_format absl::flags absl::flags_parse absl::flags_usage
  absl::cleanup absl::flat_hash_map absl::flat_hash_set absl::btree absl::log absl::check absl::span absl::base)
target_link_options(fpga-as PRIVATE -static)
install(TARGETS fpga-as RUNTIME DESTINATION bin)
