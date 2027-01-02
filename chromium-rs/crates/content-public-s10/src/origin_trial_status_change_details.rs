// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/origin_trial_status_change_details.h` and
//! its `.cc`.

use std::fmt;

use services_metrics_s1::ukm_source_id::SourceId;
use url_s3::origin::Origin;

/// `content::OriginTrialStatusChangeDetails`: the details of a change of the
/// status of an origin trial. The bool fields start as `false`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OriginTrialStatusChangeDetails {
    pub origin: Origin,
    pub partition_site: String,
    pub match_subdomains: bool,
    pub enabled: bool,
    pub source_id: Option<SourceId>,
}

impl OriginTrialStatusChangeDetails {
    /// The constructor with all fields.
    pub fn new(
        origin: Origin,
        partition_site: String,
        match_subdomains: bool,
        enabled: bool,
        source_id: Option<SourceId>,
    ) -> Self {
        Self {
            origin,
            partition_site,
            match_subdomains,
            enabled,
            source_id,
        }
    }
}

/// The text that `operator<<` writes. `source_id` is `<empty>` when unset.
impl fmt::Display for OriginTrialStatusChangeDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{")?;
        write!(f, "origin: {}, ", self.origin)?;
        write!(f, "partition_site: {}, ", self.partition_site)?;
        write!(f, "match_subdomains:{}, ", self.match_subdomains)?;
        write!(f, "enabled: {}, ", self.enabled)?;
        write!(f, "source_id: ")?;
        match self.source_id {
            Some(id) => write!(f, "{}", id)?,
            None => write!(f, "<empty>")?,
        }
        write!(f, "}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_writes_the_fields_in_order() {
        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.test".to_vec(), 443);
        let details = OriginTrialStatusChangeDetails::new(
            origin,
            "site.test".to_string(),
            false,
            true,
            Some(42),
        );
        let text = details.to_string();
        assert!(text.starts_with("{origin: "), "{text}");
        assert!(
            text.contains(
                ", partition_site: site.test, match_subdomains:false, enabled: true, source_id: 42}"
            ),
            "{text}"
        );
    }

    #[test]
    fn display_writes_empty_source_id() {
        let details = OriginTrialStatusChangeDetails::new(
            Origin::default(),
            String::new(),
            true,
            false,
            None,
        );
        assert!(details
            .to_string()
            .ends_with(", match_subdomains:true, enabled: false, source_id: <empty>}"));
    }

    #[test]
    fn default_has_no_source_id_and_false_flags() {
        let details = OriginTrialStatusChangeDetails::default();
        assert!(!details.match_subdomains);
        assert!(!details.enabled);
        assert_eq!(details.source_id, None);
        assert!(details.partition_site.is_empty());
    }
}
