// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/api/tasks/tasks_types.{h,cc}`.
//!
//! The fields that are `const` in C++ are plain fields here: Rust has no
//! constant field, and nothing in this file changes them after construction.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `ash::api::TaskList`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskList {
    /// Task list identifier.
    pub id: String,
    /// Title of the task list.
    pub title: String,
    /// Last modification time of the task list.
    pub updated: Time,
}

impl TaskList {
    /// `TaskList(id, title, updated)`.
    pub fn new(id: &str, title: &str, updated: Time) -> Self {
        Self {
            id: id.to_owned(),
            title: title.to_owned(),
            updated,
        }
    }
}

/// `ash::api::Task::OriginSurfaceType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OriginSurfaceType {
    /// The task is created via regular Tasks UI (app, web).
    #[default]
    Regular,
    /// The task is created and assigned from a document.
    Document,
    /// The task is created and assigned from a Chat Space.
    Space,
    /// The task is created and assigned from an unknown surface.
    Unknown,
}

/// `ash::api::Task`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Task identifier.
    pub id: String,
    /// Title of the task.
    pub title: String,
    /// Optional due date of the task.
    pub due: Option<Time>,
    /// Whether the task is completed (has "status" equal to "completed" on the
    /// API side).
    pub completed: bool,
    /// Whether the task has subtasks in it.
    pub has_subtasks: bool,
    /// Whether the task has an attached email link.
    pub has_email_link: bool,
    /// Whether the task has additional notes.
    pub has_notes: bool,
    /// When the task was last updated.
    pub updated: Time,
    /// Absolute link to the task in the Google Tasks Web UI.
    pub web_view_link: GURL,
    /// The type of surface the task originates from.
    pub origin_surface_type: OriginSurfaceType,
}

impl Task {
    /// `Task(id, title, due, completed, has_subtasks, has_email_link,
    /// has_notes, updated, web_view_link, origin_surface_type)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        title: &str,
        due: Option<Time>,
        completed: bool,
        has_subtasks: bool,
        has_email_link: bool,
        has_notes: bool,
        updated: Time,
        web_view_link: GURL,
        origin_surface_type: OriginSurfaceType,
    ) -> Self {
        Self {
            id: id.to_owned(),
            title: title.to_owned(),
            due,
            completed,
            has_subtasks,
            has_email_link,
            has_notes,
            updated,
            web_view_link,
            origin_surface_type,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    #[test]
    fn task_list_keeps_its_fields() {
        let updated = Time::UNIX_EPOCH + TimeDelta::from_secs(5);
        let list = TaskList::new("list-id", "My tasks", updated);
        assert_eq!("list-id", list.id);
        assert_eq!("My tasks", list.title);
        assert_eq!(updated, list.updated);
    }

    #[test]
    fn task_keeps_its_fields_and_the_surface_type() {
        let due = Time::UNIX_EPOCH + TimeDelta::from_secs(60);
        let updated = Time::UNIX_EPOCH + TimeDelta::from_secs(120);
        let task = Task::new(
            "task-id",
            "Write report",
            Some(due),
            true,
            false,
            true,
            false,
            updated,
            GURL::default(),
            OriginSurfaceType::Space,
        );
        assert_eq!("task-id", task.id);
        assert_eq!("Write report", task.title);
        assert_eq!(Some(due), task.due);
        assert!(task.completed);
        assert!(!task.has_subtasks);
        assert!(task.has_email_link);
        assert!(!task.has_notes);
        assert_eq!(updated, task.updated);
        assert_eq!(OriginSurfaceType::Space, task.origin_surface_type);
    }

    #[test]
    fn origin_surface_defaults_to_regular() {
        assert_eq!(OriginSurfaceType::Regular, OriginSurfaceType::default());
    }

    #[test]
    fn task_without_due_date() {
        let task = Task::new(
            "id",
            "",
            None,
            false,
            false,
            false,
            false,
            Time::default(),
            GURL::default(),
            OriginSurfaceType::Unknown,
        );
        assert_eq!(None, task.due);
        assert_eq!(OriginSurfaceType::Unknown, task.origin_surface_type);
    }
}
