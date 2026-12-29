// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_config.h`
//! and `.cc`.
//!
//! The C++ `l10n_util::GetStringUTF16` looks up the message ids
//! `IDS_REMOTE_ACTOR_GEMINI_NAME` and `IDS_REMOTE_ACTOR_SEARCH_AGENT_NAME`. Their
//! numbers are assigned at build time, so the ids are an enum here, and the
//! lookup is the [`RemoteActorStrings`] trait that the caller implements.

use chromium_base::value::{Dict, JsonOptions, Value};
use components_password_manager_s3::remote_actor_credential_sharing_policy::{
    get_remote_actor_type_for_origin, RemoteActorType,
};
use components_password_manager_s3::remote_actor_features::{
    remote_actor_gemini_config_json, remote_actor_search_config_json,
};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `RemoteActorConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteActorConfig {
    pub actor_type: RemoteActorType,
    /// UTF-16 text, as `std::u16string`.
    pub display_name: Vec<u16>,
    pub learn_more_url: GURL,
    pub icon_url: GURL,
    pub oauth_client_id: String,
    pub task_namespace_id: i32,
}

/// The message ids of the display names of the actors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteActorNameId {
    /// `IDS_REMOTE_ACTOR_GEMINI_NAME`.
    GeminiName,
    /// `IDS_REMOTE_ACTOR_SEARCH_AGENT_NAME`.
    SearchAgentName,
}

/// The text lookup of the messages of this file (`l10n_util::GetStringUTF16`).
pub trait RemoteActorStrings {
    /// Returns the text of `id` in the current locale, as UTF-16.
    fn get_string_utf16(&self, id: RemoteActorNameId) -> Vec<u16>;
}

/// `kGeminiTaskNamespaceId`.
const GEMINI_TASK_NAMESPACE_ID: i32 = 30;
/// `kSearchTaskNamespaceId`.
const SEARCH_TASK_NAMESPACE_ID: i32 = 41;

/// `ActorDefaultSpec`.
struct ActorDefaultSpec {
    display_name_message_id: RemoteActorNameId,
    learn_more_url: &'static str,
    oauth_client_id: &'static str,
    task_namespace_id: i32,
}

/// `GetActorDefaultSpec`.
fn get_actor_default_spec(actor_type: RemoteActorType) -> ActorDefaultSpec {
    match actor_type {
        RemoteActorType::Gemini => ActorDefaultSpec {
            display_name_message_id: RemoteActorNameId::GeminiName,
            learn_more_url: "https://support.google.com/gemini?p=lm_gpm_data",
            oauth_client_id: "320695880279-gnq6the97ga85scn208u5jctnk82qelk.\
                              apps.googleusercontent.com",
            task_namespace_id: GEMINI_TASK_NAMESPACE_ID,
        },
        RemoteActorType::Search => ActorDefaultSpec {
            display_name_message_id: RemoteActorNameId::SearchAgentName,
            learn_more_url: "https://g.co/privacypolicy",
            oauth_client_id: "240392999166-p989rucds3hg2lidtif5huititvl4ln1.\
                              apps.googleusercontent.com",
            task_namespace_id: SEARCH_TASK_NAMESPACE_ID,
        },
    }
}

/// `GetRemoteActorConfigJson`: the Finch parameter of the actor, or "".
fn get_remote_actor_config_json(actor_type: RemoteActorType) -> String {
    match actor_type {
        RemoteActorType::Gemini => remote_actor_gemini_config_json(),
        RemoteActorType::Search => remote_actor_search_config_json(),
    }
}

/// `ResolveHttpsUrl`: the URL if `candidate_spec` is a valid https URL, or an
/// empty GURL.
fn resolve_https_url(candidate_spec: Option<&str>) -> GURL {
    if let Some(spec) = candidate_spec {
        if !spec.is_empty() {
            let candidate = gurl(spec);
            if candidate.is_valid() && candidate.scheme_is(b"https") {
                return candidate;
            }
        }
    }
    GURL::default()
}

/// `FindString`: the string value of `key`, if it is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// `GetRemoteActorConfig`. The config of `actor_type`, with the defaults
/// overridden by the valid values of the Finch parameter of the actor.
pub fn get_remote_actor_config(
    actor_type: RemoteActorType,
    strings: &dyn RemoteActorStrings,
) -> RemoteActorConfig {
    let defaults = get_actor_default_spec(actor_type);
    let mut config = RemoteActorConfig {
        actor_type,
        display_name: strings.get_string_utf16(defaults.display_name_message_id),
        learn_more_url: gurl(defaults.learn_more_url),
        icon_url: GURL::default(),
        oauth_client_id: defaults.oauth_client_id.to_owned(),
        task_namespace_id: defaults.task_namespace_id,
    };

    let raw_json = get_remote_actor_config_json(actor_type);
    if raw_json.is_empty() {
        return config;
    }
    let Some(Value::Dict(actor_dict)) = Value::from_json_with(&raw_json, JsonOptions::default())
    else {
        return config;
    };

    if let Some(actor_name) = find_string(&actor_dict, "actor_name") {
        if !actor_name.is_empty() {
            config.display_name = actor_name.encode_utf16().collect();
        }
    }

    let learn_more_url = resolve_https_url(find_string(&actor_dict, "learn_more_url"));
    if learn_more_url.is_valid() {
        config.learn_more_url = learn_more_url;
    }

    let icon_url = resolve_https_url(find_string(&actor_dict, "icon_url"));
    if icon_url.is_valid() {
        config.icon_url = icon_url;
    }

    if let Some(oauth_client_id) = find_string(&actor_dict, "oauth_client_id") {
        if !oauth_client_id.is_empty() {
            config.oauth_client_id = oauth_client_id.to_owned();
        }
    }

    if let Some(Value::Int(namespace_id)) = actor_dict.get("task_namespace_id") {
        if *namespace_id > 0 {
            config.task_namespace_id = *namespace_id;
        }
    }

    config
}

/// `GetRemoteActorConfigForOrigin`. The config of the actor that `origin` is
/// for, or `None` if no actor is enabled for it.
pub fn get_remote_actor_config_for_origin(
    origin: &Origin,
    strings: &dyn RemoteActorStrings,
) -> Option<RemoteActorConfig> {
    let actor_type = get_remote_actor_type_for_origin(origin)?;
    Some(get_remote_actor_config(actor_type, strings))
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use components_password_manager_s3::remote_actor_features::{
        set_feature_list, REMOTE_ACTOR_CREDENTIAL_SHARING, REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
    };

    use super::*;

    /// The English names that the tests expect.
    struct TestStrings;

    impl RemoteActorStrings for TestStrings {
        fn get_string_utf16(&self, id: RemoteActorNameId) -> Vec<u16> {
            let text = match id {
                RemoteActorNameId::GeminiName => "Gemini",
                RemoteActorNameId::SearchAgentName => "Search Agent",
            };
            text.encode_utf16().collect()
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The feature list of a test: the Gemini and Search sharing features are on,
    /// unless `search_enabled` or `gemini_enabled` is false.
    fn set_features(gemini_enabled: bool, search_enabled: bool) -> FeatureList {
        let mut list = FeatureList::default();
        list.set_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING, gemini_enabled);
        list.set_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH, search_enabled);
        list
    }

    /// The origin of `url`, as the C++ test creates it with `url::Origin::Create`.
    fn origin(url: &str) -> Origin {
        Origin::create(&url_parse_s1::Url::default(), &gurl(url))
    }

    #[test]
    fn default_gemini_and_search_config_for_origin() {
        set_feature_list(set_features(true, true));
        let strings = TestStrings;

        let gemini_config =
            get_remote_actor_config_for_origin(&origin("https://gemini.google.com"), &strings)
                .expect("the Gemini config");
        assert_eq!(RemoteActorType::Gemini, gemini_config.actor_type);
        assert_eq!(utf16("Gemini"), gemini_config.display_name);
        assert_eq!(
            gurl("https://support.google.com/gemini?p=lm_gpm_data"),
            gemini_config.learn_more_url
        );
        assert!(gemini_config.icon_url.is_empty());
        assert_eq!(
            "320695880279-gnq6the97ga85scn208u5jctnk82qelk.apps.googleusercontent.com",
            gemini_config.oauth_client_id
        );
        assert_eq!(30, gemini_config.task_namespace_id);

        let search_config =
            get_remote_actor_config_for_origin(&origin("https://search.google.com"), &strings)
                .expect("the Search config");
        assert_eq!(RemoteActorType::Search, search_config.actor_type);
        assert_eq!(utf16("Search Agent"), search_config.display_name);
        assert_eq!(
            gurl("https://g.co/privacypolicy"),
            search_config.learn_more_url
        );
        assert!(search_config.icon_url.is_empty());
        assert_eq!(
            "240392999166-p989rucds3hg2lidtif5huititvl4ln1.apps.googleusercontent.com",
            search_config.oauth_client_id
        );
        assert_eq!(41, search_config.task_namespace_id);

        // The Search agent is off without its feature.
        set_feature_list(set_features(true, false));
        assert!(
            get_remote_actor_config_for_origin(&origin("https://gemini.google.com"), &strings)
                .is_some()
        );
        assert!(
            get_remote_actor_config_for_origin(&origin("https://search.google.com"), &strings)
                .is_none()
        );

        // The Gemini agent is off without its feature.
        set_feature_list(set_features(false, true));
        assert!(
            get_remote_actor_config_for_origin(&origin("https://gemini.google.com"), &strings)
                .is_none()
        );
        assert!(
            get_remote_actor_config_for_origin(&origin("https://search.google.com"), &strings)
                .is_some()
        );

        set_feature_list(set_features(true, true));
        assert!(
            get_remote_actor_config_for_origin(&origin("https://example.com"), &strings).is_none()
        );
    }

    #[test]
    fn finch_overrides() {
        let mut list = set_features(true, true);
        list.set_param(
            &REMOTE_ACTOR_CREDENTIAL_SHARING,
            "gemini_config_json",
            r#"{"actor_name":"Custom Gemini",
                "learn_more_url":"https://support.google.com/gemini/custom",
                "icon_url":"https://www.gstatic.com/gemini_custom.png",
                "oauth_client_id":"gemini-custom-client.apps.googleusercontent.com",
                "task_namespace_id":35}"#,
        );
        list.set_param(
            &REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
            "search_config_json",
            r#"{"actor_name":"AI Mode",
                "learn_more_url":"https://support.google.com/websearch/custom",
                "icon_url":"https://www.gstatic.com/search_custom.png",
                "oauth_client_id":"716693245890-s29c4h245s5b39r75e6vup8h0914998b.apps.googleusercontent.com",
                "task_namespace_id":42}"#,
        );
        set_feature_list(list);
        let strings = TestStrings;

        let gemini_config = get_remote_actor_config(RemoteActorType::Gemini, &strings);
        assert_eq!(utf16("Custom Gemini"), gemini_config.display_name);
        assert_eq!(
            gurl("https://support.google.com/gemini/custom"),
            gemini_config.learn_more_url
        );
        assert_eq!(
            gurl("https://www.gstatic.com/gemini_custom.png"),
            gemini_config.icon_url
        );
        assert_eq!(
            "gemini-custom-client.apps.googleusercontent.com",
            gemini_config.oauth_client_id
        );
        assert_eq!(35, gemini_config.task_namespace_id);

        let search_config =
            get_remote_actor_config_for_origin(&origin("https://search.google.com"), &strings)
                .expect("the Search config");
        assert_eq!(RemoteActorType::Search, search_config.actor_type);
        assert_eq!(utf16("AI Mode"), search_config.display_name);
        assert_eq!(
            gurl("https://support.google.com/websearch/custom"),
            search_config.learn_more_url
        );
        assert_eq!(
            gurl("https://www.gstatic.com/search_custom.png"),
            search_config.icon_url
        );
        assert_eq!(
            "716693245890-s29c4h245s5b39r75e6vup8h0914998b.apps.googleusercontent.com",
            search_config.oauth_client_id
        );
        assert_eq!(42, search_config.task_namespace_id);
    }

    #[test]
    fn invalid_finch_overrides_fall_back_to_safe_defaults() {
        let invalid_jsons = [
            "{not valid json",
            "[]",
            r#"{
                "actor_name": "",
                "learn_more_url": "http://insecure.example.com",
                "icon_url": "http://insecure.example.com/icon.png",
                "oauth_client_id": "",
                "task_namespace_id": -1
            }"#,
            r#"{
                "actor_name": "",
                "learn_more_url": "javascript:alert(1)",
                "icon_url": "not a url",
                "oauth_client_id": "",
                "task_namespace_id": "35"
            }"#,
        ];
        let strings = TestStrings;
        for invalid_json in invalid_jsons {
            let mut list = set_features(true, true);
            list.set_param(
                &REMOTE_ACTOR_CREDENTIAL_SHARING,
                "gemini_config_json",
                invalid_json,
            );
            list.set_param(
                &REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
                "search_config_json",
                invalid_json,
            );
            set_feature_list(list);

            let gemini_config = get_remote_actor_config(RemoteActorType::Gemini, &strings);
            assert_eq!(
                utf16("Gemini"),
                gemini_config.display_name,
                "{invalid_json}"
            );
            assert_eq!(
                gurl("https://support.google.com/gemini?p=lm_gpm_data"),
                gemini_config.learn_more_url
            );
            assert!(gemini_config.icon_url.is_empty());
            assert_eq!(
                "320695880279-gnq6the97ga85scn208u5jctnk82qelk.apps.googleusercontent.com",
                gemini_config.oauth_client_id
            );
            assert_eq!(30, gemini_config.task_namespace_id);

            let search_config = get_remote_actor_config(RemoteActorType::Search, &strings);
            assert_eq!(utf16("Search Agent"), search_config.display_name);
            assert_eq!(
                gurl("https://g.co/privacypolicy"),
                search_config.learn_more_url
            );
            assert!(search_config.icon_url.is_empty());
            assert_eq!(
                "240392999166-p989rucds3hg2lidtif5huititvl4ln1.apps.googleusercontent.com",
                search_config.oauth_client_id
            );
            assert_eq!(41, search_config.task_namespace_id);
        }
    }
}
