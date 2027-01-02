// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/glanceables/common/glanceables_view_id.h`: the ids of the glanceables
//! views, which tests find views by.

/// `ash::GlanceablesViewId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlanceablesViewId {
    #[default]
    DefaultIdZero,
    /// `GlanceablesListFooterView`.
    ListFooterTitleLabel,
    ListFooterSeeAllButton,
    /// `GlanceablesProgressBarView`.
    ProgressBar,
    /// `GlanceablesTimeManagementBubbleView`.
    TimeManagementBubbleHeaderView,
    TimeManagementBubbleHeaderIcon,
    TimeManagementBubbleComboBox,
    TimeManagementBubbleExpandButton,
    TimeManagementBubbleListContainer,
    TimeManagementBubbleListFooter,
    TimeManagementErrorMessageToast,
    /// `GlanceablesClassroomStudentView`.
    ClassroomBubbleEmptyListLabel,
    /// `GlanceablesTasksView`.
    TasksBubbleAddNewButton,
    /// `GlanceablesClassroomItemView`.
    ClassroomItemIcon,
    ClassroomItemCourseWorkTitleLabel,
    ClassroomItemCourseTitleLabel,
    ClassroomItemDueDateLabel,
    ClassroomItemDueTimeLabel,
    /// `GlanceablesTaskView`.
    TaskItemTitleLabel,
    TaskItemTitleTextField,
    TaskItemDueLabel,
    TaskItemEditInBrowserLabel,
    OriginSurfaceTypeIcon,
    AssignedTaskNotice,
    /// `GlanceablesContentsScrollView`.
    ContentsScrollView,
}
