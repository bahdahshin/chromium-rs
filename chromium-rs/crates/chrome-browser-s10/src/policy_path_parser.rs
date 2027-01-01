// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/install_static/policy_path_parser.{h,cc}`.
//!
//! `ExpandPathVariables` replaces variables such as `${windows}` or
//! `${user_name}` in a policy string with the values of the system. The C++
//! reads those values with Win32 calls, loaded through `GetProcAddress`. Here
//! the calls are the [`PathVariableSource`] trait. The strings are UTF-16, like
//! `std::wstring`, and are kept as `Vec<u16>`.

/// The special folders of the variables, in the order of `kWinFolderMapping`.
/// The OS layer maps each one to its `CSIDL_*` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialFolder {
    /// `${windows}`: `CSIDL_WINDOWS`.
    Windows,
    /// `${program_files}`: `CSIDL_PROGRAM_FILES`.
    ProgramFiles,
    /// `${global_app_data}`: `CSIDL_COMMON_APPDATA`.
    CommonAppData,
    /// `${profile}`: `CSIDL_PROFILE`.
    Profile,
    /// `${local_app_data}`: `CSIDL_LOCAL_APPDATA`.
    LocalAppData,
    /// `${roaming_app_data}`: `CSIDL_APPDATA`.
    AppData,
    /// `${documents}`: `CSIDL_PERSONAL`.
    Personal,
}

/// The Win32 calls that `ExpandPathVariables` makes.
pub trait PathVariableSource {
    /// `SHGetSpecialFolderPathW`. Returns the path up to its first NUL. Returns
    /// an empty string if the call fails, as C++ does (`path[0] = 0`).
    fn special_folder_path(&self, folder: SpecialFolder) -> Vec<u16>;
    /// `GetUserNameW`. `None` if the length query returns zero.
    fn user_name(&self) -> Option<Vec<u16>>;
    /// `GetComputerNameEx(ComputerNamePhysicalDnsHostname)`. `None` if the
    /// length query returns zero.
    fn machine_name(&self) -> Option<Vec<u16>>;
    /// `WTSQuerySessionInformationW(WTSClientName)`. `None` if it fails.
    fn client_name(&self) -> Option<Vec<u16>>;
    /// `WTSQuerySessionInformationW(WTSWinStationName)`. `None` if it fails.
    fn session_name(&self) -> Option<Vec<u16>>;
}

const MACHINE_NAME_POLICY_VAR: &str = "${machine_name}";
const USER_NAME_POLICY_VAR: &str = "${user_name}";
const WIN_DOCUMENTS_FOLDER_VAR: &str = "${documents}";
const WIN_LOCAL_APP_DATA_FOLDER_VAR: &str = "${local_app_data}";
const WIN_ROAMING_APP_DATA_FOLDER_VAR: &str = "${roaming_app_data}";
const WIN_PROFILE_FOLDER_VAR: &str = "${profile}";
const WIN_PROGRAM_DATA_FOLDER_VAR: &str = "${global_app_data}";
const WIN_PROGRAM_FILES_FOLDER_VAR: &str = "${program_files}";
const WIN_WINDOWS_FOLDER_VAR: &str = "${windows}";
const WIN_CLIENT_NAME: &str = "${client_name}";
const WIN_SESSION_NAME: &str = "${session_name}";

/// `kWinFolderMapping`: the variable names and their special folders.
const WIN_FOLDER_MAPPING: [(&str, SpecialFolder); 7] = [
    (WIN_WINDOWS_FOLDER_VAR, SpecialFolder::Windows),
    (WIN_PROGRAM_FILES_FOLDER_VAR, SpecialFolder::ProgramFiles),
    (WIN_PROGRAM_DATA_FOLDER_VAR, SpecialFolder::CommonAppData),
    (WIN_PROFILE_FOLDER_VAR, SpecialFolder::Profile),
    (WIN_LOCAL_APP_DATA_FOLDER_VAR, SpecialFolder::LocalAppData),
    (WIN_ROAMING_APP_DATA_FOLDER_VAR, SpecialFolder::AppData),
    (WIN_DOCUMENTS_FOLDER_VAR, SpecialFolder::Personal),
];

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `std::wstring::find`: the position of the first occurrence of `needle`.
fn find(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// `std::wstring::replace(pos, len, with)`. `pos` comes from [`find`], so the
/// range is inside `text`.
fn replace(text: &mut Vec<u16>, pos: usize, len: usize, with: &[u16]) {
    text.splice(pos..pos + len, with.iter().copied());
}

/// `install_static::ExpandPathVariables`.
///
/// The C++ documentation says that this must be called after `DllMain` has run,
/// because it loads DLLs with `GetProcAddress`. That is the job of the
/// [`PathVariableSource`] passed in.
pub fn expand_path_variables(
    source: &dyn PathVariableSource,
    untranslated_string: &[u16],
) -> Vec<u16> {
    let mut result = untranslated_string.to_vec();
    if result.is_empty() {
        return result;
    }
    // Sanitize quotes in case of any around the whole string.
    if result.len() > 1 {
        let first = result.first().copied();
        let last = result.last().copied();
        if (first == Some(u16::from(b'"')) && last == Some(u16::from(b'"')))
            || (first == Some(u16::from(b'\'')) && last == Some(u16::from(b'\'')))
        {
            // Strip first and last char which should be matching quotes now.
            result.pop();
            result.remove(0);
        }
    }

    // First translate all path variables we recognize.
    for (name, folder) in WIN_FOLDER_MAPPING {
        let name = utf16(name);
        if let Some(position) = find(&result, &name) {
            let variable_length = name.len();
            let mut path_string = source.special_folder_path(folder);
            // Remove a trailing slash if there is any, but only if the rest of the
            // string contains one right after, to avoid ending in a drive-only
            // value. If the special folder is the root of a drive, it is D:\.
            if path_string.last() == Some(&u16::from(b'\\'))
                && result.len() > position + variable_length
                && result.get(position + variable_length) == Some(&u16::from(b'\\'))
            {
                path_string.pop();
            }
            replace(&mut result, position, variable_length, &path_string);
        }
    }

    // Next translate other windows specific variables.
    let user_name_var = utf16(USER_NAME_POLICY_VAR);
    if let Some(position) = find(&result, &user_name_var) {
        if let Some(user_name) = source.user_name() {
            replace(&mut result, position, user_name_var.len(), &user_name);
        }
    }

    let machine_name_var = utf16(MACHINE_NAME_POLICY_VAR);
    if let Some(position) = find(&result, &machine_name_var) {
        if let Some(machine_name) = source.machine_name() {
            replace(&mut result, position, machine_name_var.len(), &machine_name);
        }
    }

    let client_name_var = utf16(WIN_CLIENT_NAME);
    if let Some(position) = find(&result, &client_name_var) {
        if let Some(client_name) = source.client_name() {
            replace(&mut result, position, client_name_var.len(), &client_name);
        }
    }

    let session_name_var = utf16(WIN_SESSION_NAME);
    if let Some(position) = find(&result, &session_name_var) {
        if let Some(session_name) = source.session_name() {
            replace(&mut result, position, session_name_var.len(), &session_name);
        }
    }

    result
}

/// The DLL calls of `ScopedFunctionHelper`: `LoadLibrary`, `GetProcAddress`
/// and `FreeLibrary`. The OS layer implements them.
pub trait DllLoader {
    /// A loaded library, as `HMODULE`.
    type Library: Copy;
    /// A function of a library, as the caller casts it.
    type Function: Copy;
    /// `LoadLibrary(library_name)`. `None` if it fails.
    fn load_library(&self, library_name: &str) -> Option<Self::Library>;
    /// `GetProcAddress(library, function_name)`. `None` if it fails.
    fn get_proc_address(
        &self,
        library: Self::Library,
        function_name: &str,
    ) -> Option<Self::Function>;
    /// `FreeLibrary(library)`.
    fn free_library(&self, library: Self::Library);
}

/// `ScopedFunctionHelper`: one function of a DLL, loaded by name. The library
/// is freed when the helper is dropped, if it was loaded.
///
/// The C++ asserts that the library and the function were found, and then
/// calls the function through `operator()`. Here [`ScopedFunctionHelper::function`]
/// gives `None` when either is missing, and the caller makes the call.
pub struct ScopedFunctionHelper<'a, L: DllLoader> {
    loader: &'a L,
    library: Option<L::Library>,
    function: Option<L::Function>,
}

impl<'a, L: DllLoader> ScopedFunctionHelper<'a, L> {
    /// `ScopedFunctionHelper(library_name, function_name)`. The leading `::`
    /// of `function_name` is removed first, see [`strip_function_scope`].
    pub fn new(loader: &'a L, library_name: &str, function_name: &str) -> Self {
        let library = loader.load_library(library_name);
        let function = library.and_then(|library| {
            loader.get_proc_address(library, strip_function_scope(function_name))
        });
        Self {
            loader,
            library,
            function,
        }
    }

    /// `operator()`: the loaded function, or `None` if the library or the
    /// function was not found.
    pub fn function(&self) -> Option<L::Function> {
        self.function
    }
}

impl<L: DllLoader> Drop for ScopedFunctionHelper<'_, L> {
    /// `~ScopedFunctionHelper`: frees the library if it was loaded.
    fn drop(&mut self) {
        if let Some(library) = self.library {
            self.loader.free_library(library);
        }
    }
}

/// The leading `::` that the constructor of `ScopedFunctionHelper` removes. It
/// comes from stringifying the name of a function such as `::GetUserNameW`.
/// The `::` is removed only if a character that is not `:` and not NUL follows
/// it.
pub fn strip_function_scope(function_name: &str) -> &str {
    let bytes = function_name.as_bytes();
    let strip = bytes.first() == Some(&b':')
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(&c) if c != 0 && c != b':');
    if strip {
        &function_name[2..]
    } else {
        function_name
    }
}

#[cfg(test)]
mod scoped_function_tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A DLL with the given libraries and functions. It records the calls.
    struct FakeDll {
        libraries: Vec<&'static str>,
        functions: Vec<&'static str>,
        freed: Cell<u32>,
        asked_for: RefCell<Vec<String>>,
    }

    impl FakeDll {
        fn new(libraries: &[&'static str], functions: &[&'static str]) -> Self {
            Self {
                libraries: libraries.to_vec(),
                functions: functions.to_vec(),
                freed: Cell::new(0),
                asked_for: RefCell::new(Vec::new()),
            }
        }
    }

    impl DllLoader for FakeDll {
        type Library = usize;
        type Function = usize;

        fn load_library(&self, library_name: &str) -> Option<usize> {
            self.libraries.iter().position(|name| *name == library_name)
        }

        fn get_proc_address(&self, _library: usize, function_name: &str) -> Option<usize> {
            self.asked_for.borrow_mut().push(function_name.to_string());
            self.functions
                .iter()
                .position(|name| *name == function_name)
        }

        fn free_library(&self, _library: usize) {
            self.freed.set(self.freed.get() + 1);
        }
    }

    #[test]
    fn leading_double_colon_is_removed_before_a_name() {
        assert_eq!(strip_function_scope("::GetUserNameW"), "GetUserNameW");
        assert_eq!(strip_function_scope("::a"), "a");
    }

    #[test]
    fn double_colon_is_kept_when_no_name_or_a_third_colon_follows() {
        assert_eq!(strip_function_scope(":::Name"), ":::Name");
        assert_eq!(strip_function_scope("::"), "::");
        assert_eq!(strip_function_scope(":"), ":");
        assert_eq!(strip_function_scope(""), "");
    }

    #[test]
    fn other_names_are_unchanged() {
        assert_eq!(strip_function_scope("Name"), "Name");
        assert_eq!(strip_function_scope(":Name"), ":Name");
        assert_eq!(strip_function_scope("a::b"), "a::b");
    }

    #[test]
    fn a_space_after_the_double_colon_is_a_name_character() {
        assert_eq!(strip_function_scope(":: x"), " x");
    }

    #[test]
    fn a_nul_after_the_double_colon_keeps_it() {
        assert_eq!(strip_function_scope("::\0x"), "::\0x");
    }

    #[test]
    fn loads_the_function_with_the_stripped_name_and_frees_the_library() {
        let dll = FakeDll::new(&["shell32.dll"], &["SHGetSpecialFolderPathW"]);
        {
            let helper =
                ScopedFunctionHelper::new(&dll, "shell32.dll", "::SHGetSpecialFolderPathW");
            assert_eq!(helper.function(), Some(0));
            assert_eq!(dll.freed.get(), 0);
        }
        assert_eq!(*dll.asked_for.borrow(), vec!["SHGetSpecialFolderPathW"]);
        assert_eq!(dll.freed.get(), 1);
    }

    #[test]
    fn missing_library_gives_no_function_and_frees_nothing() {
        let dll = FakeDll::new(&[], &["GetUserNameW"]);
        {
            let helper = ScopedFunctionHelper::new(&dll, "advapi32.dll", "::GetUserNameW");
            assert_eq!(helper.function(), None);
        }
        assert!(dll.asked_for.borrow().is_empty());
        assert_eq!(dll.freed.get(), 0);
    }

    #[test]
    fn missing_function_gives_no_function_and_still_frees_the_library() {
        let dll = FakeDll::new(&["wtsapi32.dll"], &[]);
        {
            let helper = ScopedFunctionHelper::new(&dll, "wtsapi32.dll", "::WTSFreeMemory");
            assert_eq!(helper.function(), None);
        }
        assert_eq!(*dll.asked_for.borrow(), vec!["WTSFreeMemory"]);
        assert_eq!(dll.freed.get(), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed values for the variables. `None` means the Win32 call fails.
    #[derive(Default)]
    struct FakeSource {
        windows: Option<&'static str>,
        program_files: Option<&'static str>,
        documents: Option<&'static str>,
        user_name: Option<&'static str>,
        machine_name: Option<&'static str>,
        client_name: Option<&'static str>,
        session_name: Option<&'static str>,
    }

    fn text(value: Option<&str>) -> Option<Vec<u16>> {
        value.map(utf16)
    }

    impl PathVariableSource for FakeSource {
        fn special_folder_path(&self, folder: SpecialFolder) -> Vec<u16> {
            let value = match folder {
                SpecialFolder::Windows => self.windows,
                SpecialFolder::ProgramFiles => self.program_files,
                SpecialFolder::Personal => self.documents,
                _ => None,
            };
            value.map(utf16).unwrap_or_default()
        }
        fn user_name(&self) -> Option<Vec<u16>> {
            text(self.user_name)
        }
        fn machine_name(&self) -> Option<Vec<u16>> {
            text(self.machine_name)
        }
        fn client_name(&self) -> Option<Vec<u16>> {
            text(self.client_name)
        }
        fn session_name(&self) -> Option<Vec<u16>> {
            text(self.session_name)
        }
    }

    fn expand(source: &FakeSource, input: &str) -> String {
        String::from_utf16(&expand_path_variables(source, &utf16(input)))
            .expect("valid UTF-16 in the tests")
    }

    #[test]
    fn empty_string_is_returned_unchanged() {
        assert_eq!(expand(&FakeSource::default(), ""), "");
    }

    #[test]
    fn matching_quotes_around_the_whole_string_are_removed() {
        let source = FakeSource::default();
        assert_eq!(expand(&source, "\"abc\""), "abc");
        assert_eq!(expand(&source, "'abc'"), "abc");
        assert_eq!(expand(&source, "\"abc'"), "\"abc'");
        assert_eq!(expand(&source, "\""), "\"");
    }

    #[test]
    fn folder_variable_is_replaced() {
        let source = FakeSource {
            windows: Some("C:\\Windows"),
            ..FakeSource::default()
        };
        assert_eq!(
            expand(&source, "${windows}\\policy.json"),
            "C:\\Windows\\policy.json"
        );
    }

    #[test]
    fn failed_folder_call_gives_an_empty_value() {
        let source = FakeSource::default();
        assert_eq!(expand(&source, "${windows}\\x"), "\\x");
    }

    #[test]
    fn trailing_slash_of_a_drive_root_is_dropped_before_a_separator() {
        let source = FakeSource {
            windows: Some("D:\\"),
            ..FakeSource::default()
        };
        assert_eq!(expand(&source, "${windows}\\x"), "D:\\x");
        // Without a separator after the variable the slash is kept.
        assert_eq!(expand(&source, "${windows}"), "D:\\");
    }

    #[test]
    fn only_the_first_occurrence_of_a_variable_is_replaced() {
        let source = FakeSource {
            documents: Some("D"),
            ..FakeSource::default()
        };
        assert_eq!(
            expand(&source, "${documents}/${documents}"),
            "D/${documents}"
        );
    }

    #[test]
    fn several_variables_are_replaced_in_the_order_of_the_mapping() {
        let source = FakeSource {
            windows: Some("C:\\W"),
            program_files: Some("C:\\PF"),
            ..FakeSource::default()
        };
        assert_eq!(
            expand(&source, "${program_files}+${windows}"),
            "C:\\PF+C:\\W"
        );
    }

    #[test]
    fn user_machine_client_and_session_names() {
        let source = FakeSource {
            user_name: Some("alice"),
            machine_name: Some("host1"),
            client_name: Some("client"),
            session_name: Some("RDP-Tcp#0"),
            ..FakeSource::default()
        };
        assert_eq!(
            expand(
                &source,
                "${user_name}/${machine_name}/${client_name}/${session_name}"
            ),
            "alice/host1/client/RDP-Tcp#0"
        );
    }

    #[test]
    fn failed_name_calls_leave_the_variable_in_place() {
        let source = FakeSource::default();
        assert_eq!(
            expand(
                &source,
                "${user_name}|${machine_name}|${client_name}|${session_name}"
            ),
            "${user_name}|${machine_name}|${client_name}|${session_name}"
        );
    }

    #[test]
    fn unknown_variables_are_kept() {
        let source = FakeSource::default();
        assert_eq!(expand(&source, "${nothing}"), "${nothing}");
    }
}
