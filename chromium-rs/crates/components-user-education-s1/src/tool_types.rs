// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ttc/app/public/tool_types.{h,cc}`.
//!
//! `ToolDefinition::Behavior` and `ToolDefinition::Verbalization` are top-level
//! enums here, because Rust cannot nest an enum in a struct of the same shape
//! without a module. They keep their C++ names.

use chromium_base::value::Dict;
use chromium_mojom::components::actor::public::mojom::actor_types::ActionResultCode;
use components_viz_s2::tool_declaration::ToolDeclaration;

/// `ToolDefinition::Behavior`: whether model execution blocks waiting for tool
/// results or continues asynchronously.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    /// Model execution blocks until tool execution completes and returns
    /// results.
    Blocking,
    /// Model execution continues without blocking on tool execution results.
    NonBlocking,
}

/// `ToolDefinition::Verbalization`: whether the model should speak or describe
/// its action while or after executing the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verbalization {
    /// Standard verbalization, where the model can speak or acknowledge tool
    /// actions.
    Standard,
    /// The tool executes without spoken verbalization from the model.
    SilentAction,
}

/// `ToolDefinition`: a tool registered with the model execution backend.
///
/// The C++ type is move-only with a `Clone()` method. Rust gives it `Clone`.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolDefinition {
    pub declaration: ToolDeclaration,
    pub behavior: Behavior,
    pub verbalization: Verbalization,
}

impl ToolDefinition {
    /// `ToolDefinition(declaration, behavior, verbalization)`.
    pub fn new(
        declaration: ToolDeclaration,
        behavior: Behavior,
        verbalization: Verbalization,
    ) -> Self {
        Self {
            declaration,
            behavior,
            verbalization,
        }
    }
}

/// `ToolRequest`: parameters for a tool call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolRequest {
    pub name: String,
    /// `base::DictValue arguments`.
    pub arguments: Dict,
    /// The server's identifier for this call. Used to correlate debug records.
    pub call_id: String,
}

/// `ToolError`: details of a failed tool call. At least one field is set.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolError {
    /// The actor error code, if the failure came from an actor tool. Never
    /// `kOk`.
    pub code: Option<ActionResultCode>,
    /// An English language description of the failure. If absent, `code` is
    /// set and callers describe the failure with it.
    pub message: Option<String>,
}

/// `VisualContent`: an image produced by a tool for the model to see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisualContent {
    /// Encoded image bytes.
    pub image_data: Vec<u8>,
    /// MIME type of `image_data`, such as `image/jpeg`.
    pub mime_type: String,
}

/// `ToolResponse`: the result of executing a tool, either a success with a
/// tool-specific result dict and an optional image, or a failure with an actor
/// error code and/or a message. Instances are created through the factories.
#[derive(Debug)]
pub struct ToolResponse {
    /// `std::variant<base::DictValue, ToolError>`.
    value: Result<Dict, ToolError>,
    visual_content: Option<VisualContent>,
}

impl ToolResponse {
    /// `ToolResponse(variant, visual_content)`. A failure must carry a code or
    /// a message.
    ///
    /// # Panics
    ///
    /// Panics if a failure has neither a code nor a message, as the `CHECK` in
    /// C++ does. The factories never create such a failure.
    fn new(value: Result<Dict, ToolError>, visual_content: Option<VisualContent>) -> Self {
        if let Err(error) = &value {
            assert!(
                error.code.is_some() || error.message.is_some(),
                "a tool failure needs a code or a message"
            );
        }
        Self {
            value,
            visual_content,
        }
    }

    /// `ToolResponse::Success(result)`. `result` may be empty.
    pub fn success(result: Dict) -> Self {
        Self::new(Ok(result), None)
    }

    /// `ToolResponse::Success(result, visual_content)`.
    ///
    /// # Panics
    ///
    /// Panics if the image data or the MIME type is empty, as the `CHECK`s in
    /// C++ do.
    pub fn success_with_visual_content(result: Dict, visual_content: VisualContent) -> Self {
        assert!(!visual_content.image_data.is_empty());
        assert!(!visual_content.mime_type.is_empty());
        Self::new(Ok(result), Some(visual_content))
    }

    /// `ToolResponse::Error(code, message)`. An empty `message` is treated as
    /// absent.
    ///
    /// # Panics
    ///
    /// Panics if `code` is `kOk`, as the `CHECK_NE` in C++ does.
    pub fn error_with_code(code: ActionResultCode, message: String) -> Self {
        assert!(code != ActionResultCode::kOk);
        let message = if message.is_empty() {
            None
        } else {
            Some(message)
        };
        Self::new(
            Err(ToolError {
                code: Some(code),
                message,
            }),
            None,
        )
    }

    /// `ToolResponse::Error(message)`: a failure that has no actor error code.
    ///
    /// # Panics
    ///
    /// Panics if `message` is empty, as the `CHECK` in C++ does.
    pub fn error_with_message(message: String) -> Self {
        assert!(!message.is_empty());
        Self::new(
            Err(ToolError {
                code: None,
                message: Some(message),
            }),
            None,
        )
    }

    /// `ToolResponse::Ok()`: whether the tool call succeeded.
    pub fn ok(&self) -> bool {
        self.value.is_ok()
    }

    /// `ToolResponse::GetResult()`.
    ///
    /// # Panics
    ///
    /// Panics if the call did not succeed, as the `CHECK(Ok())` in C++ does.
    pub fn get_result(&self) -> &Dict {
        match &self.value {
            Ok(result) => result,
            Err(_) => panic!("GetResult() called on a failed tool response"),
        }
    }

    /// `ToolResponse::TakeResult() &&`.
    ///
    /// # Panics
    ///
    /// Panics if the call did not succeed, as the `CHECK(Ok())` in C++ does.
    pub fn take_result(self) -> Dict {
        match self.value {
            Ok(result) => result,
            Err(_) => panic!("TakeResult() called on a failed tool response"),
        }
    }

    /// `ToolResponse::visual_content()`: the image for the model, if any. Never
    /// present for a failure.
    pub fn visual_content(&self) -> Option<&VisualContent> {
        self.visual_content.as_ref()
    }

    /// `ToolResponse::error()`: the details of the failure.
    ///
    /// # Panics
    ///
    /// Panics if the call succeeded, as the `CHECK(!Ok())` in C++ does.
    pub fn error(&self) -> &ToolError {
        match &self.value {
            Err(error) => error,
            Ok(_) => panic!("error() called on a successful tool response"),
        }
    }
}

/// `ToolResponseCallback`: receives the result of a tool call once.
pub type ToolResponseCallback = Box<dyn FnOnce(ToolResponse)>;

/// `PendingToolCall`: a tool call to run, with the callback that receives its
/// result.
pub struct PendingToolCall {
    pub request: ToolRequest,
    pub callback: ToolResponseCallback,
}

impl PendingToolCall {
    /// `PendingToolCall(request, callback)`.
    pub fn new(request: ToolRequest, callback: ToolResponseCallback) -> Self {
        Self { request, callback }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    fn dict_with(key: &str, value: &str) -> Dict {
        let mut dict = Dict::new();
        dict.insert(key.to_string(), Value::String(value.to_string()));
        dict
    }

    #[test]
    fn success_carries_the_result() {
        let response = ToolResponse::success(dict_with("url", "https://a.com/"));
        assert!(response.ok());
        assert_eq!(
            response.get_result().get("url"),
            Some(&Value::String("https://a.com/".to_string()))
        );
        assert!(response.visual_content().is_none());
        let taken = response.take_result();
        assert_eq!(taken.len(), 1);
    }

    #[test]
    fn success_can_be_empty() {
        let response = ToolResponse::success(Dict::new());
        assert!(response.ok());
        assert!(response.get_result().is_empty());
    }

    #[test]
    fn success_with_visual_content_keeps_the_bytes() {
        let visual = VisualContent {
            image_data: vec![0xff, 0xd8, 0xff, 0x00],
            mime_type: "image/jpeg".to_string(),
        };
        let response = ToolResponse::success_with_visual_content(Dict::new(), visual);
        assert!(response.ok());
        let content = response.visual_content();
        assert_eq!(
            content.map(|c| c.image_data.as_slice()),
            Some(&[0xff, 0xd8, 0xff, 0x00][..])
        );
        assert_eq!(content.map(|c| c.mime_type.as_str()), Some("image/jpeg"));
    }

    #[test]
    fn error_with_code_and_message() {
        let response =
            ToolResponse::error_with_code(ActionResultCode::kUrlBlocked, "blocked".to_string());
        assert!(!response.ok());
        let error = response.error();
        assert_eq!(error.code, Some(ActionResultCode::kUrlBlocked));
        assert_eq!(error.message.as_deref(), Some("blocked"));
        assert!(response.visual_content().is_none());
    }

    #[test]
    fn empty_message_is_absent() {
        let response = ToolResponse::error_with_code(ActionResultCode::kUrlBlocked, String::new());
        assert_eq!(response.error().message, None);
        assert_eq!(response.error().code, Some(ActionResultCode::kUrlBlocked));
    }

    #[test]
    fn error_with_message_has_no_code() {
        let response = ToolResponse::error_with_message("failed".to_string());
        assert!(!response.ok());
        assert_eq!(response.error().code, None);
        assert_eq!(response.error().message.as_deref(), Some("failed"));
    }

    #[test]
    #[should_panic]
    fn ok_code_is_rejected() {
        let _ = ToolResponse::error_with_code(ActionResultCode::kOk, String::new());
    }

    #[test]
    #[should_panic]
    fn empty_error_message_is_rejected() {
        let _ = ToolResponse::error_with_message(String::new());
    }

    #[test]
    #[should_panic]
    fn get_result_of_failure_panics() {
        let response = ToolResponse::error_with_message("x".to_string());
        let _ = response.get_result();
    }

    #[test]
    fn pending_call_holds_request_and_callback() {
        let request = ToolRequest {
            name: "navigate".to_string(),
            arguments: Dict::new(),
            call_id: "call-1".to_string(),
        };
        let call = PendingToolCall::new(request.clone(), Box::new(|_response| {}));
        assert_eq!(call.request, request);
        (call.callback)(ToolResponse::success(Dict::new()));
    }
}
