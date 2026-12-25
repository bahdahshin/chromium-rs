// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/preloading_trigger_type.h`.

/// `content::PreloadingTriggerType`: what started a preload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PreloadingTriggerType {
    kSpeculationRule,
    kSpeculationRuleFromIsolatedWorld,
    kSpeculationRuleFromAutoSpeculationRules,
    kEmbedder,
}
