// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/prerender/reserved_prerender_host_info.h`
//! and `.cc`.

use content_public_s2::preloading_trigger_type::PreloadingTriggerType;
use content_public_s2::prerender_host_id::PrerenderHostId;

/// `ReservedPrerenderHostInfo`: a prerender host that was reserved for a
/// trigger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReservedPrerenderHostInfo {
    /// The id of the reserved prerender host. It is valid.
    pub prerender_host_id: PrerenderHostId,
    /// What triggered the prerender.
    pub trigger_type: PreloadingTriggerType,
    /// The suffix of the histograms that record for this trigger.
    pub histogram_suffix: String,
    /// True if an existing prerender host was reused.
    pub is_prerender_host_reused: bool,
}

impl ReservedPrerenderHostInfo {
    /// Creates the info.
    ///
    /// # Panics
    ///
    /// Panics if `prerender_host_id` is the invalid id, as the C++ CHECK does.
    pub fn new(
        prerender_host_id: PrerenderHostId,
        trigger_type: PreloadingTriggerType,
        histogram_suffix: String,
        is_prerender_host_reused: bool,
    ) -> Self {
        assert!(prerender_host_id.is_valid());
        Self {
            prerender_host_id,
            trigger_type,
            histogram_suffix,
            is_prerender_host_reused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_values() {
        let info = ReservedPrerenderHostInfo::new(
            PrerenderHostId::from_unsafe_value(5),
            PreloadingTriggerType::kSpeculationRule,
            "Suffix".to_owned(),
            true,
        );
        assert_eq!(
            PrerenderHostId::from_unsafe_value(5),
            info.prerender_host_id
        );
        assert_eq!("Suffix", info.histogram_suffix);
        assert!(info.is_prerender_host_reused);
    }

    #[test]
    #[should_panic]
    fn invalid_host_id_panics() {
        let _ = ReservedPrerenderHostInfo::new(
            PrerenderHostId::default(),
            PreloadingTriggerType::kSpeculationRule,
            String::new(),
            false,
        );
    }
}
