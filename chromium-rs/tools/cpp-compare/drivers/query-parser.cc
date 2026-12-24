// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "base/i18n/icu4c_tag_converter.h"
#include "base/i18n/icubridge/default_icu_locale.h"
#include "base/no_destructor.h"
#include "base/strings/utf_string_conversions.h"
#include "components/query_parser/query_parser.h"
#include "components/query_parser/snippet.h"
#include "driver.h"
#include "third_party/icu/source/common/unicode/uloc.h"

namespace {

using query_parser::MatchingAlgorithm;
using query_parser::QueryParser;
using query_parser::Snippet;

std::u16string Text(In& in) {
  std::string bytes = in.Text();
  std::u16string text;
  for (size_t i = 0; i + 1 < bytes.size(); i += 2) {
    text.push_back(static_cast<uint8_t>(bytes[i]) |
                   static_cast<uint8_t>(bytes[i + 1]) << 8);
  }
  return text;
}

std::vector<uint32_t> Units(const std::u16string& text) {
  return {text.begin(), text.end()};
}

void Dump(const Snippet::MatchPositions& matches, Out& out) {
  for (const auto& [start, end] : matches) {
    out.F("start", start);
    out.F("end", end);
  }
}

void Query(In& in, Out& out) {
  auto algorithm = static_cast<MatchingAlgorithm>(in.U8() % 2);
  std::u16string query = Text(in);
  std::u16string text = Text(in);
  out.F("long_enough",
        QueryParser::IsWordLongEnoughForPrefixSearch(query, algorithm));
  std::u16string sqlite;
  out.F("count", QueryParser::ParseQuery(query, algorithm, &sqlite));
  out.F("sqlite", Units(sqlite));
  std::vector<std::u16string> words;
  QueryParser::ParseQueryWords(query, algorithm, &words);
  for (const auto& word : words) {
    out.F("word", Units(word));
  }
  query_parser::QueryNodeVector nodes;
  QueryParser::ParseQueryNodes(query, algorithm, &nodes);
  for (const auto& node : nodes) {
    out.F("is_word", node->IsWord());
  }
  Snippet::MatchPositions matches;
  bool match = QueryParser::DoesQueryMatch(text, nodes, &matches);
  out.F("match", match);
  if (match) {
    Dump(matches, out);
  }
  query_parser::QueryWordVector text_words;
  QueryParser::ExtractQueryWords(text, &text_words);
  for (const auto& word : text_words) {
    out.F("position", word.position);
    out.F("text_word", Units(word.word));
  }
  out.F("match_words", QueryParser::DoesQueryMatch(text_words, nodes, false));
  out.F("match_exact", QueryParser::DoesQueryMatch(text_words, nodes, true));
}

void Snippets(In& in, Out& out) {
  Snippet::MatchPositions matches;
  size_t count = in.U8() % 8;
  size_t end = 0;
  // Gaps and lengths, so that matches are in order and do not overlap.
  for (size_t i = 0; i < count; ++i) {
    size_t start = end + in.U8();
    end = start + in.U8() % 32 + 1;
    matches.emplace_back(start, end);
  }
  std::vector<uint8_t> rest = in.Rest();
  std::string document(rest.begin(), rest.end());
  while (!matches.empty() && matches.back().second > document.size()) {
    matches.pop_back();
  }
  Snippet snippet;
  snippet.ComputeSnippet(matches, document);
  out.F("text", Units(snippet.text()));
  Dump(snippet.matches(), out);
}

void Offsets(In& in, Out& out) {
  std::string column = in.Text();
  Snippet::MatchPositions matches;
  Snippet::ExtractMatchPositions(in.Text(), column, &matches);
  Dump(matches, out);
}

void Coalesce(In& in, Out& out) {
  Snippet::MatchPositions matches;
  while (!in.empty()) {
    size_t start = in.U8();
    matches.emplace_back(start, start + in.U8() % 32);
  }
  QueryParser::SortAndCoalesceMatchPositions(&matches);
  Dump(matches, out);
}

}  // namespace

void Run(In& in, Out& out) {
  // Without this, ICU uses the POSIX locale, which has its own word rules.
  [[maybe_unused]] static const bool initialized = [] {
    UErrorCode status = U_ZERO_ERROR;
    uloc_setDefault("en_US", &status);
    CHECK(U_SUCCESS(status));
    return true;
  }();
  switch (in.U8() % 4) {
    case 0:
      return Query(in, out);
    case 1:
      return Snippets(in, out);
    case 2:
      return Offsets(in, out);
    case 3:
      return Coalesce(in, out);
  }
}

// Stand-ins for Chromium's language tag code. The locale is always English.
// Neither word nor grapheme breaking depends on it here.
namespace base::i18n {

LanguageTag GetDefaultIcuLocale() {
  return GetKnownLanguageTag("en");
}

IcuLocaleConverter::IcuLocaleConverter() = default;
IcuLocaleConverter::~IcuLocaleConverter() = default;
const IcuLocaleConverter& IcuLocaleConverter::GetInstance() {
  static NoDestructor<IcuLocaleConverter> instance;
  return *instance;
}
icu::Locale IcuLocaleConverter::FromLanguageTag(const LanguageTag&) const {
  return icu::Locale::getEnglish();
}

}  // namespace base::i18n
