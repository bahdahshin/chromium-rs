// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#ifndef CPP_COMPARE_DRIVERS_DRIVER_H_
#define CPP_COMPARE_DRIVERS_DRIVER_H_

// Shared code for the comparison drivers. A driver decodes one input with
// `In`, calls Chromium's C++ and describes the result with `Out`. The Rust
// side in crates/compare does exactly the same with the ports.

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#include <string>
#include <string_view>
#include <type_traits>
#include <vector>

// Reads the fields of an input. Reading past the end gives zeros.
class In {
 public:
  In(const uint8_t* data, size_t size) : data_(data), size_(size) {}

  bool empty() const { return pos_ == size_; }
  uint8_t U8() { return empty() ? 0 : data_[pos_++]; }
  uint16_t U16() {
    uint16_t low = U8();
    return low | (U8() << 8);
  }
  uint32_t U32() {
    uint32_t low = U16();
    return low | (uint32_t{U16()} << 16);
  }
  uint64_t U64() {
    uint64_t low = U32();
    return low | (uint64_t{U32()} << 32);
  }
  // The result is copied to its own allocation, so that AddressSanitizer
  // reports any read outside it.
  std::vector<uint8_t> Bytes(size_t count) {
    count = count < size_ - pos_ ? count : size_ - pos_;
    std::vector<uint8_t> out(data_ + pos_, data_ + pos_ + count);
    pos_ += count;
    return out;
  }
  // A 16-bit length followed by that many bytes.
  std::vector<uint8_t> Block() { return Bytes(U16()); }
  std::string Text() {
    std::vector<uint8_t> bytes = Block();
    return std::string(bytes.begin(), bytes.end());
  }
  std::string RestText() {
    std::vector<uint8_t> rest = Rest();
    return {rest.begin(), rest.end()};
  }
  std::vector<uint8_t> Rest() { return Bytes(size_ - pos_); }

 private:
  const uint8_t* data_;
  size_t size_;
  size_t pos_ = 0;
};

// Collects the description of a result as `name=value` lines.
class Out {
 public:
  // Writes a number, a flag, an enum value or a (nested) list of them.
  template <typename T>
  void F(const char* name, const T& value) {
    Name(name);
    Value(value);
    text_ += '\n';
  }
  void Hex(const char* name, const void* data, size_t size) {
    static constexpr char kDigits[] = "0123456789abcdef";
    Name(name);
    const uint8_t* bytes = static_cast<const uint8_t*>(data);
    for (size_t i = 0; i < size; ++i) {
      text_ += kDigits[bytes[i] >> 4];
      text_ += kDigits[bytes[i] & 15];
    }
    text_ += '\n';
  }
  void Hex(const char* name, std::string_view text) {
    Hex(name, text.data(), text.size());
  }
  void Hex(const char* name, const std::vector<uint8_t>& bytes) {
    Hex(name, bytes.data(), bytes.size());
  }
  void Line(std::string_view text) {
    text_ += text;
    text_ += '\n';
  }
  const std::string& text() const { return text_; }

 private:
  void Name(const char* name) {
    text_ += name;
    text_ += '=';
  }
  template <typename T>
  void Value(const T& value) {
    if constexpr (std::is_enum_v<T>) {
      text_ += std::to_string(static_cast<long long>(value));
    } else if constexpr (std::is_floating_point_v<T>) {
      // Bit pattern, so that the comparison is exact.
      double wide = value;
      uint64_t bits;
      memcpy(&bits, &wide, sizeof(bits));
      text_ += std::to_string(bits);
    } else if constexpr (std::is_arithmetic_v<T>) {
      text_ += std::to_string(value);
    } else {
      text_ += '[';
      for (const auto& item : value) {
        Value(item);
        text_ += ',';
      }
      text_ += ']';
    }
  }

  std::string text_;
};

// FIELDS(out, object, a, b) writes the members a and b under their own names.
#define FIELDS_EXPAND(...) \
  FIELDS_4(FIELDS_4(FIELDS_4(FIELDS_4(__VA_ARGS__))))
#define FIELDS_4(...) FIELDS_3(FIELDS_3(FIELDS_3(FIELDS_3(__VA_ARGS__))))
#define FIELDS_3(...) FIELDS_2(FIELDS_2(FIELDS_2(FIELDS_2(__VA_ARGS__))))
#define FIELDS_2(...) __VA_ARGS__
#define FIELDS_STEP(out, object, name, ...) \
  (out).F(#name, (object).name);            \
  __VA_OPT__(FIELDS_AGAIN FIELDS_PARENS(out, object, __VA_ARGS__))
#define FIELDS_PARENS ()
#define FIELDS_AGAIN() FIELDS_STEP
#define FIELDS(...) FIELDS_EXPAND(FIELDS_STEP(__VA_ARGS__))

// Implemented by each driver.
void Run(In& in, Out& out);

#endif  // CPP_COMPARE_DRIVERS_DRIVER_H_
