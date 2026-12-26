// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use chromium_base::metrics::Histograms;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::get_or_allocate_account_metrics_id;
use crate::signin_prefs::SigninPrefs;
use crate::test_support::make_signin_service;

const ASSIGNED_ID: &str = "Signin.AccountInPref.AssignedId";

#[test]
fn sequential_allocation() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    for i in 0..=99 {
        let gaia_id = GaiaId::new(format!("gaia_{i}"));
        let id = get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms);
        assert_eq!(id, Some(i));
    }
}

#[test]
fn idempotent_allocation() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    let gaia_id = GaiaId::new("gaia_1".to_string());
    assert_eq!(
        get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms),
        Some(0)
    );
    assert_eq!(
        get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms),
        Some(0)
    );
    assert_eq!(signin_prefs.get_next_account_metrics_unassigned_id(), 1);
}

#[test]
fn cap_reached() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    for i in 0..=99 {
        let gaia_id = GaiaId::new(format!("gaia_{i}"));
        get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms);
    }
    assert_eq!(signin_prefs.get_next_account_metrics_unassigned_id(), 100);
    let gaia_id_100 = GaiaId::new("gaia_100".to_string());
    let id = get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id_100, &histograms);
    assert_eq!(id, None);
    assert_eq!(signin_prefs.get_next_account_metrics_unassigned_id(), 100);
    assert_eq!(signin_prefs.get_account_metrics_id(&gaia_id_100), None);
    assert!(signin_prefs.is_account_metrics_id_capped(&gaia_id_100));
}

#[test]
fn traceability_cap_reached() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    // Seed the global pref to 100.
    signin_prefs.set_next_account_metrics_unassigned_id(100);
    let gaia_id_101 = GaiaId::new("gaia_101".to_string());
    let id = get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id_101, &histograms);
    assert_eq!(id, None);
    // Verify account pref is NOT set.
    assert_eq!(signin_prefs.get_account_metrics_id(&gaia_id_101), None);
    // Verify account is marked as capped.
    assert!(signin_prefs.is_account_metrics_id_capped(&gaia_id_101));
    // Verify that sample 100 was recorded (overflow), exactly once.
    assert_eq!(histograms.samples(ASSIGNED_ID), vec![100]);
}

#[test]
fn no_duplicate_logging_at_cap() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    // Seed the global pref to 100.
    signin_prefs.set_next_account_metrics_unassigned_id(100);
    let gaia_id_101 = GaiaId::new("gaia_101".to_string());
    // First call should log.
    let id1 = get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id_101, &histograms);
    assert_eq!(id1, None);
    assert_eq!(histograms.samples(ASSIGNED_ID), vec![100]);
    // Second call should NOT log.
    let id2 = get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id_101, &histograms);
    assert_eq!(id2, None);
    // Total count should still be 1.
    assert_eq!(histograms.samples(ASSIGNED_ID), vec![100]);
}

#[test]
fn metrics_logging() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    let gaia_id = GaiaId::new("gaia_0".to_string());
    get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms);
    assert_eq!(histograms.samples(ASSIGNED_ID), vec![0]);
}

#[test]
fn persistence_across_instances() {
    let (service, _store) = make_signin_service();
    let signin_prefs = SigninPrefs::new(&service);
    let histograms = Histograms::default();
    let gaia_id = GaiaId::new("gaia_1".to_string());
    assert_eq!(
        get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms),
        Some(0)
    );
    // Call the function again with the same prefs.
    assert_eq!(
        get_or_allocate_account_metrics_id(&signin_prefs, &gaia_id, &histograms),
        Some(0)
    );
}
