// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/protocol_parser_json.h` and `.cc`.

use chromium_base::value::{Dict, Value};

use crate::protocol_definition::protocol_request::{PROTOCOL_MAX_INT, PROTOCOL_VERSION};
use crate::protocol_parser::{
    parse_error, App, Data, Operation, Pipeline, ProtocolParser, ProtocolParserImpl, Results,
};
use crate::version::Version;

fn get_value_string(node: &Dict, key: &str) -> String {
    node.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

fn parse_required(node: &Dict, key: &str) -> Result<String, String> {
    match node.get(key).and_then(Value::as_str) {
        Some(value) => Ok(value.to_owned()),
        None => Err(format!("Missing {key}")),
    }
}

fn parse_version(node: &Dict, key: &str) -> Result<Version, String> {
    let value = parse_required(node, key)?;
    let version = Version::parse(&value);
    if !version.is_valid() {
        return Err(format!("Invalid version: '{value}'."));
    }
    Ok(version)
}

fn parse_optional(node: &Dict, key: &str) -> Option<String> {
    node.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Reads a number, or returns `def` unless it is in `[0, 2^53)`. The value is
/// truncated towards zero.
fn parse_number_with_default(node: &Dict, key: &str, def: i64) -> i64 {
    match node.get(key).and_then(Value::as_double) {
        Some(val) if (0.0..PROTOCOL_MAX_INT as f64).contains(&val) => val as i64,
        _ => def,
    }
}

fn parse_with_default(node: &Dict, key: &str, def: &str) -> String {
    node.get(key)
        .and_then(Value::as_str)
        .map_or_else(|| def.to_owned(), str::to_owned)
}

/// `ParseWithDefault(node, outer_key, inner_key, def)`: reads `inner_key` from
/// the dictionary at `outer_key`.
fn parse_nested_with_default(node: &Dict, outer_key: &str, inner_key: &str, def: &str) -> String {
    match node.get(outer_key).and_then(Value::as_dict) {
        Some(outer) => parse_with_default(outer, inner_key, def),
        None => def.to_owned(),
    }
}

fn parse_operation(node_val: &Value) -> Result<Operation, String> {
    let node = node_val
        .as_dict()
        .ok_or_else(|| "'operation' contains a non-dictionary.".to_owned())?;
    let type_ = parse_required(node, "type")?;
    let mut op = Operation {
        type_,
        sha256_in: parse_nested_with_default(node, "in", "sha256", ""),
        sha256_out: parse_nested_with_default(node, "out", "sha256", ""),
        sha256_previous: parse_nested_with_default(node, "previous", "sha256", ""),
        path: parse_with_default(node, "path", ""),
        arguments: parse_with_default(node, "arguments", ""),
        size: parse_number_with_default(node, "size", 0),
        urls: Vec::new(),
    };
    if let Some(list) = node.get("urls").and_then(Value::as_list) {
        for url_node in list {
            let url_dict = url_node
                .as_dict()
                .ok_or_else(|| "url node is not a dict".to_owned())?;
            let url = parse_required(url_dict, "url")?;
            let gurl = url_parse_s1::gurl(&url);
            if !gurl.is_valid() {
                return Err("operation contains a malformed url".to_owned());
            }
            op.urls.push(gurl);
        }
    }
    Ok(op)
}

fn parse_pipeline(node_val: &Value) -> Result<Pipeline, String> {
    let node = node_val
        .as_dict()
        .ok_or_else(|| "'pipeline' contains a non-dictionary.".to_owned())?;
    let mut pipeline = Pipeline {
        pipeline_id: parse_with_default(node, "pipeline_id", ""),
        operations: Vec::new(),
    };
    if let Some(list) = node.get("operations").and_then(Value::as_list) {
        for operation_node in list {
            pipeline.operations.push(parse_operation(operation_node)?);
        }
    }
    Ok(pipeline)
}

fn parse_data(data_node_val: &Value, result: &mut App) {
    let Some(data_node) = data_node_val.as_dict() else {
        return;
    };
    result.data.push(Data {
        install_data_index: get_value_string(data_node, "index"),
        text: get_value_string(data_node, "#text"),
    });
}

/// Returns false with `error` set on failure. When the updatecheck status is
/// not `ok` or `noupdate`, `error` is set but the function returns true, as in
/// C++. The caller ignores `error` in that case.
fn parse_update_check(node_val: Option<&Value>, result: &mut App, error: &mut String) -> bool {
    let Some(node) = node_val.and_then(Value::as_dict) else {
        *error = "'updatecheck' node is missing or not a dictionary.".to_owned();
        return false;
    };

    for (key, value) in node {
        if let (true, Some(text)) = (key.starts_with('_'), value.as_str()) {
            result
                .custom_attributes
                .insert(key.clone(), text.to_owned());
        }
    }

    // `result.status` was set to the app status; it is overwritten here.
    match parse_required(node, "status") {
        Ok(status) => result.status = status,
        Err(message) => {
            *error = message;
            return false;
        }
    }

    if result.status == "noupdate" {
        return true;
    }

    if result.status == "ok" {
        match parse_version(node, "nextversion") {
            Ok(version) => result.nextversion = version,
            Err(message) => {
                *error = message;
                return false;
            }
        }

        if let Some(list) = node.get("pipelines").and_then(Value::as_list) {
            for pipeline_node in list {
                match parse_pipeline(pipeline_node) {
                    Ok(pipeline) => result.pipelines.push(pipeline),
                    Err(message) => {
                        *error = message;
                        return false;
                    }
                }
            }
        }
        return true;
    }

    // Return the updatecheck element status as a parsing error, which is not
    // reported as a failure.
    *error = result.status.clone();
    true
}

fn parse_app(node_value: &Value, result: &mut App, error: &mut String) -> bool {
    let Some(node) = node_value.as_dict() else {
        *error = "'app' is not a dictionary.".to_owned();
        return false;
    };

    result.cohort = parse_optional(node, "cohort");
    result.cohort_name = parse_optional(node, "cohortname");
    result.cohort_hint = parse_optional(node, "cohorthint");
    match parse_required(node, "appid") {
        Ok(app_id) => result.app_id = app_id,
        Err(message) => {
            *error = message;
            return false;
        }
    }
    match parse_required(node, "status") {
        Ok(status) => result.status = status,
        Err(message) => {
            *error = message;
            return false;
        }
    }

    if result.status == "ok" {
        if let Some(data_list) = node.get("data").and_then(Value::as_list) {
            for data in data_list {
                parse_data(data, result);
            }
        }
        return parse_update_check(node.get("updatecheck"), result, error);
    }

    true
}

/// `ProtocolParserJSON`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProtocolParserJson;

impl ProtocolParserImpl for ProtocolParserJson {
    fn do_parse(&self, response_json: &str, results: &mut Results, errors: &mut String) -> bool {
        if response_json.is_empty() {
            parse_error(errors, "Empty JSON.");
            return false;
        }

        // The JSON response has a prefix to prevent XSSI.
        let Some(body) = response_json.strip_prefix(")]}'") else {
            parse_error(errors, "Missing secure JSON prefix.");
            return false;
        };
        let Some(doc) = Value::from_json(body).and_then(|value| match value {
            Value::Dict(dict) => Some(dict),
            _ => None,
        }) else {
            parse_error(errors, "JSON read error.");
            return false;
        };
        let Some(response_node) = doc.get("response").and_then(Value::as_dict) else {
            parse_error(
                errors,
                "Missing 'response' element or 'response' is not a dictionary.",
            );
            return false;
        };
        let Some(protocol) = response_node.get("protocol").and_then(Value::as_str) else {
            parse_error(errors, "Missing/non-string protocol.");
            return false;
        };
        if protocol != PROTOCOL_VERSION {
            parse_error(
                errors,
                &format!("Incorrect protocol. (expected '{PROTOCOL_VERSION}', found '{protocol}')"),
            );
            return false;
        }

        if let Some(daystart_node) = response_node.get("daystart").and_then(Value::as_dict) {
            if let Some(elapsed_days) = daystart_node.get("elapsed_days").and_then(Value::as_int) {
                results.daystart_elapsed_days = elapsed_days;
            }
        }

        if let Some(app_list) = response_node.get("apps").and_then(Value::as_list) {
            for app in app_list {
                let mut result = App::default();
                let mut error = String::new();
                if parse_app(app, &mut result, &mut error) {
                    results.apps.push(result);
                } else {
                    parse_error(errors, &error);
                }
            }
        }

        true
    }
}

/// `ProtocolParserJSON::ParseJSON`: the results, or the error text.
pub fn parse_json(json: &str) -> Result<Results, String> {
    let mut parser = ProtocolParser::new(ProtocolParserJson);
    if parser.parse(json) {
        Ok(parser.results().clone())
    } else {
        Err(parser.errors().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON_VALID: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"pipeline_id": "pipe1",
            "operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_HASH: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [
              {"url": "http://example.com/extension_1_2_3_4.crx"}
             ],
             "out": {"sha256": "1234"}},
            {"type": "crx3",
             "in": {"sha256": "1234"}}]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_INVALID_SIZES: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines": [
           {"operations":[
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}],
              "size": 1234},
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}],
              "size": 9007199254740991},
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}],
              "size": -1234},
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}],
              "size": "-a"},
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}],
              "size": -123467890123456789},
             {"type": "download",
              "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}],
              "size": 123467890123456789}
          ]}]
         }
        }
       ]
      }}"##;
    const JSON_INVALID_MISSING_UPDATE_CHECK: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok"
        }
       ]
      }}"##;
    const JSON_INVALID_UPDATE_CHECK: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {
          "appid":"12345",
          "status":"ok",
          "updatecheck": []
        }
       ]
      }}"##;
    const JSON_MISSING_APP_ID: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_INVALID_CODEBASE: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "nonurl"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_MISSING_VERSION: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_INVALID_VERSION: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.a",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_WITH_DAYSTART: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "daystart":{"elapsed_days":456},
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_NO_UPDATE: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"noupdate"
         }
        }
       ]
      }}"##;
    const JSON_TWO_APPS_ONE_ERROR: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"aaaaaaaa",
         "status":"error-unknownApplication"
        },
        {"appid":"bbbbbbbb",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_TWO_APPS_SET_COHORT: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"aaaaaaaa",
         "cohort":"1:2q3/",
         "status":"ok",
         "updatecheck":{
          "status":"noupdate"
         }
        },
        {"appid":"bbbbbbbb",
         "cohort":"1:33z@0.33",
         "cohortname":"cname",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_UPDATE_CHECK_STATUS_OK_WITH_RUN_ACTION: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3"},
            {"type": "run",
             "path": "file.exe"}
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_APPS_STATUS_ERROR: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"aaaaaaaa", "status":"error-unknownApplication"},
        {"appid":"bbbbbbbb", "status":"restricted"},
        {"appid":"cccccccc", "status":"error-invalidAppId"},
        {"appid":"dddddddd", "status":"error-osnotsupported"},
        {"appid":"eeeeeeee", "status":"error-hwnotsupported"},
        {"appid":"ffffffff", "status":"error-hash"},
        {"appid":"gggggggg", "status":"error-unsupportedprotocol"},
        {"appid":"hhhhhhhh", "status":"error-internal"},
        {"appid":"iiiiiiii", "status":"foobar"}
       ]
      }}"##;
    const JSON_MANIFEST_RUN: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "data":[{
          "status":"ok",
          "name":"install",
          "index":"foobar_install_data_index",
          "#text":"sampledata"
         }],
         "updatecheck":{
          "status":"ok",
          "nextversion":"1.2.3.4",
          "pipelines":[
           {"operations":[
            {"type": "download",
             "urls": [{"url": "http://example.com/extension_1_2_3_4.crx"}]},
            {"type": "crx3",
             "path":"UpdaterSetup.exe",
             "arguments":"--arg1 --arg2"
            }
           ]}
          ]
         }
        }
       ]
      }}"##;
    const JSON_CUSTOM_ATTRIBUTES: &str = r##")]}'
      {"response":{
       "protocol":"4.0",
       "apps":[
        {"appid":"12345",
         "status":"ok",
         "updatecheck":{
           "_example1":"example_value1",
           "_example2":"example_value2",
           "_example_bad": {"value": "bad-non-string-value"},
           "_example_bad2": 15,
           "status":"noupdate"
         }
        }
       ]
      }}"##;

    use crate::version::Version;

    fn parser() -> ProtocolParser<ProtocolParserJson> {
        ProtocolParser::new(ProtocolParserJson)
    }

    #[test]
    fn parse() {
        let mut parser = parser();
        // Invalid input cases.
        assert!(!parser.parse(""));
        assert!(!parser.errors().is_empty());
        assert!(parser.parse(JSON_MISSING_APP_ID));
        assert!(parser.results().apps.is_empty());
        assert!(!parser.errors().is_empty());
        assert!(parser.parse(JSON_INVALID_CODEBASE));
        assert!(parser.results().apps.is_empty());
        assert!(!parser.errors().is_empty());
        assert!(parser.parse(JSON_MISSING_VERSION));
        assert!(parser.results().apps.is_empty());
        assert!(!parser.errors().is_empty());
        assert!(parser.parse(JSON_INVALID_VERSION));
        assert!(parser.results().apps.is_empty());
        assert!(!parser.errors().is_empty());
        assert!(parser.parse(JSON_INVALID_MISSING_UPDATE_CHECK));
        assert!(parser.results().apps.is_empty());
        assert!(!parser.errors().is_empty());
        assert!(parser.parse(JSON_INVALID_UPDATE_CHECK));
        assert!(parser.results().apps.is_empty());
        assert!(!parser.errors().is_empty());

        {
            // Valid input: all the parameters come out as expected.
            assert!(parser.parse(JSON_VALID), "{}", parser.errors());
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert_eq!(parser.results().apps.len(), 1);
            let first = &parser.results().apps[0];
            assert_eq!(first.status, "ok");
            assert_eq!(first.pipelines.len(), 1);
            assert_eq!(first.pipelines[0].pipeline_id, "pipe1");
            assert_eq!(first.pipelines[0].operations.len(), 2);
            assert_eq!(first.pipelines[0].operations[0].urls.len(), 1);
            assert_eq!(
                first.pipelines[0].operations[0].urls[0].spec(),
                url_parse_s1::gurl("http://example.com/extension_1_2_3_4.crx").spec()
            );
            assert_eq!(first.nextversion, Version::parse("1.2.3.4"));
        }
        {
            // A hash value.
            assert!(parser.parse(JSON_HASH));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert!(!parser.results().apps.is_empty());
            let first = &parser.results().apps[0];
            assert_eq!(first.pipelines[0].operations[0].sha256_out, "1234");
        }
        {
            // The package size: invalid and out of range values give 0.
            assert!(parser.parse(JSON_INVALID_SIZES), "{}", parser.errors());
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert!(!parser.results().apps.is_empty());
            let ops = &parser.results().apps[0].pipelines[0].operations;
            let sizes: Vec<i64> = ops.iter().map(|op| op.size).collect();
            assert_eq!(sizes, vec![1234, 9007199254740991, 0, 0, 0, 0, 0]);
        }
        {
            // A <daystart> element.
            assert!(parser.parse(JSON_WITH_DAYSTART));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert!(!parser.results().apps.is_empty());
            assert_eq!(parser.results().daystart_elapsed_days, 456);
        }
        {
            // A no-update response.
            assert!(parser.parse(JSON_NO_UPDATE), "{}", parser.errors());
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert!(!parser.results().apps.is_empty());
            let first = &parser.results().apps[0];
            assert_eq!(first.status, "noupdate");
            assert_eq!(first.app_id, "12345");
            assert!(!first.nextversion.is_valid());
        }
        {
            // One error and one success app.
            assert!(parser.parse(JSON_TWO_APPS_ONE_ERROR));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert_eq!(parser.results().apps.len(), 2);
            let first = &parser.results().apps[0];
            assert_eq!(first.app_id, "aaaaaaaa");
            assert_eq!(first.status, "error-unknownApplication");
            assert!(!first.nextversion.is_valid());
            let second = &parser.results().apps[1];
            assert_eq!(second.app_id, "bbbbbbbb");
            assert_eq!(second.status, "ok");
            assert_eq!(second.nextversion, Version::parse("1.2.3.4"));
        }
        {
            // Two apps that set the cohort info.
            assert!(parser.parse(JSON_TWO_APPS_SET_COHORT));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert_eq!(parser.results().apps.len(), 2);
            let first = &parser.results().apps[0];
            assert_eq!(first.app_id, "aaaaaaaa");
            assert_eq!(first.cohort.as_deref(), Some("1:2q3/"));
            assert_eq!(first.cohort_name, None);
            assert_eq!(first.cohort_hint, None);
            let second = &parser.results().apps[1];
            assert_eq!(second.app_id, "bbbbbbbb");
            assert_eq!(second.cohort.as_deref(), Some("1:33z@0.33"));
            assert_eq!(second.cohort_name.as_deref(), Some("cname"));
            assert_eq!(first.cohort_hint, None);
        }
        {
            assert!(parser.parse(JSON_UPDATE_CHECK_STATUS_OK_WITH_RUN_ACTION));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert!(!parser.results().apps.is_empty());
            let first = &parser.results().apps[0];
            assert_eq!(first.status, "ok");
            assert_eq!(first.app_id, "12345");
            assert_eq!(first.pipelines[0].operations[2].path, "file.exe");
        }
        {
            assert!(parser.parse(JSON_APPS_STATUS_ERROR));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            let apps = &parser.results().apps;
            assert_eq!(apps.len(), 9);
            let expected = [
                "error-unknownApplication",
                "restricted",
                "error-invalidAppId",
                "error-osnotsupported",
                "error-hwnotsupported",
                "error-hash",
                "error-unsupportedprotocol",
                "error-internal",
                "foobar",
            ];
            for (index, (result, expected_status)) in apps.iter().zip(expected).enumerate() {
                let letter = char::from(b'a' + index as u8);
                assert_eq!(result.app_id, letter.to_string().repeat(8));
                assert_eq!(result.status, expected_status);
                assert!(!result.nextversion.is_valid());
            }
        }
        {
            assert!(parser.parse(JSON_MANIFEST_RUN));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert_eq!(parser.results().apps.len(), 1);
            let result = &parser.results().apps[0];
            assert_eq!(result.pipelines[0].operations[1].path, "UpdaterSetup.exe");
            assert_eq!(result.pipelines[0].operations[1].arguments, "--arg1 --arg2");
            assert_eq!(result.data.len(), 1);
            assert_eq!(
                result.data[0].install_data_index,
                "foobar_install_data_index"
            );
            assert_eq!(result.data[0].text, "sampledata");
        }
    }

    #[test]
    fn parse_attrs() {
        let mut parser = parser();
        {
            // No custom attributes in JSON_MANIFEST_RUN.
            assert!(parser.parse(JSON_MANIFEST_RUN));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert_eq!(parser.results().apps.len(), 1);
            assert!(parser.results().apps[0].custom_attributes.is_empty());
        }
        {
            // Two custom attributes in JSON_CUSTOM_ATTRIBUTES.
            assert!(parser.parse(JSON_CUSTOM_ATTRIBUTES));
            assert!(parser.errors().is_empty(), "{}", parser.errors());
            assert_eq!(parser.results().apps.len(), 1);
            let attrs = &parser.results().apps[0].custom_attributes;
            assert_eq!(attrs.len(), 2);
            assert_eq!(
                attrs.get("_example1").map(String::as_str),
                Some("example_value1")
            );
            assert_eq!(
                attrs.get("_example2").map(String::as_str),
                Some("example_value2")
            );
        }
    }

    #[test]
    fn parse_json_returns_results_or_errors() {
        assert!(parse_json("").is_err());
        let results = parse_json(JSON_VALID).expect("valid");
        assert_eq!(results.apps.len(), 1);
    }
}
