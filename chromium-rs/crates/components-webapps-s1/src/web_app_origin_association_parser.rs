// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/services/web_app_origin_association/web_app_origin_association_parser.{h,cc}`.
//!
//! The JSON text is read through a [`JsonReaderWithError`] that the caller
//! supplies. The error text of `base::JSONReader` is made by the JSON parser,
//! and chromium-base reads JSON without it.

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use url_parse_s1::{gurl, Url as UrlFunctions};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::web_app_origin_association_uma_util::{record_parse_result, ParseResult};

/// `kWebAppOriginAssociationParserFormatError`.
pub const FORMAT_ERROR: &str = r#""Invalid association format. Associations must start with a valid
    manifest id e.g.
    {
     "https://example.com/app" : {
       "scope": "/"
      }
    }"#;

/// `kInvalidManifestId`.
pub const INVALID_MANIFEST_ID: &str = "Associated app ignored. Manifest ID is not a valid URL.";

/// `kInvalidValueType`.
pub const INVALID_VALUE_TYPE: &str = "Associated app ignored, type object expected.";

/// `kInvalidScopeUrl`.
pub const INVALID_SCOPE_URL: &str =
    "Associated app ignored. Required property 'scope' is not a valid URL.";

/// `kExtendedScope`.
const EXTENDED_SCOPE: &str = "scope";

/// `kAllowMigration`.
const ALLOW_MIGRATION: &str = "allow_migration";

/// `AssociatedWebApp`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssociatedWebApp {
    /// The manifest id of the app.
    pub web_app_identity: GURL,
    /// The scope of the association. Empty if it is not valid.
    pub scope: GURL,
    /// Whether the app may migrate from the origin.
    pub allow_migration: bool,
}

/// `ParsedAssociations`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedAssociations {
    /// The apps that are associated with the origin.
    pub apps: Vec<AssociatedWebApp>,
    /// The reasons why an entry was ignored, or why the file has no entries.
    pub warnings: Vec<String>,
}

/// Reads JSON the way `base::JSONReader::ReadAndReturnValueWithError` does with
/// `JSON_PARSE_CHROMIUM_EXTENSIONS`.
pub trait JsonReaderWithError {
    /// Returns the value, or the error text of `JSONReader::JsonParseError`.
    fn read_and_return_value_with_error(&self, json: &[u8]) -> Result<Value, String>;
}

/// `UrlIsWithinScope`.
fn url_is_within_scope(url: &GURL, extended_origin: &Origin) -> bool {
    let deps = UrlFunctions::default();
    extended_origin.is_same_origin_with_url(&deps, url)
        && url
            .path()
            .starts_with(extended_origin.get_url(&deps).path())
}

/// `ParseExtendedScope`. Returns `None` if the scope is not valid.
fn parse_extended_scope(extended_scope_info: &Dict, associate_origin: &Origin) -> Option<GURL> {
    let deps = UrlFunctions::default();
    let origin_url = associate_origin.get_url(&deps);
    let scope = match extended_scope_info.get(EXTENDED_SCOPE) {
        Some(Value::String(scope)) if !scope.is_empty() => scope,
        // No explicit `scope` defaults to root ie the scope of associate's origin.
        _ => return Some(origin_url),
    };

    let associate_extended_url = origin_url.resolve(&deps, scope.as_bytes());
    if !associate_extended_url.is_valid() {
        return None;
    }
    if !url_is_within_scope(&associate_extended_url, associate_origin) {
        return None;
    }
    Some(associate_extended_url)
}

/// `ParseAssociatedWebApps`.
fn parse_associated_web_apps(root_dict: &Dict, origin: &Origin) -> ParsedAssociations {
    let mut result = ParsedAssociations::default();
    if root_dict.is_empty() {
        result.warnings.push(FORMAT_ERROR.to_string());
        return result;
    }

    for (manifest_id, value) in root_dict {
        let web_app_manifest_id = gurl(manifest_id);
        if !web_app_manifest_id.is_valid() {
            result.warnings.push(INVALID_MANIFEST_ID.to_string());
            continue;
        }
        let Value::Dict(info) = value else {
            result.warnings.push(INVALID_VALUE_TYPE.to_string());
            continue;
        };

        let scope_url = match parse_extended_scope(info, origin) {
            Some(scope) => scope,
            None => {
                result.warnings.push(INVALID_SCOPE_URL.to_string());
                GURL::default()
            }
        };
        let allow_migration = matches!(info.get(ALLOW_MIGRATION), Some(Value::Bool(true)));
        result.apps.push(AssociatedWebApp {
            web_app_identity: web_app_manifest_id,
            scope: scope_url,
            allow_migration,
        });
    }
    result
}

/// `ParseWebAppOriginAssociations`. `histograms` gets the parse result.
pub fn parse_web_app_origin_associations(
    reader: &dyn JsonReaderWithError,
    histograms: &Histograms,
    data: &[u8],
    origin: &Origin,
) -> Result<ParsedAssociations, String> {
    let value = match reader.read_and_return_value_with_error(data) {
        Ok(value) => value,
        Err(error) => {
            record_parse_result(histograms, ParseResult::ParseFailedInvalidJson);
            return Err(error);
        }
    };
    let Value::Dict(dict) = value else {
        record_parse_result(histograms, ParseResult::ParseFailedNotADictionary);
        return Err("No valid JSON object found.".to_string());
    };
    record_parse_result(histograms, ParseResult::ParseSucceeded);
    Ok(parse_associated_web_apps(&dict, origin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web_app_origin_association_uma_util::PARSE_RESULT_HISTOGRAM;
    use chromium_base::value::JsonOptions;
    use url_parse_s1::gurl as parse_gurl;
    use url_s3::origin::Origin as UrlOrigin;

    /// The origin of the associations in the tests.
    const ASSOCIATE_ORIGIN: &str = "https://example.co.uk";

    /// Reads with `JSON_PARSE_CHROMIUM_EXTENSIONS`. The error text is this
    /// reader's own: the text of `base::JSONReader` is not in the source tree.
    struct ChromiumExtensionsReader;

    impl JsonReaderWithError for ChromiumExtensionsReader {
        fn read_and_return_value_with_error(&self, json: &[u8]) -> Result<Value, String> {
            let text = std::str::from_utf8(json).map_err(|_| "invalid UTF-8".to_string())?;
            Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
                .ok_or_else(|| "invalid JSON".to_string())
        }
    }

    fn associate_origin() -> UrlOrigin {
        let deps = UrlFunctions::default();
        UrlOrigin::create(&deps, &parse_gurl(ASSOCIATE_ORIGIN))
    }

    fn associate_origin_url() -> GURL {
        parse_gurl(ASSOCIATE_ORIGIN)
    }

    fn parse_data(data: &str) -> Result<ParsedAssociations, String> {
        parse_web_app_origin_associations(
            &ChromiumExtensionsReader,
            &Histograms::default(),
            data.as_bytes(),
            &associate_origin(),
        )
    }

    fn app(identity: &str, scope: GURL, allow_migration: bool) -> AssociatedWebApp {
        AssociatedWebApp {
            web_app_identity: parse_gurl(identity),
            scope,
            allow_migration,
        }
    }

    #[test]
    fn empty_string_is_not_a_valid_json_object() {
        // The text of the error is made by base/json/json_reader.cc. The JSON
        // reader of chromium-base gives no error text, so only the failure is
        // checked here.
        let result = parse_data("");
        assert!(result.is_err());
    }

    #[test]
    fn no_content_parses() {
        let result = parse_data("{}").expect("valid JSON");
        assert!(result.apps.is_empty());
        assert_eq!(result.warnings, vec![FORMAT_ERROR.to_string()]);
    }

    #[test]
    fn invalid_scope_type() {
        let result = parse_data("{\"https://example.com/app\": [] }").expect("valid JSON");
        assert!(result.apps.is_empty());
        assert_eq!(result.warnings, vec![INVALID_VALUE_TYPE.to_string()]);
    }

    #[test]
    fn valid_empty_scope() {
        let result = parse_data("{\"https://example.com/app\": {} }").expect("valid JSON");
        assert_eq!(result.apps.len(), 1);
        assert_eq!(
            result.apps[0].web_app_identity,
            parse_gurl("https://example.com/app")
        );
        assert!(!result.apps[0].allow_migration);
    }

    #[test]
    fn allow_migration() {
        let result = parse_data(r#"{"https://example.com/app": {"allow_migration": true} }"#)
            .expect("valid JSON");
        assert_eq!(result.apps.len(), 1);
        assert_eq!(
            result.apps[0].web_app_identity,
            parse_gurl("https://example.com/app")
        );
        assert!(result.apps[0].allow_migration);
    }

    #[test]
    fn invalid_scope_url_with_allow_migration() {
        let result = parse_data(
            r#"{"https://example.com/app": {"scope": "https://other.com", "allow_migration": true} }"#,
        )
        .expect("valid JSON");
        assert_eq!(
            result.apps,
            vec![app("https://example.com/app", GURL::default(), true)]
        );
        assert_eq!(result.warnings, vec![INVALID_SCOPE_URL.to_string()]);
    }

    #[test]
    fn multiple_errors_reporting() {
        let json = r#"{
      "https://foo.com": { "scope": "https://bar.com" },
      "https://foo.com/index": [],
      "not-a-valid-url": {}
      }"#;
        let result = parse_data(json).expect("valid JSON");
        assert_eq!(
            result.apps,
            vec![app("https://foo.com", GURL::default(), false)]
        );
        assert_eq!(
            result.warnings,
            vec![
                INVALID_SCOPE_URL.to_string(),
                INVALID_VALUE_TYPE.to_string(),
                INVALID_MANIFEST_ID.to_string()
            ]
        );
    }

    #[test]
    fn multiple_valid_apps() {
        let json = r#"{
       "https://foo.app/index": {},
       "https://foo.com": { "scope": "qwerty" },
       "https://foo.com/index": { "scope": "/app" },
       "https://foo.dev/index": { "scope": "/" },
       "https://zed.com/index": { "scope": "https://example.co.uk" }
      }"#;
        let result = parse_data(json).expect("valid JSON");
        assert!(result.warnings.is_empty());
        let origin = associate_origin_url();
        assert_eq!(
            result.apps,
            vec![
                app("https://foo.app/index", origin.clone(), false),
                app(
                    "https://foo.com",
                    parse_gurl(&format!("{ASSOCIATE_ORIGIN}/qwerty")),
                    false
                ),
                app(
                    "https://foo.com/index",
                    parse_gurl(&format!("{ASSOCIATE_ORIGIN}/app")),
                    false
                ),
                app("https://foo.dev/index", origin.clone(), false),
                app("https://zed.com/index", origin, false),
            ]
        );
    }

    #[test]
    fn ignore_invalid_and_validate_twos_apps() {
        let json = r#"{
       "https://foo.com/index": {},
       "invalid-app-url": {},
       "https://foo.dev": {}
      }"#;
        let result = parse_data(json).expect("valid JSON");
        assert_eq!(result.warnings, vec![INVALID_MANIFEST_ID.to_string()]);
        let origin = associate_origin_url();
        assert_eq!(
            result.apps,
            vec![
                app("https://foo.com/index", origin.clone(), false),
                app("https://foo.dev", origin, false),
            ]
        );
    }

    #[test]
    fn invalid_json_is_an_error_and_is_recorded() {
        let histograms = Histograms::default();
        let result = parse_web_app_origin_associations(
            &ChromiumExtensionsReader,
            &histograms,
            b"{",
            &associate_origin(),
        );
        assert!(result.is_err());
        assert_eq!(histograms.samples(PARSE_RESULT_HISTOGRAM), vec![2]);
    }

    #[test]
    fn json_that_is_not_an_object_is_recorded() {
        let histograms = Histograms::default();
        let result = parse_web_app_origin_associations(
            &ChromiumExtensionsReader,
            &histograms,
            b"[]",
            &associate_origin(),
        );
        assert_eq!(result, Err("No valid JSON object found.".to_string()));
        assert_eq!(histograms.samples(PARSE_RESULT_HISTOGRAM), vec![1]);
    }

    #[test]
    fn valid_object_is_recorded_as_succeeded() {
        let histograms = Histograms::default();
        let result = parse_web_app_origin_associations(
            &ChromiumExtensionsReader,
            &histograms,
            b"{}",
            &associate_origin(),
        );
        assert!(result.is_ok());
        assert_eq!(histograms.samples(PARSE_RESULT_HISTOGRAM), vec![0]);
    }
}
