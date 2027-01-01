// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/actor/tool_result_data.h` and `.cc`.

use std::any::Any;

use chromium_base::value::Dict;
use chromium_mojom::components::actor::public::mojom::actor_types::ActionResultCode;

/// `actor::ToolResultImage`: an image returned by a tool. Both fields borrow
/// from the `ToolResultData` that returned them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolResultImage<'a> {
    /// Encoded image bytes.
    pub data: &'a [u8],
    /// MIME type of `data`.
    pub mime_type: &'a str,
}

/// `actor::ToolResultData`: the base of the data that a tool returns.
///
/// `As<T>()` of the C++ is `as_type` on `dyn ToolResultData`. It checks the
/// type, which the C++ `static_cast` does not.
pub trait ToolResultData: Any {
    /// `ToolResultData::ToDict`.
    fn to_dict(&self) -> Dict;

    /// `ToolResultData::GetImage`. The default has no image. The returned
    /// image points into this object and must not outlive it.
    fn get_image(&self) -> Option<ToolResultImage<'_>> {
        None
    }

    /// `ToolResultData::Clone`.
    fn clone_data(&self) -> Box<dyn ToolResultData>;

    /// The value as `Any`, for `as_type`.
    fn as_any(&self) -> &dyn Any;
}

impl dyn ToolResultData {
    /// `ToolResultData::As<T>()`: the value as `T`, or `None` when it is of
    /// another type.
    pub fn as_type<T: ToolResultData>(&self) -> Option<&T> {
        self.as_any().downcast_ref::<T>()
    }
}

/// `actor::ToolError`: the error of a failed tool execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError {
    /// Error code.
    pub code: ActionResultCode,
    /// Error message. An empty message is stored as `None`.
    pub message: Option<String>,
}

impl ToolError {
    /// `ToolError::ToolError(code, message)`.
    pub fn new(code: ActionResultCode, message: Option<String>) -> Self {
        let message = message.filter(|message| !message.is_empty());
        Self { code, message }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Plain;

    impl ToolResultData for Plain {
        fn to_dict(&self) -> Dict {
            Dict::new()
        }
        fn clone_data(&self) -> Box<dyn ToolResultData> {
            Box::new(self.clone())
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[derive(Clone)]
    struct WithImage(Vec<u8>);

    impl ToolResultData for WithImage {
        fn to_dict(&self) -> Dict {
            Dict::new()
        }
        fn get_image(&self) -> Option<ToolResultImage<'_>> {
            Some(ToolResultImage {
                data: &self.0,
                mime_type: "image/png",
            })
        }
        fn clone_data(&self) -> Box<dyn ToolResultData> {
            Box::new(self.clone())
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn default_has_no_image() {
        let data: Box<dyn ToolResultData> = Box::new(Plain);
        assert_eq!(None, data.get_image());
    }

    #[test]
    fn image_points_into_the_data() {
        let data = WithImage(vec![1, 2, 3]);
        let image = data.get_image().expect("image");
        assert_eq!(&[1u8, 2, 3][..], image.data);
        assert_eq!("image/png", image.mime_type);
    }

    #[test]
    fn as_type_checks_the_type() {
        let data: Box<dyn ToolResultData> = Box::new(WithImage(vec![7]));
        assert!(data.as_type::<WithImage>().is_some());
        assert!(data.as_type::<Plain>().is_none());
    }

    #[test]
    fn clone_keeps_the_value() {
        let data: Box<dyn ToolResultData> = Box::new(WithImage(vec![9, 8]));
        let cloned = data.clone_data();
        let image = cloned.get_image();
        assert_eq!(Some(&[9u8, 8][..]), image.map(|image| image.data));
    }

    #[test]
    fn tool_error_drops_an_empty_message() {
        let error = ToolError::new(ActionResultCode::kOk, Some(String::new()));
        assert_eq!(None, error.message);
        let error = ToolError::new(ActionResultCode::kOk, Some("x".to_owned()));
        assert_eq!(Some("x"), error.message.as_deref());
        let error = ToolError::new(ActionResultCode::kOk, None);
        assert_eq!(None, error.message);
    }
}
