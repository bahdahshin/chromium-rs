// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_distiller/core/web_distiller_switches.h` and `.cc`: the
//! command-line switch names of the web distiller.

/// Switch to enable the distillability service on the renderer.
pub const ENABLE_DISTILLABILITY_SERVICE: &str = "enable-distillability-service";

/// Switch to enable the web distiller.
pub const ENABLE_WEB_DISTILLER: &str = "enable-dom-distiller";

/// Switch to enable specific heuristics for detecting if a page is distillable
/// or not.
pub const DISTILLER_HEURISTICS: &str = "reader-mode-heuristics";

/// Switch to control the display of the distiller feedback form.
pub const READER_MODE_FEEDBACK: &str = "reader-mode-feedback";

/// `switches::distiller_heuristics`: values of [`DISTILLER_HEURISTICS`].
pub mod distiller_heuristics {
    pub const ADA_BOOST: &str = "adaboost";
    pub const ALL_ARTICLES: &str = "allarticles";
    pub const OG_ARTICLE: &str = "opengraph";
    pub const ALWAYS_TRUE: &str = "alwaystrue";
    pub const NONE: &str = "none";
}

pub const READER_MODE_DISCOVERABILITY_PARAM_NAME: &str = "discoverability";

pub const READER_MODE_OFFER_IN_SETTINGS: &str = "offer-in-settings";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(
            ENABLE_DISTILLABILITY_SERVICE,
            "enable-distillability-service"
        );
        assert_eq!(ENABLE_WEB_DISTILLER, "enable-dom-distiller");
        assert_eq!(DISTILLER_HEURISTICS, "reader-mode-heuristics");
        assert_eq!(READER_MODE_FEEDBACK, "reader-mode-feedback");
        assert_eq!(distiller_heuristics::ADA_BOOST, "adaboost");
        assert_eq!(distiller_heuristics::ALL_ARTICLES, "allarticles");
        assert_eq!(distiller_heuristics::OG_ARTICLE, "opengraph");
        assert_eq!(distiller_heuristics::ALWAYS_TRUE, "alwaystrue");
        assert_eq!(distiller_heuristics::NONE, "none");
        assert_eq!(READER_MODE_DISCOVERABILITY_PARAM_NAME, "discoverability");
        assert_eq!(READER_MODE_OFFER_IN_SETTINGS, "offer-in-settings");
    }
}
