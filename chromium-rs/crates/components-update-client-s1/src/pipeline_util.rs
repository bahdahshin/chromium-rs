// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/pipeline_util.h` and `pipeline_util.cc`.

use chromium_base::value::{Dict, Value};

use crate::protocol_definition::protocol_request::{EVENT_RESULT_ERROR, EVENT_RESULT_SUCCESS};
use crate::update_client_errors::{CategorizedError, ErrorCategory};

/// `MakeSimpleOperationEvent(const CategorizedError&, int)`.
pub fn make_simple_operation_event(error: &CategorizedError, operation_type: i32) -> Dict {
    let mut event = Dict::new();
    event.insert("eventtype".to_owned(), Value::Int(operation_type));
    let is_none = error.category == ErrorCategory::None;
    event.insert(
        "eventresult".to_owned(),
        Value::Int(if is_none {
            EVENT_RESULT_SUCCESS
        } else {
            EVENT_RESULT_ERROR
        }),
    );
    if !is_none {
        event.insert("errorcat".to_owned(), Value::Int(error.category as i32));
    }
    if error.code != 0 {
        event.insert("errorcode".to_owned(), Value::Int(error.code));
    }
    if error.extra != 0 {
        event.insert("extracode1".to_owned(), Value::Int(error.extra));
    }
    event
}

/// `MakeSimpleOperationEvent(base::expected<base::FilePath, CategorizedError>,
/// int)`. A success is an error with category `None`. The value is not used.
pub fn make_simple_operation_event_from_result<T>(
    result: Result<T, CategorizedError>,
    operation_type: i32,
) -> Dict {
    let error = match result {
        Ok(_) => CategorizedError {
            category: ErrorCategory::None,
            code: 0,
            extra: 0,
        },
        Err(error) => error,
    };
    make_simple_operation_event(&error, operation_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_has_no_error_fields() {
        let event = make_simple_operation_event(&CategorizedError::default(), 3);
        assert_eq!(event.get("eventtype"), Some(&Value::Int(3)));
        assert_eq!(
            event.get("eventresult"),
            Some(&Value::Int(EVENT_RESULT_SUCCESS))
        );
        assert_eq!(event.len(), 2);
    }

    #[test]
    fn error_has_category_code_and_extra() {
        let error = CategorizedError {
            category: ErrorCategory::Download,
            code: -7,
            extra: 9,
        };
        let event = make_simple_operation_event(&error, 2);
        assert_eq!(
            event.get("eventresult"),
            Some(&Value::Int(EVENT_RESULT_ERROR))
        );
        assert_eq!(event.get("errorcat"), Some(&Value::Int(1)));
        assert_eq!(event.get("errorcode"), Some(&Value::Int(-7)));
        assert_eq!(event.get("extracode1"), Some(&Value::Int(9)));
    }

    #[test]
    fn ok_result_is_success() {
        let event = make_simple_operation_event_from_result::<()>(Ok(()), 14);
        assert_eq!(event.get("eventresult"), Some(&Value::Int(1)));
        assert!(!event.contains_key("errorcat"));
    }
}
