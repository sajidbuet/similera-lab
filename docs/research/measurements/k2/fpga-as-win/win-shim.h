// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Windows shim for fpga-as's assembler.cc (included after the upstream includes by build.nix): POSIX getline(), and binary mode for the
// standard streams (fpga-as reads FASM on stdin and writes the bitstream on stdout; text mode would rewrite bytes).
#ifndef FPGA_AS_WIN_SHIM_H
#define FPGA_AS_WIN_SHIM_H
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/types.h>

static inline ssize_t getline(char **lineptr, size_t *n, FILE *stream) {
  if (*lineptr == nullptr || *n == 0) {
    *n = 256;
    *lineptr = (char *)malloc(*n);
    if (*lineptr == nullptr) return -1;
  }
  size_t len = 0;
  int c;
  while ((c = fgetc(stream)) != EOF) {
    if (len + 2 > *n) {
      size_t bigger = *n * 2;
      char *p = (char *)realloc(*lineptr, bigger);
      if (p == nullptr) return -1;
      *lineptr = p;
      *n = bigger;
    }
    (*lineptr)[len++] = (char)c;
    if (c == '\n') break;
  }
  if (len == 0) return -1;
  (*lineptr)[len] = '\0';
  return (ssize_t)len;
}

static const int fpga_as_win_binary_mode =
  (_setmode(_fileno(stdin), _O_BINARY), _setmode(_fileno(stdout), _O_BINARY), 0);
#endif
#endif  // FPGA_AS_WIN_SHIM_H
