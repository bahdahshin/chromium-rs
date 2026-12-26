// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_metrics_id_allocator.{h,cc}`.
//!
//! The histogram `Signin.AccountInPref.AssignedId` is recorded to `histograms`,
//! the stand-in for `base::UmaHistogramExactLinear`.

use chromium_base::metrics::Histograms;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::signin_prefs::SigninPrefs;

/// `kMaxMetricsAccountId`: the largest ID that is assigned.
const MAX_METRICS_ACCOUNT_ID: i32 = 99;

/// The histogram of assigned IDs.
const ASSIGNED_ID_HISTOGRAM: &str = "Signin.AccountInPref.AssignedId";

/// `signin::GetOrAllocateAccountMetricsId`.
///
/// Returns the assigned ID for the given account. If the account has already
/// been assigned an ID, returns that ID. Otherwise, allocates a new ID. Returns
/// `None` if the ID exceeds the cap (99). When an account is fully removed from
/// Chrome and then re-added, it receives a new ID. A used ID is never reused.
///
/// # Panics
///
/// Panics if the stored ID of the account is larger than the cap, as the C++
/// `CHECK_LE` does.
pub fn get_or_allocate_account_metrics_id(
    signin_prefs: &SigninPrefs<'_>,
    gaia_id: &GaiaId,
    histograms: &Histograms,
) -> Option<i32> {
    if let Some(assigned_id) = signin_prefs.get_account_metrics_id(gaia_id) {
        assert!(
            assigned_id <= MAX_METRICS_ACCOUNT_ID,
            "assigned account metrics ID {assigned_id} is above the cap"
        );
        return Some(assigned_id);
    }
    if signin_prefs.is_account_metrics_id_capped(gaia_id) {
        return None;
    }
    let next_id = signin_prefs.get_next_account_metrics_unassigned_id();
    if next_id > MAX_METRICS_ACCOUNT_ID {
        signin_prefs.set_account_metrics_id_capped(gaia_id);
        // Still log that a new account was added. Since next_id is 100 and the
        // exclusive max is 100, this sample will fall into the overflow bucket.
        histograms.record(ASSIGNED_ID_HISTOGRAM, i64::from(next_id));
        return None;
    }
    signin_prefs.set_next_account_metrics_unassigned_id(next_id + 1);
    signin_prefs.set_account_metrics_id(gaia_id, next_id);
    histograms.record(ASSIGNED_ID_HISTOGRAM, i64::from(next_id));
    Some(next_id)
}

#[cfg(test)]
mod tests;
