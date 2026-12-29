// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/util/registry_util.h` and `.cc`.
//!
//! The registry and the file calls go through [`WindowsApi`]. The C++ code
//! holds an open `base::File` in `ProgramCompare`, and so does this port.

use crate::windows_api::{
    FileIdentity, RootKey, WindowsApi, DELETE, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
    KEY_QUERY_VALUE, KEY_SET_VALUE,
};

/// `installer::DeleteRegistryKey(root_key, key_path, wow64_access)`. A key
/// that does not exist counts as deleted.
pub fn delete_registry_key<W: WindowsApi>(
    api: &W,
    root_key: RootKey,
    key_path: &str,
    wow64_access: u32,
) -> bool {
    match api.reg_open(root_key, key_path, DELETE | wow64_access) {
        Err(ERROR_FILE_NOT_FOUND) => true,
        Err(_) => false,
        Ok(target_key) => api.reg_delete_subkey(&target_key, "") == ERROR_SUCCESS,
    }
}

/// `installer::DeleteRegistryValue(reg_root, key_path, wow64_access,
/// value_name)`. A value that does not exist counts as deleted.
pub fn delete_registry_value<W: WindowsApi>(
    api: &W,
    reg_root: RootKey,
    key_path: &str,
    wow64_access: u32,
    value_name: &str,
) -> bool {
    let result = match api.reg_open(reg_root, key_path, KEY_SET_VALUE | wow64_access) {
        Ok(key) => api.reg_delete_value(&key, Some(value_name)),
        Err(error) => error,
    };
    result == ERROR_SUCCESS || result == ERROR_FILE_NOT_FOUND
}

/// `installer::ConditionalDeleteResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionalDeleteResult {
    /// The condition was not satisfied.
    NotFound,
    /// The condition was satisfied and the delete succeeded.
    Deleted,
    /// The condition was satisfied but the delete failed.
    DeleteFailed,
}

/// `installer::RegistryValuePredicate`.
pub trait RegistryValuePredicate {
    /// `Evaluate(value)`.
    fn evaluate(&self, value: &str) -> bool;
}

/// `installer::DeleteRegistryKeyIf`. Deletes `key_to_delete_path` when the
/// value `value_name` of `key_to_test_path` satisfies `predicate`. A `None`
/// name is the default value.
pub fn delete_registry_key_if<W: WindowsApi>(
    api: &W,
    root_key: RootKey,
    key_to_delete_path: &str,
    key_to_test_path: &str,
    wow64_access: u32,
    value_name: Option<&str>,
    predicate: &dyn RegistryValuePredicate,
) -> ConditionalDeleteResult {
    let Ok(key) = api.reg_open(root_key, key_to_test_path, KEY_QUERY_VALUE | wow64_access) else {
        return ConditionalDeleteResult::NotFound;
    };
    let Ok(actual_value) = api.reg_read_string(&key, value_name) else {
        return ConditionalDeleteResult::NotFound;
    };
    if !predicate.evaluate(&actual_value) {
        return ConditionalDeleteResult::NotFound;
    }
    // `key.Close()` before the delete.
    drop(key);
    if delete_registry_key(api, root_key, key_to_delete_path, wow64_access) {
        ConditionalDeleteResult::Deleted
    } else {
        ConditionalDeleteResult::DeleteFailed
    }
}

/// `installer::DeleteRegistryValueIf`. Deletes the value `value_name` of
/// `key_path` when it satisfies `predicate`. A `None` name is the default
/// value.
pub fn delete_registry_value_if<W: WindowsApi>(
    api: &W,
    root_key: RootKey,
    key_path: &str,
    wow64_access: u32,
    value_name: Option<&str>,
    predicate: &dyn RegistryValuePredicate,
) -> ConditionalDeleteResult {
    let Ok(key) = api.reg_open(
        root_key,
        key_path,
        KEY_QUERY_VALUE | KEY_SET_VALUE | wow64_access,
    ) else {
        return ConditionalDeleteResult::NotFound;
    };
    let Ok(actual_value) = api.reg_read_string(&key, value_name) else {
        return ConditionalDeleteResult::NotFound;
    };
    if !predicate.evaluate(&actual_value) {
        return ConditionalDeleteResult::NotFound;
    }
    if api.reg_delete_value(&key, value_name) != ERROR_SUCCESS {
        ConditionalDeleteResult::DeleteFailed
    } else {
        ConditionalDeleteResult::Deleted
    }
}

/// `installer::ValueEquals`: matches a value equal to the given string.
#[derive(Debug)]
pub struct ValueEquals {
    /// `value_to_match_`.
    value_to_match: String,
}

impl ValueEquals {
    /// `ValueEquals(value_to_match)`.
    pub fn new(value_to_match: &str) -> Self {
        Self {
            value_to_match: value_to_match.to_string(),
        }
    }
}

impl RegistryValuePredicate for ValueEquals {
    /// `ValueEquals::Evaluate(value)`.
    fn evaluate(&self, value: &str) -> bool {
        value == self.value_to_match
    }
}

/// `installer::ProgramCompare`: matches a value whose program is the same
/// file as `path_to_match`, by path or by file identity.
pub struct ProgramCompare<'a, W: WindowsApi> {
    api: &'a W,
    /// `path_to_match_`.
    path_to_match: String,
    /// `file_`: the open file, if it could be opened and queried.
    file: Option<W::File>,
    /// `file_info_`: the identity of `file_`. Zero when there is no file.
    file_info: FileIdentity,
}

impl<'a, W: WindowsApi> ProgramCompare<'a, W> {
    /// `ProgramCompare(path_to_match)`. When the file cannot be opened or
    /// queried, the comparison falls back to paths only.
    pub fn new(api: &'a W, path_to_match: &str) -> Self {
        debug_assert!(!path_to_match.is_empty());
        let mut file = open_for_info(api, path_to_match);
        let mut file_info = FileIdentity::default();
        if let Some(opened) = &file {
            match get_info(api, opened) {
                Some(info) => file_info = info,
                None => file = None,
            }
        }
        Self {
            api,
            path_to_match: path_to_match.to_string(),
            file,
            file_info,
        }
    }

    /// `EvaluatePath(path)`: whether `path` is the program to match.
    pub fn evaluate_path(&self, path: &str) -> bool {
        // The simple case first: do the paths match?
        if self.api.compare_string_ignore_case(
            &self.path_to_match.encode_utf16().collect::<Vec<u16>>(),
            &path.encode_utf16().collect::<Vec<u16>>(),
        ) {
            return true;
        }

        // If the paths differ and the expected file could not be opened, do
        // what can be done: the answer is no.
        if self.file.is_none() {
            return false;
        }

        // Open the program and see whether it is the expected file.
        let Some(file) = open_for_info(self.api, path) else {
            return false;
        };
        match get_info(self.api, &file) {
            Some(info) => info == self.file_info,
            None => false,
        }
    }
}

impl<W: WindowsApi> RegistryValuePredicate for ProgramCompare<'_, W> {
    /// `ProgramCompare::Evaluate(value)`: the value is a command line, such as
    /// `"c:\foo\chrome.exe" -- "%1"`, and its program is compared.
    fn evaluate(&self, value: &str) -> bool {
        let program = program_of_command_line(value);
        if program.is_empty() {
            return false;
        }
        self.evaluate_path(&program)
    }
}

/// `ProgramCompare::OpenForInfo(path, file)`.
fn open_for_info<W: WindowsApi>(api: &W, path: &str) -> Option<W::File> {
    api.open_file_for_info(path)
}

/// `ProgramCompare::GetInfo(file, info)`.
fn get_info<W: WindowsApi>(api: &W, file: &W::File) -> Option<FileIdentity> {
    api.file_info(file)
}

/// `base::CommandLine::FromString(value).GetProgram()`. The value is trimmed,
/// and its first argument is read the way `CommandLineToArgvW` reads it: a
/// quote turns quoting on and off anywhere in the argument and is removed, a
/// pair of quotes inside quoted text is one quote, a run of backslashes before
/// a quote is halved (an odd run also gives a quote), and a space or a tab
/// outside quotes ends the argument.
fn program_of_command_line(value: &str) -> String {
    let mut chars = value.trim().chars().peekable();
    let mut program = String::new();
    let mut in_quotes = false;
    while let Some(&c) = chars.peek() {
        if !in_quotes && (c == ' ' || c == '\t') {
            break;
        }
        if c == '\\' {
            let mut backslashes = 0usize;
            while chars.peek() == Some(&'\\') {
                chars.next();
                backslashes += 1;
            }
            if chars.peek() == Some(&'"') {
                chars.next();
                program.extend(std::iter::repeat_n('\\', backslashes / 2));
                if backslashes % 2 == 1 {
                    program.push('"');
                } else {
                    in_quotes = !in_quotes;
                }
            } else {
                program.extend(std::iter::repeat_n('\\', backslashes));
            }
            continue;
        }
        chars.next();
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                chars.next();
                program.push('"');
            } else {
                in_quotes = !in_quotes;
            }
        } else {
            program.push(c);
        }
    }
    program
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use super::*;
    use crate::test_support::{FakeWindows, TempDir};

    /// A predicate that checks the value it is given, and counts the calls.
    /// With `expected` set, a call with another value fails the test.
    struct ScriptedPredicate {
        expected: Option<String>,
        result: bool,
        calls: Cell<u32>,
    }

    impl ScriptedPredicate {
        /// The predicate must not be called.
        fn never() -> Self {
            Self {
                expected: Some("<not called>".to_string()),
                result: false,
                calls: Cell::new(0),
            }
        }

        /// The predicate is called once with `expected`, and returns `result`.
        fn once(expected: &str, result: bool) -> Self {
            Self {
                expected: Some(expected.to_string()),
                result,
                calls: Cell::new(0),
            }
        }
    }

    impl RegistryValuePredicate for ScriptedPredicate {
        fn evaluate(&self, value: &str) -> bool {
            self.calls.set(self.calls.get() + 1);
            if let Some(expected) = &self.expected {
                assert_eq!(expected, value);
            }
            self.result
        }
    }

    const ROOT: RootKey = RootKey::CurrentUser;
    const WOW64_DEFAULT: u32 = 0;

    #[test]
    fn test_delete_registry_key_if() {
        let api = FakeWindows::new();
        let parent = r"SomeKey\ToDelete";
        let child = format!(r"{parent}\ChildKey\WithAValue");
        let value_name = Some("some_value_name");
        let value = "hi mom";

        // Nothing to delete if the keys are not even there.
        {
            let pred = ScriptedPredicate::never();
            assert_eq!(
                ConditionalDeleteResult::NotFound,
                delete_registry_key_if(
                    &api,
                    ROOT,
                    parent,
                    &child,
                    WOW64_DEFAULT,
                    value_name,
                    &pred
                )
            );
            assert_eq!(pred.calls.get(), 0);
            assert!(!api.key_exists(ROOT, parent));
        }

        // Parent exists, but not child: no delete.
        {
            let pred = ScriptedPredicate::never();
            api.create_key(ROOT, parent);
            assert_eq!(
                ConditionalDeleteResult::NotFound,
                delete_registry_key_if(
                    &api,
                    ROOT,
                    parent,
                    &child,
                    WOW64_DEFAULT,
                    value_name,
                    &pred
                )
            );
            assert_eq!(pred.calls.get(), 0);
            assert!(api.key_exists(ROOT, parent));
        }

        // Child exists, but no value: no delete.
        {
            let pred = ScriptedPredicate::never();
            api.create_key(ROOT, &child);
            assert_eq!(
                ConditionalDeleteResult::NotFound,
                delete_registry_key_if(
                    &api,
                    ROOT,
                    parent,
                    &child,
                    WOW64_DEFAULT,
                    value_name,
                    &pred
                )
            );
            assert_eq!(pred.calls.get(), 0);
            assert!(api.key_exists(ROOT, parent));
        }

        // Value exists, but does not match: no delete.
        {
            let pred = ScriptedPredicate::once("foosball!", false);
            api.write_string(ROOT, &child, value_name, "foosball!");
            assert_eq!(
                ConditionalDeleteResult::NotFound,
                delete_registry_key_if(
                    &api,
                    ROOT,
                    parent,
                    &child,
                    WOW64_DEFAULT,
                    value_name,
                    &pred
                )
            );
            assert_eq!(pred.calls.get(), 1);
            assert!(api.key_exists(ROOT, parent));
        }

        // Value exists, and matches: delete.
        {
            let pred = ScriptedPredicate::once(value, true);
            api.write_string(ROOT, &child, value_name, value);
            assert_eq!(
                ConditionalDeleteResult::Deleted,
                delete_registry_key_if(
                    &api,
                    ROOT,
                    parent,
                    &child,
                    WOW64_DEFAULT,
                    value_name,
                    &pred
                )
            );
            assert_eq!(pred.calls.get(), 1);
            assert!(!api.key_exists(ROOT, parent));
        }

        // Default value exists and matches: delete.
        {
            let pred = ScriptedPredicate::once(value, true);
            api.write_string(ROOT, &child, None, value);
            assert_eq!(
                ConditionalDeleteResult::Deleted,
                delete_registry_key_if(&api, ROOT, parent, &child, WOW64_DEFAULT, None, &pred)
            );
            assert_eq!(pred.calls.get(), 1);
            assert!(!api.key_exists(ROOT, parent));
        }
    }

    #[test]
    fn test_delete_registry_value_if() {
        let key_path = r"SomeKey\ToDelete";
        let value_name = Some("some_value_name");
        let value = "hi mom";

        {
            let api = FakeWindows::new();
            // Nothing to delete if the key is not even there.
            {
                let pred = ScriptedPredicate::never();
                assert_eq!(
                    ConditionalDeleteResult::NotFound,
                    delete_registry_value_if(
                        &api,
                        ROOT,
                        key_path,
                        WOW64_DEFAULT,
                        value_name,
                        &pred
                    )
                );
                assert_eq!(pred.calls.get(), 0);
                assert!(!api.key_exists(ROOT, key_path));
            }

            // Key exists, but no value: no delete.
            {
                let pred = ScriptedPredicate::never();
                api.create_key(ROOT, key_path);
                assert_eq!(
                    ConditionalDeleteResult::NotFound,
                    delete_registry_value_if(
                        &api,
                        ROOT,
                        key_path,
                        WOW64_DEFAULT,
                        value_name,
                        &pred
                    )
                );
                assert_eq!(pred.calls.get(), 0);
                assert!(api.key_exists(ROOT, key_path));
            }

            // Value exists, but does not match: no delete.
            {
                let pred = ScriptedPredicate::once("foosball!", false);
                api.write_string(ROOT, key_path, value_name, "foosball!");
                assert_eq!(
                    ConditionalDeleteResult::NotFound,
                    delete_registry_value_if(
                        &api,
                        ROOT,
                        key_path,
                        WOW64_DEFAULT,
                        value_name,
                        &pred
                    )
                );
                assert!(api.key_exists(ROOT, key_path));
                assert!(api.value_exists(ROOT, key_path, value_name));
            }

            // Value exists, and matches: delete.
            {
                let pred = ScriptedPredicate::once(value, true);
                api.write_string(ROOT, key_path, value_name, value);
                assert_eq!(
                    ConditionalDeleteResult::Deleted,
                    delete_registry_value_if(
                        &api,
                        ROOT,
                        key_path,
                        WOW64_DEFAULT,
                        value_name,
                        &pred
                    )
                );
                assert!(api.key_exists(ROOT, key_path));
                assert!(!api.value_exists(ROOT, key_path, value_name));
            }
        }

        // The default value matches: delete it, with the empty name.
        {
            let api = FakeWindows::new();
            let pred = ScriptedPredicate::once(value, true);
            api.write_string(ROOT, key_path, Some(""), value);
            assert_eq!(
                ConditionalDeleteResult::Deleted,
                delete_registry_value_if(&api, ROOT, key_path, WOW64_DEFAULT, Some(""), &pred)
            );
            assert!(api.key_exists(ROOT, key_path));
            assert!(!api.value_exists(ROOT, key_path, None));
        }

        // The default value matches: delete it, with no name.
        {
            let api = FakeWindows::new();
            let pred = ScriptedPredicate::once(value, true);
            api.write_string(ROOT, key_path, None, value);
            assert_eq!(
                ConditionalDeleteResult::Deleted,
                delete_registry_value_if(&api, ROOT, key_path, WOW64_DEFAULT, None, &pred)
            );
            assert!(api.key_exists(ROOT, key_path));
            assert!(!api.value_exists(ROOT, key_path, None));
        }
    }

    #[test]
    fn test_value_equals() {
        let pred = ValueEquals::new("howdy");

        assert!(!pred.evaluate(""));
        assert!(!pred.evaluate("Howdy"));
        assert!(!pred.evaluate("howdy!"));
        assert!(!pred.evaluate("!howdy"));
        assert!(pred.evaluate("howdy"));
    }

    #[test]
    fn test_program_of_command_line() {
        let cases = [
            (r#""C:\a b\chrome.exe" -- "%1""#, r"C:\a b\chrome.exe"),
            (r"  C:\x.exe  arg", r"C:\x.exe"),
            (r#"C:\a"b c"d.exe x"#, r"C:\ab cd.exe"),
            (r#""C:\unterminated"#, r"C:\unterminated"),
            (r#"a\\\"b.exe"#, r#"a\"b.exe"#),
            ("\"a\"\"b c\"", "a\"b c"),
            ("\"\"", ""),
            ("", ""),
        ];
        for (value, expected) in cases {
            assert_eq!(program_of_command_line(value), expected, "{value}");
        }
    }

    #[test]
    fn test_program_compare() {
        let api = FakeWindows::new();
        let test_dir = TempDir::new();
        let some_long_dir = Path::new(test_dir.path()).join("Some Long Directory Name");
        let expect = some_long_dir.join("file.txt");
        let expect_upcase = some_long_dir.join("FILE.txt");
        let other = some_long_dir.join("otherfile.txt");
        let expect = expect.to_string_lossy().into_owned();
        let expect_upcase = expect_upcase.to_string_lossy().into_owned();
        let other = other.to_string_lossy().into_owned();
        let quoted = |path: &str| format!("\"{path}\"");

        // Tests where the expected file does not exist.

        // Paths do not match.
        assert!(!ProgramCompare::new(&api, &expect).evaluate(&quoted(&other)));
        // Paths match exactly.
        assert!(ProgramCompare::new(&api, &expect).evaluate(&quoted(&expect)));
        // Paths differ by case.
        assert!(ProgramCompare::new(&api, &expect).evaluate(&quoted(&expect_upcase)));

        // Tests where the expected file exists.
        assert!(std::fs::create_dir_all(&some_long_dir).is_ok());
        assert!(std::fs::write(&expect, b"data").is_ok());
        // Paths do not match.
        assert!(!ProgramCompare::new(&api, &expect).evaluate(&quoted(&other)));
        // Paths match exactly.
        assert!(ProgramCompare::new(&api, &expect).evaluate(&quoted(&expect)));
        // Paths differ by case.
        assert!(ProgramCompare::new(&api, &expect).evaluate(&quoted(&expect_upcase)));

        // The strings do not match, but the same file is indicated by the short
        // name. The fake registers that name for the file.
        let short_expect = format!("{expect}~short");
        api.set_short_name(&expect, &short_expect);
        assert!(ProgramCompare::new(&api, &expect).evaluate(&quoted(&short_expect)));
    }
}
