// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/register_bound_session_payload.h` and `.cc`.

use chromium_base::value::{Dict, List, Value};

/// `RegisterBoundSessionPayload::ParserError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParserError {
    RequiredFieldMissing,
    RequiredCredentialFieldMissing,
    RequiredScopeFieldMissing,
    MalformedRefreshInitiator,
    MalformedSessionScopeSpecification,
    InvalidScopeType,
    InvalidCredentialType,
}

/// `RegisterBoundSessionPayload::Scope::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScopeType {
    #[default]
    Exclude,
    Include,
}

/// `RegisterBoundSessionPayload::Scope`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    pub domain: String,
    pub path: String,
    pub r#type: ScopeType,
}

/// `RegisterBoundSessionPayload::SessionScope`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionScope {
    pub origin: String,
    pub include_site: bool,
    pub specifications: Vec<Scope>,
}

/// `RegisterBoundSessionPayload::Credential`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Credential {
    pub name: String,
    pub r#type: String,
    pub scope: Scope,
    pub attributes: String,
}

/// `RegisterBoundSessionPayload`: the payload of the bound session
/// registration response.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegisterBoundSessionPayload {
    pub session_id: String,
    pub refresh_url: String,
    pub scope: SessionScope,
    pub credentials: Vec<Credential>,
    pub allowed_refresh_initiators: Vec<String>,
    /// `true` if the payload was parsed for the DBSC standard format, `false`
    /// for the DBSC prototype format.
    pub parsed_for_dbsc_standard: bool,
}

/// `base::DictValue::FindString`: the string under `key`, if it is one.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `base::DictValue::FindBool`.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `base::DictValue::FindDict`.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// `base::DictValue::FindList`.
fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    dict.get(key).and_then(Value::as_list)
}

fn parse_scope_type(scope_type: &str) -> Result<ScopeType, ParserError> {
    match scope_type {
        "exclude" => Ok(ScopeType::Exclude),
        "include" => Ok(ScopeType::Include),
        _ => Err(ParserError::InvalidScopeType),
    }
}

fn parse_session_scope_specification(dict: &Dict) -> Result<Scope, ParserError> {
    let scope_type = find_string(dict, "type").ok_or(ParserError::RequiredScopeFieldMissing)?;
    Ok(Scope {
        domain: find_string(dict, "domain").unwrap_or("*").to_string(),
        path: find_string(dict, "path").unwrap_or("/").to_string(),
        r#type: parse_scope_type(scope_type)?,
    })
}

fn parse_credential_scope(dict: &Dict) -> Result<Scope, ParserError> {
    let mut scope = Scope::default();
    match find_string(dict, "domain") {
        Some(domain) if !domain.is_empty() => scope.domain = domain.to_string(),
        _ => return Err(ParserError::RequiredScopeFieldMissing),
    }
    match find_string(dict, "path") {
        Some(path) if !path.is_empty() => scope.path = path.to_string(),
        _ => return Err(ParserError::RequiredScopeFieldMissing),
    }
    Ok(scope)
}

fn parse_credentials(
    credentials_list: &List,
    parse_for_dbsc_standard: bool,
) -> Result<Vec<Credential>, ParserError> {
    let mut credentials = Vec::new();
    for credential_val in credentials_list {
        let Some(credential_dict) = credential_val.as_dict() else {
            continue;
        };
        let mut credential = Credential::default();
        match find_string(credential_dict, "name") {
            Some(name) if !name.is_empty() => credential.name = name.to_string(),
            _ => return Err(ParserError::RequiredCredentialFieldMissing),
        }
        if parse_for_dbsc_standard {
            if let Some(attributes) = find_string(credential_dict, "attributes") {
                credential.attributes = attributes.to_string();
            }
            let credential_type = find_string(credential_dict, "type")
                .ok_or(ParserError::RequiredCredentialFieldMissing)?;
            if credential_type != "cookie" {
                return Err(ParserError::InvalidCredentialType);
            }
            credential.r#type = credential_type.to_string();
        } else {
            let scope = find_dict(credential_dict, "scope")
                .ok_or(ParserError::RequiredCredentialFieldMissing)?;
            credential.scope = parse_credential_scope(scope)?;
        }
        credentials.push(credential);
    }
    Ok(credentials)
}

fn parse_allowed_refresh_initiators(list: &List) -> Result<Vec<String>, ParserError> {
    let mut allowed_refresh_initiators = Vec::new();
    for value in list {
        let initiator = value
            .as_str()
            .ok_or(ParserError::MalformedRefreshInitiator)?;
        allowed_refresh_initiators.push(initiator.to_string());
    }
    Ok(allowed_refresh_initiators)
}

fn parse_session_scope(dict: &Dict) -> Result<SessionScope, ParserError> {
    let mut scope = SessionScope::default();
    if let Some(origin) = find_string(dict, "origin") {
        scope.origin = origin.to_string();
    }
    if let Some(include_site) = find_bool(dict, "include_site") {
        scope.include_site = include_site;
    }
    let Some(specifications) = find_list(dict, "scope_specification") else {
        return Ok(scope);
    };
    for specification_val in specifications {
        let specification_dict = specification_val
            .as_dict()
            .ok_or(ParserError::MalformedSessionScopeSpecification)?;
        scope
            .specifications
            .push(parse_session_scope_specification(specification_dict)?);
    }
    Ok(scope)
}

impl RegisterBoundSessionPayload {
    /// `RegisterBoundSessionPayload::ParseFromJson`. Returns an error if any
    /// of the required fields are missing.
    ///
    /// `parse_for_dbsc_standard` selects the DBSC standard session format if
    /// `true`, and the DBSC prototype format if `false`.
    pub fn parse_from_json(
        dict: &Dict,
        parse_for_dbsc_standard: bool,
    ) -> Result<Self, ParserError> {
        let mut payload = Self {
            parsed_for_dbsc_standard: parse_for_dbsc_standard,
            ..Self::default()
        };

        match find_string(dict, "session_identifier") {
            Some(session_id) if !session_id.is_empty() => {
                payload.session_id = session_id.to_string();
            }
            _ => return Err(ParserError::RequiredFieldMissing),
        }
        match find_string(dict, "refresh_url") {
            Some(refresh_url) if !refresh_url.is_empty() => {
                payload.refresh_url = refresh_url.to_string();
            }
            _ => return Err(ParserError::RequiredFieldMissing),
        }
        let credentials_list = match find_list(dict, "credentials") {
            Some(list) if !list.is_empty() => list,
            _ => return Err(ParserError::RequiredFieldMissing),
        };
        payload.credentials = parse_credentials(credentials_list, parse_for_dbsc_standard)?;

        if parse_for_dbsc_standard {
            let scope = find_dict(dict, "scope").ok_or(ParserError::RequiredFieldMissing)?;
            payload.scope = parse_session_scope(scope)?;

            if let Some(list) = find_list(dict, "allowed_refresh_initiators") {
                payload.allowed_refresh_initiators = parse_allowed_refresh_initiators(list)?;
            }
        }

        Ok(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;

    /// `base::test::ParseJsonDict`, which allows trailing commas.
    fn parse_json_dict(text: &str) -> Dict {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::default()
        };
        match Value::from_json_with(text, options) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    fn parse(json: &str, standard: bool) -> Result<RegisterBoundSessionPayload, ParserError> {
        RegisterBoundSessionPayload::parse_from_json(&parse_json_dict(json), standard)
    }

    fn scope(domain: &str, path: &str) -> Scope {
        Scope {
            domain: domain.to_string(),
            path: path.to_string(),
            r#type: ScopeType::Exclude,
        }
    }

    const COOKIE_SCOPE_CREDENTIAL: &str = r#"
        {
          "type": "cookie",
          "name": "__Secure-1PSIDTS",
          "scope": {
            "domain": ".youtube.com",
            "path": "/"
          }
        }"#;

    #[test]
    fn parse_from_json_success() {
        let json = format!(
            r#"
            {{
              "session_identifier": "id",
              "credentials": [
                {COOKIE_SCOPE_CREDENTIAL},
                {{
                  "type": "cookie",
                  "name": "__Secure-3PSIDTS",
                  "scope": {{
                    "domain": ".youtube.com",
                    "path": "/"
                  }}
                }}
              ],
              "refresh_url": "/RotateBoundCookies"
            }}
          "#
        );
        let payload = parse(&json, false).expect("parse");
        assert!(!payload.parsed_for_dbsc_standard);
        assert_eq!(payload.session_id, "id");
        assert_eq!(payload.refresh_url, "/RotateBoundCookies");
        assert_eq!(payload.credentials.len(), 2);
        let mut names: Vec<&str> = payload
            .credentials
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["__Secure-1PSIDTS", "__Secure-3PSIDTS"]);
        for credential in &payload.credentials {
            assert_eq!(credential.scope, scope(".youtube.com", "/"));
        }
    }

    #[test]
    fn parse_from_json_missing_session_id() {
        let json = format!(
            r#"
            {{
              "credentials": [{COOKIE_SCOPE_CREDENTIAL}],
              "refresh_url": "/RotateBoundCookies"
            }}
          "#
        );
        assert_eq!(parse(&json, false), Err(ParserError::RequiredFieldMissing));
    }

    #[test]
    fn parse_from_json_missing_refresh_url() {
        let json = format!(
            r#"
            {{
              "session_identifier": "id",
              "credentials": [{COOKIE_SCOPE_CREDENTIAL}]
            }}
          "#
        );
        assert_eq!(parse(&json, false), Err(ParserError::RequiredFieldMissing));
    }

    #[test]
    fn parse_from_json_missing_credentials() {
        let json = r#"
            {
              "session_identifier": "id",
              "refresh_url": "/RotateBoundCookies"
            }
          "#;
        assert_eq!(parse(json, false), Err(ParserError::RequiredFieldMissing));
    }

    #[test]
    fn parse_from_json_missing_credential_name() {
        let json = r#"
            {
              "session_identifier": "id",
              "credentials": [
                {
                  "type": "cookie",
                  "scope": {
                    "domain": ".youtube.com",
                    "path": "/"
                  }
                }
              ],
              "refresh_url": "/RotateBoundCookies"
            }
          "#;
        assert_eq!(
            parse(json, false),
            Err(ParserError::RequiredCredentialFieldMissing)
        );
    }

    #[test]
    fn parse_from_json_missing_credential_type() {
        let json = r#"
            {
              "session_identifier": "id",
              "credentials": [
                {
                  "name": "__Secure-1PSIDTS",
                  "scope": {
                    "domain": ".youtube.com",
                    "path": "/"
                  }
                }
              ],
              "refresh_url": "/RotateBoundCookies"
            }
          "#;
        let payload = parse(json, false).expect("parse");
        assert_eq!(payload.session_id, "id");
        assert_eq!(payload.refresh_url, "/RotateBoundCookies");
        assert_eq!(payload.credentials.len(), 1);
        assert_eq!(payload.credentials[0].name, "__Secure-1PSIDTS");
        assert_eq!(payload.credentials[0].scope, scope(".youtube.com", "/"));
    }

    #[test]
    fn parse_from_json_missing_credential_scope() {
        let json = r#"
            {
              "session_identifier": "id",
              "credentials": [
                {
                  "type": "cookie",
                  "name": "__Secure-1PSIDTS"
                }
              ],
              "refresh_url": "/RotateBoundCookies"
            }
          "#;
        assert_eq!(
            parse(json, false),
            Err(ParserError::RequiredCredentialFieldMissing)
        );
    }

    #[test]
    fn parse_from_json_missing_credential_scope_domain() {
        let json = r#"
            {
              "session_identifier": "id",
              "credentials": [
                {
                  "type": "cookie",
                  "name": "__Secure-1PSIDTS",
                  "scope": {
                    "path": "/"
                  }
                }
              ],
              "refresh_url": "/RotateBoundCookies"
            }
          "#;
        assert_eq!(
            parse(json, false),
            Err(ParserError::RequiredScopeFieldMissing)
        );
    }

    #[test]
    fn parse_from_json_missing_credential_scope_path() {
        let json = r#"
            {
              "session_identifier": "id",
              "credentials": [
                {
                  "type": "cookie",
                  "name": "__Secure-1PSIDTS",
                  "scope": {
                    "domain": ".youtube.com",
                  }
                }
              ],
              "refresh_url": "/RotateBoundCookies"
            }
          "#;
        assert_eq!(
            parse(json, false),
            Err(ParserError::RequiredScopeFieldMissing)
        );
    }

    const STANDARD_SCOPE: &str = r#"
        "scope": {
          "origin": "https://a.test",
          "include_site": true,
          "scope_specification" : [
            {
              "type": "include",
              "domain": "trusted.a.test",
              "path": "/only_trusted_path"
            }
          ]
        }"#;

    const STANDARD_CREDENTIAL: &str = r#"
        "credentials": [{
          "type": "cookie",
          "name": "auth_cookie",
          "attributes": "Domain=a.test; Path=/; Secure; SameSite=None"
        }]"#;

    fn standard_json(scope: &str, credentials: &str, extra: &str) -> String {
        format!(
            r#"
            {{
              "session_identifier": "session_id",
              "refresh_url": "/refresh_url",
              {scope},
              {credentials}{extra}
            }}
          "#
        )
    }

    #[test]
    fn parse_from_json_standard_format_success() {
        let json = standard_json(
            STANDARD_SCOPE,
            STANDARD_CREDENTIAL,
            r#",
              "allowed_refresh_initiators": ["https://a.test"]"#,
        );
        let payload = parse(&json, true).expect("parse");
        assert!(payload.parsed_for_dbsc_standard);
        assert_eq!(payload.session_id, "session_id");
        assert_eq!(payload.refresh_url, "/refresh_url");
        assert_eq!(payload.scope.origin, "https://a.test");
        assert!(payload.scope.include_site);
        assert_eq!(
            payload.scope.specifications,
            [Scope {
                domain: "trusted.a.test".to_string(),
                path: "/only_trusted_path".to_string(),
                r#type: ScopeType::Include,
            }]
        );
        assert_eq!(payload.credentials.len(), 1);
        assert_eq!(payload.credentials[0].name, "auth_cookie");
        assert_eq!(payload.credentials[0].r#type, "cookie");
        assert_eq!(
            payload.credentials[0].attributes,
            "Domain=a.test; Path=/; Secure; SameSite=None"
        );
        assert_eq!(payload.allowed_refresh_initiators, ["https://a.test"]);
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_origin_missing() {
        let scope = r#"
            "scope": {
              "include_site": true,
              "scope_specification" : [
                {
                  "type": "include",
                  "domain": "trusted.a.test",
                  "path": "/only_trusted_path"
                }
              ]
            }"#;
        let payload = parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true).expect("parse");
        assert_eq!(payload.scope.origin, "");
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_specification_missing() {
        let scope = r#"
            "scope": {
              "origin": "https://a.test",
              "include_site": true
            }"#;
        let payload = parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true).expect("parse");
        assert!(payload.scope.specifications.is_empty());
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_specification_domain_missing() {
        let scope = r#"
            "scope": {
              "origin": "https://a.test",
              "include_site": true,
              "scope_specification" : [
                {
                  "type": "include",
                  "path": "/only_trusted_path"
                }
              ]
            }"#;
        let payload = parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true).expect("parse");
        assert_eq!(payload.scope.specifications.len(), 1);
        assert_eq!(payload.scope.specifications[0].domain, "*");
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_specification_path_missing() {
        let scope = r#"
            "scope": {
              "origin": "https://a.test",
              "include_site": true,
              "scope_specification" : [
                {
                  "type": "include",
                  "domain": "trusted.a.test"
                }
              ]
            }"#;
        let payload = parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true).expect("parse");
        assert_eq!(payload.scope.specifications.len(), 1);
        assert_eq!(payload.scope.specifications[0].path, "/");
    }

    #[test]
    fn parse_from_json_standard_format_success_session_scope_include_site_missing() {
        let scope = r#"
            "scope": {
              "origin": "https://a.test",
              "scope_specification" : [
                {
                  "type": "include",
                  "domain": "trusted.a.test",
                  "path": "/only_trusted_path"
                }
              ]
            }"#;
        let payload = parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true).expect("parse");
        assert!(!payload.scope.include_site);
    }

    #[test]
    fn parse_from_json_standard_format_success_credential_attributes_missing() {
        let credentials = r#"
            "credentials": [{
              "type": "cookie",
              "name": "auth_cookie"
            }]"#;
        let payload = parse(&standard_json(STANDARD_SCOPE, credentials, ""), true).expect("parse");
        assert_eq!(payload.credentials.len(), 1);
        assert_eq!(payload.credentials[0].attributes, "");
    }

    #[test]
    fn parse_from_json_standard_format_success_refresh_initiators_missing() {
        let payload = parse(
            &standard_json(STANDARD_SCOPE, STANDARD_CREDENTIAL, ""),
            true,
        )
        .expect("parse");
        assert!(payload.allowed_refresh_initiators.is_empty());
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_missing() {
        let json = r#"
            {
              "session_identifier": "session_id",
              "refresh_url": "/refresh_url",
              "credentials": [{
                "type": "cookie",
                "name": "auth_cookie",
                "attributes": "Domain=a.test; Path=/; Secure; SameSite=None"
              }]
            }
          "#;
        assert_eq!(parse(json, true), Err(ParserError::RequiredFieldMissing));
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_malformed() {
        let scope = r#"
            "scope": {
              "origin": "https://a.test",
              "include_site": true,
              "scope_specification" : ["malformed"]
            }"#;
        assert_eq!(
            parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true),
            Err(ParserError::MalformedSessionScopeSpecification)
        );
    }

    #[test]
    fn parse_from_json_standard_format_session_scope_specification_invalid_type() {
        let scope = r#"
            "scope": {
              "origin": "https://a.test",
              "include_site": true,
              "scope_specification" : [
                {
                  "type": "inv4lid",
                  "domain": "trusted.a.test",
                  "path": "/only_trusted_path"
                }
              ]
            }"#;
        assert_eq!(
            parse(&standard_json(scope, STANDARD_CREDENTIAL, ""), true),
            Err(ParserError::InvalidScopeType)
        );
    }

    #[test]
    fn parse_from_json_standard_format_credentials_missing() {
        let json = standard_json(STANDARD_SCOPE, "", "");
        assert_eq!(parse(&json, true), Err(ParserError::RequiredFieldMissing));
    }

    #[test]
    fn parse_from_json_standard_format_credential_type_missing() {
        let credentials = r#"
            "credentials": [{
              "name": "auth_cookie",
              "attributes": "Domain=a.test; Path=/; Secure; SameSite=None"
            }]"#;
        assert_eq!(
            parse(&standard_json(STANDARD_SCOPE, credentials, ""), true),
            Err(ParserError::RequiredCredentialFieldMissing)
        );
    }

    #[test]
    fn parse_from_json_standard_format_credential_type_invalid() {
        let credentials = r#"
            "credentials": [{
              "type": "invalid",
              "name": "auth_cookie",
              "attributes": "Domain=a.test; Path=/; Secure; SameSite=None"
            }]"#;
        assert_eq!(
            parse(&standard_json(STANDARD_SCOPE, credentials, ""), true),
            Err(ParserError::InvalidCredentialType)
        );
    }

    #[test]
    fn parse_from_json_standard_format_credential_name_missing() {
        let credentials = r#"
            "credentials": [{
              "type": "cookie",
              "attributes": "Domain=a.test; Path=/; Secure; SameSite=None"
            }]"#;
        assert_eq!(
            parse(&standard_json(STANDARD_SCOPE, credentials, ""), true),
            Err(ParserError::RequiredCredentialFieldMissing)
        );
    }

    #[test]
    fn parse_from_json_standard_format_refresh_initiators_malformed() {
        let json = standard_json(
            STANDARD_SCOPE,
            STANDARD_CREDENTIAL,
            r#",
              "allowed_refresh_initiators": [1]"#,
        );
        assert_eq!(
            parse(&json, true),
            Err(ParserError::MalformedRefreshInitiator)
        );
    }
}
