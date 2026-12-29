// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_internals/log_message.h`
//! and `.cc`.
//!
//! The C++ defines the messages with a macro, `AUTOFILL_LOG_MESSAGE_TEMPLATES`,
//! and expands it into the enum and into the two `switch` statements. The same
//! list is kept here in [`for_each_log_message`], which is expanded in the same
//! way.

use components_autofill_s3::logging::log_buffer::LogBuffer;

/// Calls `$callback!` with the list of messages: each name, followed by its text.
macro_rules! for_each_log_message {
    ($callback:ident) => {
        $callback! {
            ParsedForms = "Parsed forms:",
            SendAutofillQuery = "Sending Autofill Query Request:",
            CachedAutofillQuery = "Retrieved Cached Autofill Query Request:",
            SendAutofillUpload = "Sending Autofill Upload Request:",
            LocalHeuristicRegExMatched = "RegEx of local heuristic matched:",
            LocalHeuristicDidNotFindEnoughFillableFields = concat!(
                "Local heuristics did not find enough fillable fields to classify the ",
                "form as fillable; therefore it did not produce any classifications."
            ),
            AbortParsingTooManyForms = "Abort parsing form: Too many forms in cache: ",
            AbortParsingNotAllowedScheme = concat!(
                "Abort parsing form: Ignoring form because the source url has no allowed ",
                "scheme"
            ),
            AbortParsingNotEnoughFields = "Abort parsing form: Not enough fields in form: ",
            AbortParsingSearchForm = "Abort parsing form: Search form detected.",
            AbortParsingFormHasNoTextfield = "Abort parsing form: Form has no text field.",
            FunnelMetrics = "Funnel Metrics",
            KeyMetrics = "Key Metrics",
            ImportAddressProfileComplementedCountryCode =
                "Country code inferred for profile import: ",
            ImportAddressProfileFromForm = "FormDataImporter::ImportAddressProfiles for form:  ",
            ImportAddressProfileFromFormFailed =
                "Address profile can not be imported from the form: ",
            ImportAddressProfileFromFormNumberOfImports = "Number of imported address profiles: ",
            ImportAddressProfileFromFormSection = "ImportAddressProfileForSection: ",
            ImportAddressProfileFromFormAddressRequirements =
                "Requirements for the address import: ",
            ImportAddressProfileFromFormRemoveInvalidValue =
                "Removing value because validation failed: ",
            FormSubmissionDetected = "Form submission detected: ",
            FormSubmissionDetectedButIgnoredDueToActorTask =
                "Form submission detected but ignored (active actor task):",
            SendFillingData = "Sending data to fill to renderer: ",
            CreditCardUploadEnabled = "Credit card upload is enabled.",
            CreditCardUploadDisabled = "Credit card upload is disabled. Reason: ",
            CardUploadDecisionUploadOffered = "Credit card upload was offered.",
            CardUploadDecisionUploadNotOffered = "Credit card upload was not offered.",
            SuggestionSuppressed = "Autofill suggestion(s) suppressed.",
            Rationalization = "Rationalization: ",
            ProcessingServerData = "Processing server data.",
            JavaScriptChangedAutofilledValue = concat!(
                "JavaScript set value of autofilled ",
                "field: "
            ),
            TouchToFill = "Touch To Fill: ",
            AutofillAi = "Autofill with AI: ",
            PersonalContextPrefetch = "Personal Context Prefetch: ",
            TriggeringClientsideModelFor = "Triggered clientside classification model for : ",
            CustomFormControlScriptAvailable = concat!(
                "A custom form control script is available for this site. Loading it ",
                "for: "
            ),
        }
    };
}

macro_rules! define_log_message {
    ($($name:ident = $text:expr,)*) => {
        /// `LogMessage`: the messages that Autofill writes to its internals log.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum LogMessage {
            $(
                #[doc = concat!("`LogMessage::k", stringify!($name), "`.")]
                $name,
            )*
            /// `LogMessage::kLastMessage`. It has no text.
            LastMessage,
        }

        /// `LogMessageToString`: the name of the message, such as "ParsedForms".
        pub fn log_message_to_string(message: LogMessage) -> &'static str {
            match message {
                $(LogMessage::$name => stringify!($name),)*
                LogMessage::LastMessage => "",
            }
        }

        /// `LogMessageValue`: the text of the message.
        pub fn log_message_value(message: LogMessage) -> &'static str {
            match message {
                $(LogMessage::$name => $text,)*
                LogMessage::LastMessage => "",
            }
        }
    };
}

for_each_log_message!(define_log_message);

/// `operator<<(LogBuffer&, LogMessage)`: writes a `div` with the name and the
/// class `log-message`, and the text of the message as its content. Nothing is
/// written when the buffer is not active.
pub fn write_log_message(buf: &mut LogBuffer, message: LogMessage) -> &mut LogBuffer {
    if !buf.active() {
        return buf;
    }
    buf.tag("div")
        .attrib("message", log_message_to_string(message))
        .attrib("class", "log-message")
        .text(log_message_value(message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    #[test]
    fn serialization() {
        let mut buffer = LogBuffer::new();
        write_log_message(&mut buffer, LogMessage::ParsedForms);
        let json = buffer
            .retrieve_result()
            .map(|dict| Value::Dict(dict).to_json());
        assert_eq!(
            json.as_deref(),
            Some(
                r#"{"attributes":{"class":"log-message","message":"ParsedForms"},"children":[{"type":"text","value":"Parsed forms:"}],"type":"element","value":"div"}"#
            )
        );
    }

    #[test]
    fn last_message_has_no_name_and_no_text() {
        assert_eq!(log_message_to_string(LogMessage::LastMessage), "");
        assert_eq!(log_message_value(LogMessage::LastMessage), "");
    }

    #[test]
    fn concatenated_texts_are_joined() {
        assert_eq!(
            log_message_value(LogMessage::LocalHeuristicDidNotFindEnoughFillableFields),
            "Local heuristics did not find enough fillable fields to classify the form as fillable; therefore it did not produce any classifications."
        );
        assert_eq!(
            log_message_value(LogMessage::JavaScriptChangedAutofilledValue),
            "JavaScript set value of autofilled field: "
        );
    }

    #[test]
    fn inactive_buffer_writes_nothing() {
        let mut buffer = LogBuffer::with_active(false);
        write_log_message(&mut buffer, LogMessage::KeyMetrics);
        assert!(buffer.retrieve_result().is_none());
    }
}
