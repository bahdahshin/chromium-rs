// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/launchpad/mojom/launchpad_types_mojom_traits.{h,cc}`.
//!
//! The generated classes of `launchpad_types.mojom` are not in `chromium-mojom`.
//! The wire side is therefore a set of `*DataView` traits: each one is what the
//! generated code gives the `Read` functions, and each read returns `None`
//! where the C++ `Read*` call returns `false`. The getters of the `StructTraits`
//! and `UnionTraits` are functions that take the C++ value. Nested structs are
//! given as views, and the `Read` function of the type decodes them, as the
//! C++ does.

use chromium_base::strings::{is_string_utf8, trim_ascii_whitespace};
use chromium_base::time::Time;
use url_s2::gurl::GURL;

use crate::launchpad_task::{
    is_valid_task_id, is_valid_timestamp, ActionPayload, BrowserTaskAction, ChromeHistoryEntry,
    GmailReference, HumanAction, LaunchpadAction, LaunchpadTask, SourceReference, TaskFeedback,
    TaskStatus, TasksGenerationMetadata, ViewReferencesAction,
};

/// `launchpad::mojom::TaskStatus`, the generated enum of `launchpad_types.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojomTaskStatus {
    Active,
    Completed,
    Dismissed,
}

/// `launchpad::mojom::SourceReferenceDataView::Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceReferenceTag {
    Gmail,
    ChromeHistoryEntry,
}

/// `launchpad::mojom::ActionPayloadDataView::Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionPayloadTag {
    HumanAction,
    ViewReferencesAction,
    BrowserTaskAction,
}

/// `launchpad::mojom::GmailReferenceDataView`.
pub trait GmailReferenceDataView {
    fn read_message_url(&self) -> Option<GURL>;
    fn read_subject(&self) -> Option<String>;
}

/// `launchpad::mojom::ChromeHistoryEntryDataView`.
pub trait ChromeHistoryEntryDataView {
    fn read_url(&self) -> Option<GURL>;
    fn read_title(&self) -> Option<String>;
    fn read_visit_timestamp(&self) -> Option<Time>;
}

/// `launchpad::mojom::SourceReferenceDataView`.
pub trait SourceReferenceDataView {
    fn tag(&self) -> SourceReferenceTag;
    fn read_gmail(&self) -> Option<Box<dyn GmailReferenceDataView>>;
    fn read_chrome_history_entry(&self) -> Option<Box<dyn ChromeHistoryEntryDataView>>;
}

/// `launchpad::mojom::HumanActionDataView`.
pub trait HumanActionDataView {
    fn read_target_url(&self) -> Option<GURL>;
}

/// `launchpad::mojom::ViewReferencesActionDataView`.
pub trait ViewReferencesActionDataView {
    fn read_references(&self) -> Option<Vec<Box<dyn SourceReferenceDataView>>>;
}

/// `launchpad::mojom::BrowserTaskActionDataView`.
pub trait BrowserTaskActionDataView {
    fn read_target_url(&self) -> Option<GURL>;
    fn read_action_prompt(&self) -> Option<String>;
}

/// `launchpad::mojom::ActionPayloadDataView`.
pub trait ActionPayloadDataView {
    fn tag(&self) -> ActionPayloadTag;
    fn read_human_action(&self) -> Option<Box<dyn HumanActionDataView>>;
    fn read_view_references_action(&self) -> Option<Box<dyn ViewReferencesActionDataView>>;
    fn read_browser_task_action(&self) -> Option<Box<dyn BrowserTaskActionDataView>>;
}

/// `launchpad::mojom::LaunchpadActionDataView`.
pub trait LaunchpadActionDataView {
    fn read_label(&self) -> Option<String>;
    fn read_payload(&self) -> Option<Box<dyn ActionPayloadDataView>>;
}

/// `launchpad::mojom::LaunchpadTaskDataView`.
pub trait LaunchpadTaskDataView {
    fn read_id(&self) -> Option<String>;
    fn read_title(&self) -> Option<String>;
    fn read_description(&self) -> Option<String>;
    fn read_status(&self) -> Option<MojomTaskStatus>;
    fn score(&self) -> f32;
    fn read_source_references(&self) -> Option<Vec<Box<dyn SourceReferenceDataView>>>;
    fn read_actions(&self) -> Option<Vec<Box<dyn LaunchpadActionDataView>>>;
    fn read_deadline_label(&self) -> Option<String>;
}

/// `launchpad::mojom::TasksGenerationMetadataDataView`.
pub trait TasksGenerationMetadataDataView {
    /// The outer `None` is a failed read. The inner one is a null time.
    fn read_last_generation_time(&self) -> Option<Option<Time>>;
    fn is_generating(&self) -> bool;
    fn has_error(&self) -> bool;
}

/// `launchpad::mojom::TaskFeedbackDataView`.
pub trait TaskFeedbackDataView {
    fn read_task_id(&self) -> Option<String>;
    fn liked(&self) -> bool;
}

/// `EnumTraits<TaskStatus, LaunchpadTask::Status>::ToMojom`.
pub fn task_status_to_mojom(input: TaskStatus) -> MojomTaskStatus {
    match input {
        TaskStatus::Active => MojomTaskStatus::Active,
        TaskStatus::Completed => MojomTaskStatus::Completed,
        TaskStatus::Dismissed => MojomTaskStatus::Dismissed,
    }
}

/// `EnumTraits<TaskStatus, LaunchpadTask::Status>::FromMojom`.
pub fn task_status_from_mojom(input: MojomTaskStatus) -> TaskStatus {
    match input {
        MojomTaskStatus::Active => TaskStatus::Active,
        MojomTaskStatus::Completed => TaskStatus::Completed,
        MojomTaskStatus::Dismissed => TaskStatus::Dismissed,
    }
}

/// `StructTraits<GmailReferenceDataView, GmailReference>::message_url`.
pub fn gmail_reference_message_url(reference: &GmailReference) -> &GURL {
    &reference.url
}

/// `StructTraits<GmailReferenceDataView, GmailReference>::subject`.
pub fn gmail_reference_subject(reference: &GmailReference) -> &str {
    &reference.subject
}

/// `StructTraits<GmailReferenceDataView, GmailReference>::Read`. The URL must
/// be valid and HTTP or HTTPS.
pub fn read_gmail_reference(data: &dyn GmailReferenceDataView) -> Option<GmailReference> {
    let url = data.read_message_url()?;
    if !(url.is_valid() && url.scheme_is_http_or_https()) {
        return None;
    }
    let subject = data.read_subject()?;
    Some(GmailReference { url, subject })
}

/// `StructTraits<ChromeHistoryEntryDataView, ChromeHistoryEntry>::url`.
pub fn chrome_history_entry_url(entry: &ChromeHistoryEntry) -> &GURL {
    &entry.url
}

/// `StructTraits<ChromeHistoryEntryDataView, ChromeHistoryEntry>::title`.
pub fn chrome_history_entry_title(entry: &ChromeHistoryEntry) -> &str {
    &entry.title
}

/// `StructTraits<ChromeHistoryEntryDataView, ChromeHistoryEntry>::visit_timestamp`.
pub fn chrome_history_entry_visit_timestamp(entry: &ChromeHistoryEntry) -> Time {
    entry.visit_timestamp
}

/// `StructTraits<ChromeHistoryEntryDataView, ChromeHistoryEntry>::Read`.
pub fn read_chrome_history_entry(
    data: &dyn ChromeHistoryEntryDataView,
) -> Option<ChromeHistoryEntry> {
    let url = data.read_url()?;
    if !(url.is_valid() && url.scheme_is_http_or_https()) {
        return None;
    }
    let title = data.read_title()?;
    let visit_timestamp = data.read_visit_timestamp()?;
    Some(ChromeHistoryEntry {
        url,
        title,
        visit_timestamp,
    })
}

/// `UnionTraits<SourceReferenceDataView, SourceReference>::GetTag`.
pub fn source_reference_tag(reference: &SourceReference) -> SourceReferenceTag {
    match reference {
        SourceReference::Gmail(_) => SourceReferenceTag::Gmail,
        SourceReference::ChromeHistoryEntry(_) => SourceReferenceTag::ChromeHistoryEntry,
    }
}

/// `UnionTraits<SourceReferenceDataView, SourceReference>::gmail`. `None` for
/// the other member, where the C++ `std::get` fails.
pub fn source_reference_gmail(reference: &SourceReference) -> Option<&GmailReference> {
    match reference {
        SourceReference::Gmail(gmail) => Some(gmail),
        SourceReference::ChromeHistoryEntry(_) => None,
    }
}

/// `UnionTraits<SourceReferenceDataView, SourceReference>::chrome_history_entry`.
/// `None` for the other member, where the C++ `std::get` fails.
pub fn source_reference_chrome_history_entry(
    reference: &SourceReference,
) -> Option<&ChromeHistoryEntry> {
    match reference {
        SourceReference::ChromeHistoryEntry(entry) => Some(entry),
        SourceReference::Gmail(_) => None,
    }
}

/// `UnionTraits<SourceReferenceDataView, SourceReference>::Read`.
pub fn read_source_reference(data: &dyn SourceReferenceDataView) -> Option<SourceReference> {
    match data.tag() {
        SourceReferenceTag::Gmail => {
            let gmail = data.read_gmail()?;
            Some(SourceReference::Gmail(read_gmail_reference(&*gmail)?))
        }
        SourceReferenceTag::ChromeHistoryEntry => {
            let entry = data.read_chrome_history_entry()?;
            Some(SourceReference::ChromeHistoryEntry(
                read_chrome_history_entry(&*entry)?,
            ))
        }
    }
}

/// `StructTraits<HumanActionDataView, HumanAction>::target_url`.
pub fn human_action_target_url(action: &HumanAction) -> &GURL {
    &action.target_url
}

/// `StructTraits<HumanActionDataView, HumanAction>::Read`.
pub fn read_human_action(data: &dyn HumanActionDataView) -> Option<HumanAction> {
    let target_url = data.read_target_url()?;
    if !(target_url.is_valid() && target_url.scheme_is_http_or_https()) {
        return None;
    }
    Some(HumanAction { target_url })
}

/// `StructTraits<ViewReferencesActionDataView, ViewReferencesAction>::references`.
pub fn view_references_action_references(action: &ViewReferencesAction) -> &[SourceReference] {
    &action.references
}

/// `StructTraits<ViewReferencesActionDataView, ViewReferencesAction>::Read`.
/// There must be at least one reference, and each one must be valid.
pub fn read_view_references_action(
    data: &dyn ViewReferencesActionDataView,
) -> Option<ViewReferencesAction> {
    let mut references = Vec::new();
    for reference in data.read_references()? {
        references.push(read_source_reference(&*reference)?);
    }
    if references.is_empty() {
        return None;
    }
    Some(ViewReferencesAction { references })
}

/// `StructTraits<BrowserTaskActionDataView, BrowserTaskAction>::target_url`.
pub fn browser_task_action_target_url(action: &BrowserTaskAction) -> &GURL {
    &action.target_url
}

/// `StructTraits<BrowserTaskActionDataView, BrowserTaskAction>::action_prompt`.
pub fn browser_task_action_action_prompt(action: &BrowserTaskAction) -> &str {
    &action.action_prompt
}

/// `StructTraits<BrowserTaskActionDataView, BrowserTaskAction>::Read`. The URL
/// must be valid and HTTP or HTTPS, and the prompt must not be blank.
pub fn read_browser_task_action(data: &dyn BrowserTaskActionDataView) -> Option<BrowserTaskAction> {
    let target_url = data.read_target_url()?;
    if !(target_url.is_valid() && target_url.scheme_is_http_or_https()) {
        return None;
    }
    let action_prompt = data.read_action_prompt()?;
    if trim_ascii_whitespace(&action_prompt).is_empty() {
        return None;
    }
    Some(BrowserTaskAction {
        target_url,
        action_prompt,
    })
}

/// `UnionTraits<ActionPayloadDataView, LaunchpadAction::Payload>::GetTag`.
pub fn action_payload_tag(payload: &ActionPayload) -> ActionPayloadTag {
    match payload {
        ActionPayload::HumanAction(_) => ActionPayloadTag::HumanAction,
        ActionPayload::ViewReferencesAction(_) => ActionPayloadTag::ViewReferencesAction,
        ActionPayload::BrowserTaskAction(_) => ActionPayloadTag::BrowserTaskAction,
    }
}

/// `UnionTraits<ActionPayloadDataView, LaunchpadAction::Payload>::human_action`.
pub fn action_payload_human_action(payload: &ActionPayload) -> Option<&HumanAction> {
    match payload {
        ActionPayload::HumanAction(action) => Some(action),
        _ => None,
    }
}

/// `UnionTraits<ActionPayloadDataView, LaunchpadAction::Payload>::view_references_action`.
pub fn action_payload_view_references_action(
    payload: &ActionPayload,
) -> Option<&ViewReferencesAction> {
    match payload {
        ActionPayload::ViewReferencesAction(action) => Some(action),
        _ => None,
    }
}

/// `UnionTraits<ActionPayloadDataView, LaunchpadAction::Payload>::browser_task_action`.
pub fn action_payload_browser_task_action(payload: &ActionPayload) -> Option<&BrowserTaskAction> {
    match payload {
        ActionPayload::BrowserTaskAction(action) => Some(action),
        _ => None,
    }
}

/// `UnionTraits<ActionPayloadDataView, LaunchpadAction::Payload>::Read`.
pub fn read_action_payload(data: &dyn ActionPayloadDataView) -> Option<ActionPayload> {
    match data.tag() {
        ActionPayloadTag::HumanAction => {
            let action = data.read_human_action()?;
            Some(ActionPayload::HumanAction(read_human_action(&*action)?))
        }
        ActionPayloadTag::ViewReferencesAction => {
            let action = data.read_view_references_action()?;
            Some(ActionPayload::ViewReferencesAction(
                read_view_references_action(&*action)?,
            ))
        }
        ActionPayloadTag::BrowserTaskAction => {
            let action = data.read_browser_task_action()?;
            Some(ActionPayload::BrowserTaskAction(read_browser_task_action(
                &*action,
            )?))
        }
    }
}

/// `StructTraits<LaunchpadActionDataView, LaunchpadAction>::label`.
pub fn launchpad_action_label(action: &LaunchpadAction) -> &str {
    &action.label
}

/// `StructTraits<LaunchpadActionDataView, LaunchpadAction>::payload`.
pub fn launchpad_action_payload(action: &LaunchpadAction) -> &ActionPayload {
    &action.payload
}

/// `StructTraits<LaunchpadActionDataView, LaunchpadAction>::Read`.
pub fn read_launchpad_action(data: &dyn LaunchpadActionDataView) -> Option<LaunchpadAction> {
    let label = data.read_label()?;
    let payload = data.read_payload()?;
    Some(LaunchpadAction {
        label,
        payload: read_action_payload(&*payload)?,
    })
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::id`.
pub fn launchpad_task_id(task: &LaunchpadTask) -> &str {
    &task.id
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::title`.
pub fn launchpad_task_title(task: &LaunchpadTask) -> &str {
    &task.title
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::description`.
pub fn launchpad_task_description(task: &LaunchpadTask) -> &str {
    &task.description
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::status`.
pub fn launchpad_task_status(task: &LaunchpadTask) -> TaskStatus {
    task.status
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::score`.
pub fn launchpad_task_score(task: &LaunchpadTask) -> f32 {
    task.importance_score
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::source_references`.
pub fn launchpad_task_source_references(task: &LaunchpadTask) -> &[SourceReference] {
    &task.source_references
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::actions`.
pub fn launchpad_task_actions(task: &LaunchpadTask) -> &[LaunchpadAction] {
    &task.actions
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::deadline_label`.
pub fn launchpad_task_deadline_label(task: &LaunchpadTask) -> &str {
    &task.deadline_label
}

/// `StructTraits<LaunchpadTaskDataView, LaunchpadTask>::Read`. The ID must be
/// valid and the score finite.
pub fn read_launchpad_task(data: &dyn LaunchpadTaskDataView) -> Option<LaunchpadTask> {
    let id = data.read_id()?;
    if id.is_empty() {
        return None;
    }
    let title = data.read_title()?;
    let description = data.read_description()?;
    let status = task_status_from_mojom(data.read_status()?);
    let mut source_references = Vec::new();
    for reference in data.read_source_references()? {
        source_references.push(read_source_reference(&*reference)?);
    }
    let mut actions = Vec::new();
    for action in data.read_actions()? {
        actions.push(read_launchpad_action(&*action)?);
    }
    let deadline_label = data.read_deadline_label()?;
    let score = data.score();
    if !score.is_finite() {
        return None;
    }
    Some(LaunchpadTask {
        id,
        title,
        description,
        status,
        importance_score: score,
        source_references,
        actions,
        deadline_label,
        ..Default::default()
    })
}

/// `StructTraits<TasksGenerationMetadataDataView, TasksGenerationMetadata>::is_generating`.
pub fn tasks_generation_metadata_is_generating(metadata: &TasksGenerationMetadata) -> bool {
    metadata.is_generating
}

/// `StructTraits<TasksGenerationMetadataDataView, TasksGenerationMetadata>::last_generation_time`.
pub fn tasks_generation_metadata_last_generation_time(
    metadata: &TasksGenerationMetadata,
) -> Option<Time> {
    metadata.last_generation_time
}

/// `StructTraits<TasksGenerationMetadataDataView, TasksGenerationMetadata>::has_error`.
pub fn tasks_generation_metadata_has_error(metadata: &TasksGenerationMetadata) -> bool {
    metadata.has_error
}

/// `StructTraits<TasksGenerationMetadataDataView, TasksGenerationMetadata>::Read`.
/// A last generation time that is set must be a valid timestamp.
pub fn read_tasks_generation_metadata(
    data: &dyn TasksGenerationMetadataDataView,
) -> Option<TasksGenerationMetadata> {
    let last_generation_time = data.read_last_generation_time()?;
    if let Some(time) = last_generation_time {
        if !is_valid_timestamp(time) {
            return None;
        }
    }
    Some(TasksGenerationMetadata {
        is_generating: data.is_generating(),
        last_generation_time,
        has_error: data.has_error(),
    })
}

/// `StructTraits<TaskFeedbackDataView, TaskFeedback>::task_id`.
pub fn task_feedback_task_id(feedback: &TaskFeedback) -> &str {
    &feedback.task_id
}

/// `StructTraits<TaskFeedbackDataView, TaskFeedback>::liked`.
pub fn task_feedback_liked(feedback: &TaskFeedback) -> bool {
    feedback.liked
}

/// `StructTraits<TaskFeedbackDataView, TaskFeedback>::Read`. The ID must be a
/// valid task ID.
pub fn read_task_feedback(data: &dyn TaskFeedbackDataView) -> Option<TaskFeedback> {
    let task_id = data.read_task_id()?;
    if !is_valid_task_id(task_id.as_bytes()) {
        return None;
    }
    Some(TaskFeedback {
        task_id,
        liked: data.liked(),
    })
}

/// Whether `bytes` is UTF-8. A mojom string must be, so a view that reads one
/// fails otherwise.
pub fn is_mojom_string(bytes: &[u8]) -> bool {
    is_string_utf8(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launchpad_task::{ChromeHistoryEntry, TaskFeedback, TaskStatus};
    use chromium_base::time::TimeDelta;
    use url_parse_s1::gurl;

    // The generated classes, as test doubles. `to_view_*` makes the view that
    // the mojo layer gives the `Read` function for a C++ value, so each round
    // trip runs the getters and the `Read` functions.

    #[derive(Clone)]
    struct FakeGmail {
        url: GURL,
        subject: String,
    }

    impl GmailReferenceDataView for FakeGmail {
        fn read_message_url(&self) -> Option<GURL> {
            Some(self.url.clone())
        }
        fn read_subject(&self) -> Option<String> {
            Some(self.subject.clone())
        }
    }

    #[derive(Clone)]
    struct FakeHistory {
        url: GURL,
        title: String,
        visit_timestamp: Time,
    }

    impl ChromeHistoryEntryDataView for FakeHistory {
        fn read_url(&self) -> Option<GURL> {
            Some(self.url.clone())
        }
        fn read_title(&self) -> Option<String> {
            Some(self.title.clone())
        }
        fn read_visit_timestamp(&self) -> Option<Time> {
            Some(self.visit_timestamp)
        }
    }

    /// A source reference. The unset member is `None`.
    #[derive(Clone)]
    struct FakeSourceReference {
        gmail: Option<FakeGmail>,
        history: Option<FakeHistory>,
    }

    impl SourceReferenceDataView for FakeSourceReference {
        fn tag(&self) -> SourceReferenceTag {
            if self.gmail.is_some() {
                SourceReferenceTag::Gmail
            } else {
                SourceReferenceTag::ChromeHistoryEntry
            }
        }
        fn read_gmail(&self) -> Option<Box<dyn GmailReferenceDataView>> {
            self.gmail
                .clone()
                .map(|gmail| Box::new(gmail) as Box<dyn GmailReferenceDataView>)
        }
        fn read_chrome_history_entry(&self) -> Option<Box<dyn ChromeHistoryEntryDataView>> {
            self.history
                .clone()
                .map(|history| Box::new(history) as Box<dyn ChromeHistoryEntryDataView>)
        }
    }

    #[derive(Clone)]
    struct FakeHumanAction {
        target_url: GURL,
    }

    impl HumanActionDataView for FakeHumanAction {
        fn read_target_url(&self) -> Option<GURL> {
            Some(self.target_url.clone())
        }
    }

    #[derive(Clone)]
    struct FakeViewReferences {
        references: Vec<FakeSourceReference>,
    }

    impl ViewReferencesActionDataView for FakeViewReferences {
        fn read_references(&self) -> Option<Vec<Box<dyn SourceReferenceDataView>>> {
            Some(
                self.references
                    .iter()
                    .cloned()
                    .map(|reference| Box::new(reference) as Box<dyn SourceReferenceDataView>)
                    .collect(),
            )
        }
    }

    #[derive(Clone)]
    struct FakeBrowserTask {
        target_url: GURL,
        action_prompt: String,
    }

    impl BrowserTaskActionDataView for FakeBrowserTask {
        fn read_target_url(&self) -> Option<GURL> {
            Some(self.target_url.clone())
        }
        fn read_action_prompt(&self) -> Option<String> {
            Some(self.action_prompt.clone())
        }
    }

    /// An action payload. Exactly one member is set.
    #[derive(Clone)]
    struct FakePayload {
        human: Option<FakeHumanAction>,
        view_references: Option<FakeViewReferences>,
        browser_task: Option<FakeBrowserTask>,
    }

    impl ActionPayloadDataView for FakePayload {
        fn tag(&self) -> ActionPayloadTag {
            if self.human.is_some() {
                ActionPayloadTag::HumanAction
            } else if self.view_references.is_some() {
                ActionPayloadTag::ViewReferencesAction
            } else {
                ActionPayloadTag::BrowserTaskAction
            }
        }
        fn read_human_action(&self) -> Option<Box<dyn HumanActionDataView>> {
            self.human
                .clone()
                .map(|action| Box::new(action) as Box<dyn HumanActionDataView>)
        }
        fn read_view_references_action(&self) -> Option<Box<dyn ViewReferencesActionDataView>> {
            self.view_references
                .clone()
                .map(|action| Box::new(action) as Box<dyn ViewReferencesActionDataView>)
        }
        fn read_browser_task_action(&self) -> Option<Box<dyn BrowserTaskActionDataView>> {
            self.browser_task
                .clone()
                .map(|action| Box::new(action) as Box<dyn BrowserTaskActionDataView>)
        }
    }

    #[derive(Clone)]
    struct FakeAction {
        label: String,
        payload: FakePayload,
    }

    impl LaunchpadActionDataView for FakeAction {
        fn read_label(&self) -> Option<String> {
            Some(self.label.clone())
        }
        fn read_payload(&self) -> Option<Box<dyn ActionPayloadDataView>> {
            Some(Box::new(self.payload.clone()))
        }
    }

    struct FakeTask {
        id: String,
        title: String,
        description: String,
        status: MojomTaskStatus,
        score: f32,
        source_references: Vec<FakeSourceReference>,
        actions: Vec<FakeAction>,
        deadline_label: String,
    }

    impl LaunchpadTaskDataView for FakeTask {
        fn read_id(&self) -> Option<String> {
            Some(self.id.clone())
        }
        fn read_title(&self) -> Option<String> {
            Some(self.title.clone())
        }
        fn read_description(&self) -> Option<String> {
            Some(self.description.clone())
        }
        fn read_status(&self) -> Option<MojomTaskStatus> {
            Some(self.status)
        }
        fn score(&self) -> f32 {
            self.score
        }
        fn read_source_references(&self) -> Option<Vec<Box<dyn SourceReferenceDataView>>> {
            Some(
                self.source_references
                    .iter()
                    .cloned()
                    .map(|reference| Box::new(reference) as Box<dyn SourceReferenceDataView>)
                    .collect(),
            )
        }
        fn read_actions(&self) -> Option<Vec<Box<dyn LaunchpadActionDataView>>> {
            Some(
                self.actions
                    .iter()
                    .cloned()
                    .map(|action| Box::new(action) as Box<dyn LaunchpadActionDataView>)
                    .collect(),
            )
        }
        fn read_deadline_label(&self) -> Option<String> {
            Some(self.deadline_label.clone())
        }
    }

    /// Makes the fake view of a C++ value, as the generated code does.
    fn source_reference_view(reference: &SourceReference) -> FakeSourceReference {
        match reference {
            SourceReference::Gmail(gmail) => FakeSourceReference {
                gmail: Some(FakeGmail {
                    url: gmail_reference_message_url(gmail).clone(),
                    subject: gmail_reference_subject(gmail).to_string(),
                }),
                history: None,
            },
            SourceReference::ChromeHistoryEntry(entry) => FakeSourceReference {
                gmail: None,
                history: Some(FakeHistory {
                    url: chrome_history_entry_url(entry).clone(),
                    title: chrome_history_entry_title(entry).to_string(),
                    visit_timestamp: chrome_history_entry_visit_timestamp(entry),
                }),
            },
        }
    }

    fn payload_view(payload: &ActionPayload) -> FakePayload {
        FakePayload {
            human: action_payload_human_action(payload).map(|a| FakeHumanAction {
                target_url: human_action_target_url(a).clone(),
            }),
            view_references: action_payload_view_references_action(payload).map(|a| {
                FakeViewReferences {
                    references: view_references_action_references(a)
                        .iter()
                        .map(source_reference_view)
                        .collect(),
                }
            }),
            browser_task: action_payload_browser_task_action(payload).map(|a| FakeBrowserTask {
                target_url: browser_task_action_target_url(a).clone(),
                action_prompt: browser_task_action_action_prompt(a).to_string(),
            }),
        }
    }

    fn task_view(task: &LaunchpadTask) -> FakeTask {
        FakeTask {
            id: launchpad_task_id(task).to_string(),
            title: launchpad_task_title(task).to_string(),
            description: launchpad_task_description(task).to_string(),
            status: task_status_to_mojom(launchpad_task_status(task)),
            score: launchpad_task_score(task),
            source_references: launchpad_task_source_references(task)
                .iter()
                .map(source_reference_view)
                .collect(),
            actions: launchpad_task_actions(task)
                .iter()
                .map(|action| FakeAction {
                    label: launchpad_action_label(action).to_string(),
                    payload: payload_view(launchpad_action_payload(action)),
                })
                .collect(),
            deadline_label: launchpad_task_deadline_label(task).to_string(),
        }
    }

    fn serialize_and_deserialize_task(task: &LaunchpadTask) -> Option<LaunchpadTask> {
        read_launchpad_task(&task_view(task))
    }

    fn valid_task() -> LaunchpadTask {
        LaunchpadTask {
            id: "task_uuid_1".to_string(),
            title: "Review design doc".to_string(),
            description: "Leave comments before EOD".to_string(),
            status: TaskStatus::Active,
            importance_score: 0.5,
            ..Default::default()
        }
    }

    fn unix(seconds: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs(seconds)
    }

    #[test]
    fn task_status_round_trip() {
        for (cpp_status, mojom_status) in [
            (TaskStatus::Active, MojomTaskStatus::Active),
            (TaskStatus::Completed, MojomTaskStatus::Completed),
            (TaskStatus::Dismissed, MojomTaskStatus::Dismissed),
        ] {
            assert_eq!(mojom_status, task_status_to_mojom(cpp_status));
            assert_eq!(
                cpp_status,
                task_status_from_mojom(task_status_to_mojom(cpp_status))
            );
        }
    }

    #[test]
    fn launchpad_task_round_trip() {
        let mut input_task = valid_task();
        input_task.status = TaskStatus::Completed;
        input_task.importance_score = 0.75;
        input_task.source_references = vec![
            SourceReference::Gmail(GmailReference {
                url: gurl("https://mail.google.com/mail/u/0/#inbox/xyz"),
                subject: "Design review request".to_string(),
            }),
            SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
                url: gurl("https://docs.google.com/document/d/123"),
                title: "LaunchPad Design".to_string(),
                visit_timestamp: unix(1_700_000_123),
            }),
            SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
                url: gurl("https://example.com/no-timestamp"),
                title: "Unset Timestamp Entry".to_string(),
                visit_timestamp: Time::default(),
            }),
        ];
        input_task.actions = vec![
            LaunchpadAction {
                label: "Open doc".to_string(),
                payload: ActionPayload::HumanAction(HumanAction {
                    target_url: gurl("https://docs.google.com/document/d/123"),
                }),
            },
            LaunchpadAction {
                label: "Open references".to_string(),
                payload: ActionPayload::ViewReferencesAction(ViewReferencesAction {
                    references: vec![
                        SourceReference::Gmail(GmailReference {
                            url: gurl("https://mail.google.com/mail/u/0/#inbox/xyz"),
                            subject: "Design review request".to_string(),
                        }),
                        SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
                            url: gurl("https://docs.google.com/document/d/123"),
                            title: "LaunchPad Design".to_string(),
                            visit_timestamp: unix(1_700_000_123),
                        }),
                    ],
                }),
            },
            LaunchpadAction {
                label: "Fill RSVP".to_string(),
                payload: ActionPayload::BrowserTaskAction(BrowserTaskAction {
                    target_url: gurl("https://example.com/rsvp"),
                    action_prompt: "Fill out the RSVP form with attending = yes.".to_string(),
                }),
            },
        ];
        let output_task = serialize_and_deserialize_task(&input_task).expect("round trip");
        assert_eq!(input_task.id, output_task.id);
        assert_eq!(input_task.title, output_task.title);
        assert_eq!(input_task.description, output_task.description);
        assert_eq!(input_task.status, output_task.status);
        assert_eq!(input_task.importance_score, output_task.importance_score);
        assert_eq!(input_task.source_references, output_task.source_references);
        assert_eq!(input_task.actions, output_task.actions);
        assert_eq!(3, output_task.source_references.len());
        match &output_task.source_references[0] {
            SourceReference::Gmail(gmail) => {
                assert_eq!(
                    gurl("https://mail.google.com/mail/u/0/#inbox/xyz"),
                    gmail.url
                );
                assert_eq!("Design review request", gmail.subject);
            }
            other => panic!("unexpected {other:?}"),
        }
        match &output_task.source_references[2] {
            SourceReference::ChromeHistoryEntry(entry) => {
                assert_eq!(gurl("https://example.com/no-timestamp"), entry.url);
                assert_eq!("Unset Timestamp Entry", entry.title);
                assert!(entry.visit_timestamp.is_null());
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(3, output_task.actions.len());
        assert_eq!("Open doc", output_task.actions[0].label);
        assert_eq!(
            ActionPayload::HumanAction(HumanAction {
                target_url: gurl("https://docs.google.com/document/d/123"),
            }),
            output_task.actions[0].payload
        );
        assert_eq!("Open references", output_task.actions[1].label);
        match &output_task.actions[1].payload {
            ActionPayload::ViewReferencesAction(view_refs) => {
                assert_eq!(2, view_refs.references.len());
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!("Fill RSVP", output_task.actions[2].label);
        match &output_task.actions[2].payload {
            ActionPayload::BrowserTaskAction(browser_task) => {
                assert_eq!(gurl("https://example.com/rsvp"), browser_task.target_url);
                assert_eq!(
                    "Fill out the RSVP form with attending = yes.",
                    browser_task.action_prompt
                );
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn mojom_struct_to_cpp_task() {
        let mojom_task = FakeTask {
            id: "task_uuid_2".to_string(),
            title: "Archive receipts".to_string(),
            description: "Tax folder".to_string(),
            status: MojomTaskStatus::Dismissed,
            score: 0.25,
            source_references: vec![
                source_reference_view(&SourceReference::Gmail(GmailReference {
                    url: gurl("https://mail.google.com/mail/u/0/#inbox/receipt"),
                    subject: "Order receipt".to_string(),
                })),
                source_reference_view(&SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
                    url: gurl("https://example.com/receipts"),
                    title: "Receipts".to_string(),
                    visit_timestamp: Time::default(),
                })),
            ],
            actions: vec![FakeAction {
                label: String::new(),
                payload: FakePayload {
                    human: Some(FakeHumanAction {
                        target_url: gurl("https://example.com/receipts"),
                    }),
                    view_references: None,
                    browser_task: None,
                },
            }],
            deadline_label: String::new(),
        };
        let from_mojom = read_launchpad_task(&mojom_task).expect("read");
        assert_eq!("task_uuid_2", from_mojom.id);
        assert_eq!("Archive receipts", from_mojom.title);
        assert_eq!("Tax folder", from_mojom.description);
        assert_eq!(TaskStatus::Dismissed, from_mojom.status);
        assert_eq!(0.25, from_mojom.importance_score);
        assert_eq!(2, from_mojom.source_references.len());
        assert_eq!(1, from_mojom.actions.len());
        assert_eq!("", from_mojom.actions[0].label);
        assert_eq!(
            ActionPayload::HumanAction(HumanAction {
                target_url: gurl("https://example.com/receipts"),
            }),
            from_mojom.actions[0].payload
        );
        match &from_mojom.source_references[1] {
            SourceReference::ChromeHistoryEntry(entry) => {
                assert_eq!(gurl("https://example.com/receipts"), entry.url);
                assert_eq!("Receipts", entry.title);
                assert!(entry.visit_timestamp.is_null());
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn rejects_empty_id() {
        let mut task = valid_task();
        task.id.clear();
        assert!(serialize_and_deserialize_task(&task).is_none());
    }

    #[test]
    fn rejects_invalid_or_disallowed_human_action_url() {
        for bad_url in [
            GURL::default(),
            gurl("not-a-url"),
            gurl("chrome://settings"),
            gurl("javascript:alert(1)"),
            gurl("file:///etc/passwd"),
        ] {
            let action = FakeHumanAction {
                target_url: bad_url,
            };
            assert!(read_human_action(&action).is_none());
        }
    }

    #[test]
    fn rejects_empty_or_invalid_view_references_action() {
        let empty = FakeViewReferences { references: vec![] };
        assert!(read_view_references_action(&empty).is_none());
        let bad_reference = FakeViewReferences {
            references: vec![source_reference_view(&SourceReference::ChromeHistoryEntry(
                ChromeHistoryEntry {
                    url: gurl("chrome://settings"),
                    title: "Settings".to_string(),
                    visit_timestamp: Time::default(),
                },
            ))],
        };
        assert!(read_view_references_action(&bad_reference).is_none());
    }

    #[test]
    fn rejects_invalid_browser_task_action() {
        for bad_url in [
            GURL::default(),
            gurl("not-a-url"),
            gurl("chrome://settings"),
            gurl("javascript:alert(1)"),
            gurl("file:///etc/passwd"),
        ] {
            let action = FakeBrowserTask {
                target_url: bad_url,
                action_prompt: "Fill form".to_string(),
            };
            assert!(read_browser_task_action(&action).is_none());
        }
        for bad_prompt in ["", "   ", "\t\r\n"] {
            let action = FakeBrowserTask {
                target_url: gurl("https://example.com/rsvp"),
                action_prompt: bad_prompt.to_string(),
            };
            assert!(read_browser_task_action(&action).is_none());
        }
    }

    #[test]
    fn rejects_invalid_task_actions() {
        let mut task = valid_task();
        task.actions.push(LaunchpadAction {
            label: "Bad URL".to_string(),
            payload: ActionPayload::HumanAction(HumanAction {
                target_url: gurl("javascript:alert(1)"),
            }),
        });
        assert!(serialize_and_deserialize_task(&task).is_none());

        let mut task = valid_task();
        task.actions.push(LaunchpadAction {
            label: "Empty references".to_string(),
            payload: ActionPayload::ViewReferencesAction(ViewReferencesAction::default()),
        });
        assert!(serialize_and_deserialize_task(&task).is_none());

        let mut task = valid_task();
        task.actions.push(LaunchpadAction {
            label: "Whitespace prompt".to_string(),
            payload: ActionPayload::BrowserTaskAction(BrowserTaskAction {
                target_url: gurl("https://example.com/rsvp"),
                action_prompt: "   ".to_string(),
            }),
        });
        assert!(serialize_and_deserialize_task(&task).is_none());
    }

    #[test]
    fn rejects_invalid_or_disallowed_gmail_url() {
        for bad_url in [
            GURL::default(),
            gurl("not-a-url"),
            gurl("chrome://settings"),
            gurl("javascript:alert(1)"),
        ] {
            let reference = FakeGmail {
                url: bad_url,
                subject: "Subject".to_string(),
            };
            assert!(read_gmail_reference(&reference).is_none());
        }
    }

    #[test]
    fn rejects_invalid_or_disallowed_chrome_history_url() {
        for bad_url in [
            GURL::default(),
            gurl("not-a-url"),
            gurl("chrome://settings"),
            gurl("javascript:alert(1)"),
            gurl("file:///etc/passwd"),
        ] {
            let entry = FakeHistory {
                url: bad_url,
                title: "Title".to_string(),
                visit_timestamp: Time::default(),
            };
            assert!(read_chrome_history_entry(&entry).is_none());
        }
    }

    #[test]
    fn rejects_non_finite_score() {
        for bad_score in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut task = valid_task();
            task.importance_score = bad_score;
            assert!(serialize_and_deserialize_task(&task).is_none());
        }
    }

    #[test]
    fn tasks_generation_metadata_round_trip() {
        let unset_input = TasksGenerationMetadata {
            is_generating: true,
            last_generation_time: None,
            has_error: false,
        };
        let unset_output =
            read_tasks_generation_metadata(&FakeMetadata::from(&unset_input)).expect("round trip");
        assert!(unset_output.is_generating);
        assert_eq!(None, unset_output.last_generation_time);
        assert!(!unset_output.has_error);

        let completed_input = TasksGenerationMetadata {
            is_generating: false,
            last_generation_time: Some(unix(1_700_000_555)),
            has_error: true,
        };
        let completed_output =
            read_tasks_generation_metadata(&FakeMetadata::from(&completed_input))
                .expect("round trip");
        assert!(!completed_output.is_generating);
        assert_eq!(
            Some(unix(1_700_000_555)),
            completed_output.last_generation_time
        );
        assert!(completed_output.has_error);
    }

    #[test]
    fn rejects_invalid_last_generation_time() {
        for bad_time in [
            Time::default(),
            Time::from_origin(TimeDelta::from_micros(-1)),
            Time::from_origin(TimeDelta::MIN),
            Time::MAX,
        ] {
            let input = TasksGenerationMetadata {
                is_generating: false,
                last_generation_time: Some(bad_time),
                has_error: false,
            };
            assert!(read_tasks_generation_metadata(&FakeMetadata::from(&input)).is_none());
        }
    }

    /// A metadata view: a present time, or a null one.
    struct FakeMetadata {
        last_generation_time: Option<Time>,
        is_generating: bool,
        has_error: bool,
    }

    impl From<&TasksGenerationMetadata> for FakeMetadata {
        fn from(metadata: &TasksGenerationMetadata) -> Self {
            Self {
                last_generation_time: tasks_generation_metadata_last_generation_time(metadata),
                is_generating: tasks_generation_metadata_is_generating(metadata),
                has_error: tasks_generation_metadata_has_error(metadata),
            }
        }
    }

    impl TasksGenerationMetadataDataView for FakeMetadata {
        fn read_last_generation_time(&self) -> Option<Option<Time>> {
            Some(self.last_generation_time)
        }
        fn is_generating(&self) -> bool {
            self.is_generating
        }
        fn has_error(&self) -> bool {
            self.has_error
        }
    }

    #[test]
    fn deadline_label_round_trip() {
        let input = valid_task();
        let output = serialize_and_deserialize_task(&input).expect("round trip");
        assert_eq!("", output.deadline_label);

        let mut input = valid_task();
        input.deadline_label = "Due today".to_string();
        let output = serialize_and_deserialize_task(&input).expect("round trip");
        assert_eq!("Due today", output.deadline_label);
    }

    /// A feedback view. `bytes` is what the wire carried.
    struct FakeFeedback {
        task_id: Vec<u8>,
        liked: bool,
    }

    impl TaskFeedbackDataView for FakeFeedback {
        fn read_task_id(&self) -> Option<String> {
            // A mojom string must be UTF-8, so the mojo layer refuses other bytes.
            if !is_mojom_string(&self.task_id) {
                return None;
            }
            String::from_utf8(self.task_id.clone()).ok()
        }
        fn liked(&self) -> bool {
            self.liked
        }
    }

    #[test]
    fn task_feedback_round_trip() {
        for liked in [true, false] {
            let input = TaskFeedback {
                task_id: "task_uuid_1".to_string(),
                liked,
            };
            let output = read_task_feedback(&FakeFeedback {
                task_id: input.task_id.clone().into_bytes(),
                liked: input.liked,
            })
            .expect("round trip");
            assert_eq!(input, output);
        }
    }

    #[test]
    fn rejects_invalid_task_feedback() {
        for bad_id in [
            Vec::new(),
            vec![b'a'; crate::launchpad_task::MAX_TASK_ID_LENGTH + 1],
            b"\xff\xfe".to_vec(),
        ] {
            let feedback = FakeFeedback {
                task_id: bad_id,
                liked: true,
            };
            assert!(read_task_feedback(&feedback).is_none());
        }
    }
}
