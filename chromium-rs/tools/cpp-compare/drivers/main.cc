// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Usage: DRIVER INPUTS FIRST
//
// INPUTS holds records of a 32-bit little-endian length and that many bytes.
// Starting at record FIRST, writes one result per record to stdout in the same
// format. Each result is written before the next input is processed, so the
// caller can tell which input caused a crash.

#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#include "driver.h"

namespace {

void WriteAll(const std::string& data) {
  size_t done = 0;
  while (done < data.size()) {
    ssize_t count = write(STDOUT_FILENO, data.data() + done,
                          data.size() - done);
    if (count <= 0) {
      _exit(3);
    }
    done += static_cast<size_t>(count);
  }
}

}  // namespace

int main(int argc, char** argv) {
  if (argc != 3) {
    return 2;
  }
  FILE* file = fopen(argv[1], "rb");
  if (!file) {
    return 2;
  }
  size_t first = strtoul(argv[2], nullptr, 10);
  std::vector<uint8_t> data;
  uint8_t head[4];
  for (size_t index = 0; fread(head, 1, 4, file) == 4; ++index) {
    size_t size = head[0] | (head[1] << 8) | (head[2] << 16) |
                  (static_cast<size_t>(head[3]) << 24);
    data.resize(size);
    if (size != 0 && fread(data.data(), 1, size, file) != size) {
      return 2;
    }
    if (index < first) {
      continue;
    }
    In in(data.data(), data.size());
    Out out;
    Run(in, out);
    size_t length = out.text().size();
    std::string record;
    for (int shift = 0; shift < 32; shift += 8) {
      record += static_cast<char>(length >> shift);
    }
    WriteAll(record + out.text());
  }
  fclose(file);
  return 0;
}
