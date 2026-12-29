// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_internals/logging_scope.h`
//! and `.cc`.

use components_autofill_s3::logging::log_buffer::LogBuffer;

/// Calls `$callback!` with the list of scopes.
macro_rules! for_each_logging_scope {
    ($callback:ident) => {
        $callback! {
            Context,
            Parsing,
            Rationalization,
            AbortParsing,
            Filling,
            Submission,
            AutofillServer,
            Metrics,
            AddressProfileFormImport,
            CreditCardUploadStatus,
            CardUploadDecision,
            WebsiteModifiedFieldValue,
            TouchToFill,
            AutofillAi,
            AutofillActor,
            OneTimeTokens,
            EmailVerification,
            CustomFormControls,
        }
    };
}

macro_rules! define_logging_scope {
    ($($name:ident,)*) => {
        /// `LoggingScope`: the part of Autofill that a log entry belongs to.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum LoggingScope {
            $(
                #[doc = concat!("`LoggingScope::k", stringify!($name), "`.")]
                $name,
            )*
            /// `LoggingScope::kLastScope`. It has no name.
            LastScope,
        }

        /// `LoggingScopeToString`: the name of the scope, such as "Context".
        pub fn logging_scope_to_string(scope: LoggingScope) -> &'static str {
            match scope {
                $(LoggingScope::$name => stringify!($name),)*
                LoggingScope::LastScope => "",
            }
        }
    };
}

for_each_logging_scope!(define_logging_scope);

/// `operator<<(LogBuffer&, LoggingScope)`: opens a `div` with the attributes
/// `scope` and `class` (`log-entry`). Nothing is written when the buffer is not
/// active.
pub fn write_logging_scope(buf: &mut LogBuffer, scope: LoggingScope) -> &mut LogBuffer {
    if !buf.active() {
        return buf;
    }
    buf.tag("div")
        .attrib("scope", logging_scope_to_string(scope))
        .attrib("class", "log-entry")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    #[test]
    fn serialization() {
        let mut buffer = LogBuffer::new();
        write_logging_scope(&mut buffer, LoggingScope::Context);
        let json = buffer
            .retrieve_result()
            .map(|dict| Value::Dict(dict).to_json());
        assert_eq!(
            json.as_deref(),
            Some(
                r#"{"attributes":{"class":"log-entry","scope":"Context"},"type":"element","value":"div"}"#
            )
        );
    }

    #[test]
    fn last_scope_has_no_name() {
        assert_eq!(logging_scope_to_string(LoggingScope::LastScope), "");
    }
}
