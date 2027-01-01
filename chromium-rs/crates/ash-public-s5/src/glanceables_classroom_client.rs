// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/glanceables/classroom/glanceables_classroom_client.h`: the client of
//! the Google Classroom assignments.

use ash_public_s4::glanceables_classroom_types::GlanceablesClassroomAssignment;

/// `ash::GlanceablesClassroomClient::IsRoleEnabledCallback`.
pub type IsRoleEnabledCallback = Box<dyn FnOnce(bool)>;

/// `ash::GlanceablesClassroomClient::GetAssignmentsCallback`. `success` tells
/// whether the assignments were refreshed; if not, they may be obsolete.
pub type GetAssignmentsCallback = Box<dyn FnOnce(bool, Vec<Box<GlanceablesClassroomAssignment>>)>;

/// `ash::GlanceablesClassroomClient`.
pub trait GlanceablesClassroomClient {
    /// Whether the Classroom integration is disabled by admin: the integration is
    /// not listed in the calendar integrations, the Classroom app is disabled by
    /// policy, or the Classroom web UI is blocked by policy.
    fn is_disabled_by_admin(&self) -> bool;

    /// Whether the user is enrolled in at least one course as a student.
    fn is_student_role_active(&self, callback: IsRoleEnabledCallback);

    /// Completed student assignments.
    fn get_completed_student_assignments(&self, callback: GetAssignmentsCallback);

    /// Student assignments with an approaching due date.
    fn get_student_assignments_with_approaching_due_date(&self, callback: GetAssignmentsCallback);

    /// Student assignments with a missed due date.
    fn get_student_assignments_with_missed_due_date(&self, callback: GetAssignmentsCallback);

    /// Student assignments without a due date.
    fn get_student_assignments_without_due_date(&self, callback: GetAssignmentsCallback);

    /// The glanceables bubble closed. The client may invalidate its cached data.
    fn on_glanceables_bubble_closed(&self);
}
