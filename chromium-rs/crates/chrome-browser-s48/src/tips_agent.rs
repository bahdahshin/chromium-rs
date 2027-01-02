// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `notifications::TipsAgent`, from
//! `chrome/browser/notifications/scheduler/public/tips_agent.{h,cc}`.

use chrome_browser_s18::tips_types::TipsNotificationsFeatureType;

/// `notifications::TipsAgent`.
pub trait TipsAgent {
    /// Shows the tips promo in UI.
    fn show_tips_promo(&self, feature_type: TipsNotificationsFeatureType);
}

/// `TipsAgentDefault`: does nothing when a promo is shown.
#[derive(Debug, Default)]
pub struct TipsAgentDefault;

impl TipsAgent for TipsAgentDefault {
    fn show_tips_promo(&self, _feature_type: TipsNotificationsFeatureType) {}
}

/// `TipsAgent::Create()`: the default agent.
pub fn create() -> Box<dyn TipsAgent> {
    Box::new(TipsAgentDefault)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_agent_accepts_any_feature_type() {
        let agent = create();
        agent.show_tips_promo(TipsNotificationsFeatureType::EnhancedSafeBrowsing);
    }
}
