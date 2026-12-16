// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Portable replacement for fpga/memory-mapped-file.cc of fpga-as (Apache-2.0, upstream file uses POSIX mmap). It implements the same
// interface declared in fpga/memory-mapped-file.h by reading the whole file into memory, so it builds with MinGW for Windows.
#include <cerrno>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string>
#include <string_view>

#include "absl/status/status.h"
#include "absl/status/statusor.h"
#include "absl/strings/str_format.h"
#include "fpga/memory-mapped-file.h"

namespace fpga {
namespace {
class HeapFile final : public MemoryBlock {
 public:
  explicit HeapFile(std::string data) : data_(std::move(data)) {}
  std::string_view AsStringView() const override { return data_; }

 private:
  const std::string data_;
};
}  // namespace

absl::StatusOr<std::unique_ptr<MemoryBlock>> MemoryMapFile(
  std::string_view path) {
  FILE *const f = std::fopen(std::string(path).c_str(), "rb");
  if (f == nullptr) {
    return absl::Status(absl::ErrnoToStatus(
      errno, absl::StrFormat("could not open file: %s", path)));
  }
  std::string data;
  char buf[1 << 16];
  size_t n;
  while ((n = std::fread(buf, 1, sizeof buf, f)) > 0) data.append(buf, n);
  const bool failed = std::ferror(f) != 0;
  std::fclose(f);
  if (failed) {
    return absl::Status(absl::ErrnoToStatus(
      errno, absl::StrFormat("could not read file: %s", path)));
  }
  return std::make_unique<HeapFile>(std::move(data));
}
}  // namespace fpga
