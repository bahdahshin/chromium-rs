// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/app/llvm_profile_util.{h,cc}`.
//!
//! The C++ calls `__llvm_profile_get_filename` and `__llvm_profile_set_filename`
//! from the LLVM runtime, and only when the build has `CLANG_PGO_PROFILING`.
//! Those calls are made through the [`LlvmProfileRuntime`] trait here. A caller
//! that has no LLVM runtime does not pass one, and then
//! [`set_llvm_profile_process_type`] does nothing, as the C++ does without PGO.

/// The process types that have a profile prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileProcessType {
    Renderer,
}

/// The two calls that the LLVM profile runtime provides. The name is raw bytes:
/// the runtime passes it to `fopen()` unchanged.
pub trait LlvmProfileRuntime {
    /// `__llvm_profile_get_filename()`. Returns `None` for a null pointer.
    fn get_filename(&self) -> Option<Vec<u8>>;
    /// `__llvm_profile_set_filename(name)`.
    fn set_filename(&mut self, name: &[u8]);
}

/// `GetProfilePrefix`.
fn get_profile_prefix(process_type: ProfileProcessType) -> &'static [u8] {
    match process_type {
        ProfileProcessType::Renderer => b"renderer",
    }
}

/// Returns the profile filename with the prefix for `process_type`, if
/// `current` has a filename that starts with `default-`. Returns an empty
/// vector otherwise.
///
/// The path is handled as raw bytes, as the C++ does. Only `/` separates
/// path components on this platform.
pub fn get_llvm_profile_filename(current: &[u8], process_type: ProfileProcessType) -> Vec<u8> {
    if current.is_empty() {
        return Vec::new();
    }
    // Position of the first byte of the file name.
    let filename_start = current
        .iter()
        .rposition(|&b| b == b'/')
        .map_or(0, |separator| separator + 1);

    // Only a name that starts with "default-" is rewritten. Any other name is
    // left alone.
    let (parent, filename) = current.split_at(filename_start);
    const DEFAULT_PREFIX: &[u8] = b"default-";
    let Some(rest) = filename.strip_prefix(DEFAULT_PREFIX) else {
        return Vec::new();
    };

    let mut result = parent.to_vec();
    result.extend_from_slice(get_profile_prefix(process_type));
    result.push(b'-');
    result.extend_from_slice(rest);
    result
}

/// Replaces the `default-` prefix of the profile filename template of the
/// runtime with the prefix of `process_type`. Does nothing if there is no
/// runtime, or if the runtime has no filename, or if the name does not start
/// with `default-`.
pub fn set_llvm_profile_process_type(
    process_type: ProfileProcessType,
    runtime: Option<&mut dyn LlvmProfileRuntime>,
) {
    let Some(runtime) = runtime else {
        return;
    };
    let Some(current) = runtime.get_filename() else {
        return;
    };
    let new_path = get_llvm_profile_filename(&current, process_type);
    if !new_path.is_empty() {
        runtime.set_filename(&new_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filename(current: &[u8]) -> Vec<u8> {
        get_llvm_profile_filename(current, ProfileProcessType::Renderer)
    }

    #[test]
    fn replaces_default_prefix() {
        // Simple filenames without path.
        assert_eq!(filename(b"default-%2m.profraw"), b"renderer-%2m.profraw");
        assert_eq!(
            filename(b"default-%p-%m.profraw"),
            b"renderer-%p-%m.profraw"
        );
        // POSIX directory paths.
        assert_eq!(
            filename(b"/path/to/profile/default-%2m.profraw"),
            b"/path/to/profile/renderer-%2m.profraw"
        );
        assert_eq!(filename(b"/default-%p.profraw"), b"/renderer-%p.profraw");
        // On non-Windows, backslashes are ordinary filename characters.
        assert_eq!(filename(b"/path/to/profile\\default-%2m.profraw"), b"");
    }

    #[test]
    fn paths_without_default_prefix_are_left_untouched() {
        assert_eq!(filename(b"custom-%p.profraw"), b"");
        assert_eq!(filename(b"/path/to/custom-%p.profraw"), b"");
        assert_eq!(filename(b"default.profraw"), b"");
        assert_eq!(filename(b""), b"");
    }

    #[test]
    fn bytes_that_are_not_utf8_are_kept() {
        assert_eq!(
            filename(b"dir\xff/default-\xfe%p"),
            b"dir\xff/renderer-\xfe%p"
        );
    }

    #[test]
    fn set_process_type_uses_the_runtime() {
        struct FakeRuntime {
            name: Option<Vec<u8>>,
            set_calls: usize,
        }
        impl LlvmProfileRuntime for FakeRuntime {
            fn get_filename(&self) -> Option<Vec<u8>> {
                self.name.clone()
            }
            fn set_filename(&mut self, name: &[u8]) {
                self.name = Some(name.to_vec());
                self.set_calls += 1;
            }
        }

        let mut runtime = FakeRuntime {
            name: Some(b"/tmp/default-%p-%m.profraw".to_vec()),
            set_calls: 0,
        };
        set_llvm_profile_process_type(ProfileProcessType::Renderer, Some(&mut runtime));
        assert_eq!(Some(b"/tmp/renderer-%p-%m.profraw".to_vec()), runtime.name);
        assert_eq!(1, runtime.set_calls);

        // A name without the prefix is not set again.
        set_llvm_profile_process_type(ProfileProcessType::Renderer, Some(&mut runtime));
        assert_eq!(1, runtime.set_calls);

        // No runtime: nothing happens.
        set_llvm_profile_process_type(ProfileProcessType::Renderer, None);
    }

    #[test]
    fn set_process_type_without_a_filename_does_nothing() {
        struct NoName {
            set_calls: usize,
        }
        impl LlvmProfileRuntime for NoName {
            fn get_filename(&self) -> Option<Vec<u8>> {
                None
            }
            fn set_filename(&mut self, _name: &[u8]) {
                self.set_calls += 1;
            }
        }
        let mut runtime = NoName { set_calls: 0 };
        set_llvm_profile_process_type(ProfileProcessType::Renderer, Some(&mut runtime));
        assert_eq!(0, runtime.set_calls);
    }
}
