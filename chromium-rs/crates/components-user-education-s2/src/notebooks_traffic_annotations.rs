// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/notebooks/internal/notebooks_traffic_annotations.h` and
//! `.cc`. The annotation texts are the C++ ones, and they are kept as data.
//! The tag depends only on the unique id, as `net::DefineNetworkTrafficAnnotation`
//! does here.

use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// The unique id and the annotation text of one `DefineNetworkTrafficAnnotation`.
pub struct AnnotationSource {
    pub unique_id: &'static str,
    pub text: &'static str,
}

/// The annotation of `notebooks::GetCreateNotebookTrafficAnnotation()`.
pub const CREATE_NOTEBOOK: AnnotationSource = AnnotationSource {
    unique_id: "notebooks_service_create_notebook",
    text: r#"
      semantics {
        sender: "Notebooks Service Create Notebook"
        description:
          "Chrome feature that creates a notebook, which is a container for "
          "tab and user-uploaded sources providing functionality for users "
          "to make queries and generate artifacts based on those sources."
        trigger: "User upgrades tab group to notebook."
        data:
          "The OAuth token for the signed in account and the user-defined "
          "display name for the notebook."
        destination: GOOGLE_OWNED_SERVICE
        api_service_name: "labsnotebooklm.pa.googleapis.com"
        user_data {
          type: ACCESS_TOKEN
          type: USER_CONTENT
        }
        last_reviewed: "2026-07-15"
        internal {
          contacts {
            email: "chrome-ai-productivity-eng@google.com"
          }
          contacts {
            email: "woodchip@chromium.org"
          }
        }
      }
      policy {
        cookies_allowed: NO
        setting:
          "This feature can be disabled in Chrome settings by toggling off "
          "'History and tabs' under 'You and Google' > 'In your Google "
          "Account'."
        chrome_policy {
          SyncDisabled {
            SyncDisabled: true
          }
        }
        chrome_policy {
          SyncTypesListDisabled {
            SyncTypesListDisabled {
              entries: "tabs"
            }
          }
        }
        chrome_policy {
          GenAiDefaultSettings {
            GenAiDefaultSettings: 2
          }
        }
      }"#,
};

/// `notebooks::GetCreateNotebookTrafficAnnotation()`.
pub fn create_notebook_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new(CREATE_NOTEBOOK.unique_id),
        CREATE_NOTEBOOK.text,
    )
}

/// The annotation of `notebooks::GetCreateNotebookSourceTrafficAnnotation()`.
pub const CREATE_NOTEBOOK_SOURCE: AnnotationSource = AnnotationSource {
    unique_id: "notebooks_service_create_notebook_source",
    text: r#"
      semantics {
        sender: "Notebooks Service Create Notebook Source"
        description:
          "Chrome feature that adds a tab source to a notebook. A notebook is "
          "a container for tab and user-uploaded sources that provides "
          "functionality for users to make queries and generate artifacts "
          "based on said sources."
        trigger: "User opens a new tab inside an existing notebook."
        data:
          "The OAuth token for the signed in account, the tab identifier "
          "string, and the string identifier for the notebook to which the "
          "source is being added."
        destination: GOOGLE_OWNED_SERVICE
        api_service_name: "labsnotebooklm.pa.googleapis.com"
        user_data {
          type: ACCESS_TOKEN
          type: SENSITIVE_URL
        }
        last_reviewed: "2026-07-20"
        internal {
          contacts {
            email: "chrome-ai-productivity-eng@google.com"
          }
          contacts {
            email: "woodchip@chromium.org"
          }
        }
      }
      policy {
        cookies_allowed: NO
        setting:
          "This feature can be disabled in Chrome settings by toggling off "
          "'History and tabs' under 'You and Google' > 'In your Google "
          "Account'."
        chrome_policy {
          SyncDisabled {
            SyncDisabled: true
          }
        }
        chrome_policy {
          SyncTypesListDisabled {
            SyncTypesListDisabled {
              entries: "tabs"
            }
          }
        }
        chrome_policy {
          GenAiDefaultSettings {
            GenAiDefaultSettings: 2
          }
        }
      }"#,
};

/// `notebooks::GetCreateNotebookSourceTrafficAnnotation()`.
pub fn create_notebook_source_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new(CREATE_NOTEBOOK_SOURCE.unique_id),
        CREATE_NOTEBOOK_SOURCE.text,
    )
}

/// The annotation of `notebooks::GetListNotebooksForUserTrafficAnnotation()`.
pub const LIST_NOTEBOOKS_FOR_USER: AnnotationSource = AnnotationSource {
    unique_id: "notebooks_service_list_notebooks_for_user",
    text: r#"
      semantics {
        sender: "Notebooks Service List Notebooks for User"
        description:
          "Chrome feature that lists basic information, such as display name,"
          "about all the notebooks owned by the signed-in user. Notebooks are "
          "containers for tab and user-uploaded sources providing "
          "functionality for users to make queries and generate artifacts "
          "based on those sources."
        trigger:
          "User hovers over 'Notebooks' in the Chrome menu or over 'add tabs "
          "to Notebook' option on tab right-click menu, or opens Chrome left "
          "rail, and notebooks list is not already cached. "
        data:
          "The OAuth token for the signed in account."
        destination: GOOGLE_OWNED_SERVICE
        api_service_name: "labsnotebooklm.pa.googleapis.com"
        user_data {
          type: ACCESS_TOKEN
        }
        last_reviewed: "2026-07-29"
        internal {
          contacts {
            email: "chrome-ai-productivity-eng@google.com"
          }
          contacts {
            email: "woodchip@chromium.org"
          }
        }
      }
      policy {
        cookies_allowed: NO
        setting:
          "This feature can be disabled in Chrome settings by toggling off "
          "'History and tabs' under 'You and Google' > 'In your Google "
          "Account'."
        chrome_policy {
          SyncDisabled {
            SyncDisabled: true
          }
        }
        chrome_policy {
          SyncTypesListDisabled {
            SyncTypesListDisabled {
              entries: "tabs"
            }
          }
        }
        chrome_policy {
          GenAiDefaultSettings {
            GenAiDefaultSettings: 2
          }
        }
      }"#,
};

/// `notebooks::GetListNotebooksForUserTrafficAnnotation()`.
pub fn list_notebooks_for_user_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new(LIST_NOTEBOOKS_FOR_USER.unique_id),
        LIST_NOTEBOOKS_FOR_USER.text,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_log_s1::network_traffic_annotation::internal::compute_annotation_hash;

    #[test]
    fn each_tag_is_the_hash_of_its_unique_id() {
        assert_eq!(
            create_notebook_traffic_annotation().unique_id_hash_code,
            compute_annotation_hash("notebooks_service_create_notebook")
        );
        assert_eq!(
            create_notebook_source_traffic_annotation().unique_id_hash_code,
            compute_annotation_hash("notebooks_service_create_notebook_source")
        );
        assert_eq!(
            list_notebooks_for_user_traffic_annotation().unique_id_hash_code,
            compute_annotation_hash("notebooks_service_list_notebooks_for_user")
        );
    }

    #[test]
    fn the_annotations_have_their_own_text() {
        assert!(CREATE_NOTEBOOK
            .text
            .contains("sender: \"Notebooks Service Create Notebook\""));
        assert!(CREATE_NOTEBOOK_SOURCE.text.contains("SENSITIVE_URL"));
        assert!(LIST_NOTEBOOKS_FOR_USER
            .text
            .contains("last_reviewed: \"2026-07-29\""));
    }
}
