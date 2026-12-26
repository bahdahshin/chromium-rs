// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/autocomplete_provider_listener.h`.

/// `AutocompleteProviderListener`. `P` is `AutocompleteProvider`, which is not
/// in a crate yet.
pub trait AutocompleteProviderListener<P: ?Sized> {
    /// `OnProviderUpdate`: called when the provider has new matches, or
    /// `updated_matches` is false when it only finished. `provider` is `None`
    /// when the call does not come from a provider (for example, on match
    /// deletion), as the C++ null pointer is.
    fn on_provider_update(&mut self, updated_matches: bool, provider: Option<&P>);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the calls that it gets.
    #[derive(Default)]
    struct Recorder {
        calls: Vec<(bool, Option<String>)>,
    }

    impl AutocompleteProviderListener<str> for Recorder {
        fn on_provider_update(&mut self, updated_matches: bool, provider: Option<&str>) {
            self.calls
                .push((updated_matches, provider.map(str::to_string)));
        }
    }

    #[test]
    fn provider_may_be_absent() {
        let mut recorder = Recorder::default();
        recorder.on_provider_update(true, Some("provider"));
        recorder.on_provider_update(false, None);
        assert_eq!(
            recorder.calls,
            vec![(true, Some("provider".to_string())), (false, None)]
        );
    }
}
