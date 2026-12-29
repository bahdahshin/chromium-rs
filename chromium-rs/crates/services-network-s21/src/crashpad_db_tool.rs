// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/crash/crashpad_db_tool.cc`: the tool that prints the
//! completed and the pending crash reports of the Crashpad database of the
//! host. The C++ file is a program with a `main`. Here the tool is a type, and
//! the caller supplies the platform, the Crashpad library, and the two output
//! streams.
//!
//! Differences from the C++:
//! - `std::cout` and `std::cerr` are the two methods of [`ToolOutput`]. Each
//!   message ends with a newline, as in the C++.
//! - The C++ `main` calls the tool with the default platform and the Crashpad
//!   library. Here the caller passes them, and the exit status is the return
//!   value of [`RemotingCrashpadDatabaseTool::database_tool_main`].
//! - The path is printed with `FilePath` in the C++ stream. Here its bytes are
//!   shown with invalid UTF-8 replaced by U+FFFD.

use remoting_base_s5::crash::crashpad_database_manager::{
    get_crashpad_database_path_without_creating, CrashpadDatabaseManager, CrashpadDatabasePlatform,
    Logger,
};
use remoting_base_s5::crash::crashpad_report_database::CrashpadLibrary;

/// `EXIT_SUCCESS` of the C library.
pub const EXIT_SUCCESS: i32 = 0;
/// `EXIT_FAILURE` of the C library.
pub const EXIT_FAILURE: i32 = 1;

/// The two output streams of the tool: `std::cout` and `std::cerr`.
pub trait ToolOutput {
    /// Writes `text` to standard output.
    fn write_stdout(&self, text: &str);
    /// Writes `text` to standard error.
    fn write_stderr(&self, text: &str);
}

/// `RemotingCrashpadDatabaseTool`.
pub struct RemotingCrashpadDatabaseTool<'a> {
    output: &'a dyn ToolOutput,
    platform: &'a dyn CrashpadDatabasePlatform,
    library: &'a dyn CrashpadLibrary,
}

impl<'a> RemotingCrashpadDatabaseTool<'a> {
    /// `RemotingCrashpadDatabaseTool::RemotingCrashpadDatabaseTool`.
    pub fn new(
        output: &'a dyn ToolOutput,
        platform: &'a dyn CrashpadDatabasePlatform,
        library: &'a dyn CrashpadLibrary,
    ) -> Self {
        Self {
            output,
            platform,
            library,
        }
    }

    /// `RemotingCrashpadDatabaseTool::DatabaseToolMain`. Returns the exit
    /// status.
    pub fn database_tool_main(&self) -> i32 {
        let db_path = get_crashpad_database_path_without_creating(self.platform);
        if db_path.is_empty() {
            self.output
                .write_stdout("Unable to load crashpad database at <none>\n");
            return EXIT_FAILURE;
        }

        let mut database = CrashpadDatabaseManager::new(self, self.platform, self.library);
        if !database.initialize_crashpad_database_without_creating(&db_path) {
            let shown = String::from_utf8_lossy(db_path.as_utf8_unsafe());
            self.output
                .write_stdout(&format!("Unable to load crashpad database at {shown}\n"));
            return EXIT_FAILURE;
        }

        database.log_completed_crashpad_reports();
        database.log_pending_crashpad_reports();
        EXIT_SUCCESS
    }
}

impl Logger for RemotingCrashpadDatabaseTool<'_> {
    /// `RemotingCrashpadDatabaseTool::Log`: to standard output.
    fn log(&self, message: &str) {
        self.output.write_stdout(&format!("{message}\n"));
    }

    /// `RemotingCrashpadDatabaseTool::LogError`: to standard error.
    fn log_error(&self, message: &str) {
        self.output.write_stderr(&format!("{message}\n"));
    }
}

/// `main` of `crashpad_db_tool.cc`: runs `RemotingCrashpadDatabaseTool()` and
/// returns its `DatabaseToolMain()` as the exit status.
///
/// The C++ `main` ignores `argc` and `argv`, and so does this function. The
/// binary's own `fn main` calls it with the platform, the Crashpad library and
/// the output streams that it supplies.
pub fn crashpad_db_tool_main(
    output: &dyn ToolOutput,
    platform: &dyn CrashpadDatabasePlatform,
    library: &dyn CrashpadLibrary,
) -> i32 {
    RemotingCrashpadDatabaseTool::new(output, platform, library).database_tool_main()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    use remoting_base_s5::crash::crashpad_database_manager::ScopedClosureRunner;
    use remoting_base_s5::crash::crashpad_report_database::CrashReportDatabase;
    use storage_browser_s1::file_path::FilePath;

    #[derive(Default)]
    struct RecordingOutput {
        stdout: RefCell<String>,
        stderr: RefCell<String>,
    }

    impl ToolOutput for RecordingOutput {
        fn write_stdout(&self, text: &str) {
            self.stdout.borrow_mut().push_str(text);
        }
        fn write_stderr(&self, text: &str) {
            self.stderr.borrow_mut().push_str(text);
        }
    }

    /// A platform whose database path is `path`, or none.
    struct FakePlatform {
        path: PathBuf,
    }

    impl CrashpadDatabasePlatform for FakePlatform {
        fn resolve_crashpad_database_path(&self, _allow_create_temp_dir: bool) -> PathBuf {
            self.path.clone()
        }

        fn prepare_database_for_inspection(
            &self,
            _normalized_path: &Path,
            _logger: &dyn Logger,
        ) -> Option<ScopedClosureRunner> {
            Some(ScopedClosureRunner::new(Box::new(|| {})))
        }
    }

    /// A library that never opens a database.
    struct FailingLibrary;

    impl CrashpadLibrary for FailingLibrary {
        fn initialize(&self, _path: &FilePath) -> Option<Box<dyn CrashReportDatabase>> {
            None
        }

        fn initialize_without_creating(
            &self,
            _path: &FilePath,
        ) -> Option<Box<dyn CrashReportDatabase>> {
            None
        }
    }

    #[test]
    fn reports_when_no_database_path_is_found() {
        let output = RecordingOutput::default();
        let platform = FakePlatform {
            path: PathBuf::new(),
        };
        let tool = RemotingCrashpadDatabaseTool::new(&output, &platform, &FailingLibrary);

        assert_eq!(tool.database_tool_main(), EXIT_FAILURE);
        assert_eq!(
            *output.stdout.borrow(),
            "Unable to load crashpad database at <none>\n"
        );
        assert!(output.stderr.borrow().is_empty());
    }

    #[test]
    fn reports_when_the_database_cannot_be_loaded() {
        let output = RecordingOutput::default();
        let platform = FakePlatform {
            path: PathBuf::from("/nonexistent-crashpad-db-tool-test"),
        };
        let tool = RemotingCrashpadDatabaseTool::new(&output, &platform, &FailingLibrary);

        assert_eq!(tool.database_tool_main(), EXIT_FAILURE);
        assert_eq!(
            *output.stdout.borrow(),
            "Unable to load crashpad database at /nonexistent-crashpad-db-tool-test\n"
        );
    }
}
