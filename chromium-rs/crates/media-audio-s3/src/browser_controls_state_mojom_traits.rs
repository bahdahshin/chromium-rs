// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/mojom/browser_controls_state_mojom_traits.h`.
//!
//! The enum `cc::mojom::BrowserControlsState` is not in `chromium-mojom`, so it
//! is defined here with the values of `cc/mojom/browser_controls_state.mojom`.

use url_s1::browser_controls_state::BrowserControlsState;

/// `cc.mojom.BrowserControlsState`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojomBrowserControlsState {
    kShown = 1,
    kHidden = 2,
    kBoth = 3,
}

/// `EnumTraits::ToMojom`.
pub fn to_mojom(input: BrowserControlsState) -> MojomBrowserControlsState {
    match input {
        BrowserControlsState::Shown => MojomBrowserControlsState::kShown,
        BrowserControlsState::Hidden => MojomBrowserControlsState::kHidden,
        BrowserControlsState::Both => MojomBrowserControlsState::kBoth,
    }
}

/// `EnumTraits::FromMojom`.
pub fn from_mojom(input: MojomBrowserControlsState) -> BrowserControlsState {
    match input {
        MojomBrowserControlsState::kShown => BrowserControlsState::Shown,
        MojomBrowserControlsState::kHidden => BrowserControlsState::Hidden,
        MojomBrowserControlsState::kBoth => BrowserControlsState::Both,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_state_both_ways() {
        for (state, mojom) in [
            (
                BrowserControlsState::Shown,
                MojomBrowserControlsState::kShown,
            ),
            (
                BrowserControlsState::Hidden,
                MojomBrowserControlsState::kHidden,
            ),
            (BrowserControlsState::Both, MojomBrowserControlsState::kBoth),
        ] {
            assert_eq!(mojom, to_mojom(state));
            assert_eq!(state, from_mojom(mojom));
        }
    }

    #[test]
    fn values_match_the_mojom_file() {
        assert_eq!(1, MojomBrowserControlsState::kShown as i32);
        assert_eq!(2, MojomBrowserControlsState::kHidden as i32);
        assert_eq!(3, MojomBrowserControlsState::kBoth as i32);
    }
}
