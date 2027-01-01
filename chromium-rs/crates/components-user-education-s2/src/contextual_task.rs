// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_tasks/public/contextual_task.h` and `.cc`.
//!
//! The C++ `base::Uuid` is the stand-in of `components-bookmarks-s2`. Its
//! random value is passed in, as `GenerateRandomV4` takes none here.

use chromium_base::time::{Time, TimeDelta};
use components_bookmarks_s2::base_uuid::Uuid;
use components_feature_engagement_s1::session_id::SessionID;
use url_s2::gurl::GURL;

/// `contextual_tasks::ThreadType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreadType {
    Unknown,
    AiMode,
    Gemini,
}

/// `contextual_tasks::ResourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceType {
    Unknown,
    Webpage,
    Image,
    Pdf,
}

/// `base::Time::FromMillisecondsSinceUnixEpoch()`.
fn time_from_millis_since_unix_epoch(millis: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
}

/// `contextual_tasks::Thread`: the conversation of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    /// `type` in C++.
    pub thread_type: ThreadType,
    pub server_id: String,
    pub title: String,
    pub last_turn_time: Time,
    pub conversation_turn_id: Option<String>,
}

impl Thread {
    /// `Thread::Thread(ThreadType, const std::string&, const std::string&,
    /// int64_t, std::optional<std::string>)`.
    pub fn new(
        thread_type: ThreadType,
        server_id: &str,
        title: &str,
        last_turn_time_unix_epoch_millis: i64,
        conversation_turn_id: Option<String>,
    ) -> Self {
        Self {
            thread_type,
            server_id: server_id.to_owned(),
            title: title.to_owned(),
            last_turn_time: time_from_millis_since_unix_epoch(last_turn_time_unix_epoch_millis),
            conversation_turn_id,
        }
    }
}

/// `contextual_tasks::UrlResource`: a web page, image or PDF of a task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlResource {
    pub url_id: Uuid,
    pub url: GURL,
    pub tab_id: Option<SessionID>,
    pub title: Option<String>,
    pub context_id: Option<i64>,
    pub has_chrome_tab_data: bool,
    pub resource_type: ResourceType,
    pub timestamp: Option<Time>,
}

impl Default for ResourceType {
    /// `ResourceType::kUnknown`, the value a default resource has.
    fn default() -> Self {
        Self::Unknown
    }
}

impl UrlResource {
    /// `UrlResource::UrlResource(const GURL&, ResourceType)`.
    pub fn new(url: GURL, resource_type: ResourceType) -> Self {
        Self {
            url,
            resource_type,
            ..Self::default()
        }
    }

    /// `UrlResource::UrlResource(const base::Uuid&, const GURL&)`.
    pub fn with_url_id(url_id: Uuid, url: GURL) -> Self {
        Self {
            url_id,
            url,
            ..Self::default()
        }
    }
}

/// `contextual_tasks::ContextualTask`: a task of the user, with its
/// conversation, web resources and tabs.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextualTask {
    task_id: Uuid,
    is_ephemeral: bool,
    title: String,
    thread: Option<Thread>,
    url_resources: Vec<UrlResource>,
    tab_ids: Vec<SessionID>,
}

impl ContextualTask {
    /// `ContextualTask::ContextualTask(const base::Uuid&, bool)`.
    pub fn new(task_id: Uuid, is_ephemeral: bool) -> Self {
        Self {
            task_id,
            is_ephemeral,
            title: String::new(),
            thread: None,
            url_resources: Vec::new(),
            tab_ids: Vec::new(),
        }
    }

    /// `ContextualTask::GetTaskId()`.
    pub fn get_task_id(&self) -> &Uuid {
        &self.task_id
    }

    /// `ContextualTask::IsEphemeral()`.
    pub fn is_ephemeral(&self) -> bool {
        self.is_ephemeral
    }

    /// `ContextualTask::SetTitle()`.
    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_owned();
    }

    /// `ContextualTask::GetTitle()`.
    pub fn get_title(&self) -> String {
        self.title.clone()
    }

    /// `ContextualTask::AddThread()`: replaces the thread.
    pub fn add_thread(&mut self, thread: Thread) {
        self.thread = Some(thread);
    }

    /// `ContextualTask::RemoveThread()`: removes the thread if both its type
    /// and its server id match.
    pub fn remove_thread(&mut self, thread_type: ThreadType, server_id: &str) {
        if let Some(thread) = &self.thread {
            if thread.thread_type == thread_type && thread.server_id == server_id {
                self.thread = None;
            }
        }
    }

    /// `ContextualTask::GetThread()`.
    pub fn get_thread(&self) -> Option<Thread> {
        self.thread.clone()
    }

    /// `ContextualTask::AddUrlResource()`. Returns false, and adds nothing,
    /// when a resource with the same URL is there already.
    pub fn add_url_resource(&mut self, url_resource: &UrlResource) -> bool {
        if self
            .url_resources
            .iter()
            .any(|existing| existing.url == url_resource.url)
        {
            return false;
        }
        self.url_resources.push(url_resource.clone());
        true
    }

    /// `ContextualTask::SetUrlResourcesFromServer()`. The resources are sorted
    /// by timestamp, stably: the most recently selected is the leftmost. A
    /// resource without a timestamp comes first.
    pub fn set_url_resources_from_server(&mut self, mut url_resources: Vec<UrlResource>) {
        url_resources.sort_by(|a, b| {
            if timestamp_less(a, b) {
                std::cmp::Ordering::Less
            } else if timestamp_less(b, a) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        self.url_resources = url_resources;
    }

    /// `ContextualTask::GetUrlResources()`.
    pub fn get_url_resources(&self) -> Vec<UrlResource> {
        self.url_resources.clone()
    }

    /// `ContextualTask::RemoveUrl()`: removes the first resource with this URL
    /// and returns its id.
    pub fn remove_url(&mut self, url: &GURL) -> Option<Uuid> {
        let index = self
            .url_resources
            .iter()
            .position(|resource| resource.url == *url)?;
        let removed = self.url_resources.remove(index);
        Some(removed.url_id)
    }

    /// `ContextualTask::GetTabIds()`.
    pub fn get_tab_ids(&self) -> Vec<SessionID> {
        self.tab_ids.clone()
    }

    /// `ContextualTask::AddTabId()`. A tab is added once.
    pub fn add_tab_id(&mut self, tab_id: SessionID) {
        if !self.tab_ids.contains(&tab_id) {
            self.tab_ids.push(tab_id);
        }
    }

    /// `ContextualTask::RemoveTabId()`: removes every entry of the tab.
    pub fn remove_tab_id(&mut self, tab_id: SessionID) {
        self.tab_ids.retain(|id| *id != tab_id);
    }

    /// `ContextualTask::ClearTabIds()`.
    pub fn clear_tab_ids(&mut self) {
        self.tab_ids.clear();
    }
}

/// The order of `SetUrlResourcesFromServer`: two timestamps compare by value,
/// and a resource with a timestamp is not less than one without.
fn timestamp_less(a: &UrlResource, b: &UrlResource) -> bool {
    match (a.timestamp, b.timestamp) {
        (Some(a), Some(b)) => a < b,
        _ => b.timestamp.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `base::Time::InMillisecondsSinceUnixEpoch()`, used by the tests only.
    fn time_in_millis_since_unix_epoch(time: Time) -> i64 {
        (time - Time::UNIX_EPOCH).in_millis()
    }

    /// A random value for `GenerateRandomV4`, which is different for each `n`.
    fn uuid(n: u8) -> Uuid {
        Uuid::generate_random_v4([n; 16])
    }

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn get_task_id() {
        let task_id = uuid(1);
        let task = ContextualTask::new(task_id, false);
        assert_eq!(task_id, *task.get_task_id());
    }

    #[test]
    fn is_ephemeral() {
        let task_id1 = uuid(1);
        let task_id2 = uuid(2);
        let task1 = ContextualTask::new(task_id1, true);
        let task2 = ContextualTask::new(task_id2, false);
        assert!(task1.is_ephemeral());
        assert!(!task2.is_ephemeral());
        assert_eq!(task_id1, *task1.get_task_id());
        assert_eq!(task_id2, *task2.get_task_id());
    }

    #[test]
    fn add_and_remove_url_resource() {
        let mut task = ContextualTask::new(uuid(1), false);
        let url_resource = UrlResource::with_url_id(uuid(2), gurl("https://www.google.com"));
        assert!(task.add_url_resource(&url_resource));
        assert!(!task.add_url_resource(&url_resource));
        assert_eq!(task.get_url_resources().len(), 1);
        assert_eq!(
            task.remove_url(&url_resource.url),
            Some(url_resource.url_id)
        );
        assert_eq!(task.get_url_resources().len(), 0);
        assert_eq!(task.remove_url(&url_resource.url), None);
    }

    #[test]
    fn add_thread() {
        let mut task = ContextualTask::new(uuid(1), false);
        let thread_type = ThreadType::AiMode;
        task.add_thread(Thread::new(
            thread_type,
            "server_id",
            "foo",
            1,
            Some("conversation_turn_id".to_owned()),
        ));
        let thread = task.get_thread();
        assert!(thread.is_some());
        let thread = thread.unwrap_or_else(|| unreachable!());
        assert_eq!(thread.thread_type, thread_type);
        assert_eq!(thread.server_id, "server_id");
        assert_eq!(thread.title, "foo");
        assert_eq!(time_in_millis_since_unix_epoch(thread.last_turn_time), 1);
        assert_eq!(
            thread.conversation_turn_id.as_deref(),
            Some("conversation_turn_id")
        );

        task.add_thread(Thread::new(
            thread_type,
            "server_id_2",
            "foo_2",
            2,
            Some("conversation_turn_id_2".to_owned()),
        ));
        let thread = task.get_thread().unwrap_or_else(|| unreachable!());
        assert_eq!(thread.thread_type, thread_type);
        assert_eq!(thread.server_id, "server_id_2");
        assert_eq!(thread.title, "foo_2");
        assert_eq!(time_in_millis_since_unix_epoch(thread.last_turn_time), 2);
        assert_eq!(
            thread.conversation_turn_id.as_deref(),
            Some("conversation_turn_id_2")
        );
    }

    #[test]
    fn remove_thread() {
        let mut task = ContextualTask::new(uuid(1), false);
        let thread_type = ThreadType::AiMode;
        task.add_thread(Thread::new(
            thread_type,
            "server_id",
            "foo",
            1,
            Some("conversation_turn_id".to_owned()),
        ));
        assert!(task.get_thread().is_some());
        task.remove_thread(thread_type, "wrong_server_id");
        assert!(task.get_thread().is_some());
        task.remove_thread(thread_type, "server_id");
        assert!(task.get_thread().is_none());
    }

    #[test]
    fn add_and_remove_tab_id() {
        let mut task = ContextualTask::new(uuid(1), false);
        let tab_id = SessionID::from_serialized_value(1);
        task.add_tab_id(tab_id);
        task.add_tab_id(tab_id);
        assert_eq!(task.get_tab_ids().len(), 1);
        task.remove_tab_id(tab_id);
        assert_eq!(task.get_tab_ids().len(), 0);
    }

    #[test]
    fn clear_tab_ids() {
        let mut task = ContextualTask::new(uuid(1), false);
        task.add_tab_id(SessionID::from_serialized_value(1));
        task.add_tab_id(SessionID::from_serialized_value(2));
        assert_eq!(task.get_tab_ids().len(), 2);
        task.clear_tab_ids();
        assert_eq!(task.get_tab_ids().len(), 0);
    }

    #[test]
    fn set_and_get_title() {
        let mut task = ContextualTask::new(uuid(1), false);
        task.set_title("test title");
        assert_eq!(task.get_title(), "test title");
    }

    #[test]
    fn set_url_resources_from_server() {
        let mut task = ContextualTask::new(uuid(1), false);
        // Add some initial resources.
        task.add_url_resource(&UrlResource::new(
            gurl("https://initial1.com"),
            ResourceType::Webpage,
        ));
        task.add_url_resource(&UrlResource::new(
            gurl("https://initial2.com"),
            ResourceType::Webpage,
        ));
        assert_eq!(task.get_url_resources().len(), 2);

        // Set new resources.
        let new_resources = vec![
            UrlResource::with_url_id(uuid(2), gurl("https://new1.com")),
            UrlResource::with_url_id(uuid(3), gurl("https://new2.com")),
            UrlResource::with_url_id(uuid(4), gurl("https://new3.com")),
        ];
        task.set_url_resources_from_server(new_resources);
        let resources = task.get_url_resources();
        assert_eq!(resources.len(), 3);
        assert_eq!(resources[0].url, gurl("https://new1.com"));
        assert_eq!(resources[1].url, gurl("https://new2.com"));
        assert_eq!(resources[2].url, gurl("https://new3.com"));

        // Set with an empty vector.
        task.set_url_resources_from_server(Vec::new());
        assert_eq!(task.get_url_resources().len(), 0);
    }
}
