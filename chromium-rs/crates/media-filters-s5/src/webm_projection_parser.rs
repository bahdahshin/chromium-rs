// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_projection_parser.h` and `.cc`.

use media_base_s2::video_spatial_format::VideoProjectionType;
use media_base_s2::video_transformation::VideoTransformation;
use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s6::media_log::MediaLog;
use webm_parser::constants::{
    ID_PROJECTION, ID_PROJECTION_POSE_ROLL, ID_PROJECTION_POSE_YAW, ID_PROJECTION_PRIVATE,
    ID_PROJECTION_TYPE, PROJECTION_TYPE_CUBEMAP, PROJECTION_TYPE_EQUIRECTANGULAR,
    PROJECTION_TYPE_MESH, PROJECTION_TYPE_RECTANGULAR,
};
use webm_parser::parser::WebMParserClient;

/// Returns true if `val` is in the closed range [`min`, `max`]. NaN is not.
fn is_valid_angle(val: f64, min: f64, max: f64) -> bool {
    val >= min && val <= max
}

/// Values for "ProjectionType" are spec'd here:
/// <https://www.matroska.org/technical/elements.html#ProjectionType>
fn is_valid_projection_type(projection_type_code: i64) -> bool {
    let projection_type_min = PROJECTION_TYPE_RECTANGULAR;
    let projection_type_max = PROJECTION_TYPE_MESH;
    projection_type_code >= projection_type_min && projection_type_code <= projection_type_max
}

/// Writes `message` at the error level if there is a log.
fn log_error(media_log: Option<&MediaLog>, message: String) {
    if let Some(media_log) = media_log {
        media_log.add_message(MediaLogMessageLevel::Error, message);
    }
}

/// Parser for WebM Projection element.
#[derive(Default)]
pub struct WebMProjectionParser {
    media_log: Option<MediaLog>,
    projection_type: Option<i64>,
    projection_private: Vec<u8>,
    /// Value must be in [-180, 180].
    pose_yaw: Option<f64>,
    /// Value must be in [-180, 180].
    pose_roll: Option<f64>,

    // Derived fields, used to store calculated projection type and
    // transformation.
    video_projection_type: VideoProjectionType,
    video_transformation: VideoTransformation,
}

impl WebMProjectionParser {
    /// Creates a parser that logs to a clone of `media_log`, made with
    /// `MediaLog::CloneSafely`.
    pub fn new(media_log: Option<&MediaLog>) -> Self {
        let mut parser = Self {
            media_log: MediaLog::clone_safely(media_log),
            ..Self::default()
        };
        parser.reset();
        parser
    }

    /// Clears all the values that were parsed and the derived fields.
    pub fn reset(&mut self) {
        self.projection_type = None;
        self.projection_private.clear();
        self.pose_yaw = None;
        self.pose_roll = None;
        self.video_projection_type = VideoProjectionType::None;
        self.video_transformation = VideoTransformation::default();
    }

    /// Checks that the parsed values are complete and consistent with the
    /// projection type.
    pub fn validate(&self) -> bool {
        let media_log = self.media_log.as_ref();
        let Some(projection_type) = self.projection_type else {
            log_error(
                media_log,
                "Projection element is incomplete; ProjectionType required.".to_owned(),
            );
            return false;
        };

        // According to the EBML/Matroska specification, orientation angle
        // elements (ProjectionPoseYaw and ProjectionPoseRoll) are optional and
        // default to 0.0 degrees if omitted by the Muxer. Therefore, we do not
        // require them to be present during validation.
        match projection_type {
            PROJECTION_TYPE_RECTANGULAR => {
                if !self.projection_private.is_empty() {
                    log_error(
                        media_log,
                        "ProjectionPrivate must not be present when ProjectionType is \
                         Rectangular (0)."
                            .to_owned(),
                    );
                    return false;
                }
            }
            PROJECTION_TYPE_EQUIRECTANGULAR => {
                if self.projection_private.is_empty() {
                    log_error(
                        media_log,
                        "ProjectionPrivate element required when ProjectionType is \
                         Equirectangular (1)."
                            .to_owned(),
                    );
                    return false;
                }
                // 16 bytes for raw bounds, or 20 bytes if ISOBMFF FullBox header
                // is present.
                let size = self.projection_private.len();
                if size != 16 && size != 20 {
                    log_error(
                        media_log,
                        format!("ProjectionPrivate element has unexpected size: {size}"),
                    );
                    return false;
                }
            }
            PROJECTION_TYPE_CUBEMAP | PROJECTION_TYPE_MESH => {
                if self.projection_private.is_empty() {
                    log_error(
                        media_log,
                        "ProjectionPrivate element required when ProjectionType is \
                         Cubemap (2) or Mesh (3)."
                            .to_owned(),
                    );
                    return false;
                }
            }
            _ => return false,
        }
        true
    }

    /// Returns the transformation that was derived by the last list end.
    pub fn get_video_transformation(&self) -> VideoTransformation {
        self.video_transformation
    }

    /// Returns the projection type that was derived by the last list end.
    pub fn get_projection_type(&self) -> VideoProjectionType {
        self.video_projection_type
    }
}

impl WebMParserClient for WebMProjectionParser {
    fn on_uint(&mut self, id: u32, val: i64) -> bool {
        if id != ID_PROJECTION_TYPE {
            log_error(
                self.media_log.as_ref(),
                format!("Unexpected id in Projection: 0x{id:x}"),
            );
            return false;
        }

        if let Some(previous) = self.projection_type {
            log_error(
                self.media_log.as_ref(),
                // The C++ stream is in hex mode after `std::hex`, so the values
                // are printed in hex too.
                format!("Multiple values for id: 0x{id:x} specified ({previous:x} and {val:x})"),
            );
            return false;
        }

        if !is_valid_projection_type(val) {
            log_error(
                self.media_log.as_ref(),
                format!("Unexpected value for ProjectionType: 0x{val:x}"),
            );
            return false;
        }

        self.projection_type = Some(val);
        true
    }

    fn on_float(&mut self, id: u32, val: f64) -> bool {
        let (dst, is_valid) = match id {
            ID_PROJECTION_POSE_YAW => (
                &mut self.pose_yaw,
                // Valid range defined:
                // https://www.matroska.org/technical/elements.html#ProjectionPoseYaw
                is_valid_angle(val, -180.0, 180.0),
            ),
            ID_PROJECTION_POSE_ROLL => (
                &mut self.pose_roll,
                // Valid range defined:
                // https://www.matroska.org/technical/elements.html#ProjectionPoseRoll
                is_valid_angle(val, -180.0, 180.0),
            ),
            _ => {
                log_error(
                    self.media_log.as_ref(),
                    format!("Unexpected id in Projection: 0x{id:x}"),
                );
                return false;
            }
        };

        if let Some(previous) = *dst {
            log_error(
                self.media_log.as_ref(),
                format!("Multiple values for id: 0x{id:x} specified ({previous} and {val})"),
            );
            return false;
        }

        if !is_valid {
            log_error(
                self.media_log.as_ref(),
                format!("Value not within valid range. id: 0x{id:x} val:{val}"),
            );
            return false;
        }

        *dst = Some(val);
        true
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        if id != ID_PROJECTION_PRIVATE {
            log_error(
                self.media_log.as_ref(),
                format!("Unexpected id in Projection: 0x{id:x}"),
            );
            return false;
        }

        if !self.projection_private.is_empty() {
            log_error(
                self.media_log.as_ref(),
                format!("Multiple values for id: 0x{id:x} specified"),
            );
            return false;
        }

        self.projection_private = data.to_vec();
        true
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        if id != ID_PROJECTION {
            return true;
        }

        if !self.validate() {
            return false;
        }

        // `validate` has checked that the type is set.
        let Some(projection_type) = self.projection_type else {
            return false;
        };

        if projection_type == PROJECTION_TYPE_EQUIRECTANGULAR {
            // Skip 4 bytes of ISOBMFF FullBox header if present.
            let offset = if self.projection_private.len() == 20 {
                4
            } else {
                0
            };
            // `validate` has checked the size, so the 16 bytes of bounds are
            // there. A missing range gives no projection.
            let Some(bounds) = self.projection_private.get(offset..offset + 16) else {
                return false;
            };
            // Equirectangular projection bounds are 0.32 fixed-point values. A
            // 180-degree video has approx 25% (0x40000000) cropped from both the
            // left and right. We use an 18.75% (0x30000000) threshold to
            // distinguish 180-degree from slightly cropped 360-degree video.
            const EQUIRECT_180_THRESHOLD: u32 = 0x3000_0000;
            let (Some(left), Some(right)) = (bounds.get(8..12), bounds.get(12..16)) else {
                return false;
            };
            let bounds_left = u32::from_be_bytes([left[0], left[1], left[2], left[3]]);
            let bounds_right = u32::from_be_bytes([right[0], right[1], right[2], right[3]]);
            self.video_projection_type = if bounds_left >= EQUIRECT_180_THRESHOLD
                && bounds_right >= EQUIRECT_180_THRESHOLD
            {
                VideoProjectionType::Equirect180
            } else {
                VideoProjectionType::Equirect360
            };
        } else {
            self.video_projection_type = VideoProjectionType::None;
        }

        let yaw = self.pose_yaw.unwrap_or(0.0);
        let roll = self.pose_roll.unwrap_or(0.0);
        // `on_float` has checked the range, so these hold.
        assert!(yaw >= -180.0);
        assert!(yaw <= 180.0);

        const YAW_MIRROR_THRESHOLD: f64 = 1.0;
        self.video_transformation =
            VideoTransformation::from_angle(roll, (yaw.abs() - 180.0).abs() < YAW_MIRROR_THRESHOLD);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use media_base_s4::media_log_record::MediaLogRecord;
    use media_base_s6::media_log::MediaLogBackend;
    use std::sync::{Arc, Mutex};
    use webm_parser::constants::{ID_PRIMARY_B_CHROMATICITY_X, ID_PROJECTION_POSE_YAW};

    /// The error messages that a test's log received.
    type Messages = Arc<Mutex<Vec<String>>>;

    /// A backend that keeps the text of each error message.
    struct RecordingBackend(Messages);

    impl MediaLogBackend for RecordingBackend {
        fn add_log_record_locked(&mut self, record: MediaLogRecord) {
            if let Some(Value::String(text)) = record.params.get("error") {
                if let Ok(mut messages) = self.0.lock() {
                    messages.push(text.clone());
                }
            }
        }
    }

    /// Returns a parser, its messages, and the root log. The clone that the
    /// parser holds stops working when the root log is dropped, so the root is
    /// returned to the test.
    fn make_parser() -> (WebMProjectionParser, Messages, MediaLog) {
        let messages = Messages::default();
        let log = MediaLog::with_backend(Box::new(RecordingBackend(messages.clone())));
        (WebMProjectionParser::new(Some(&log)), messages, log)
    }

    /// Returns the messages logged so far, and clears them.
    fn take_messages(messages: &Messages) -> Vec<String> {
        messages
            .lock()
            .map(|mut messages| std::mem::take(&mut *messages))
            .unwrap_or_default()
    }

    /// Checks that exactly one error was logged, and that it contains `text`.
    fn expect_one_error(messages: &Messages, text: &str) {
        let logged = take_messages(messages);
        assert_eq!(logged.len(), 1, "logged: {logged:?}");
        assert!(logged[0].contains(text), "logged: {logged:?}");
    }

    fn expect_no_error(messages: &Messages) {
        let logged = take_messages(messages);
        assert!(logged.is_empty(), "logged: {logged:?}");
    }

    const EQUIRECT_PRIVATE_DATA: [u8; 16] = [
        0x00, 0x00, 0x00, 0x00, // top
        0x00, 0x00, 0x00, 0x00, // bottom
        0x00, 0x00, 0x00, 0x00, // left
        0x00, 0x00, 0x00, 0x00, // right
    ];

    const EQUIRECT180_PRIVATE_DATA: [u8; 16] = [
        0x00, 0x00, 0x00, 0x00, // top
        0x00, 0x00, 0x00, 0x00, // bottom
        0x30, 0x00, 0x00, 0x00, // left
        0x30, 0x00, 0x00, 0x00, // right
    ];

    #[test]
    fn unexpected_int() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_uint(ID_PRIMARY_B_CHROMATICITY_X, 1));
        expect_one_error(&messages, "Unexpected id in Projection: 0x");
    }

    #[test]
    fn unexpected_float() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_float(ID_PRIMARY_B_CHROMATICITY_X, 0.0));
        expect_one_error(&messages, "Unexpected id in Projection: 0x");
    }

    #[test]
    fn invalid_projection_type() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_uint(ID_PROJECTION_TYPE, 4));
        expect_one_error(&messages, "Unexpected value for ProjectionType: 0x");
    }

    #[test]
    fn multiple_projection_type() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        expect_no_error(&messages);
        assert!(!parser.on_uint(ID_PROJECTION_TYPE, 1));
        expect_one_error(&messages, "Multiple values for id: 0x7671");
    }

    #[test]
    fn invalid_projection_yaw() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_float(ID_PROJECTION_POSE_YAW, 181.0));
        expect_one_error(&messages, "Value not within valid range. id: 0x7673 val:");
    }

    #[test]
    fn invalid_projection_roll() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_float(ID_PROJECTION_POSE_ROLL, 181.0));
        expect_one_error(&messages, "Value not within valid range. id: 0x7675 val:");
    }

    #[test]
    fn multiple_projection_yaw() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 180.0));
        expect_no_error(&messages);
        assert!(!parser.on_float(ID_PROJECTION_POSE_YAW, 180.0));
        expect_one_error(&messages, "Multiple values for id: 0x7673");
    }

    #[test]
    fn multiple_projection_roll() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 180.0));
        expect_no_error(&messages);
        assert!(!parser.on_float(ID_PROJECTION_POSE_ROLL, 180.0));
        expect_one_error(&messages, "Multiple values for id: 0x7675");
    }

    #[test]
    fn missing_projection_type() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_list_end(ID_PROJECTION));
        expect_one_error(
            &messages,
            "Projection element is incomplete; ProjectionType required.",
        );
    }

    #[test]
    fn partial_projection_pose() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 90.0));
        assert!(parser.on_list_end(ID_PROJECTION));
        expect_no_error(&messages);

        assert_eq!(
            parser.get_projection_type(),
            VideoProjectionType::Equirect360
        );
        let transform = parser.get_video_transformation();
        assert_eq!(
            transform.rotation,
            media_base_s2::video_transformation::VideoRotation::Rotate0
        );
        assert!(!transform.mirrored);
    }

    #[test]
    fn projection_private_unexpected_id() {
        let (mut parser, messages, _log) = make_parser();
        assert!(!parser.on_binary(ID_PRIMARY_B_CHROMATICITY_X, &[0]));
        expect_one_error(&messages, "Unexpected id in Projection: 0x");
    }

    #[test]
    fn projection_private_rectangular() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 0));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
        expect_no_error(&messages);

        assert!(!parser.on_list_end(ID_PROJECTION));
        expect_one_error(
            &messages,
            "ProjectionPrivate must not be present when ProjectionType is Rectangular (0).",
        );
        assert_eq!(parser.get_projection_type(), VideoProjectionType::None);
    }

    #[test]
    fn projection_private_invalid_size() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        // Left bounds are incomplete.
        let data = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &data));
        expect_no_error(&messages);

        assert!(!parser.on_list_end(ID_PROJECTION));
        expect_one_error(&messages, "ProjectionPrivate element has unexpected size:");
    }

    #[test]
    fn multiple_projection_private() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
        expect_no_error(&messages);
        assert!(!parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
        expect_one_error(&messages, "Multiple values for id: 0x7672");
    }

    /// Parses an equirectangular projection with yaw 0 and roll 0 and the given
    /// private data, and returns the derived projection type.
    fn equirect_type(private: &[u8]) -> VideoProjectionType {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, private));
        assert!(parser.on_list_end(ID_PROJECTION));
        expect_no_error(&messages);
        parser.get_projection_type()
    }

    #[test]
    fn projection_private_equirect360() {
        assert_eq!(
            equirect_type(&EQUIRECT_PRIVATE_DATA),
            VideoProjectionType::Equirect360
        );
    }

    #[test]
    fn projection_private_equirect180() {
        assert_eq!(
            equirect_type(&EQUIRECT180_PRIVATE_DATA),
            VideoProjectionType::Equirect180
        );
    }

    #[test]
    fn projection_private_before_projection_type() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        assert!(parser.on_list_end(ID_PROJECTION));
        expect_no_error(&messages);
        assert_eq!(
            parser.get_projection_type(),
            VideoProjectionType::Equirect360
        );
    }

    #[test]
    fn projection_type_before_projection_private() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        assert!(parser.on_list_end(ID_PROJECTION));
        expect_no_error(&messages);
        assert_eq!(
            parser.get_projection_type(),
            VideoProjectionType::Equirect360
        );
    }

    #[test]
    fn projection_private180_before_projection_type() {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT180_PRIVATE_DATA));
        assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        assert!(parser.on_list_end(ID_PROJECTION));
        expect_no_error(&messages);
        assert_eq!(
            parser.get_projection_type(),
            VideoProjectionType::Equirect180
        );
    }

    /// Parses a projection of `projection_type` without private data, and
    /// checks the one error that the end of the list logs.
    fn missing_private_data(projection_type: i64, text: &str) {
        let (mut parser, messages, _log) = make_parser();
        assert!(parser.on_uint(ID_PROJECTION_TYPE, projection_type));
        assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
        assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
        assert!(!parser.on_list_end(ID_PROJECTION));
        expect_one_error(&messages, text);
    }

    #[test]
    fn projection_private_missing_equirect() {
        missing_private_data(
            1,
            "ProjectionPrivate element required when ProjectionType is Equirectangular (1).",
        );
    }

    #[test]
    fn projection_private_missing_cubemap() {
        missing_private_data(
            2,
            "ProjectionPrivate element required when ProjectionType is Cubemap (2) or Mesh (3).",
        );
    }

    #[test]
    fn projection_private_missing_mesh() {
        missing_private_data(
            3,
            "ProjectionPrivate element required when ProjectionType is Cubemap (2) or Mesh (3).",
        );
    }
}
