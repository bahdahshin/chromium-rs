// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/profile_metrics/counts.{h,cc}`.
//!
//! The histograms are recorded in a [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `Counts`: the numbers of profiles of each kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub total: i32,
    pub signedin: i32,
    pub supervised: i32,
    pub active: i32,
    pub unused: i32,
}

/// `ProfileActivityThreshold`: the time after which a profile is unused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileActivityThreshold {
    Duration1Day,
    Duration7Days,
    /// The default threshold.
    Duration28Days,
}

/// `GetProfileActivityThresholdSuffix`: the suffix of the histogram name of a
/// threshold. The default threshold has no suffix.
pub fn get_profile_activity_threshold_suffix(
    activity_threshold: ProfileActivityThreshold,
) -> &'static str {
    match activity_threshold {
        ProfileActivityThreshold::Duration1Day => ".1Day",
        ProfileActivityThreshold::Duration7Days => ".7Days",
        ProfileActivityThreshold::Duration28Days => "",
    }
}

/// `GetProfileActivityThresholdDuration`: the duration of a threshold.
pub fn get_profile_activity_threshold_duration(
    activity_threshold: ProfileActivityThreshold,
) -> TimeDelta {
    match activity_threshold {
        ProfileActivityThreshold::Duration1Day => TimeDelta::from_days(1),
        ProfileActivityThreshold::Duration7Days => TimeDelta::from_days(7),
        ProfileActivityThreshold::Duration28Days => TimeDelta::from_days(28),
    }
}

/// `LogTotalNumberOfProfiles`: records the number of profiles.
pub fn log_total_number_of_profiles(histograms: &Histograms, number_of_profiles: i32) {
    histograms.record("Profile.NumberOfProfiles", i64::from(number_of_profiles));
}

/// `LogProfileMetricsCounts`: records the counts of the profiles. Nothing is
/// recorded if there are no profiles.
pub fn log_profile_metrics_counts(
    histograms: &Histograms,
    counts: &Counts,
    activity_threshold: ProfileActivityThreshold,
) {
    // Do not record specific metrics if there are no profiles.
    if counts.total <= 0 {
        return;
    }
    let suffix = get_profile_activity_threshold_suffix(activity_threshold);
    let percentage = counts.supervised.saturating_mul(100) / counts.total;
    let record = |name: &str, sample: i32| {
        histograms.record(&format!("{name}{suffix}"), i64::from(sample));
    };
    record("Profile.NumberOfManagedProfiles", counts.supervised);
    record("Profile.PercentageOfManagedProfiles", percentage);
    record("Profile.NumberOfSignedInProfiles2", counts.signedin);
    record("Profile.NumberOfActiveProfiles", counts.active);
    record("Profile.NumberOfUnusedProfiles", counts.unused);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_durations_match_the_cpp_test() {
        assert_eq!(
            TimeDelta::from_days(1),
            get_profile_activity_threshold_duration(ProfileActivityThreshold::Duration1Day)
        );
        assert_eq!(
            TimeDelta::from_days(7),
            get_profile_activity_threshold_duration(ProfileActivityThreshold::Duration7Days)
        );
        assert_eq!(
            TimeDelta::from_days(28),
            get_profile_activity_threshold_duration(ProfileActivityThreshold::Duration28Days)
        );
    }

    #[test]
    fn log_profile_metrics_counts_records_the_suffixed_names() {
        let histograms = Histograms::default();
        let counts = Counts {
            total: 4,
            signedin: 3,
            supervised: 1,
            active: 2,
            unused: 1,
        };
        log_profile_metrics_counts(
            &histograms,
            &counts,
            ProfileActivityThreshold::Duration7Days,
        );
        assert_eq!(
            histograms.samples("Profile.NumberOfManagedProfiles.7Days"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("Profile.PercentageOfManagedProfiles.7Days"),
            vec![25]
        );
        assert_eq!(
            histograms.samples("Profile.NumberOfSignedInProfiles2.7Days"),
            vec![3]
        );
        assert_eq!(
            histograms.samples("Profile.NumberOfActiveProfiles.7Days"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("Profile.NumberOfUnusedProfiles.7Days"),
            vec![1]
        );

        // With no profiles, nothing is recorded.
        let histograms = Histograms::default();
        log_profile_metrics_counts(
            &histograms,
            &Counts::default(),
            ProfileActivityThreshold::Duration1Day,
        );
        assert_eq!(histograms.total("Profile.NumberOfManagedProfiles.1Day"), 0);
    }

    #[test]
    fn log_total_number_of_profiles_records_the_count() {
        let histograms = Histograms::default();
        log_total_number_of_profiles(&histograms, 5);
        assert_eq!(histograms.samples("Profile.NumberOfProfiles"), vec![5]);
    }
}
