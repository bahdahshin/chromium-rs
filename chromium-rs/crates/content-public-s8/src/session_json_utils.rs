// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_json_utils.{h,cc}`: parsing of
//! the JSON session specification of a device bound session.

use chromium_base::value::{Dict, List, Value};
use net_device_bound_sessions_s1::session_error::{ErrorType, SessionError};
use net_device_bound_sessions_s1::session_params::{
    Credential, Scope, SessionParams, Specification, SpecificationType, WellKnownParams,
};
use url_s2::gurl::GURL;

/// `base::JSONReader::ReadDict(json, JSON_PARSE_RFC, /*max_depth=*/5u)`: the
/// root must be a dictionary. Its nesting, the root included, may be at most
/// `max_depth - 1` levels deep.
fn read_dict(json: &str) -> Option<Dict> {
    const MAX_DEPTH: usize = 5;
    let value = Value::from_json(json)?;
    if container_depth(&value) >= MAX_DEPTH {
        return None;
    }
    match value {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// The number of nested lists and dictionaries of `value`, counting `value`
/// itself when it is one of them.
fn container_depth(value: &Value) -> usize {
    match value {
        Value::List(list) => 1 + list.iter().map(container_depth).max().unwrap_or(0),
        Value::Dict(dict) => 1 + dict.values().map(container_depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

fn find_string_with_default(dict: &Dict, key: &str, default_value: &str) -> String {
    find_string(dict, key).unwrap_or(default_value).to_owned()
}

fn parse_scope(scope_dict: &Dict) -> Result<Scope, Box<SessionError>> {
    let Some(include_site) = scope_dict.get("include_site").and_then(Value::as_bool) else {
        return Err(Box::new(SessionError::new(
            ErrorType::MissingScopeIncludeSite,
        )));
    };
    let mut scope = Scope {
        include_site,
        specifications: Vec::new(),
        origin: find_string(scope_dict, "origin").unwrap_or("").to_owned(),
    };

    let Some(specifications_list) = scope_dict
        .get("scope_specification")
        .and_then(Value::as_list)
    else {
        return Ok(scope);
    };
    for specification in specifications_list {
        let Some(specification_dict) = specification.as_dict() else {
            return Err(Box::new(SessionError::new(
                ErrorType::InvalidScopeSpecification,
            )));
        };
        let Some(rule_type_text) = find_string(specification_dict, "type") else {
            return Err(Box::new(SessionError::new(
                ErrorType::MissingScopeSpecificationType,
            )));
        };
        let domain = find_string_with_default(specification_dict, "domain", "*");
        if domain.is_empty() {
            return Err(Box::new(SessionError::new(
                ErrorType::EmptyScopeSpecificationDomain,
            )));
        }
        let path = find_string_with_default(specification_dict, "path", "/");
        if path.is_empty() {
            return Err(Box::new(SessionError::new(
                ErrorType::EmptyScopeSpecificationPath,
            )));
        }
        let kind = match rule_type_text {
            "include" => SpecificationType::Include,
            "exclude" => SpecificationType::Exclude,
            _ => {
                return Err(Box::new(SessionError::new(
                    ErrorType::InvalidScopeSpecificationType,
                )))
            }
        };
        scope
            .specifications
            .push(Specification { kind, domain, path });
    }
    Ok(scope)
}

fn parse_credentials(credentials_list: &List) -> Result<Vec<Credential>, Box<SessionError>> {
    let mut cookie_credentials = Vec::new();
    for json_credential in credentials_list {
        let Some(credential_dict) = json_credential.as_dict() else {
            return Err(Box::new(SessionError::new(
                ErrorType::InvalidCredentialsConfig,
            )));
        };
        if find_string(credential_dict, "type") != Some("cookie") {
            return Err(Box::new(SessionError::new(
                ErrorType::InvalidCredentialsType,
            )));
        }
        let name = match find_string(credential_dict, "name") {
            Some(name) if !name.is_empty() => name,
            _ => {
                return Err(Box::new(SessionError::new(
                    ErrorType::InvalidCredentialsEmptyName,
                )))
            }
        };
        let attributes = find_string_with_default(credential_dict, "attributes", "");
        cookie_credentials.push(Credential {
            name: name.to_owned(),
            attributes,
        });
    }
    Ok(cookie_credentials)
}

/// Parses the full JSON session instructions. Returns the session to create on
/// success. If the JSON contains `"continue": false`, the error is
/// `ErrorType::ServerRequestedTermination`. Any other failure is
/// `ErrorType::InvalidSessionConfig` or a more specific error type.
pub fn parse_session_instruction_json(
    fetcher_url: GURL,
    expected_session_id: Option<String>,
    response_json: &str,
) -> Result<SessionParams, Box<SessionError>> {
    let Some(root) = read_dict(response_json) else {
        return Err(Box::new(SessionError::new(ErrorType::InvalidConfigJson)));
    };

    let Some(session_id) = find_string(&root, "session_identifier").filter(|id| !id.is_empty())
    else {
        return Err(Box::new(SessionError::new(ErrorType::InvalidSessionId)));
    };
    if let Some(expected) = expected_session_id {
        if expected != session_id {
            return Err(Box::new(SessionError::new(ErrorType::MismatchedSessionId)));
        }
    }

    if root.get("continue").and_then(Value::as_bool) == Some(false) {
        return Err(Box::new(SessionError::new(
            ErrorType::ServerRequestedTermination,
        )));
    }

    let Some(scope_dict) = root.get("scope").and_then(Value::as_dict) else {
        return Err(Box::new(SessionError::new(ErrorType::MissingScope)));
    };
    let scope = parse_scope(scope_dict)?;

    let refresh_url = find_string(&root, "refresh_url").unwrap_or("").to_owned();

    let mut credentials = Vec::new();
    if let Some(credentials_list) = root.get("credentials").and_then(Value::as_list) {
        credentials = parse_credentials(credentials_list)?;
    }
    if credentials.is_empty() {
        return Err(Box::new(SessionError::new(ErrorType::NoCredentials)));
    }

    let mut allowed_refresh_initiators = Vec::new();
    if let Some(initiator_list) = root
        .get("allowed_refresh_initiators")
        .and_then(Value::as_list)
    {
        for initiator in initiator_list {
            let Some(initiator) = initiator.as_str() else {
                return Err(Box::new(SessionError::new(
                    ErrorType::RefreshInitiatorNotString,
                )));
            };
            allowed_refresh_initiators.push(initiator.to_owned());
        }
    }

    Ok(SessionParams {
        session_id: session_id.to_owned(),
        fetcher_url,
        refresh_url,
        scope,
        credentials,
        allowed_refresh_initiators,
        ..Default::default()
    })
}

/// Parses the `.well-known` JSON of a device bound session. `None` if the JSON
/// is not valid, or a member has the wrong type.
pub fn parse_well_known_json(response_json: &str) -> Option<WellKnownParams> {
    let root = read_dict(response_json)?;
    let mut params = WellKnownParams::default();

    if let Some(registering_origins) = root.get("registering_origins") {
        let list = registering_origins.as_list()?;
        let strings = string_list(list)?;
        params.registering_origins = Some(strings);
    }

    if let Some(relying_origins) = root.get("relying_origins") {
        let list = relying_origins.as_list()?;
        let strings = string_list(list)?;
        params.relying_origins = Some(strings);
    }

    if let Some(provider_origin) = root.get("provider_origin") {
        params.provider_origin = Some(provider_origin.as_str()?.to_owned());
    }

    Some(params)
}

/// Every item of `list` as a string. `None` if an item is not a string.
fn string_list(list: &List) -> Option<Vec<String>> {
    list.iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}
