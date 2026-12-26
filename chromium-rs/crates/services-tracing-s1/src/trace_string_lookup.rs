// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::GetThreadType`: maps a thread name to the thread type that the
//! trace shows for it.
//!
//! The C++ type is the pbzero enum `perfetto::protos::chrome_enums::pbzero::
//! ThreadType`. No crate has the protocol, so [`ThreadType`] has the same names
//! without the numeric values, which the C++ code does not compare.

/// `ThreadType`, with the names of the pbzero enum.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThreadType {
    #[default]
    Unspecified,
    BrowserMain,
    RendererMain,
    GpuMain,
    UtilityMain,
    PpapiMain,
    Main,
    ChildIo,
    BrowserIo,
    Io,
    PoolFgWorker,
    Compositor,
    SamplingProfiler,
    CompositorWorker,
    CacheBlockfile,
    Media,
    NetworkService,
    PoolBgWorker,
    PoolFgBlocking,
    PoolBgBlocking,
    PoolService,
    VizCompositor,
    ServiceWorker,
    MemoryInfra,
    AudioOutputdevice,
    GpuMemory,
    GpuVsync,
    BrowserVsync,
    DxaVideodecoder,
    BrowserWatchdog,
    WebrtcNetwork,
    WindowOwner,
    WebrtcSignaling,
    GpuWatchdog,
    Swapper,
    GamepadPolling,
    AudioInputdevice,
    WebrtcWorker,
    Webcrypto,
    Database,
    Proxyresolver,
    Devtoolsadb,
    Networkconfigwatcher,
    WasapiRender,
    LoaderLockSampler,
    CompositorGpu,
}

/// `kThreadTypes` entry: a thread name pattern and the type it gives.
struct ThreadTypeEntry {
    name: &'static [u8],
    thread_type: ThreadType,
}

/// The order matters: the first pattern that matches wins, so the catch-alls
/// come after the names that they would also match.
const THREAD_TYPES: &[ThreadTypeEntry] = &[
    ThreadTypeEntry {
        name: b"CrBrowserMain",
        thread_type: ThreadType::BrowserMain,
    },
    ThreadTypeEntry {
        name: b"CrWebMain",
        thread_type: ThreadType::BrowserMain,
    },
    ThreadTypeEntry {
        name: b"CrRendererMain",
        thread_type: ThreadType::RendererMain,
    },
    ThreadTypeEntry {
        name: b"CrGpuMain",
        thread_type: ThreadType::GpuMain,
    },
    ThreadTypeEntry {
        name: b"CrUtilityMain",
        thread_type: ThreadType::UtilityMain,
    },
    ThreadTypeEntry {
        name: b"CrPPAPIMain",
        thread_type: ThreadType::PpapiMain,
    },
    // Catch-all, should appear after all the other main threads.
    ThreadTypeEntry {
        name: b"Cr*Main",
        thread_type: ThreadType::Main,
    },
    ThreadTypeEntry {
        name: b"Chrome_ChildIOThread",
        thread_type: ThreadType::ChildIo,
    },
    ThreadTypeEntry {
        name: b"Chrome_IOThread",
        thread_type: ThreadType::BrowserIo,
    },
    ThreadTypeEntry {
        name: b"Web_IOThread",
        thread_type: ThreadType::BrowserIo,
    },
    // Catch-all, should appear after the other I/O threads.
    ThreadTypeEntry {
        name: b"Chrome*IOThread",
        thread_type: ThreadType::Io,
    },
    ThreadTypeEntry {
        name: b"ThreadPoolForegroundWorker*",
        thread_type: ThreadType::PoolFgWorker,
    },
    ThreadTypeEntry {
        name: b"Compositor",
        thread_type: ThreadType::Compositor,
    },
    ThreadTypeEntry {
        name: b"StackSamplingProfiler",
        thread_type: ThreadType::SamplingProfiler,
    },
    ThreadTypeEntry {
        name: b"CompositorTileWorker*",
        thread_type: ThreadType::CompositorWorker,
    },
    ThreadTypeEntry {
        name: b"CacheThread_BlockFile",
        thread_type: ThreadType::CacheBlockfile,
    },
    ThreadTypeEntry {
        name: b"Media",
        thread_type: ThreadType::Media,
    },
    ThreadTypeEntry {
        name: b"NetworkService",
        thread_type: ThreadType::NetworkService,
    },
    ThreadTypeEntry {
        name: b"ThreadPoolBackgroundWorker*",
        thread_type: ThreadType::PoolBgWorker,
    },
    ThreadTypeEntry {
        name: b"ThreadPool*ForegroundBlocking*",
        thread_type: ThreadType::PoolFgBlocking,
    },
    ThreadTypeEntry {
        name: b"ThreadPool*BackgroundBlocking*",
        thread_type: ThreadType::PoolBgBlocking,
    },
    ThreadTypeEntry {
        name: b"ThreadPoolService*",
        thread_type: ThreadType::PoolService,
    },
    ThreadTypeEntry {
        name: b"VizCompositor*",
        thread_type: ThreadType::VizCompositor,
    },
    ThreadTypeEntry {
        name: b"ServiceWorker*",
        thread_type: ThreadType::ServiceWorker,
    },
    ThreadTypeEntry {
        name: b"MemoryInfra",
        thread_type: ThreadType::MemoryInfra,
    },
    ThreadTypeEntry {
        name: b"AudioOutputDevice",
        thread_type: ThreadType::AudioOutputdevice,
    },
    ThreadTypeEntry {
        name: b"GpuMemoryThread",
        thread_type: ThreadType::GpuMemory,
    },
    ThreadTypeEntry {
        name: b"GpuVSyncThread",
        thread_type: ThreadType::GpuVsync,
    },
    ThreadTypeEntry {
        name: b"VSyncThread",
        thread_type: ThreadType::BrowserVsync,
    },
    ThreadTypeEntry {
        name: b"DXVAVideoDecoderThread",
        thread_type: ThreadType::DxaVideodecoder,
    },
    ThreadTypeEntry {
        name: b"BrowserWatchdog",
        thread_type: ThreadType::BrowserWatchdog,
    },
    ThreadTypeEntry {
        name: b"WebRTC_Network",
        thread_type: ThreadType::WebrtcNetwork,
    },
    ThreadTypeEntry {
        name: b"Window owner thread",
        thread_type: ThreadType::WindowOwner,
    },
    ThreadTypeEntry {
        name: b"WebRTC_Signaling",
        thread_type: ThreadType::WebrtcSignaling,
    },
    ThreadTypeEntry {
        name: b"GpuWatchdog",
        thread_type: ThreadType::GpuWatchdog,
    },
    ThreadTypeEntry {
        name: b"swapper",
        thread_type: ThreadType::Swapper,
    },
    ThreadTypeEntry {
        name: b"Gamepad polling thread",
        thread_type: ThreadType::GamepadPolling,
    },
    ThreadTypeEntry {
        name: b"AudioInputDevice",
        thread_type: ThreadType::AudioInputdevice,
    },
    ThreadTypeEntry {
        name: b"WebRTC_Worker",
        thread_type: ThreadType::WebrtcWorker,
    },
    ThreadTypeEntry {
        name: b"WebCrypto",
        thread_type: ThreadType::Webcrypto,
    },
    ThreadTypeEntry {
        name: b"Database thread",
        thread_type: ThreadType::Database,
    },
    ThreadTypeEntry {
        name: b"Proxy Resolver",
        thread_type: ThreadType::Proxyresolver,
    },
    ThreadTypeEntry {
        name: b"Chrome_DevToolsADBThread",
        thread_type: ThreadType::Devtoolsadb,
    },
    ThreadTypeEntry {
        name: b"NetworkConfigWatcher",
        thread_type: ThreadType::Networkconfigwatcher,
    },
    ThreadTypeEntry {
        name: b"wasapi_render_thread",
        thread_type: ThreadType::WasapiRender,
    },
    ThreadTypeEntry {
        name: b"LoaderLockSampler",
        thread_type: ThreadType::LoaderLockSampler,
    },
    ThreadTypeEntry {
        name: b"CompositorGpuThread",
        thread_type: ThreadType::CompositorGpu,
    },
];

/// `tracing::GetThreadType`. The name is a C string, so it ends at the first NUL
/// byte. Names that match no pattern give [`ThreadType::Unspecified`].
pub fn get_thread_type(thread_name: &[u8]) -> ThreadType {
    let thread_name = thread_name
        .split(|&byte| byte == 0)
        .next()
        .unwrap_or_default();
    THREAD_TYPES
        .iter()
        .find(|entry| match_pattern(thread_name, entry.name))
        .map_or(ThreadType::Unspecified, |entry| entry.thread_type)
}

/// `base::MatchPattern` (base/strings/pattern.h), which no crate has. `*` matches
/// any sequence of bytes, `?` matches one byte, and the match is case sensitive.
fn match_pattern(string: &[u8], pattern: &[u8]) -> bool {
    let (mut s, mut p) = (0, 0);
    // The position in the pattern after the last `*`, and the string position
    // that it was tried at. The star is retried one byte further on a mismatch.
    let mut star: Option<(usize, usize)> = None;
    while s < string.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p + 1, s));
                p += 1;
            }
            Some(&byte) if byte == b'?' || Some(&byte) == string.get(s) => {
                s += 1;
                p += 1;
            }
            _ => match star {
                Some((star_p, star_s)) => {
                    star = Some((star_p, star_s + 1));
                    p = star_p;
                    s = star_s + 1;
                }
                None => return false,
            },
        }
    }
    pattern
        .get(p..)
        .unwrap_or_default()
        .iter()
        .all(|&byte| byte == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_threads() {
        assert_eq!(get_thread_type(b"CrBrowserMain"), ThreadType::BrowserMain);
        assert_eq!(get_thread_type(b"CrWebMain"), ThreadType::BrowserMain);
        assert_eq!(get_thread_type(b"CrRendererMain"), ThreadType::RendererMain);
        assert_eq!(get_thread_type(b"CrSomethingMain"), ThreadType::Main);
    }

    #[test]
    fn io_threads() {
        assert_eq!(
            get_thread_type(b"Chrome_ChildIOThread"),
            ThreadType::ChildIo
        );
        assert_eq!(get_thread_type(b"Chrome_IOThread"), ThreadType::BrowserIo);
        assert_eq!(get_thread_type(b"Chrome_OtherIOThread"), ThreadType::Io);
    }

    #[test]
    fn patterns_and_unknown_names() {
        assert_eq!(
            get_thread_type(b"ThreadPoolForegroundWorker3"),
            ThreadType::PoolFgWorker
        );
        assert_eq!(
            get_thread_type(b"ThreadPoolForegroundBlockingX"),
            ThreadType::PoolFgBlocking
        );
        assert_eq!(get_thread_type(b"Media"), ThreadType::Media);
        assert_eq!(get_thread_type(b"media"), ThreadType::Unspecified);
        assert_eq!(get_thread_type(b""), ThreadType::Unspecified);
        assert_eq!(get_thread_type(b"Media\0ignored"), ThreadType::Media);
    }

    #[test]
    fn match_pattern_wildcards() {
        assert!(match_pattern(b"abc", b"abc"));
        assert!(match_pattern(b"abc", b"a?c"));
        assert!(!match_pattern(b"abc", b"a?"));
        assert!(match_pattern(b"abc", b"*"));
        assert!(match_pattern(b"", b"*"));
        assert!(match_pattern(b"abcabc", b"*b*c"));
        assert!(!match_pattern(b"abc", b"*d"));
        assert!(match_pattern(b"a*b", b"a*"));
    }
}
