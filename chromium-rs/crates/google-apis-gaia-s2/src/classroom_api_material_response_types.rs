// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/classroom/classroom_api_material_response_types.h`
//! and its `.cc`.
//!
//! `Material` is the shared type of a material attached to a course work
//! item. `Material::Type` is [`MaterialType`], and `Material::ConvertMaterial`
//! is [`Material::convert_material`].

use chromium_base::value::Value;

// JSON keys related to materials.
const API_RESPONSE_ITEM_TITLE_KEY: &str = "title";
const API_RESPONSE_MATERIAL_DRIVE_KEY: &str = "driveFile";
const API_RESPONSE_MATERIAL_YOUTUBE_VIDEO_KEY: &str = "youtubeVideo";
const API_RESPONSE_MATERIAL_LINK_KEY: &str = "link";
const API_RESPONSE_MATERIAL_FORM_KEY: &str = "form";
const API_RESPONSE_MATERIAL_GUIDED_LEARNING_KEY: &str = "guidedLearning";
const API_RESPONSE_MATERIAL_NOTEBOOK: &str = "notebook";

/// `Material::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MaterialType {
    SharedDriveFile,
    YoutubeVideo,
    Link,
    Form,
    #[default]
    Unknown,
    GuidedLearning,
    Notebook,
}

/// `google_apis::classroom::Material`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Material {
    title: String,
    material_type: MaterialType,
}

impl Material {
    /// `Material::Material()`: an empty title and an unknown type.
    pub fn new() -> Self {
        Self::default()
    }

    /// `title()`.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// `type()`.
    pub fn material_type(&self) -> MaterialType {
        self.material_type
    }

    /// `Material::ConvertMaterial(const base::Value*, Material*)`.
    ///
    /// Returns false when `input` is not a dictionary, or when a `driveFile`
    /// key has no nested `driveFile` dictionary. Then `output` is not changed.
    /// When no known key is present, the type becomes `Unknown` and the title
    /// is left as it was.
    pub fn convert_material(input: &Value, output: &mut Material) -> bool {
        let Some(dict) = input.as_dict() else {
            return false;
        };
        let find_dict = |key: &str| dict.get(key).and_then(Value::as_dict);

        let shared_drive_file = find_dict(API_RESPONSE_MATERIAL_DRIVE_KEY);
        let youtube_video = find_dict(API_RESPONSE_MATERIAL_YOUTUBE_VIDEO_KEY);
        let link = find_dict(API_RESPONSE_MATERIAL_LINK_KEY);
        let form = find_dict(API_RESPONSE_MATERIAL_FORM_KEY);
        let guided_learning = find_dict(API_RESPONSE_MATERIAL_GUIDED_LEARNING_KEY);
        let notebook = find_dict(API_RESPONSE_MATERIAL_NOTEBOOK);

        let mut content_dict = None;
        let mut content_type = MaterialType::Unknown;
        if let Some(shared_drive_file) = shared_drive_file {
            let Some(drive) = shared_drive_file
                .get(API_RESPONSE_MATERIAL_DRIVE_KEY)
                .and_then(Value::as_dict)
            else {
                // Shared drive file should contain a drive file.
                return false;
            };
            content_dict = Some(drive);
            content_type = MaterialType::SharedDriveFile;
        } else if let Some(youtube_video) = youtube_video {
            content_dict = Some(youtube_video);
            content_type = MaterialType::YoutubeVideo;
        } else if let Some(link) = link {
            content_dict = Some(link);
            content_type = MaterialType::Link;
        } else if let Some(form) = form {
            content_dict = Some(form);
            content_type = MaterialType::Form;
        } else if let Some(guided_learning) = guided_learning {
            content_dict = Some(guided_learning);
            content_type = MaterialType::GuidedLearning;
        } else if let Some(notebook) = notebook {
            content_dict = Some(notebook);
            content_type = MaterialType::Notebook;
        }

        let Some(content_dict) = content_dict else {
            output.material_type = MaterialType::Unknown;
            return true;
        };

        let title = content_dict
            .get(API_RESPONSE_ITEM_TITLE_KEY)
            .and_then(Value::as_str)
            .unwrap_or("");
        output.title = title.to_owned();
        output.material_type = content_type;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MaterialTestCase {
        test_name: &'static str,
        json: &'static str,
        expected_title: &'static str,
        expected_type: MaterialType,
    }

    fn parse(json: &str) -> Value {
        Value::from_json(json).expect("test JSON must parse")
    }

    #[test]
    fn converts_material_type() {
        let cases = [
            MaterialTestCase {
                test_name: "YoutubeVideo",
                json: r#"{"youtubeVideo": {"title": "Test Video"}}"#,
                expected_title: "Test Video",
                expected_type: MaterialType::YoutubeVideo,
            },
            MaterialTestCase {
                test_name: "DriveFile",
                json: r#"{"driveFile": {"driveFile": {"title": "Test Doc"}}}"#,
                expected_title: "Test Doc",
                expected_type: MaterialType::SharedDriveFile,
            },
            MaterialTestCase {
                test_name: "Link",
                json: r#"{"link": {"title": "Test Link"}}"#,
                expected_title: "Test Link",
                expected_type: MaterialType::Link,
            },
            MaterialTestCase {
                test_name: "Form",
                json: r#"{"form": {"title": "Test Form"}}"#,
                expected_title: "Test Form",
                expected_type: MaterialType::Form,
            },
            MaterialTestCase {
                test_name: "Unknown",
                json: r#"{"someNewApiField": {"title": "Future Feature"}}"#,
                expected_title: "",
                expected_type: MaterialType::Unknown,
            },
            MaterialTestCase {
                test_name: "GuidedLearning",
                json: r#"{"guidedLearning": {"title": "Test Guided Learning"}}"#,
                expected_title: "Test Guided Learning",
                expected_type: MaterialType::GuidedLearning,
            },
            MaterialTestCase {
                test_name: "Notebook",
                json: r#"{"notebook": {"title": "Test Notebook"}}"#,
                expected_title: "Test Notebook",
                expected_type: MaterialType::Notebook,
            },
        ];
        for case in cases {
            let mut material = Material::new();
            let raw_material = parse(case.json);
            let result = Material::convert_material(&raw_material, &mut material);
            assert!(result, "{}", case.test_name);
            assert_eq!(material.title(), case.expected_title, "{}", case.test_name);
            assert_eq!(
                material.material_type(),
                case.expected_type,
                "{}",
                case.test_name
            );
        }
    }

    #[test]
    fn fails_on_malformed_drive_file() {
        // A malformed driveFile (missing the nested driveFile object) causes a
        // parsing failure.
        let raw_material = parse(r#"{"driveFile": {"title": "This is incorrect"}}"#);
        let mut material = Material::new();
        assert!(!Material::convert_material(&raw_material, &mut material));
    }

    #[test]
    fn fails_on_a_value_that_is_not_a_dictionary() {
        let mut material = Material::new();
        assert!(!Material::convert_material(
            &Value::from("text"),
            &mut material
        ));
        assert!(!Material::convert_material(
            &Value::List(Vec::new()),
            &mut material
        ));
    }
}
