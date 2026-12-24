// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "driver.h"
#include "net/cookies/cookie_inclusion_status.h"
#include "net/cookies/cookie_util.h"
#include "net/cookies/parsed_cookie.h"

namespace {

using net::ParsedCookie;
using Status = net::CookieInclusionStatus;

void Dump(const Status& status, Out& out) {
  using Exclusion = Status::ExclusionReason;
  out.F("include", status.IsInclude());
  out.F("no_content",
        status.HasExclusionReason(Exclusion::EXCLUDE_NO_COOKIE_CONTENT));
  out.F("too_long", status.HasExclusionReason(
                        Exclusion::EXCLUDE_NAME_VALUE_PAIR_EXCEEDS_MAX_SIZE));
  out.F("bad_character",
        status.HasExclusionReason(Exclusion::EXCLUDE_DISALLOWED_CHARACTER));
  out.F("long_attribute",
        status.HasWarningReason(
            Status::WarningReason::WARN_ATTRIBUTE_VALUE_EXCEEDS_MAX_SIZE));
}

void Dump(const ParsedCookie& cookie, Out& out) {
  out.F("valid", cookie.IsValid());
  auto type = cookie.NamelessCookieLineParseTypeForMetrics();
  out.F("type", type ? static_cast<int>(*type) : -1);
  if (!cookie.IsValid()) {
    // The accessors must not be called.
    return;
  }
  out.Hex("name", cookie.Name());
  out.Hex("value", cookie.Value());
  auto attribute = [&](const char* name,
                       std::optional<std::string_view> value) {
    if (value) {
      out.Hex(name, *value);
    }
  };
  attribute("path", cookie.Path());
  attribute("domain", cookie.Domain());
  attribute("expires", cookie.Expires());
  attribute("max_age", cookie.MaxAge());
  out.F("secure", cookie.IsSecure());
  out.F("http_only", cookie.IsHttpOnly());
  out.F("partitioned", cookie.IsPartitioned());
  out.F("same_site", cookie.SameSite().first);
  out.F("same_site_string", cookie.SameSite().second);
  out.F("priority", cookie.Priority());
  out.F("attributes", cookie.NumberOfAttributes());
  cookie.ForEachAttribute([&](std::string_view name, std::string_view value) {
    out.Hex("attribute", name);
    out.Hex("value", value);
    return true;
  });
  out.Hex("line", cookie.ToCookieLine());
}

bool Set(ParsedCookie& cookie, uint8_t op, const std::string& text) {
  bool flag = !text.empty();
  switch (op % 11) {
    case 0:
      return cookie.SetName(text);
    case 1:
      return cookie.SetValue(text);
    case 2:
      return cookie.SetPath(text);
    case 3:
      return cookie.SetDomain(text);
    case 4:
      return cookie.SetExpires(text);
    case 5:
      return cookie.SetMaxAge(text);
    case 6:
      return cookie.SetIsSecure(flag);
    case 7:
      return cookie.SetIsHttpOnly(flag);
    case 8:
      return cookie.SetSameSite(text);
    case 9:
      return cookie.SetPriority(text);
    default:
      return cookie.SetIsPartitioned(flag);
  }
}

void Lines(In& in, Out& out) {
  Status status;
  ParsedCookie cookie(in.Text(), &status);
  Dump(status, out);
  Dump(cookie, out);
  while (!in.empty()) {
    uint8_t op = in.U8();
    out.F("set", Set(cookie, op, in.Text()));
    Dump(cookie, out);
  }
}

void Pieces(In& in, Out& out) {
  std::string name = in.Text();
  std::string value = in.Text();
  out.F("terminator",
        ParsedCookie::FindFirstTerminator(name) - std::string_view(name).begin());
  out.Hex("token", ParsedCookie::ParseTokenString(name));
  out.Hex("value", ParsedCookie::ParseValueString(value));
  out.F("matches", ParsedCookie::ValueMatchesParsedValue(value));
  out.F("valid_name", ParsedCookie::IsValidCookieName(name));
  out.F("valid_value", ParsedCookie::IsValidCookieValue(value));
  out.F("char_set", ParsedCookie::CookieAttributeValueHasValidCharSet(value));
  out.F("size", ParsedCookie::CookieAttributeValueHasValidSize(value));
  Status status;
  out.F("valid_pair",
        ParsedCookie::IsValidCookieNameValuePair(name, value, &status));
  Dump(status, out);
}

void Dates(In& in, Out& out) {
  base::Time time = net::cookie_util::ParseCookieExpirationTime(in.RestText());
  out.F("ok", !time.is_null());
  if (!time.is_null()) {
    // Whole seconds, rounded down.
    out.F("time", (time - base::Time::UnixEpoch()).InSecondsFloored());
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 3) {
    case 0:
      return Lines(in, out);
    case 1:
      return Pieces(in, out);
    case 2:
      return Dates(in, out);
  }
}
