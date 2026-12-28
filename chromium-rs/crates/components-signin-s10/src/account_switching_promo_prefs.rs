// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/account_switching_promo_prefs.{h,cc}`:
//! the Local State dictionary of the smart account switching startup promo.
//! It keeps the per-account-pair "Not now" counts, and the 24-hour retention
//! of an accepted switch.
//!
//! The C++ reads `base::Time::Now()` and writes a global histogram. Here the
//! current time is passed in as a [`Clock`], and the histogram is recorded on
//! the [`Histograms`] that the caller passes. Global cooldowns and caps are
//! enforced by Feature Engagement Tracker, as in C++.
//!
//! The schema of the dictionary (the comment of the C++ .cc file):
//!
//! ```text
//! {
//!   "accepted_switch_info": {
//!     "last_accepted_switch_time": "<base::Time>",
//!     "switched_target_gaia_id": "<target_gaia_id>"
//!   },
//!   "pairs": {
//!     "<primary_gaia_id>": {
//!       "<target_gaia_id>": { "explicit_dismissal_count": 1 }
//!     }
//!   }
//! }
//! ```

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `kAccountSwitchingPromoStatePref`: the Local State dictionary.
pub const ACCOUNT_SWITCHING_PROMO_STATE_PREF: &str = "signin.account_switching_promo.state";

const PAIRS_DICT_KEY: &str = "pairs";
const PAIR_EXPLICIT_DISMISSAL_COUNT_KEY: &str = "explicit_dismissal_count";
const ACCEPTED_SWITCH_INFO_DICT_KEY: &str = "accepted_switch_info";
const LAST_ACCEPTED_SWITCH_TIME_KEY: &str = "last_accepted_switch_time";
const SWITCHED_TARGET_GAIA_ID_KEY: &str = "switched_target_gaia_id";

/// Maximum number of explicit dismissals for a `(primary, target)` pair before
/// that pair is suppressed (until one of the accounts is removed).
const MAX_PAIR_EXPLICIT_DISMISSALS: i32 = 2;

/// Duration during which retention is measured after accepting a switch.
fn retention_window() -> TimeDelta {
    TimeDelta::from_hours(24)
}

/// Histogram recording whether the user switched away within 24 hours of
/// accepting the promo.
pub const SWITCHED_AWAY_WITHIN_24_HOURS_HISTOGRAM: &str =
    "Signin.AccountSwitchingPromo.SwitchedAwayWithin24Hours";

/// Ensures that `dict[key]` is a dictionary, and returns it. A value of another
/// type is overwritten, as `DictValue::EnsureDict` does.
fn ensure_dict<'a>(dict: &'a mut Dict, key: &str) -> &'a mut Dict {
    let value = dict.entry(key.to_owned()).or_insert(Value::Null);
    if !matches!(value, Value::Dict(_)) {
        *value = Value::Dict(Dict::new());
    }
    if let Value::Dict(inner) = value {
        return inner;
    }
    unreachable!("the value was set to a dictionary above")
}

/// Ensures and returns the mutable per-pair dictionary for
/// `(primary_gaia_id, target_gaia_id)`.
fn ensure_pair_dict<'a>(
    state_dict: &'a mut Dict,
    primary_gaia_id: &GaiaId,
    target_gaia_id: &GaiaId,
) -> &'a mut Dict {
    let pairs = ensure_dict(state_dict, PAIRS_DICT_KEY);
    let primary = ensure_dict(pairs, primary_gaia_id.as_str());
    ensure_dict(primary, target_gaia_id.as_str())
}

/// Returns true if the per-pair rules suppress the promo for
/// `(primary_gaia_id, target_gaia_id)`.
fn is_suppressed_by_pair_rules(
    pairs_dict: Option<&Dict>,
    primary_gaia_id: &GaiaId,
    target_gaia_id: &GaiaId,
) -> bool {
    // No per-pair state has been recorded for the primary account, or for the
    // pair.
    let Some(pairs_dict) = pairs_dict else {
        return false;
    };
    let Some(primary_dict) = pairs_dict
        .get(primary_gaia_id.as_str())
        .and_then(Value::as_dict)
    else {
        return false;
    };
    let Some(pair_dict) = primary_dict
        .get(target_gaia_id.as_str())
        .and_then(Value::as_dict)
    else {
        return false;
    };
    pair_dict
        .get(PAIR_EXPLICIT_DISMISSAL_COUNT_KEY)
        .and_then(Value::as_int)
        .unwrap_or(0)
        >= MAX_PAIR_EXPLICIT_DISMISSALS
}

/// Returns true if the accepted switch references a target account that is not
/// in `active_gaia_ids`.
fn was_accepted_switch_target_account_removed(
    accepted_switch_dict: Option<&Dict>,
    active_gaia_ids: &BTreeSet<GaiaId>,
) -> bool {
    let Some(accepted_switch_dict) = accepted_switch_dict else {
        return false;
    };
    accepted_switch_dict
        .get(SWITCHED_TARGET_GAIA_ID_KEY)
        .and_then(Value::as_str)
        .is_some_and(|target| !active_gaia_ids.contains(&GaiaId::new(target.to_owned())))
}

/// `RegisterAccountSwitchingPromoLocalStatePrefs`: registers the Local State
/// preference of the promo.
pub fn register_account_switching_promo_local_state_prefs(registry: &PrefRegistrySimple) {
    register_on(registry.registry());
}

/// The registration on a plain registry. The preference is a dictionary,
/// empty by default.
pub fn register_on(registry: &PrefRegistry) {
    registry.register_preference(
        ACCOUNT_SWITCHING_PROMO_STATE_PREF,
        Value::Dict(Dict::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// `CanShowAccountSwitchingPromo`: returns whether the promo may be shown for
/// the `(primary_gaia_id, target_gaia_id)` pair. Applies the per-pair rule of
/// two explicit dismissals. Global cooldowns are enforced by Feature Engagement
/// Tracker.
pub fn can_show_account_switching_promo(
    local_state: &PrefService,
    primary_gaia_id: &GaiaId,
    target_gaia_id: &GaiaId,
) -> bool {
    let state_dict = local_state.get_dict(ACCOUNT_SWITCHING_PROMO_STATE_PREF);
    !is_suppressed_by_pair_rules(
        state_dict.get(PAIRS_DICT_KEY).and_then(Value::as_dict),
        primary_gaia_id,
        target_gaia_id,
    )
}

/// `DeleteAccountSwitchingPromoStateForRemovedAccounts`: deletes the stored
/// per-pair state and the pending retention state that refer to accounts that
/// are not in `active_gaia_ids`. The preference is set only when it changes
/// (through the pref service), so observers are notified only then.
pub fn delete_account_switching_promo_state_for_removed_accounts(
    local_state: &PrefService,
    active_gaia_ids: &BTreeSet<GaiaId>,
) {
    let mut state = local_state.get_dict(ACCOUNT_SWITCHING_PROMO_STATE_PREF);

    // Drops the pending retention evaluation if the switched target account was
    // removed.
    if was_accepted_switch_target_account_removed(
        state
            .get(ACCEPTED_SWITCH_INFO_DICT_KEY)
            .and_then(Value::as_dict),
        active_gaia_ids,
    ) {
        state.remove(ACCEPTED_SWITCH_INFO_DICT_KEY);
    }

    if let Some(Value::Dict(pairs_dict)) = state.get_mut(PAIRS_DICT_KEY) {
        for primary_value in pairs_dict.values_mut() {
            if let Value::Dict(primary_dict) = primary_value {
                primary_dict
                    .retain(|target, _| active_gaia_ids.contains(&GaiaId::new(target.clone())));
            }
        }
        pairs_dict.retain(|primary, primary_value| {
            let primary_dict = primary_value.as_dict();
            active_gaia_ids.contains(&GaiaId::new(primary.clone()))
                && primary_dict.is_some_and(|dict| !dict.is_empty())
        });
    }
    local_state.set_dict(ACCOUNT_SWITCHING_PROMO_STATE_PREF, state);
}

/// `RecordAccountSwitchingPromoExplicitlyDismissed`: adds one to the "Not now"
/// count of the `(primary_gaia_id, target_gaia_id)` pair.
///
/// # Panics
///
/// Panics if either Gaia ID is empty, or if they are equal (`CHECK`).
pub fn record_account_switching_promo_explicitly_dismissed(
    local_state: &PrefService,
    primary_gaia_id: &GaiaId,
    target_gaia_id: &GaiaId,
) {
    assert!(!primary_gaia_id.empty());
    assert!(!target_gaia_id.empty());
    assert_ne!(primary_gaia_id, target_gaia_id);

    ScopedDictPrefUpdate::new(local_state, ACCOUNT_SWITCHING_PROMO_STATE_PREF).get(|state_dict| {
        let pair_dict = ensure_pair_dict(state_dict, primary_gaia_id, target_gaia_id);
        let pair_dismissals = pair_dict
            .get(PAIR_EXPLICIT_DISMISSAL_COUNT_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0);
        pair_dict.insert(
            PAIR_EXPLICIT_DISMISSAL_COUNT_KEY.to_owned(),
            Value::Int(pair_dismissals.saturating_add(1)),
        );
    });
}

/// `RecordAccountSwitchingPromoAccepted`: records the time of acceptance and
/// the target account, for the retention check. `now` is the time of the
/// acceptance. A pending entry is overwritten.
///
/// # Panics
///
/// Panics if `switched_target_gaia_id` is empty (`CHECK`).
pub fn record_account_switching_promo_accepted(
    local_state: &PrefService,
    switched_target_gaia_id: &GaiaId,
    clock: &dyn Clock,
) {
    assert!(!switched_target_gaia_id.empty());
    if switched_target_gaia_id.empty() {
        return;
    }
    ScopedDictPrefUpdate::new(local_state, ACCOUNT_SWITCHING_PROMO_STATE_PREF).get(|state_dict| {
        let accepted_switch_dict = ensure_dict(state_dict, ACCEPTED_SWITCH_INFO_DICT_KEY);
        accepted_switch_dict.insert(
            LAST_ACCEPTED_SWITCH_TIME_KEY.to_owned(),
            time_to_value(clock.now()),
        );
        accepted_switch_dict.insert(
            SWITCHED_TARGET_GAIA_ID_KEY.to_owned(),
            Value::String(switched_target_gaia_id.as_str().to_owned()),
        );
    });
}

/// `MaybeRecordAccountSwitchingRetention`: evaluates the 24-hour retention of
/// an accepted switch, and records `Signin.AccountSwitchingPromo.SwitchedAwayWithin24Hours`
/// if a terminal state is reached. `current_primary_gaia_id` is the signed-in
/// primary account, or an empty Gaia ID when signed out.
///
/// - If 24 hours have elapsed, records `false`.
/// - If the user switched away before that, records `true`.
/// - If the clock moved back before the switch, drops the pending state with no
///   record.
/// - Otherwise, does nothing.
///
/// A recorded metric clears the pending state.
pub fn maybe_record_account_switching_retention(
    local_state: &PrefService,
    current_primary_gaia_id: &GaiaId,
    clock: &dyn Clock,
    histograms: &Histograms,
) {
    let state_dict = local_state.get_dict(ACCOUNT_SWITCHING_PROMO_STATE_PREF);
    // No switch has ever been accepted via the promo.
    let Some(accepted_switch_dict) = state_dict
        .get(ACCEPTED_SWITCH_INFO_DICT_KEY)
        .and_then(Value::as_dict)
    else {
        return;
    };

    let switch_time = accepted_switch_dict
        .get(LAST_ACCEPTED_SWITCH_TIME_KEY)
        .and_then(value_to_time);
    let target_gaia = accepted_switch_dict
        .get(SWITCHED_TARGET_GAIA_ID_KEY)
        .and_then(Value::as_str);
    let (Some(switch_time), Some(target_gaia)) = (switch_time, target_gaia) else {
        // No accepted switch is pending evaluation.
        return;
    };
    if target_gaia.is_empty() {
        return;
    }

    let elapsed = clock.now() - switch_time;
    if elapsed < TimeDelta::default() {
        // The system clock moved backwards after acceptance. Drop the pending
        // state without recording an inaccurate metric.
        ScopedDictPrefUpdate::new(local_state, ACCOUNT_SWITCHING_PROMO_STATE_PREF).get(
            |state_dict| {
                state_dict.remove(ACCEPTED_SWITCH_INFO_DICT_KEY);
            },
        );
        return;
    }

    let window_elapsed = elapsed >= retention_window();
    let switched_away = current_primary_gaia_id.as_str() != target_gaia;
    if window_elapsed {
        // The 24-hour window elapsed without a switch being recorded.
        histograms.record(SWITCHED_AWAY_WITHIN_24_HOURS_HISTOGRAM, 0);
    } else if switched_away {
        // The user switched away from the target account within 24 hours.
        histograms.record(SWITCHED_AWAY_WITHIN_24_HOURS_HISTOGRAM, 1);
    } else {
        // The window has not elapsed and the user is still on the target
        // account. Nothing is recorded.
        return;
    }

    // The metric was recorded, so clean up the prefs.
    ScopedDictPrefUpdate::new(local_state, ACCOUNT_SWITCHING_PROMO_STATE_PREF).get(|state_dict| {
        state_dict.remove(ACCEPTED_SWITCH_INFO_DICT_KEY);
    });
}

#[cfg(test)]
mod tests;
