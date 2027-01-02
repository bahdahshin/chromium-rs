// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/tasks/tasks_api_url_generator_utils.h` and `.cc`.

use google_apis_gaia_s1::gaia_urls::get_gaia_urls_instance;
use net_base_s1::url_util::append_or_replace_query_parameter;
use url_s2::gurl::GURL;

use crate::url_deps::UrlDeps;

const FIELDS_PARAMETER_NAME: &str = "fields";
const MAX_RESULTS_PARAMETER_NAME: &str = "maxResults";
const PAGE_TOKEN_PARAMETER_NAME: &str = "pageToken";
const PREVIOUS_TASK_PARAMETER_NAME: &str = "previous";
const SHOW_ASSIGNED_PARAMETER_NAME: &str = "showAssigned";
const SHOW_COMPLETED_PARAMETER_NAME: &str = "showCompleted";
const TASK_LISTS_LIST_URL: &str = "tasks/v1/users/@me/lists";
const TASK_LISTS_LIST_REQUESTED_FIELDS: &str = "kind,items(id,title,updated),nextPageToken";
const TASKS_LIST_REQUESTED_FIELDS: &str =
    "kind,items(id,title,status,parent,position,due,links(type),notes,updated,\
     webViewLink),nextPageToken";
const TASKS_LIST_REQUESTED_FIELDS_WITH_ASSIGNMENT_INFO: &str =
    "kind,items(id,title,status,parent,position,due,links(type),notes,updated,\
     webViewLink,assignmentInfo(surfaceType)),nextPageToken";

/// The Tasks API origin, from the process `GaiaUrls`.
fn get_base_url() -> GURL {
    get_gaia_urls_instance(&UrlDeps)
        .tasks_api_origin_url()
        .clone()
}

/// `GetBaseUrl().Resolve(relative)`.
fn resolve_path(relative: &str) -> GURL {
    get_base_url().resolve(&UrlDeps, relative.as_bytes())
}

/// `tasks/v1/lists/$1/tasks`. The C++ `base::ReplaceStringPlaceholders` puts each
/// value in once, so the values are not read as placeholders.
fn tasks_list_path(task_list_id: &str) -> String {
    format!("tasks/v1/lists/{task_list_id}/tasks")
}

/// `GetListTaskListsUrl()`.
pub fn get_list_task_lists_url(max_results: Option<i32>, page_token: &str) -> GURL {
    let mut url = resolve_path(TASK_LISTS_LIST_URL);
    url = append_or_replace_query_parameter(
        &UrlDeps,
        &url,
        FIELDS_PARAMETER_NAME,
        Some(TASK_LISTS_LIST_REQUESTED_FIELDS),
    );
    if let Some(max_results) = max_results {
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            MAX_RESULTS_PARAMETER_NAME,
            Some(&max_results.to_string()),
        );
    }
    if !page_token.is_empty() {
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            PAGE_TOKEN_PARAMETER_NAME,
            Some(page_token),
        );
    }
    url
}

/// `GetListTasksUrl()`.
///
/// # Panics
///
/// Panics if `task_list_id` is empty, as the C++ `CHECK` does.
pub fn get_list_tasks_url(
    task_list_id: &str,
    include_completed: bool,
    include_assigned: bool,
    max_results: Option<i32>,
    page_token: &str,
) -> GURL {
    assert!(!task_list_id.is_empty());
    let mut url = resolve_path(&tasks_list_path(task_list_id));
    url = append_or_replace_query_parameter(
        &UrlDeps,
        &url,
        FIELDS_PARAMETER_NAME,
        Some(if include_assigned {
            TASKS_LIST_REQUESTED_FIELDS_WITH_ASSIGNMENT_INFO
        } else {
            TASKS_LIST_REQUESTED_FIELDS
        }),
    );
    if !include_completed {
        // The default is `true`.
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            SHOW_COMPLETED_PARAMETER_NAME,
            Some("false"),
        );
    }
    if include_assigned {
        // The default is `false`.
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            SHOW_ASSIGNED_PARAMETER_NAME,
            Some("true"),
        );
    }
    if let Some(max_results) = max_results {
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            MAX_RESULTS_PARAMETER_NAME,
            Some(&max_results.to_string()),
        );
    }
    if !page_token.is_empty() {
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            PAGE_TOKEN_PARAMETER_NAME,
            Some(page_token),
        );
    }
    url
}

/// `GetPatchTaskUrl()`.
///
/// # Panics
///
/// Panics if `task_list_id` or `task_id` is empty, as the C++ `CHECK`s do.
pub fn get_patch_task_url(task_list_id: &str, task_id: &str) -> GURL {
    assert!(!task_list_id.is_empty());
    assert!(!task_id.is_empty());
    resolve_path(&format!("tasks/v1/lists/{task_list_id}/tasks/{task_id}"))
}

/// `GetInsertTaskUrl()`.
///
/// # Panics
///
/// Panics if `task_list_id` is empty, as the C++ `CHECK` does.
pub fn get_insert_task_url(task_list_id: &str, previous_task_id: &str) -> GURL {
    assert!(!task_list_id.is_empty());
    let mut url = resolve_path(&tasks_list_path(task_list_id));
    if !previous_task_id.is_empty() {
        url = append_or_replace_query_parameter(
            &UrlDeps,
            &url,
            PREVIOUS_TASK_PARAMETER_NAME,
            Some(previous_task_id),
        );
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(url: &GURL) -> String {
        String::from_utf8_lossy(url.spec()).into_owned()
    }

    #[test]
    fn returns_list_task_lists_url() {
        assert_eq!(
            spec(&get_list_task_lists_url(None, "")),
            "https://tasks.googleapis.com/tasks/v1/users/@me/lists\
             ?fields=kind%2Citems(id%2Ctitle%2Cupdated)%2CnextPageToken"
        );
    }

    #[test]
    fn returns_list_task_lists_url_with_optional_args() {
        assert_eq!(
            spec(&get_list_task_lists_url(Some(100), "qwerty")),
            "https://tasks.googleapis.com/tasks/v1/users/@me/lists\
             ?fields=kind%2Citems(id%2Ctitle%2Cupdated)%2CnextPageToken\
             &maxResults=100\
             &pageToken=qwerty"
        );
    }

    #[test]
    fn returns_list_tasks_url() {
        assert_eq!(
            spec(&get_list_tasks_url("task-list-id", false, false, None, "")),
            "https://tasks.googleapis.com/tasks/v1/lists/task-list-id/tasks\
             ?fields=kind%2Citems(id%2Ctitle%2Cstatus%2Cparent%2Cposition\
             %2Cdue%2Clinks(type)%2Cnotes%2Cupdated%2CwebViewLink)%2CnextPageToken\
             &showCompleted=false"
        );
        assert_eq!(
            spec(&get_list_tasks_url("task-list-id", false, true, None, "")),
            "https://tasks.googleapis.com/tasks/v1/lists/task-list-id/tasks\
             ?fields=kind%2Citems(id%2Ctitle%2Cstatus%2Cparent%2Cposition\
             %2Cdue%2Clinks(type)%2Cnotes%2Cupdated%2CwebViewLink\
             %2CassignmentInfo(surfaceType))%2CnextPageToken\
             &showCompleted=false\
             &showAssigned=true"
        );
    }

    #[test]
    fn returns_list_tasks_url_with_optional_args() {
        assert_eq!(
            spec(&get_list_tasks_url(
                "task-list-id",
                true,
                false,
                Some(100),
                "qwerty"
            )),
            "https://tasks.googleapis.com/tasks/v1/lists/task-list-id/tasks\
             ?fields=kind%2Citems(id%2Ctitle%2Cstatus%2Cparent%2Cposition%\
             2Cdue%2Clinks(type)%2Cnotes%2Cupdated%2CwebViewLink)%2CnextPageToken\
             &maxResults=100\
             &pageToken=qwerty"
        );
    }

    #[test]
    fn returns_patch_task_url() {
        assert_eq!(
            spec(&get_patch_task_url("task-list-id", "task-id")),
            "https://tasks.googleapis.com/tasks/v1/lists/task-list-id/tasks/task-id"
        );
    }

    #[test]
    fn returns_insert_task_url() {
        assert_eq!(
            spec(&get_insert_task_url("task-list-id", "")),
            "https://tasks.googleapis.com/tasks/v1/lists/task-list-id/tasks"
        );
    }

    #[test]
    fn returns_insert_task_url_with_optional_args() {
        assert_eq!(
            spec(&get_insert_task_url("task-list-id", "previous-task-id")),
            "https://tasks.googleapis.com/tasks/v1/lists/task-list-id/tasks\
             ?previous=previous-task-id"
        );
    }
}
