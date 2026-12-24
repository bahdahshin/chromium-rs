// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <set>

#include "driver.h"
#include "net/http/http_byte_range.h"
#include "net/http/http_security_headers.h"
#include "net/http/http_util.h"

namespace {

using net::HttpUtil;

void Dump(net::HttpByteRange range, int64_t size, Out& out) {
  out.F("first", range.first_byte_position());
  out.F("last", range.last_byte_position());
  out.F("suffix", range.suffix_length());
  out.F("is_suffix", range.IsSuffixByteRange());
  out.F("has_first", range.HasFirstBytePosition());
  out.F("has_last", range.HasLastBytePosition());
  out.F("valid", range.IsValid());
  if (range.IsValid()) {
    out.Hex("header", range.GetHeaderValue());
  }
  bool ok = range.ComputeBounds(size);
  out.F("bounds", ok);
  out.F("again", range.ComputeBounds(size));
  if (ok) {
    out.F("first", range.first_byte_position());
    out.F("last", range.last_byte_position());
  }
}

void Characters(const std::string& s, const std::string& t, Out& out) {
  for (char c : s) {
    out.F("lws", HttpUtil::IsLWS(c));
    out.F("token", HttpUtil::IsTokenChar(c));
    out.F("control", HttpUtil::IsControlChar(c));
  }
  out.F("is_token", HttpUtil::IsToken(s));
  out.F("is_parm_name", HttpUtil::IsParmName(s));
  out.F("is_valid_name", HttpUtil::IsValidHeaderName(s));
  out.F("is_valid_value", HttpUtil::IsValidHeaderValue(s));
  out.F("is_non_coalescing", HttpUtil::IsNonCoalescingHeader(s));
  out.F("is_safe", HttpUtil::IsSafeHeader(s, t));
  out.F("is_method_safe", HttpUtil::IsMethodSafe(s));
  out.F("is_method_idempotent", HttpUtil::IsMethodIdempotent(s));
  out.Hex("trim", HttpUtil::TrimLWS(s));
  size_t begin = 0;
  size_t end = s.size();
  HttpUtil::TrimLWS(s, begin, end);
  out.F("begin", begin);
  out.F("end", end);
}

void Quotes(const std::string& s, Out& out) {
  out.Hex("unquote", HttpUtil::Unquote(s));
  std::string text;
  bool ok = HttpUtil::StrictUnquote(s, &text);
  out.F("strict", ok);
  if (ok) {
    out.Hex("strict_unquote", text);
  }
  out.Hex("quote", HttpUtil::Quote(s));
}

void RawHeaders(const std::string& s, size_t start, Out& out) {
  auto offset = [&](const char* name, size_t value) {
    out.F(name, value == std::string::npos ? -1 : static_cast<int64_t>(value));
  };
  auto bytes = base::as_byte_span(s);
  offset("status_line", HttpUtil::LocateStartOfStatusLine(bytes));
  offset("end", HttpUtil::LocateEndOfHeaders(bytes, start));
  offset("end_additional",
         HttpUtil::LocateEndOfAdditionalHeaders(bytes, start));
  std::string raw = HttpUtil::AssembleRawHeaders(s);
  out.Hex("raw", raw);
  out.Hex("back", HttpUtil::ConvertHeadersBackToHTTPResponse(raw));
}

void Ranges(const std::string& s, int64_t size, Out& out) {
  std::vector<net::HttpByteRange> ranges;
  bool ok = HttpUtil::ParseRangeHeader(s, &ranges);
  out.F("ranges", ok);
  if (ok) {
    for (const auto& range : ranges) {
      Dump(range, size, out);
    }
  }
  for (bool allow : {false, true}) {
    auto range = HttpUtil::ParseFetchSingleRange(s, allow);
    out.F("fetch", range.has_value());
    if (range) {
      Dump(*range, size, out);
    }
  }
  int64_t first = 0;
  int64_t last = 0;
  int64_t length = 0;
  ok = HttpUtil::ParseContentRangeHeaderFor206(s, &first, &last, &length);
  out.F("content_range", ok);
  if (ok) {
    out.F("first", first);
    out.F("last", last);
    out.F("length", length);
  }
}

void ByteRange(In& in, Out& out) {
  net::HttpByteRange range;
  switch (in.U8() % 4) {
    case 0:
      break;
    case 1: {
      int64_t first = in.U64();
      range = net::HttpByteRange::Bounded(first, in.U64());
      break;
    }
    case 2:
      range = net::HttpByteRange::RightUnbounded(in.U64());
      break;
    case 3:
      range = net::HttpByteRange::Suffix(in.U64());
      break;
  }
  Dump(range, in.U64(), out);
}

void Encodings(const std::string& s, Out& out) {
  for (auto parse :
       {&HttpUtil::ParseAcceptEncoding, &HttpUtil::ParseContentEncoding}) {
    std::set<std::string> encodings;
    bool ok = parse(s, &encodings);
    out.F("encodings", ok);
    if (ok) {
      for (const auto& encoding : encodings) {
        out.Hex("encoding", encoding);
      }
    }
  }
  base::TimeDelta max_age;
  bool include_subdomains = false;
  bool ok = net::ParseHSTSHeader(s, &max_age, &include_subdomains);
  out.F("hsts", ok);
  if (ok) {
    out.F("max_age", max_age.InSeconds());
    out.F("include_subdomains", include_subdomains);
  }
}

void Iterators(const std::string& s,
               const std::string& delimiters,
               uint8_t options,
               Out& out) {
  HttpUtil::HeadersIterator headers(s, delimiters);
  while (headers.GetNext()) {
    out.F("name_begin", headers.name_begin());
    out.F("name_end", headers.name_end());
    out.F("values_begin", headers.values_begin());
    out.F("values_end", headers.values_end());
    out.Hex("name", headers.name());
    out.Hex("values", headers.values());
  }
  char delimiter = delimiters.empty() ? ',' : delimiters[0];
  HttpUtil::ValuesIterator values(s, delimiter, options & 1);
  while (values.GetNext()) {
    out.F("value_begin", values.value_begin());
    out.F("value_end", values.value_end());
    out.Hex("value", values.value());
  }
  using Pairs = HttpUtil::NameValuePairsIterator;
  Pairs pairs(
      s, delimiter,
      options & 2 ? Pairs::Values::REQUIRED : Pairs::Values::NOT_REQUIRED,
      options & 4 ? Pairs::Quotes::STRICT_QUOTES : Pairs::Quotes::NOT_STRICT);
  while (pairs.GetNext()) {
    out.Hex("name", pairs.name());
    out.Hex("value", pairs.value());
    out.Hex("raw", pairs.raw_value());
    out.F("quoted", pairs.value_is_quoted());
  }
  out.F("valid", pairs.valid());
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 8) {
    case 0: {
      std::string first = in.Text();
      return Characters(first, in.Text(), out);
    }
    case 1:
      return Quotes(in.RestText(), out);
    case 2: {
      uint8_t start = in.U8();
      std::string text = in.RestText();
      return RawHeaders(text, std::min<size_t>(start, text.size()), out);
    }
    case 3: {
      int64_t size = in.U64();
      return Ranges(in.RestText(), size, out);
    }
    case 4:
      return ByteRange(in, out);
    case 5:
      return Encodings(in.RestText(), out);
    case 6: {
      uint8_t options = in.U8();
      std::string delimiters = in.Text();
      return Iterators(in.RestText(), delimiters, options, out);
    }
    case 7: {
      int code = static_cast<int32_t>(in.U32());
      out.F("code", HttpUtil::MapStatusCodeForHistogram(code));
      out.F("count", HttpUtil::GetStatusCodesForHistogram().size());
      std::string text = in.RestText();
      out.Hex("expand", HttpUtil::ExpandLanguageList(text));
      out.Hex("accept", HttpUtil::GenerateAcceptLanguageHeader(text));
    }
  }
}
