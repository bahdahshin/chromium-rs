// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The starter pack, from `components/search_engines/template_url_starter_pack_data.h`
//! and `.cc`.
//!
//! The starter pack is the set of built-in search engines that let the user
//! search parts of Chrome from the Omnibox in keyword mode.
//!
//! The C++ `IDS_*` message IDs come from `components_strings.h`, which is
//! generated and is not in this crate. Each engine keeps the name of its
//! message ID, such as `"IDS_SEARCH_ENGINES_STARTER_PACK_BOOKMARKS_NAME"`, and
//! the caller maps that to its text. `TemplateURLDataFromStarterPackEngine` is
//! in `template_url_data_util`, which is not ported here. So
//! [`get_starter_pack_engines`] takes that conversion as a parameter.

use std::collections::BTreeSet;

use components_policy_s2::search_engines::search_engine_type::{
    SearchEngineType, SEARCH_ENGINE_STARTER_PACK_AI_MODE, SEARCH_ENGINE_STARTER_PACK_BOOKMARKS,
    SEARCH_ENGINE_STARTER_PACK_GEMINI, SEARCH_ENGINE_STARTER_PACK_HISTORY,
    SEARCH_ENGINE_STARTER_PACK_PAGE, SEARCH_ENGINE_STARTER_PACK_TABS,
};

use crate::template_url_data::TemplateURLData;

/// `template_url_starter_pack_data::kCurrentDataVersion`. Update this whenever
/// a change is made to any starter pack data.
pub const CURRENT_DATA_VERSION: i32 = 13;

/// `kFirstCompatibleDataVersion`. Only update this if there is an incompatible
/// change that requires force updating the user's starter pack data.
pub const FIRST_COMPATIBLE_DATA_VERSION: i32 = 10;

/// `StarterPackId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StarterPackId {
    /// `kNone`.
    #[default]
    None = 0,
    /// `kBookmarks`.
    Bookmarks = 1,
    /// `kHistory`.
    History = 2,
    /// `kTabs`.
    Tabs = 3,
    /// `kGemini`.
    Gemini = 4,
    /// `kPage`.
    Page = 5,
    /// `kAiMode`.
    AiMode = 6,
}

/// `StarterPackIdSet`: a set of starter pack IDs. The C++ `base::EnumSet` is a
/// bit set. Here it is an ordered set with the same contents.
pub type StarterPackIdSet = BTreeSet<StarterPackId>;

/// `StarterPackEngine`: the constant description of one engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StarterPackEngine {
    /// The message ID of the name, such as `IDS_..._NAME`.
    pub name_message_id: &'static str,
    /// The message ID of the keyword, such as `IDS_..._KEYWORD`.
    pub keyword_message_id: &'static str,
    /// The favicon URL. The starter pack engines have none.
    pub favicon_url: Option<&'static str>,
    /// The search URL with the `{searchTerms}` placeholder.
    pub search_url: &'static str,
    /// The destination URL.
    pub destination_url: &'static str,
    /// The starter pack ID.
    pub id: StarterPackId,
    /// The search engine type.
    pub engine_type: SearchEngineType,
}

/// `bookmarks`: exposed for testing in C++.
pub const BOOKMARKS: StarterPackEngine = StarterPackEngine {
    name_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_BOOKMARKS_NAME",
    keyword_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_BOOKMARKS_KEYWORD",
    favicon_url: None,
    search_url: "chrome://bookmarks/?q={searchTerms}",
    destination_url: "chrome://bookmarks",
    id: StarterPackId::Bookmarks,
    engine_type: SEARCH_ENGINE_STARTER_PACK_BOOKMARKS,
};

/// `history`.
pub const HISTORY: StarterPackEngine = StarterPackEngine {
    name_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_HISTORY_NAME",
    keyword_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_HISTORY_KEYWORD",
    favicon_url: None,
    search_url: "chrome://history/?q={searchTerms}",
    destination_url: "chrome://history",
    id: StarterPackId::History,
    engine_type: SEARCH_ENGINE_STARTER_PACK_HISTORY,
};

/// `tabs`. The search URL is a placeholder for the tab search engine, which
/// only provides suggestions from the open tab provider.
pub const TABS: StarterPackEngine = StarterPackEngine {
    name_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_TABS_NAME",
    keyword_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_TABS_KEYWORD",
    favicon_url: None,
    search_url: "chrome://tabs/?q={searchTerms}",
    destination_url: "http://support.google.com/chrome/?p=tab_search",
    id: StarterPackId::Tabs,
    engine_type: SEARCH_ENGINE_STARTER_PACK_TABS,
};

/// `gemini`.
pub const GEMINI: StarterPackEngine = StarterPackEngine {
    name_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_GEMINI_NAME",
    keyword_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_GEMINI_KEYWORD",
    favicon_url: None,
    search_url: "https://gemini.google.com/app?q={searchTerms}",
    destination_url: "https://gemini.google.com",
    id: StarterPackId::Gemini,
    engine_type: SEARCH_ENGINE_STARTER_PACK_GEMINI,
};

/// `page`.
pub const PAGE: StarterPackEngine = StarterPackEngine {
    name_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_PAGE_NAME",
    keyword_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_PAGE_KEYWORD",
    favicon_url: None,
    search_url: "chrome://page/?q={searchTerms}",
    destination_url: "chrome://page",
    id: StarterPackId::Page,
    engine_type: SEARCH_ENGINE_STARTER_PACK_PAGE,
};

/// `ai_mode`. `udm=50` selects AI mode, and `aep=48` says that the request
/// comes from the omnibox.
pub const AI_MODE: StarterPackEngine = StarterPackEngine {
    name_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_AI_MODE_NAME",
    keyword_message_id: "IDS_SEARCH_ENGINES_STARTER_PACK_AI_MODE_KEYWORD",
    favicon_url: None,
    search_url: "https://www.google.com/search?sourceid=chrome&udm=50&aep=48&q={searchTerms}",
    destination_url: "https://www.google.com",
    id: StarterPackId::AiMode,
    engine_type: SEARCH_ENGINE_STARTER_PACK_AI_MODE,
};

/// `engines[]`: all starter pack engines, in order.
pub const ENGINES: [&StarterPackEngine; 6] =
    [&BOOKMARKS, &HISTORY, &TABS, &GEMINI, &PAGE, &AI_MODE];

/// `GetDataVersion()`: the current version of the starter pack data. Callers
/// use it to know when they must merge again.
pub fn get_data_version() -> i32 {
    CURRENT_DATA_VERSION
}

/// `GetFirstCompatibleDataVersion()`: any starter pack data before this version
/// is force updated, whatever the user changed.
pub fn get_first_compatible_data_version() -> i32 {
    FIRST_COMPATIBLE_DATA_VERSION
}

/// `GetStarterPackEngines()`: all starter pack engines, in `TemplateURLData`
/// form. `to_template_url_data` is `TemplateURLDataFromStarterPackEngine`, which
/// is not ported in this crate. It is called for each engine, in order.
pub fn get_starter_pack_engines(
    mut to_template_url_data: impl FnMut(&StarterPackEngine) -> TemplateURLData,
) -> Vec<Box<TemplateURLData>> {
    ENGINES
        .iter()
        .map(|engine| Box::new(to_template_url_data(engine)))
        .collect()
}

/// `GetDestinationUrlForStarterPackId(id)`: the destination of the engine with
/// `id`, or empty if there is none.
pub fn get_destination_url_for_starter_pack_id(id: StarterPackId) -> Vec<u16> {
    ENGINES
        .iter()
        .find(|engine| engine.id == id)
        .map(|engine| engine.destination_url.encode_utf16().collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_versions() {
        assert_eq!(get_data_version(), 13);
        assert_eq!(get_first_compatible_data_version(), 10);
    }

    #[test]
    fn destination_for_each_id() {
        let text = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            get_destination_url_for_starter_pack_id(StarterPackId::Bookmarks),
            text("chrome://bookmarks")
        );
        assert_eq!(
            get_destination_url_for_starter_pack_id(StarterPackId::Tabs),
            text("http://support.google.com/chrome/?p=tab_search")
        );
        assert_eq!(
            get_destination_url_for_starter_pack_id(StarterPackId::AiMode),
            text("https://www.google.com")
        );
        assert!(get_destination_url_for_starter_pack_id(StarterPackId::None).is_empty());
    }

    #[test]
    fn engines_are_in_order_with_their_types() {
        let ids: Vec<StarterPackId> = ENGINES.iter().map(|e| e.id).collect();
        assert_eq!(
            ids,
            vec![
                StarterPackId::Bookmarks,
                StarterPackId::History,
                StarterPackId::Tabs,
                StarterPackId::Gemini,
                StarterPackId::Page,
                StarterPackId::AiMode,
            ]
        );
        assert_eq!(AI_MODE.engine_type, 80);
        assert_eq!(BOOKMARKS.engine_type, 61);
    }

    #[test]
    fn get_starter_pack_engines_builds_each_in_order() {
        let mut seen = Vec::new();
        let clock = crate::test_support::FakeClock;
        let random = crate::test_support::FakeRandom::new(1);
        let engines = get_starter_pack_engines(|engine| {
            seen.push(engine.id);
            let mut data = TemplateURLData::new(&clock, &random);
            data.starter_pack_id = engine.id as i32;
            data
        });
        assert_eq!(engines.len(), 6);
        assert_eq!(seen.len(), 6);
        assert_eq!(seen[5], StarterPackId::AiMode);
        assert_eq!(engines[5].starter_pack_id, 6);
    }
}
