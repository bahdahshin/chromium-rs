// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Validation of the "About this site" metadata, from
//! `components/page_info/core/about_this_site_validation.h` and `.cc`.
//!
//! The messages of `components/page_info/core/proto/about_this_site_metadata.proto`
//! are not generated in `chromium-proto`. The validation reads them through the
//! traits of this module, with the presence of each field as an `Option`: a
//! field that is not set is `None`, as `has_field()` is false in C++.

use url_parse_s1::gurl;

/// `AboutThisSiteStatus`. The values are persisted to logs, and are not to be
/// renumbered or reused. They match `AboutThisSiteStatus` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AboutThisSiteStatus {
    Valid = 0,
    NoResult = 1,
    MissingSiteInfo = 2,
    EmptySiteInfo = 3,
    // kIncompleteDescription = 4 is deprecated.
    IncompleteSource = 5,
    InvalidSource = 6,
    IncompleteTimeStamp = 7,
    InvalidTimeStamp = 8,
    Unknown = 9,
    // kMissingDescription = 10 is deprecated.
    MissingDescriptionDescription = 11,
    MissingDescriptionName = 12,
    MissingDescriptionLang = 13,
    MissingDescriptionSource = 14,
    // kMissingBannerInfo = 15 is deprecated.
    InvalidMoreAbout = 16,
    MissingMoreAbout = 17,
}

/// `AboutThisSiteStatus::kMaxValue`.
pub const ABOUT_THIS_SITE_STATUS_MAX_VALUE: AboutThisSiteStatus =
    AboutThisSiteStatus::MissingMoreAbout;

/// `proto::DurationUnit::UNIT_UNSPECIFIED`.
pub const UNIT_UNSPECIFIED: i32 = 0;
/// `proto::DurationPrecision::PRECISION_UNSPECIFIED`.
pub const PRECISION_UNSPECIFIED: i32 = 0;

/// `proto::Hyperlink`.
pub trait Hyperlink {
    /// `label()`, if set.
    fn label(&self) -> Option<&str>;
    /// `url()`, if set.
    fn url(&self) -> Option<&str>;
}

/// `proto::SiteFirstSeen`. The enums are their numbers.
pub trait SiteFirstSeen {
    /// `count()`, if set.
    fn count(&self) -> Option<i32>;
    /// `unit()`, if set.
    fn unit(&self) -> Option<i32>;
    /// `precision()`, if set.
    fn precision(&self) -> Option<i32>;
}

/// `proto::SiteDescription`.
pub trait SiteDescription {
    /// `name()`, if set.
    fn name(&self) -> Option<&str>;
    /// `description()`, if set.
    fn description(&self) -> Option<&str>;
    /// `lang()`, if set.
    fn lang(&self) -> Option<&str>;
    /// `source()`, if set.
    fn source(&self) -> Option<&dyn Hyperlink>;
}

/// `proto::MoreAbout`.
pub trait MoreAbout {
    /// `url()`, if set.
    fn url(&self) -> Option<&str>;
}

/// `proto::SiteInfo`.
pub trait SiteInfo {
    /// `first_seen()`, if set.
    fn first_seen(&self) -> Option<&dyn SiteFirstSeen>;
    /// `description()`, if set.
    fn description(&self) -> Option<&dyn SiteDescription>;
    /// `more_about()`, if set.
    fn more_about(&self) -> Option<&dyn MoreAbout>;
}

/// `proto::AboutThisSiteMetadata`.
pub trait AboutThisSiteMetadata {
    /// `site_info()`, if set.
    fn site_info(&self) -> Option<&dyn SiteInfo>;
}

/// `ValidateSource`.
pub fn validate_source(source: &dyn Hyperlink) -> AboutThisSiteStatus {
    let (Some(_label), Some(url)) = (source.label(), source.url()) else {
        return AboutThisSiteStatus::IncompleteSource;
    };

    let url = gurl(url);
    if !url.is_valid() || !url.scheme_is_http_or_https() {
        return AboutThisSiteStatus::InvalidSource;
    }
    AboutThisSiteStatus::Valid
}

/// `ValidateDescription`.
pub fn validate_description(description: &dyn SiteDescription) -> AboutThisSiteStatus {
    if description.description().is_none() {
        return AboutThisSiteStatus::MissingDescriptionDescription;
    }
    if description.name().is_none() {
        return AboutThisSiteStatus::MissingDescriptionName;
    }
    if description.lang().is_none() {
        return AboutThisSiteStatus::MissingDescriptionLang;
    }
    let Some(source) = description.source() else {
        return AboutThisSiteStatus::MissingDescriptionSource;
    };

    validate_source(source)
}

/// `ValidateFirstSeen`.
pub fn validate_first_seen(first_seen: &dyn SiteFirstSeen) -> AboutThisSiteStatus {
    let (Some(count), Some(unit), Some(precision)) = (
        first_seen.count(),
        first_seen.unit(),
        first_seen.precision(),
    ) else {
        return AboutThisSiteStatus::IncompleteTimeStamp;
    };

    if count < 0 {
        return AboutThisSiteStatus::InvalidTimeStamp;
    }
    if unit == UNIT_UNSPECIFIED {
        return AboutThisSiteStatus::InvalidTimeStamp;
    }
    if precision == PRECISION_UNSPECIFIED {
        return AboutThisSiteStatus::InvalidTimeStamp;
    }

    AboutThisSiteStatus::Valid
}

/// `ValidateMoreAbout`.
pub fn validate_more_about(more_info: &dyn MoreAbout) -> AboutThisSiteStatus {
    match more_info.url() {
        Some(url) if gurl(url).is_valid() => AboutThisSiteStatus::Valid,
        _ => AboutThisSiteStatus::InvalidMoreAbout,
    }
}

/// `ValidateSiteInfo`.
pub fn validate_site_info(site_info: &dyn SiteInfo) -> AboutThisSiteStatus {
    let has_description = site_info.description().is_some();
    let has_first_seen = site_info.first_seen().is_some();
    let has_more_about = site_info.more_about().is_some();
    if !has_description && !has_first_seen && !has_more_about {
        return AboutThisSiteStatus::EmptySiteInfo;
    }

    let mut status = AboutThisSiteStatus::Valid;

    if let Some(description) = site_info.description() {
        status = validate_description(description);
    }

    if status != AboutThisSiteStatus::Valid {
        return status;
    }

    if let Some(first_seen) = site_info.first_seen() {
        status = validate_first_seen(first_seen);
    }

    if status != AboutThisSiteStatus::Valid {
        return status;
    }

    let Some(more_about) = site_info.more_about() else {
        return AboutThisSiteStatus::MissingMoreAbout;
    };

    validate_more_about(more_about)
}

/// `ValidateMetadata`. `None` is a metadata that is not there.
pub fn validate_metadata(metadata: Option<&dyn AboutThisSiteMetadata>) -> AboutThisSiteStatus {
    let Some(metadata) = metadata else {
        return AboutThisSiteStatus::NoResult;
    };
    match metadata.site_info() {
        None => AboutThisSiteStatus::MissingSiteInfo,
        Some(site_info) => validate_site_info(site_info),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `proto::Hyperlink` whose fields may be unset.
    #[derive(Clone, Default)]
    struct FakeHyperlink {
        label: Option<String>,
        url: Option<String>,
    }

    impl Hyperlink for FakeHyperlink {
        fn label(&self) -> Option<&str> {
            self.label.as_deref()
        }
        fn url(&self) -> Option<&str> {
            self.url.as_deref()
        }
    }

    #[derive(Clone, Default)]
    struct FakeFirstSeen {
        count: Option<i32>,
        unit: Option<i32>,
        precision: Option<i32>,
    }

    impl SiteFirstSeen for FakeFirstSeen {
        fn count(&self) -> Option<i32> {
            self.count
        }
        fn unit(&self) -> Option<i32> {
            self.unit
        }
        fn precision(&self) -> Option<i32> {
            self.precision
        }
    }

    #[derive(Clone, Default)]
    struct FakeDescription {
        name: Option<String>,
        description: Option<String>,
        lang: Option<String>,
        source: Option<FakeHyperlink>,
    }

    impl SiteDescription for FakeDescription {
        fn name(&self) -> Option<&str> {
            self.name.as_deref()
        }
        fn description(&self) -> Option<&str> {
            self.description.as_deref()
        }
        fn lang(&self) -> Option<&str> {
            self.lang.as_deref()
        }
        fn source(&self) -> Option<&dyn Hyperlink> {
            self.source.as_ref().map(|s| s as &dyn Hyperlink)
        }
    }

    #[derive(Clone, Default)]
    struct FakeMoreAbout {
        url: Option<String>,
    }

    impl MoreAbout for FakeMoreAbout {
        fn url(&self) -> Option<&str> {
            self.url.as_deref()
        }
    }

    #[derive(Clone, Default)]
    struct FakeSiteInfo {
        first_seen: Option<FakeFirstSeen>,
        description: Option<FakeDescription>,
        more_about: Option<FakeMoreAbout>,
    }

    impl SiteInfo for FakeSiteInfo {
        fn first_seen(&self) -> Option<&dyn SiteFirstSeen> {
            self.first_seen.as_ref().map(|f| f as &dyn SiteFirstSeen)
        }
        fn description(&self) -> Option<&dyn SiteDescription> {
            self.description.as_ref().map(|d| d as &dyn SiteDescription)
        }
        fn more_about(&self) -> Option<&dyn MoreAbout> {
            self.more_about.as_ref().map(|m| m as &dyn MoreAbout)
        }
    }

    #[derive(Clone, Default)]
    struct FakeMetadata {
        site_info: Option<FakeSiteInfo>,
    }

    impl AboutThisSiteMetadata for FakeMetadata {
        fn site_info(&self) -> Option<&dyn SiteInfo> {
            self.site_info.as_ref().map(|s| s as &dyn SiteInfo)
        }
    }

    const UNIT_DAYS: i32 = 1;
    const PRECISION_ABOUT: i32 = 1;

    fn sample_source() -> FakeHyperlink {
        FakeHyperlink {
            label: Some("Example Source".into()),
            url: Some("https://example.com".into()),
        }
    }

    fn sample_description() -> FakeDescription {
        FakeDescription {
            name: Some("Example".into()),
            description: Some("Example Entity".into()),
            lang: Some("en_US".into()),
            source: Some(sample_source()),
        }
    }

    fn sample_first_seen() -> FakeFirstSeen {
        FakeFirstSeen {
            count: Some(5),
            unit: Some(UNIT_DAYS),
            precision: Some(PRECISION_ABOUT),
        }
    }

    fn sample_more_about() -> FakeMoreAbout {
        FakeMoreAbout {
            url: Some("https://example.com".into()),
        }
    }

    fn sample_metadata() -> FakeMetadata {
        FakeMetadata {
            site_info: Some(FakeSiteInfo {
                description: Some(sample_description()),
                first_seen: Some(sample_first_seen()),
                more_about: Some(sample_more_about()),
            }),
        }
    }

    /// Tests that correct proto messages are accepted.
    #[test]
    fn validate_protos() {
        let mut metadata = sample_metadata();
        assert_eq!(
            AboutThisSiteStatus::Valid,
            validate_metadata(Some(&metadata))
        );

        // The proto should still be valid without a timestamp.
        metadata.site_info.as_mut().unwrap().first_seen = None;
        assert_eq!(
            AboutThisSiteStatus::Valid,
            validate_metadata(Some(&metadata))
        );
    }

    #[test]
    fn invalid_site_info_proto() {
        let mut metadata = FakeMetadata::default();
        assert_eq!(
            AboutThisSiteStatus::MissingSiteInfo,
            validate_metadata(Some(&metadata))
        );
        metadata.site_info = Some(FakeSiteInfo::default());
        assert_eq!(
            AboutThisSiteStatus::EmptySiteInfo,
            validate_metadata(Some(&metadata))
        );
    }

    #[test]
    fn no_metadata_is_no_result() {
        assert_eq!(AboutThisSiteStatus::NoResult, validate_metadata(None));
    }

    #[test]
    fn invalid_description() {
        let mut description = sample_description();
        description.description = None;
        assert_eq!(
            AboutThisSiteStatus::MissingDescriptionDescription,
            validate_description(&description)
        );

        description = sample_description();
        description.name = None;
        assert_eq!(
            AboutThisSiteStatus::MissingDescriptionName,
            validate_description(&description)
        );

        description = sample_description();
        description.lang = None;
        assert_eq!(
            AboutThisSiteStatus::MissingDescriptionLang,
            validate_description(&description)
        );

        description = sample_description();
        description.source = None;
        assert_eq!(
            AboutThisSiteStatus::MissingDescriptionSource,
            validate_description(&description)
        );
    }

    #[test]
    fn only_more_about() {
        let site_info = FakeSiteInfo {
            more_about: Some(sample_more_about()),
            ..FakeSiteInfo::default()
        };
        assert_eq!(AboutThisSiteStatus::Valid, validate_site_info(&site_info));
    }

    #[test]
    fn invalid_source() {
        let mut source = sample_source();
        source.label = None;
        assert_eq!(
            AboutThisSiteStatus::IncompleteSource,
            validate_source(&source)
        );

        source = sample_source();
        source.url = None;
        assert_eq!(
            AboutThisSiteStatus::IncompleteSource,
            validate_source(&source)
        );

        source = sample_source();
        source.url = Some("example.com".into());
        assert_eq!(AboutThisSiteStatus::InvalidSource, validate_source(&source));

        source.url = Some("ftp://example.com".into());
        assert_eq!(AboutThisSiteStatus::InvalidSource, validate_source(&source));
    }

    #[test]
    fn invalid_first_seen_duration() {
        let mut first_seen = sample_first_seen();
        first_seen.count = None;
        assert_eq!(
            AboutThisSiteStatus::IncompleteTimeStamp,
            validate_first_seen(&first_seen)
        );

        first_seen = sample_first_seen();
        first_seen.unit = Some(UNIT_UNSPECIFIED);
        assert_eq!(
            AboutThisSiteStatus::InvalidTimeStamp,
            validate_first_seen(&first_seen)
        );
    }

    #[test]
    fn first_seen_with_negative_count_or_unspecified_precision_is_invalid() {
        let mut first_seen = sample_first_seen();
        first_seen.count = Some(-1);
        assert_eq!(
            AboutThisSiteStatus::InvalidTimeStamp,
            validate_first_seen(&first_seen)
        );

        first_seen = sample_first_seen();
        first_seen.precision = Some(PRECISION_UNSPECIFIED);
        assert_eq!(
            AboutThisSiteStatus::InvalidTimeStamp,
            validate_first_seen(&first_seen)
        );

        first_seen = sample_first_seen();
        first_seen.precision = None;
        assert_eq!(
            AboutThisSiteStatus::IncompleteTimeStamp,
            validate_first_seen(&first_seen)
        );
    }

    #[test]
    fn invalid_more_about() {
        let mut more_about = sample_more_about();
        more_about.url = None;
        assert_eq!(
            AboutThisSiteStatus::InvalidMoreAbout,
            validate_more_about(&more_about)
        );

        more_about = sample_more_about();
        more_about.url = Some("not a url".into());
        assert_eq!(
            AboutThisSiteStatus::InvalidMoreAbout,
            validate_more_about(&more_about)
        );
    }

    #[test]
    fn missing_more_about() {
        let mut metadata = sample_metadata();
        assert_eq!(
            AboutThisSiteStatus::Valid,
            validate_metadata(Some(&metadata))
        );

        metadata.site_info.as_mut().unwrap().more_about = None;
        assert_eq!(
            AboutThisSiteStatus::MissingMoreAbout,
            validate_metadata(Some(&metadata))
        );
    }

    #[test]
    fn status_values_match_the_enum_numbers() {
        assert_eq!(0, AboutThisSiteStatus::Valid as i32);
        assert_eq!(9, AboutThisSiteStatus::Unknown as i32);
        assert_eq!(17, ABOUT_THIS_SITE_STATUS_MAX_VALUE as i32);
    }
}
