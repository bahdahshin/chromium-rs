// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/app_launch_prefetch/app_launch_prefetch.{h,cc}`.
//!
//! The C++ asks `base::win::GetVersion()` for the Windows version. Here the
//! caller says whether the system is Windows 11 or later, as the argument
//! `win11_or_later`. The file is built for Windows only; its functions have no
//! preprocessor condition, so they are ported as they are.

/// `app_launch_prefetch::SubprocessType`: the splits of App Launch PreFetch
/// (ALPF) by process type and subtype.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubprocessType {
    Browser,
    BrowserBackground,
    CatchAll,
    Crashpad,
    CrashpadFallback,
    Extension,
    /// Extension renderer process loading a child renderer module instead of
    /// the main browser module.
    ExtensionChildModule,
    Gpu,
    GpuInfo,
    Ppapi,
    Renderer,
    /// Normal renderer process loading a child renderer module instead of the
    /// main browser module.
    RendererChildModule,
    UtilityAudio,
    UtilityNetworkService,
    UtilityStorage,
    UtilityOther,
}

// /prefetch:# arguments to use when launching various process types. It has
// been observed that when file reads are consistent for 3 process launches with
// the same /prefetch:# argument, the Windows prefetcher starts issuing reads in
// batch at process launch. Because reads depend on the process type, the
// prefetcher wouldn't be able to observe consistent reads if no /prefetch:#
// arguments were used. Note that the browser process has no /prefetch:#
// argument; as such all other processes must have one in order to avoid
// polluting its profile.
//
// On Windows versions before Win11 21H2 the value must always be in [1, 8];
// otherwise it is treated as 0 by the Windows prefetcher and will interfere
// with the main process launch.
//
// On Windows 11 21H2 and later the prefetch range was expanded to be [1,16].

/// (switch, bucket) pairs: `kPrefetchArgument1` to `kPrefetchArgument16`.
const PREFETCH_ARGUMENT: [(&str, u32); 16] = [
    ("/prefetch:1", 1),
    ("/prefetch:2", 2),
    ("/prefetch:3", 3),
    ("/prefetch:4", 4),
    ("/prefetch:5", 5),
    ("/prefetch:6", 6),
    ("/prefetch:7", 7),
    ("/prefetch:8", 8),
    ("/prefetch:9", 9),
    ("/prefetch:10", 10),
    ("/prefetch:11", 11),
    ("/prefetch:12", 12),
    ("/prefetch:13", 13),
    ("/prefetch:14", 14),
    ("/prefetch:15", 15),
    ("/prefetch:16", 16),
];

/// `kPrefetchArgumentN`: the switch and bucket with number `n` (1 to 16).
const fn argument(n: usize) -> (&'static str, u32) {
    PREFETCH_ARGUMENT[n - 1]
}

/// `GetPrefetchInfo`: the switch and bucket for `process_type`.
///
/// # Panics
///
/// Panics for [`SubprocessType::Browser`], which has no prefetch argument. The
/// C++ calls NOTREACHED() there.
fn get_prefetch_info(process_type: SubprocessType, win11_or_later: bool) -> (&'static str, u32) {
    use SubprocessType::*;
    if win11_or_later {
        // These are the prefetch arguments used on Windows versions for Win11
        // and later. There are fewer processes using the same values and this
        // should lead to better App Launch PreFetch (ALPF) behavior.

        // kPrefetchArgument8 is currently unused.
        match process_type {
            Browser => panic!("NOTREACHED: the browser process has no prefetch argument"),
            Renderer => argument(1),
            Gpu => argument(2),
            Ppapi => argument(3),
            Crashpad => argument(4),
            BrowserBackground => argument(5),
            RendererChildModule => argument(6),
            CrashpadFallback => argument(7),
            Extension => argument(9),
            GpuInfo => argument(10),
            UtilityNetworkService => argument(11),
            UtilityAudio => argument(12),
            UtilityStorage => argument(13),
            UtilityOther => argument(14),
            ExtensionChildModule => argument(15),
            CatchAll => argument(16),
        }
    } else {
        // These are the prefetch arguments used on Windows versions before
        // Win11 21H2. There are multiple processes using the same values and
        // this leads to less than optimal App Launch PreFetch (ALPF) behavior.
        match process_type {
            Browser => panic!("NOTREACHED: the browser process has no prefetch argument"),
            Renderer => argument(1),
            Gpu => argument(2),
            Extension => argument(2),
            Ppapi => argument(3),
            UtilityNetworkService => argument(3),
            Crashpad => argument(4),
            BrowserBackground => argument(5),
            RendererChildModule | ExtensionChildModule => argument(6),
            CrashpadFallback => argument(7),
            GpuInfo => argument(8),
            UtilityAudio => argument(8),
            UtilityStorage => argument(8),
            UtilityOther => argument(8),
            CatchAll => argument(8),
        }
    }
}

/// `app_launch_prefetch::GetPrefetchSwitch`: the switch to add to a command
/// line so that the Windows prefetcher uses the profile of `process_type`.
///
/// # Panics
///
/// Panics for [`SubprocessType::Browser`], as [`get_prefetch_info`] does.
pub fn get_prefetch_switch(process_type: SubprocessType, win11_or_later: bool) -> &'static str {
    get_prefetch_info(process_type, win11_or_later).0
}

/// `app_launch_prefetch::GetPrefetchBucket`: the bucket number in the switch of
/// `process_type`.
///
/// # Panics
///
/// Panics for [`SubprocessType::Browser`], as [`get_prefetch_info`] does.
pub fn get_prefetch_bucket(process_type: SubprocessType, win11_or_later: bool) -> u32 {
    get_prefetch_info(process_type, win11_or_later).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_the_switch_names() {
        for (index, (switch, bucket)) in PREFETCH_ARGUMENT.iter().enumerate() {
            assert_eq!(format!("/prefetch:{}", index + 1), *switch);
            assert_eq!(index as u32 + 1, *bucket);
        }
    }

    #[test]
    fn win11_arguments() {
        assert_eq!(
            "/prefetch:1",
            get_prefetch_switch(SubprocessType::Renderer, true)
        );
        assert_eq!(2, get_prefetch_bucket(SubprocessType::Gpu, true));
        assert_eq!(3, get_prefetch_bucket(SubprocessType::Ppapi, true));
        assert_eq!(4, get_prefetch_bucket(SubprocessType::Crashpad, true));
        assert_eq!(
            5,
            get_prefetch_bucket(SubprocessType::BrowserBackground, true)
        );
        assert_eq!(
            6,
            get_prefetch_bucket(SubprocessType::RendererChildModule, true)
        );
        assert_eq!(
            7,
            get_prefetch_bucket(SubprocessType::CrashpadFallback, true)
        );
        // Extension uses 9 on Win11, not 2 as before.
        assert_eq!(9, get_prefetch_bucket(SubprocessType::Extension, true));
        assert_eq!(10, get_prefetch_bucket(SubprocessType::GpuInfo, true));
        assert_eq!(
            11,
            get_prefetch_bucket(SubprocessType::UtilityNetworkService, true)
        );
        assert_eq!(12, get_prefetch_bucket(SubprocessType::UtilityAudio, true));
        assert_eq!(
            13,
            get_prefetch_bucket(SubprocessType::UtilityStorage, true)
        );
        assert_eq!(14, get_prefetch_bucket(SubprocessType::UtilityOther, true));
        assert_eq!(
            15,
            get_prefetch_bucket(SubprocessType::ExtensionChildModule, true)
        );
        assert_eq!(16, get_prefetch_bucket(SubprocessType::CatchAll, true));
    }

    #[test]
    fn pre_win11_arguments_share_values() {
        assert_eq!(2, get_prefetch_bucket(SubprocessType::Gpu, false));
        assert_eq!(2, get_prefetch_bucket(SubprocessType::Extension, false));
        assert_eq!(3, get_prefetch_bucket(SubprocessType::Ppapi, false));
        assert_eq!(
            3,
            get_prefetch_bucket(SubprocessType::UtilityNetworkService, false)
        );
        assert_eq!(
            6,
            get_prefetch_bucket(SubprocessType::RendererChildModule, false)
        );
        assert_eq!(
            6,
            get_prefetch_bucket(SubprocessType::ExtensionChildModule, false)
        );
        assert_eq!(
            7,
            get_prefetch_bucket(SubprocessType::CrashpadFallback, false)
        );
        for process in [
            SubprocessType::GpuInfo,
            SubprocessType::UtilityAudio,
            SubprocessType::UtilityStorage,
            SubprocessType::UtilityOther,
            SubprocessType::CatchAll,
        ] {
            assert_eq!(8, get_prefetch_bucket(process, false), "{process:?}");
            assert_eq!("/prefetch:8", get_prefetch_switch(process, false));
        }
    }

    #[test]
    fn every_switch_is_one_of_the_table_entries() {
        let processes = [
            SubprocessType::BrowserBackground,
            SubprocessType::CatchAll,
            SubprocessType::Crashpad,
            SubprocessType::CrashpadFallback,
            SubprocessType::Extension,
            SubprocessType::ExtensionChildModule,
            SubprocessType::Gpu,
            SubprocessType::GpuInfo,
            SubprocessType::Ppapi,
            SubprocessType::Renderer,
            SubprocessType::RendererChildModule,
            SubprocessType::UtilityAudio,
            SubprocessType::UtilityNetworkService,
            SubprocessType::UtilityStorage,
            SubprocessType::UtilityOther,
        ];
        for win11 in [true, false] {
            for process in processes {
                let bucket = get_prefetch_bucket(process, win11);
                assert!((1..=16).contains(&bucket));
                assert_eq!(
                    format!("/prefetch:{bucket}"),
                    get_prefetch_switch(process, win11)
                );
            }
        }
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn browser_has_no_argument() {
        let _ = get_prefetch_switch(SubprocessType::Browser, true);
    }
}
