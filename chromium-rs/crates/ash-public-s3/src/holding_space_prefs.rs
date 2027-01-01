// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/holding_space/holding_space_prefs.h` and `.cc`.

use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::value_conv::value_to_time;

/// Boolean preference that stores whether holding space previews are enabled.
const PREVIEWS_ENABLED: &str = "ash.holding_space.previews_enabled";
/// Boolean preference that stores whether the suggestions section is expanded.
const SUGGESTIONS_EXPANDED: &str = "ash.holding_space.suggestions_expanded";
/// Time preference that stores when an item was first added to holding space.
const TIME_OF_FIRST_ADD: &str = "ash.holding_space.time_of_first_add";
/// Time preference that stores when holding space first became available.
const TIME_OF_FIRST_AVAILABILITY: &str = "ash.holding_space.time_of_first_availability";
/// Time preference that stores when holding space was first entered.
const TIME_OF_FIRST_ENTRY: &str = "ash.holding_space.time_of_first_entry";
/// Time preference that stores when the first pin to holding space occurred.
const TIME_OF_FIRST_PIN: &str = "ash.holding_space.time_of_first_pin";

/// `base::RepeatingClosure`.
pub type RepeatingClosure = Rc<dyn Fn()>;

/// Registers the holding space profile preferences to `registry`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    // Boolean prefs.
    registry.register_boolean_pref(PREVIEWS_ENABLED, true, 0);
    registry.register_boolean_pref(SUGGESTIONS_EXPANDED, true, 0);

    // Time prefs.
    let unix_epoch = Time::UNIX_EPOCH;
    registry.register_time_pref(TIME_OF_FIRST_ADD, unix_epoch, 0);
    registry.register_time_pref(TIME_OF_FIRST_AVAILABILITY, unix_epoch, 0);
    registry.register_time_pref(TIME_OF_FIRST_ENTRY, unix_epoch, 0);
    registry.register_time_pref(TIME_OF_FIRST_PIN, unix_epoch, 0);
}

/// Resets all preferences to their default values.
pub fn reset_profile_prefs_for_testing(prefs: &PrefService) {
    prefs.clear_pref(PREVIEWS_ENABLED);
    prefs.clear_pref(TIME_OF_FIRST_ADD);
    prefs.clear_pref(TIME_OF_FIRST_AVAILABILITY);
    prefs.clear_pref(TIME_OF_FIRST_ENTRY);
    prefs.clear_pref(TIME_OF_FIRST_PIN);
}

/// Adds `callback` to `registrar`, to run when previews are enabled or disabled.
pub fn add_previews_enabled_changed_callback(
    registrar: &PrefChangeRegistrar,
    callback: RepeatingClosure,
) {
    registrar.add(PREVIEWS_ENABLED, named(callback));
}

/// Adds `callback` to `registrar`, to run when the suggestions section is
/// expanded or collapsed.
pub fn add_suggestions_expanded_changed_callback(
    registrar: &PrefChangeRegistrar,
    callback: RepeatingClosure,
) {
    registrar.add(SUGGESTIONS_EXPANDED, named(callback));
}

/// Adds `callback` to `registrar`, to run when the time of first add changes.
pub fn add_time_of_first_add_changed_callback(
    registrar: &PrefChangeRegistrar,
    callback: RepeatingClosure,
) {
    registrar.add(TIME_OF_FIRST_ADD, named(callback));
}

/// Adds `callback` to `registrar`, to run when the time of first pin changes.
pub fn add_time_of_first_pin_changed_callback(
    registrar: &PrefChangeRegistrar,
    callback: RepeatingClosure,
) {
    registrar.add(TIME_OF_FIRST_PIN, named(callback));
}

/// Adapts a closure to the callback of the registrar, which gets the name of
/// the preference. The name is not used.
fn named(callback: RepeatingClosure) -> Rc<dyn Fn(&str)> {
    Rc::new(move |_name: &str| callback())
}

/// `base::Time::Now()`, from the system clock. The clock of chromium-base is
/// the `Clock` trait, which has no system clock, so it is read here.
fn now() -> Time {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// Whether the preference `path` is at its default value. A preference that
/// is not registered counts as at its default value.
fn is_default(prefs: &PrefService, path: &str) -> bool {
    match prefs.find_preference(path) {
        Some(pref) => pref.is_default_value(),
        None => true,
    }
}

/// The time that the preference `path` holds, or `None` when it is at its
/// default value or is not a time.
fn time_of(prefs: &PrefService, path: &str) -> Option<Time> {
    if is_default(prefs, path) {
        return None;
    }
    prefs
        .find_preference(path)
        .and_then(|pref| value_to_time(&pref.get_value()))
}

/// Whether previews are enabled.
pub fn is_previews_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(PREVIEWS_ENABLED)
}

/// Sets whether previews are enabled.
pub fn set_previews_enabled(prefs: &PrefService, enabled: bool) {
    prefs.set_boolean(PREVIEWS_ENABLED, enabled);
}

/// Whether the suggestions are expanded.
pub fn is_suggestions_expanded(prefs: &PrefService) -> bool {
    prefs.get_boolean(SUGGESTIONS_EXPANDED)
}

/// Sets whether the suggestions are expanded.
pub fn set_suggestions_expanded(prefs: &PrefService, expanded: bool) {
    prefs.set_boolean(SUGGESTIONS_EXPANDED, expanded);
}

/// The time when a holding space item was first added. The time is `None`
/// when it is not marked. Before the time of first add is marked, the time of
/// first pin is used, because the first add preference was added later.
pub fn get_time_of_first_add(prefs: &PrefService) -> Option<Time> {
    if is_default(prefs, TIME_OF_FIRST_ADD) {
        get_time_of_first_pin(prefs)
    } else {
        time_of(prefs, TIME_OF_FIRST_ADD)
    }
}

/// Marks the time when the first holding space item was added. Returns false,
/// and does nothing, when it was marked before.
pub fn mark_time_of_first_add(prefs: &PrefService) -> bool {
    if is_default(prefs, TIME_OF_FIRST_ADD) {
        // If the time of first pin was recorded, it is more accurate than now.
        let time = get_time_of_first_pin(prefs).unwrap_or_else(now);
        prefs.set_time(TIME_OF_FIRST_ADD, time);
        true
    } else {
        false
    }
}

/// The time when holding space first became available, or `None` when it is
/// not marked.
pub fn get_time_of_first_availability(prefs: &PrefService) -> Option<Time> {
    time_of(prefs, TIME_OF_FIRST_AVAILABILITY)
}

/// Marks the time when holding space first became available. Returns false,
/// and does nothing, when it was marked before.
pub fn mark_time_of_first_availability(prefs: &PrefService) -> bool {
    if is_default(prefs, TIME_OF_FIRST_AVAILABILITY) {
        prefs.set_time(TIME_OF_FIRST_AVAILABILITY, now());
        true
    } else {
        false
    }
}

/// The time when holding space was first entered, or `None` when it is not
/// marked.
pub fn get_time_of_first_entry(prefs: &PrefService) -> Option<Time> {
    time_of(prefs, TIME_OF_FIRST_ENTRY)
}

/// Marks the time when holding space was first entered. Returns false, and
/// does nothing, when it was marked before.
pub fn mark_time_of_first_entry(prefs: &PrefService) -> bool {
    if is_default(prefs, TIME_OF_FIRST_ENTRY) {
        prefs.set_time(TIME_OF_FIRST_ENTRY, now());
        true
    } else {
        false
    }
}

/// The time of the first pin to holding space, or `None` when it is not
/// marked.
pub fn get_time_of_first_pin(prefs: &PrefService) -> Option<Time> {
    time_of(prefs, TIME_OF_FIRST_PIN)
}

/// Marks the time of the first pin to holding space. Returns false, and does
/// nothing, when it was marked before.
pub fn mark_time_of_first_pin(prefs: &PrefService) -> bool {
    if is_default(prefs, TIME_OF_FIRST_PIN) {
        prefs.set_time(TIME_OF_FIRST_PIN, now());
        true
    } else {
        false
    }
}
