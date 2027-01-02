// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/actor/core/task_source_info.h` and `.cc`.

/// The client that started a task. `actor::TaskSourceInfo::Client` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    /// `kUnknown`.
    Unknown = 0,
    /// `kTest`.
    Test = 1,
    /// `kExperimentalActor`.
    ExperimentalActor = 2,
    /// `kGlic`.
    Glic = 3,
    /// `kContextualTasks`.
    ContextualTasks = 4,
    /// `kTtc`.
    Ttc = 5,
    /// `kBrowserActuator`.
    BrowserActuator = 6,
}

/// The provider of a conversation. `TaskSourceInfo::Conversation::Provider`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    /// `kGemini`.
    Gemini,
}

/// A conversation that a task belongs to. `TaskSourceInfo::Conversation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    /// The provider of the conversation.
    pub provider: Provider,
    /// The id of the conversation. It is not empty in a [`TaskSourceInfo`].
    pub id: String,
}

/// Where a task came from. `actor::TaskSourceInfo` in C++.
#[derive(Clone, Debug)]
pub struct TaskSourceInfo {
    /// The client that started the task.
    pub r#type: Client,
    /// The conversation, if the task belongs to one.
    pub conversation: Option<Conversation>,
}

impl TaskSourceInfo {
    /// Makes the source of a task.
    ///
    /// # Panics
    ///
    /// Panics if `conversation` has an empty id, as the C++ `CHECK` does.
    pub fn new(client: Client, conversation: Option<Conversation>) -> Self {
        assert!(
            conversation
                .as_ref()
                .is_none_or(|conversation| !conversation.id.is_empty()),
            "a conversation must have an id"
        );
        Self {
            r#type: client,
            conversation,
        }
    }
}

/// Returns the id of the conversation, or `None` if there is no conversation or
/// its id is empty.
pub fn get_conversation_id(source_info: &TaskSourceInfo) -> Option<&str> {
    match &source_info.conversation {
        Some(conversation) if !conversation.id.is_empty() => Some(conversation.id.as_str()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(id: &str) -> Conversation {
        Conversation {
            provider: Provider::Gemini,
            id: id.to_string(),
        }
    }

    #[test]
    fn client_only_constructor_sets_client() {
        let source_info = TaskSourceInfo::new(Client::Glic, None);
        assert_eq!(source_info.r#type, Client::Glic);
    }

    #[test]
    fn client_only_constructor_leaves_conversation_unset() {
        let source_info = TaskSourceInfo::new(Client::Glic, None);
        assert!(source_info.conversation.is_none());
    }

    #[test]
    fn conversation_constructor_sets_conversation() {
        let source_info = TaskSourceInfo::new(Client::Glic, Some(conversation("conv-123")));
        assert_eq!(source_info.conversation, Some(conversation("conv-123")));
    }

    #[test]
    fn get_conversation_id_returns_id_when_set() {
        let source_info = TaskSourceInfo::new(Client::Glic, Some(conversation("conv-123")));
        assert_eq!(get_conversation_id(&source_info), Some("conv-123"));
    }

    #[test]
    fn get_conversation_id_returns_none_when_unset() {
        let source_info = TaskSourceInfo::new(Client::Glic, None);
        assert_eq!(get_conversation_id(&source_info), None);
    }

    #[test]
    fn get_conversation_id_returns_none_when_empty() {
        let mut source_info = TaskSourceInfo::new(Client::Glic, Some(conversation("conv-123")));
        if let Some(conversation) = source_info.conversation.as_mut() {
            conversation.id.clear();
        }
        assert_eq!(get_conversation_id(&source_info), None);
    }

    #[test]
    #[should_panic(expected = "a conversation must have an id")]
    fn constructor_rejects_empty_conversation_id() {
        let _ = TaskSourceInfo::new(Client::Glic, Some(conversation("")));
    }
}
