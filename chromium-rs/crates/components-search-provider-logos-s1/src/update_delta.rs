// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_items_collection/core/update_delta.h` and `.cc`.

/// `UpdateDelta`: which parts of an offline item changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateDelta {
    /// Whether the state of the offline item has been changed. The new state
    /// can be found from the current offline item update.
    pub state_changed: bool,
    /// Whether the visuals have changed since the last update. The observers
    /// should query for the visuals again.
    pub visuals_changed: bool,
}

impl Default for UpdateDelta {
    /// `UpdateDelta::UpdateDelta()`: the state has changed, the visuals have
    /// not.
    fn default() -> Self {
        UpdateDelta {
            state_changed: true,
            visuals_changed: false,
        }
    }
}

impl UpdateDelta {
    /// `UpdateDelta::MergeUpdates`. A missing update is replaced by the other
    /// one. Two updates give a delta where each flag is the OR of both flags.
    pub fn merge_updates(
        update1: Option<UpdateDelta>,
        update2: Option<UpdateDelta>,
    ) -> Option<UpdateDelta> {
        let Some(update1) = update1 else {
            return update2;
        };
        let Some(update2) = update2 else {
            return Some(update1);
        };
        Some(UpdateDelta {
            state_changed: update1.state_changed || update2.state_changed,
            visuals_changed: update1.visuals_changed || update2.visuals_changed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_state_changed() {
        let delta = UpdateDelta::default();
        assert!(delta.state_changed);
        assert!(!delta.visuals_changed);
    }

    #[test]
    fn merge_with_missing_update_returns_the_other() {
        let delta = UpdateDelta {
            state_changed: false,
            visuals_changed: true,
        };
        assert_eq!(UpdateDelta::merge_updates(None, None), None);
        assert_eq!(UpdateDelta::merge_updates(Some(delta), None), Some(delta));
        assert_eq!(UpdateDelta::merge_updates(None, Some(delta)), Some(delta));
    }

    #[test]
    fn merge_ors_the_flags() {
        let first = UpdateDelta {
            state_changed: true,
            visuals_changed: false,
        };
        let second = UpdateDelta {
            state_changed: false,
            visuals_changed: true,
        };
        let merged = UpdateDelta::merge_updates(Some(first), Some(second));
        assert_eq!(
            merged,
            Some(UpdateDelta {
                state_changed: true,
                visuals_changed: true,
            })
        );
    }
}
