// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/suid/common/suid_unsafe_environment_variables.h`.

/// `kSUIDUnsafeEnvironmentVariables`: the variables that the dynamic loader
/// and the C library read in a way that is unsafe for a setuid program. The C
/// array ends with a `NULL`, which is not part of this list.
pub const SUID_UNSAFE_ENVIRONMENT_VARIABLES: &[&str] = &[
    "LD_AOUT_LIBRARY_PATH",
    "LD_AOUT_PRELOAD",
    "GCONV_PATH",
    "GETCONF_DIR",
    "HOSTALIASES",
    "LD_AUDIT",
    "LD_DEBUG",
    "LD_DEBUG_OUTPUT",
    "LD_DYNAMIC_WEAK",
    "LD_LIBRARY_PATH",
    "LD_ORIGIN_PATH",
    "LD_PRELOAD",
    "LD_PROFILE",
    "LD_SHOW_AUXV",
    "LD_USE_LOAD_BIAS",
    "LOCALDOMAIN",
    "LOCPATH",
    "MALLOC_TRACE",
    "NIS_PATH",
    "NLSPATH",
    "RESOLV_HOST_CONF",
    "RES_OPTIONS",
    "TMPDIR",
    "TZDIR",
];

/// The prefix that `SandboxSavedEnvironmentVariable` puts in front of a name.
const SAVED_PREFIX: &[u8] = b"SANDBOX_";

/// `SandboxSavedEnvironmentVariable`: the name under which a variable is kept
/// before the helper clears it, that is `SANDBOX_` followed by `envvar`.
///
/// `envvar` is a C string in the C++ code, so only the bytes before its first
/// NUL byte are used. The name is returned as bytes, so a name that is not
/// UTF-8 is kept as it is. The C++ returns `NULL` when the allocation fails or
/// the size would overflow. The port returns `None` only when the length would
/// overflow `usize`.
#[must_use]
pub fn sandbox_saved_environment_variable(envvar: &[u8]) -> Option<Vec<u8>> {
    let name = match envvar.iter().position(|&b| b == 0) {
        Some(end) => &envvar[..end],
        None => envvar,
    };
    // The C++ code checks `envvar_len > kMaxSizeT - 1 - 8`.
    if name.len() > usize::MAX - 1 - SAVED_PREFIX.len() {
        return None;
    }
    let mut saved = Vec::with_capacity(SAVED_PREFIX.len() + name.len());
    saved.extend_from_slice(SAVED_PREFIX);
    saved.extend_from_slice(name);
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_the_entries_of_the_c_array() {
        assert_eq!(SUID_UNSAFE_ENVIRONMENT_VARIABLES.len(), 24);
        assert_eq!(SUID_UNSAFE_ENVIRONMENT_VARIABLES[0], "LD_AOUT_LIBRARY_PATH");
        assert_eq!(SUID_UNSAFE_ENVIRONMENT_VARIABLES[11], "LD_PRELOAD");
        assert_eq!(SUID_UNSAFE_ENVIRONMENT_VARIABLES[23], "TZDIR");
    }

    #[test]
    fn saved_name_has_the_prefix() {
        assert_eq!(
            sandbox_saved_environment_variable(b"LD_PRELOAD"),
            Some(b"SANDBOX_LD_PRELOAD".to_vec())
        );
    }

    #[test]
    fn saved_name_of_empty_variable_is_the_prefix() {
        assert_eq!(
            sandbox_saved_environment_variable(b""),
            Some(b"SANDBOX_".to_vec())
        );
    }

    #[test]
    fn saved_name_stops_at_nul() {
        assert_eq!(
            sandbox_saved_environment_variable(b"TMP\0DIR"),
            Some(b"SANDBOX_TMP".to_vec())
        );
    }

    #[test]
    fn saved_name_keeps_bytes_that_are_not_utf8() {
        assert_eq!(
            sandbox_saved_environment_variable(&[0xFF, b'A']),
            Some(vec![
                b'S', b'A', b'N', b'D', b'B', b'O', b'X', b'_', 0xFF, b'A'
            ])
        );
    }
}
