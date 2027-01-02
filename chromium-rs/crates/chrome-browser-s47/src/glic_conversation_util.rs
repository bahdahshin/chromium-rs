// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/public/glic_conversation_util.h` and `.cc`.

use components_dbus_s1::actor_task_source_info::{get_conversation_id, Provider, TaskSourceInfo};

/// Returns the Gemini conversation ID from `source_info` if present and
/// non-empty, or `None` otherwise. `glic::GetGeminiConversationId`.
pub fn get_gemini_conversation_id(source_info: &TaskSourceInfo) -> Option<&str> {
    let conversation = source_info.conversation.as_ref()?;
    match conversation.provider {
        Provider::Gemini => get_conversation_id(source_info),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_dbus_s1::actor_task_source_info::{Client, Conversation};

    fn gemini(id: &str) -> Conversation {
        Conversation {
            provider: Provider::Gemini,
            id: id.to_string(),
        }
    }

    #[test]
    fn returns_id_for_glic_gemini_conversation() {
        let source_info = TaskSourceInfo::new(Client::Glic, Some(gemini("c_Conv123")));
        assert_eq!(get_gemini_conversation_id(&source_info), Some("c_Conv123"));
    }

    #[test]
    fn returns_id_for_browser_actuator_gemini_conversation() {
        let source_info = TaskSourceInfo::new(Client::BrowserActuator, Some(gemini("c_Conv123")));
        assert_eq!(get_gemini_conversation_id(&source_info), Some("c_Conv123"));
    }

    #[test]
    fn returns_none_when_conversation_unset() {
        let source_info = TaskSourceInfo::new(Client::Glic, None);
        assert_eq!(get_gemini_conversation_id(&source_info), None);
    }

    #[test]
    fn returns_none_for_other_client_without_conversation() {
        let source_info = TaskSourceInfo::new(Client::ExperimentalActor, None);
        assert_eq!(get_gemini_conversation_id(&source_info), None);
    }

    #[test]
    fn returns_none_when_conversation_id_empty() {
        let mut source_info = TaskSourceInfo::new(Client::Glic, Some(gemini("c_Conv123")));
        if let Some(conversation) = source_info.conversation.as_mut() {
            conversation.id.clear();
        }
        assert_eq!(get_gemini_conversation_id(&source_info), None);
    }
}
