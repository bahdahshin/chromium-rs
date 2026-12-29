// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/solution_states.h`
//! and `.cc`: the runtime config-loading and active-consumer state of the
//! solutions of a manifest.
//!
//! The C++ `flat_map` keeps its entries sorted by key, as `BTreeMap` does.
//! The C++ move operations and destructors are the Rust ones, so they are not
//! written.

use std::collections::BTreeMap;

use chromium_proto::components::optimization_guide::proto::manifest::{Recipes, SolutionConfig};
use components_optimization_guide_s13::model_broker_impl::SolutionId;

/// `SolutionState`: the runtime state of one `SolutionRecipe`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolutionState {
    /// The state of the config load.
    pub status: SolutionStatus,
    /// The config of the solution.
    pub config: SolutionConfig,
    /// Fresh ID minted by `ModelBrokerImpl` on each config load, so that
    /// reloads issue a distinct solution identity. The default is the null
    /// id.
    pub id: SolutionId,
    /// Number of living `Solution` instances backed by this recipe (current
    /// or draining).
    pub active_count: i32,
}

/// `SolutionState::Status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SolutionStatus {
    /// `kNotLoaded`.
    #[default]
    NotLoaded,
    /// `kLoading`.
    Loading,
    /// `kFailed`.
    Failed,
    /// `kReady`.
    Ready,
}

/// `SolutionStates`: runtime states keyed by `SolutionRecipeId` for the
/// solutions in a manifest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolutionStates {
    /// The state of each solution, by its id in the manifest.
    pub states: BTreeMap<String, SolutionState>,
}

impl SolutionStates {
    /// `SolutionStates::SolutionStates(const proto::Recipes&)`: one default
    /// state for each solution of the recipes.
    pub fn new(recipes: &Recipes) -> Self {
        let states = recipes
            .solutions
            .keys()
            .map(|name| (name.clone(), SolutionState::default()))
            .collect();
        Self { states }
    }

    /// `IsConfigReady`: true if the solution is known and its config is ready.
    pub fn is_config_ready(&self, solution_id: &str) -> bool {
        self.states
            .get(solution_id)
            .is_some_and(|state| state.status == SolutionStatus::Ready)
    }

    /// `IsInUse`: true if the solution is known and has an active consumer.
    pub fn is_in_use(&self, solution_id: &str) -> bool {
        self.states
            .get(solution_id)
            .is_some_and(|state| state.active_count > 0)
    }
}
