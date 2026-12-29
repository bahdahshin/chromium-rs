// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/parsed_request_cookie_mojom_traits.{h,cc}`:
//! the `StructTraits` of `net::cookie_util::ParsedRequestCookie`, which is a
//! `std::pair` of a name and a value.

use chromium_mojom::services::network::public::mojom::parsed_request_cookie::ParsedRequestCookie as Wire;

/// `net::cookie_util::ParsedRequestCookie`: the name and the value.
pub type ParsedRequestCookie = (String, String);

/// `StructTraits::name`.
pub fn name(cookie: &ParsedRequestCookie) -> &str {
    &cookie.0
}

/// `StructTraits::value`.
pub fn value(cookie: &ParsedRequestCookie) -> &str {
    &cookie.1
}

/// `StructTraits::Read`. Both fields are read; the mojom struct has both.
pub fn read(data: Wire) -> ParsedRequestCookie {
    (data.name, data.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_cookie() {
        let original: ParsedRequestCookie = ("chocolate".to_owned(), "milk".to_owned());
        let copied = read(Wire {
            name: name(&original).to_owned(),
            value: value(&original).to_owned(),
        });
        assert_eq!(original, copied);
    }
}
