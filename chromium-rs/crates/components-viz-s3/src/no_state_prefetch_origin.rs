// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/no_state_prefetch/common/no_state_prefetch_origin.{h,cc}`.
//!
//! The obsolete origins are not variants of [`Origin`], as in the C++ header,
//! but their names are in [`ORIGIN_NAMES`], since `NameFromOrigin` takes any
//! value up to `ORIGIN_MAX`.

/// `prerender::Origin`: the live values only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Origin {
    None = 6,
    LinkRelPrerenderSameDomain = 7,
    LinkRelPrerenderCrossDomain = 8,
}

/// `prerender::ORIGIN_MAX`.
pub const ORIGIN_MAX: i32 = 18;

/// The names for the values 0 to `ORIGIN_MAX`, in order.
pub const ORIGIN_NAMES: [&str; 19] = [
    "[Deprecated] Link Rel Prerender (original)",
    "[Deprecated] Omnibox (original)",
    "GWS Prerender",
    "[Deprecated] Omnibox (conservative)",
    "[Deprecated] Omnibox (exact)",
    "Omnibox",
    "None",
    "Link Rel Prerender (same domain)",
    "Link Rel Prerender (cross domain)",
    "[Deprecated] Local Predictor",
    "[Deprecated] External Request",
    "[Deprecated] Instant",
    "[Deprecated] Link Rel Next",
    "[Deprecated] External Request Forced Cellular",
    "[Deprecated] Offline",
    "[Deprecated] Navigation Predictor",
    "[Deprecated] Isolated Prerender",
    "Speculation Rules Same Origin Prerender",
    "Max",
];

/// `NameFromOrigin` for a raw origin value. Returns `None` for a value outside
/// `0..=ORIGIN_MAX`, where the C++ has a DCHECK and then reads past the table.
pub fn name_from_origin_value(origin: i32) -> Option<&'static str> {
    let index = usize::try_from(origin).ok()?;
    ORIGIN_NAMES.get(index).copied()
}

/// `NameFromOrigin`.
pub fn name_from_origin(origin: Origin) -> &'static str {
    name_from_origin_value(origin as i32).unwrap_or("None")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_origins_have_their_names() {
        assert_eq!(name_from_origin(Origin::None), "None");
        assert_eq!(
            name_from_origin(Origin::LinkRelPrerenderSameDomain),
            "Link Rel Prerender (same domain)"
        );
        assert_eq!(
            name_from_origin(Origin::LinkRelPrerenderCrossDomain),
            "Link Rel Prerender (cross domain)"
        );
    }

    #[test]
    fn table_has_max_plus_one_entries() {
        assert_eq!(ORIGIN_NAMES.len() as i32, ORIGIN_MAX + 1);
        assert_eq!(name_from_origin_value(ORIGIN_MAX), Some("Max"));
        assert_eq!(
            name_from_origin_value(0),
            Some("[Deprecated] Link Rel Prerender (original)")
        );
        assert_eq!(name_from_origin_value(ORIGIN_MAX + 1), None);
        assert_eq!(name_from_origin_value(-1), None);
    }
}
