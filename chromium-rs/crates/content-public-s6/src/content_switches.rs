// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/common/content_switches.h` and `.cc`.
//!
//! The names of the command-line switches of `content`. The values are the
//! switch names as they appear on the command line. The C++ names lose their
//! leading `k` and are written in upper snake case.
//!
//! The C++ header declares 11 more switches that have no definition in the
//! source tree. They are not here, because their values are not known.
//! See `lib.rs`.

// By default, file:// URIs cannot read other file:// URIs. This is an
// override for developers who need the old behavior for testing.
pub const ALLOW_FILE_ACCESS_FROM_FILES: &str = "allow-file-access-from-files";
// Enables TLS/SSL errors on localhost to be ignored (no interstitial,
// no blocking of requests).
pub const ALLOW_INSECURE_LOCALHOST: &str = "allow-insecure-localhost";
// Allows loopback interface to be added in network list for peer connection.
pub const ALLOW_LOOPBACK_IN_PEER_CONNECTION: &str = "allow-loopback-in-peer-connection";
// Allows plugins to be loaded in the command line for testing.
pub const ALLOW_COMMAND_LINE_PLUGINS: &str = "allow-command-line-plugins";
// Bypasses the dialog prompting the user for permission to capture
// cameras and microphones. Useful in automatic tests of video-conferencing
// Web applications.
// This is nearly identical to kUseFakeUIForMediaStream, with the exception
// being that this flag does NOT affect screen-capture.
pub const AUTO_ACCEPT_CAMERA_AND_MICROPHONE_CAPTURE: &str =
    "auto-accept-camera-and-microphone-capture";
// Causes the browser process to crash on startup.
pub const BROWSER_CRASH_TEST: &str = "crash-test";
// Causes the browser process to display a dialog on launch.
pub const BROWSER_STARTUP_DIALOG: &str = "browser-startup-dialog";
// Path to the exe to run for the renderer and plugin subprocesses.
pub const BROWSER_SUBPROCESS_PATH: &str = "browser-subprocess-path";
// Tells whether the code is running browser tests (this changes the startup URL
// used by the content shell and also disables features that can make tests
// flaky [like monitoring of memory pressure]).
pub const BROWSER_TEST: &str = "browser-test";
// After a zygote forks a new process, change the stack canary. This switch is
// useful so not all forked processes use the same canary (a secret value),
// which can be vulnerable to information leaks and brute force attacks. See
// https://crbug.com/1206626.
// This requires that all functions on the stack at the time
// content::RunZygote() is called be compiled without stack canaries.
// Valid values are "enable" or "disable".
pub const CHANGE_STACK_GUARD_ON_FORK: &str = "change-stack-guard-on-fork";
pub const CHANGE_STACK_GUARD_ON_FORK_ENABLED: &str = "enable";
pub const CHANGE_STACK_GUARD_ON_FORK_DISABLED: &str = "disable";
// Disable antialiasing on 2d canvas.
pub const DISABLE2D_CANVAS_ANTIALIASING: &str = "disable-canvas-aa";
// Disables client-visible 3D APIs, in particular WebGL.
// This is controlled by policy and is kept separate from the other
// enable/disable switches to avoid accidentally regressing the policy
// support for controlling access to these APIs.
pub const DISABLE3_DAP_IS: &str = "disable-3d-apis";
// Disable gpu-accelerated 2d canvas.
pub const DISABLE_ACCELERATED2D_CANVAS: &str = "disable-accelerated-2d-canvas";
// Enable in-progress canvas 2d API methods BeginLayer and EndLayer.
pub const ENABLE_CANVAS2_D_LAYERS: &str = "canvas-2d-layers";
// Disables hardware acceleration of video decode, where available.
// Warning: do not remove or rename this flag, as it is used inside ChromeOS
// code to implement the DeviceHardwareVideoDecodingEnabled policy.
pub const DISABLE_ACCELERATED_VIDEO_DECODE: &str = "disable-accelerated-video-decode";
// Disables hardware acceleration of video encode, where available.
pub const DISABLE_ACCELERATED_VIDEO_ENCODE: &str = "disable-accelerated-video-encode";
// Disable limits on the number of backing stores. Can prevent blinking for
// users with many windows/tabs and lots of memory.
pub const DISABLE_BACKING_STORE_LIMIT: &str = "disable-backing-store-limit";
// Disable task throttling of timer tasks from background pages.
pub const DISABLE_BACKGROUND_TIMER_THROTTLING: &str = "disable-background-timer-throttling";
// Disables the BackForwardCache feature.
pub const DISABLE_BACK_FORWARD_CACHE: &str = "disable-back-forward-cache";
// Delays execution of TaskPriority::BEST_EFFORT tasks until shutdown.
pub const DISABLE_BEST_EFFORT_TASKS: &str = "disable-best-effort-tasks";
// Disable one or more Blink runtime-enabled features.
// Use names from runtime_enabled_features.json5, separated by commas.
// Applied after kEnableBlinkFeatures, and after other flags that change these
// features.
pub const DISABLE_BLINK_FEATURES: &str = "disable-blink-features";
// Disable the per-domain blocking for 3D APIs after GPU reset.
// This switch is intended only for tests.
pub const DISABLE_DOMAIN_BLOCKING_FOR3_DAP_IS: &str = "disable-domain-blocking-for-3d-apis";
// Disables the in-process stack traces.
pub const DISABLE_IN_PROCESS_STACK_TRACES: &str = "disable-in-process-stack-traces";
// Disable all versions of WebGL.
pub const DISABLE_WEB_GL: &str = "disable-webgl";
// Disable WebGL2.
pub const DISABLE_WEB_GL2: &str = "disable-webgl2";
// Disable FileSystem API.
pub const DISABLE_FILE_SYSTEM: &str = "disable-file-system";
// Disable user gesture requirement for presentation.
pub const DISABLE_GESTURE_REQUIREMENT_FOR_PRESENTATION: &str =
    "disable-gesture-requirement-for-presentation";
// Disables GPU hardware acceleration.  If software renderer is not in place,
// then the GPU process won't launch.
pub const DISABLE_GPU: &str = "disable-gpu";
// Disable proactive early init of GPU process.
pub const DISABLE_GPU_EARLY_INIT: &str = "disable-gpu-early-init";
// Disable GpuMemoryBuffer backed VideoFrames.
pub const DISABLE_GPU_MEMORY_BUFFER_VIDEO_FRAMES: &str = "disable-gpu-memory-buffer-video-frames";
// For tests, to disable the limit on the number of times the GPU process may be
// restarted.
pub const DISABLE_GPU_PROCESS_CRASH_LIMIT: &str = "disable-gpu-process-crash-limit";
// For tests, to disable falling back to software compositing if the GPU Process
// has crashed, and reached the GPU Process crash limit.
pub const DISABLE_SOFTWARE_COMPOSITING_FALLBACK: &str = "disable-software-compositing-fallback";
// Disable the thread that crashes the GPU process if it stops responding to
// messages.
pub const DISABLE_GPU_WATCHDOG: &str = "disable-gpu-watchdog";
// Disables the IPC flooding protection.
// It is activated by default. Some javascript functions can be used to flood
// the browser process with IPC. This protection limits the rate at which they
// can be used.
pub const DISABLE_IPC_FLOODING_PROTECTION: &str = "disable-ipc-flooding-protection";
// Disables the IgnoreDuplicateNavs feature. This prevent navigations from
// being unintentionally ignored in tests.
pub const DISABLE_IGNORE_DUPLICATE_NAVS_FOR_TESTING: &str =
    "disable-ignore-duplicate-navs-for-testing";
// Disable the RenderThread's HistogramCustomizer.
pub const DISABLE_HISTOGRAM_CUSTOMIZER: &str = "disable-histogram-customizer";
// Don't kill a child process when it sends a bad IPC message.  Apart
// from testing, it is a bad idea from a security perspective to enable
// this switch.
pub const DISABLE_KILL_AFTER_BAD_IPC: &str = "disable-kill-after-bad-ipc";
// Disables LCD text.
pub const DISABLE_LCD_TEXT: &str = "disable-lcd-text";
// Disable LocalStorage.
pub const DISABLE_LOCAL_STORAGE: &str = "disable-local-storage";
// Force logging to be disabled.  Logging is enabled by default in debug
// builds.
pub const DISABLE_LOGGING: &str = "disable-logging";
// Disables using CODECAPI_AVLowLatencyMode when creating DXVA decoders.
pub const DISABLE_LOW_LATENCY_DXVA: &str = "disable-low-latency-dxva";
// Disables renaming the main browser thread to "CrBrowserMain" during browser
// startup. The internally mapped thread name is being emitted to Perfetto
// traces, which means that the main thread is identified as "CrBrowserMain"
// instead of the process name. Enabling this switch will prevent the thread
// from being named, which fixes the Perfetto trace issue.
pub const DISABLE_MAIN_THREAD_NAME_OVERRIDE: &str = "disable-main-thread-name-override";
// Disables Mojo broker capabilities in the browser during Mojo initialization.
pub const DISABLE_MOJO_BROKER: &str = "disable-mojo-broker";
// Disables clearing the rendering output of a renderer when it didn't commit
// new output for a while after a top-frame navigation.
pub const DISABLE_NEW_CONTENT_RENDERING_TIMEOUT: &str = "disable-new-content-rendering-timeout";
// Disables the Web Notification and the Push APIs.
pub const DISABLE_NOTIFICATIONS: &str = "disable-notifications";
// Disables the activation of browser and web accessibility via interactions
// with the platform's accessibility integration (i.e., a screenreader will not
// be able to function with the browser).
pub const DISABLE_PLATFORM_ACCESSIBILITY_INTEGRATION: &str =
    "disable-platform-accessibility-integration";
// Disables the Presentation API.
pub const DISABLE_PRESENTATION_API: &str = "disable-presentation-api";
// Disables throttling of history.pushState/replaceState calls.
pub const DISABLE_PUSH_STATE_THROTTLE: &str = "disable-pushstate-throttle";
// Taints all <canvas> elements, regardless of origin.
pub const DISABLE_READING_FROM_CANVAS: &str = "disable-reading-from-canvas";
// Disables remote web font support. SVG font should always work whether this
// option is specified or not.
pub const DISABLE_REMOTE_FONTS: &str = "disable-remote-fonts";
// Disables the RemotePlayback API.
pub const DISABLE_REMOTE_PLAYBACK_API: &str = "disable-remote-playback-api";
// Prevent renderer process backgrounding when set. Renderer processes keep a
// foreground priority at the OS level, and renderers are never told that they
// are backgrounded or hidden.
//
// The browser still computes each renderer process's priority as usual (e.g.
// RenderProcessHost::GetPriority()), so that tests can verify the priority
// policy without being slowed down by actual backgrounding.
pub const DISABLE_RENDERER_BACKGROUNDING: &str = "disable-renderer-backgrounding";
// Whether the ResourceScheduler is disabled.  Note this is only useful for C++
// Headless embedders who need to implement their own resource scheduling.
pub const DISABLE_RESOURCE_SCHEDULER: &str = "disable-resource-scheduler";
// Disable shared workers.
pub const DISABLE_SHARED_WORKERS: &str = "disable-shared-workers";
// Do not use runtime-detected high-end CPU optimizations in Skia.  This is
// useful for forcing a baseline code path for e.g. web tests.
pub const DISABLE_SKIA_RUNTIME_OPTS: &str = "disable-skia-runtime-opts";
// Disable smooth scrolling for testing.
pub const DISABLE_SMOOTH_SCROLLING: &str = "disable-smooth-scrolling";
// Disables the use of a 3D software rasterizer.
pub const DISABLE_SOFTWARE_RASTERIZER: &str = "disable-software-rasterizer";
// Disables the Web Speech API (both speech recognition and synthesis).
pub const DISABLE_SPEECH_API: &str = "disable-speech-api";
// Disables the speech synthesis part of Web Speech API.
pub const DISABLE_SPEECH_SYNTHESIS_API: &str = "disable-speech-synthesis-api";
// Disable multithreaded GPU compositing of web content.
pub const DISABLE_THREADED_COMPOSITING: &str = "disable-threaded-compositing";
// Disable V8 idle tasks.
pub const DISABLE_V8_IDLE_TASKS: &str = "disable-v8-idle-tasks";
// Don't enforce the same-origin policy; meant for website testing only.
// This switch has no effect unless --user-data-dir (as defined by the content
// embedder) is also present.
pub const DISABLE_WEB_SECURITY: &str = "disable-web-security";
// Specifies if the |DOMAutomationController| needs to be bound in the
// renderer. This binding happens on per-frame basis and hence can potentially
// be a performance bottleneck. One should only enable it when automating dom
// based tests.
pub const DOM_AUTOMATION_CONTROLLER: &str = "dom-automation";
// Disable antialiasing on 2d canvas clips
pub const DISABLE2D_CANVAS_CLIP_ANTIALIASING: &str = "disable-2d-canvas-clip-aa";
// Disable YUV image decoding for those formats and cases where it's supported.
// Has no effect unless GPU rasterization is enabled.
pub const DISABLE_YUV_IMAGE_DECODING: &str = "disable-yuv-image-decoding";
// Enables LCD text.
pub const ENABLE_LCD_TEXT: &str = "enable-lcd-text";
// Enable one or more Blink runtime-enabled features.
// Use names from runtime_enabled_features.json5, separated by commas.
// Applied before kDisableBlinkFeatures, and after other flags that change these
// features.
pub const ENABLE_BLINK_FEATURES: &str = "enable-blink-features";
// Enable native caret browsing, in which a moveable cursor is placed on a web
// page, allowing a user to select and navigate through non-editable text using
// just a keyboard. See https://crbug.com/977390 for links to i2i.
pub const ENABLE_CARET_BROWSING: &str = "enable-caret-browsing";
// Flag that turns on a group of experimental/newly added cookie-related
// features together, as a convenience for e.g. testing, to avoid having to set
// multiple switches individually which may be error-prone (not to mention
// tedious). There is not a corresponding switch to disable all these features,
// because that is discouraged, and for testing purposes you'd need to switch
// them off individually to identify the problematic feature anyway.
//
// At present this turns on:
// net::features::kSameSiteDefaultChecksMethodRigorously
// net::features::kCookieSameSiteConsidersRedirectChain
// net::features::kEnablePortBoundCookies
// net::features::kEnableSchemeBoundCookies
pub const ENABLE_EXPERIMENTAL_COOKIE_FEATURES: &str = "enable-experimental-cookie-features";
// Enables experimental WebAssembly features.
pub const ENABLE_EXPERIMENTAL_WEB_ASSEMBLY_FEATURES: &str =
    "enable-experimental-webassembly-features";
// Enables Web Platform features that are in development.
pub const ENABLE_EXPERIMENTAL_WEB_PLATFORM_FEATURES: &str =
    "enable-experimental-web-platform-features";
// Enables blink runtime enabled features with status:"test" or
// status:"experimental", which are enabled when running web tests.
pub const ENABLE_BLINK_TEST_FEATURES: &str = "enable-blink-test-features";
// Exposes the window.internals object in JavaScript for testing.
pub const EXPOSE_INTERNALS_FOR_TESTING: &str = "expose-internals-for-testing";
// Disables all RuntimeEnabledFeatures that can be enabled via OriginTrials.
pub const DISABLE_ORIGIN_TRIAL_CONTROLLED_BLINK_FEATURES: &str =
    "disable-origin-trial-controlled-blink-features";
// Enable GpuMemoryBuffer backed VideoFrames.
pub const ENABLE_GPU_MEMORY_BUFFER_VIDEO_FRAMES: &str = "enable-gpu-memory-buffer-video-frames";
// Enables Isolated Web Apps (IWAs) in a renderer process. There are two ways
// to enable the IWAs: by feature flag and by enterprise policy. If IWAs are
// enabled by any of the mentioned above ways then this flag is passed to
// the renderer process. This flag should not be used from command line.
// To enable IWAs from command line one should use kIsolatedWebApps feature
// flag.
pub const ENABLE_ISOLATED_WEB_APPS_IN_RENDERER: &str = "enable-isolated-web-apps-in-renderer";
// Force logging to be enabled.  Logging is disabled by default in release
// builds.
pub const ENABLE_LOGGING: &str = "enable-logging";
// Enables the type, downlinkMax attributes of the NetInfo API. Also, enables
// triggering of change attribute of the NetInfo API when there is a change in
// the connection type.
pub const ENABLE_NETWORK_INFORMATION_DOWNLINK_MAX: &str = "enable-network-information-downlink-max";
// Disables the video decoder from drawing to an NV12 textures instead of ARGB.
pub const DISABLE_NV12_DXGI_VIDEO: &str = "disable-nv12-dxgi-video";
// Enables testing features of the Plugin Placeholder. For internal use only.
pub const ENABLE_PLUGIN_PLACEHOLDER_TESTING: &str = "enable-plugin-placeholder-testing";
// Make the values returned to window.performance.memory more granular and more
// up to date in shared worker. Without this flag, the memory information is
// still available, but it is bucketized and updated less frequently. This flag
// also applys to workers.
pub const ENABLE_PRECISE_MEMORY_INFO: &str = "enable-precise-memory-info";
// Enables Privacy Sandbox APIs: Attribution Reporting, Fledge, Topics, Fenced
// Frames, Private Aggregation, and their associated features.
pub const ENABLE_PRIVACY_SANDBOX_ADS_APIS: &str = "enable-privacy-sandbox-ads-apis";
// Set options to cache V8 data. (none, code, or default)
pub const V8_CACHE_OPTIONS: &str = "v8-cache-options";
// Disallows overriding of v8 feature flags.
pub const DISALLOW_V8_FEATURE_FLAG_OVERRIDES: &str = "disallow-v8-feature-flag-overrides";
// If true the ServiceProcessLauncher is used to launch services. This allows
// for service binaries to be loaded rather than using the utility process. This
// is only useful for tests.
pub const ENABLE_SERVICE_BINARY_LAUNCHER: &str = "enable-service-binary-launcher";
// Enables the Skia benchmarking extension.
pub const ENABLE_SKIA_BENCHMARKING: &str = "enable-skia-benchmarking";
// On platforms that support it, enables smooth scroll animation.
pub const ENABLE_SMOOTH_SCROLLING: &str = "enable-smooth-scrolling";
// Enable spatial navigation
pub const ENABLE_SPATIAL_NAVIGATION: &str = "enable-spatial-navigation";
// Blocks all insecure requests from secure contexts, and prevents the user
// from overriding that decision.
pub const ENABLE_STRICT_MIXED_CONTENT_CHECKING: &str = "enable-strict-mixed-content-checking";
// When specified along with a value in the range (0,1] will --enable-tracing
// for (roughly) that percentage of tests being run. This is done in a stable
// manner such that the same tests are chosen each run, and under the assumption
// that tests hash equally across the range of possible values.
// The flag will enable all tracing categories for those tests, and none for the
// rest. This flag could be used with other tracing switches like
// --enable-tracing-format, but any other switches that will enable tracing will
// turn tracing on for all tests.
pub const ENABLE_TRACING_FRACTION: &str = "enable-tracing-fraction";
// Enable screen capturing support for MediaStream API.
pub const ENABLE_USER_MEDIA_SCREEN_CAPTURING: &str = "enable-usermedia-screen-capturing";
// Enables the use of the @viewport CSS rule, which allows
// pages to control aspects of their own layout. This also turns on touch-screen
// pinch gestures.
pub const ENABLE_VIEWPORT: &str = "enable-viewport";
// Enables WebGL developer extensions which are not generally exposed
// to the web platform.
pub const ENABLE_WEB_GL_DEVELOPER_EXTENSIONS: &str = "enable-webgl-developer-extensions";
// Define an alias root directory which is replaced with the replacement string
// in file URLs. The format is "/alias=/replacement", which would turn
// file:///alias/some/path.html into file:///replacement/some/path.html.
pub const FILE_URL_PATH_ALIAS: &str = "file-url-path-alias";
// Forces recording of NavigationTimeline UKM.
// Useful for testing NavigationTimeline UKM recording in browser tests.
pub const FORCE_NAVIGATION_TIMELINE_UKM_RECORDING_FOR_TESTING: &str =
    "force-navigation-timeline-ukm-recording-for-testing";
// This forces pages to be loaded as presentation receivers.  Useful for testing
// behavior specific to presentation receivers.
// Spec: https://www.w3.org/TR/presentation-api/#interface-presentationreceiver
pub const FORCE_PRESENTATION_RECEIVER_FOR_TESTING: &str = "force-presentation-receiver-for-testing";
pub const GPU_CLIENT_ID: &str = "gpu-client-id";
// Extra command line options for launching the GPU process (normally used
// for debugging). Use like renderer-cmd-prefix.
pub const GPU_LAUNCHER: &str = "gpu-launcher";
// Makes this process a GPU sub-process.
pub const GPU_PROCESS: &str = "gpu-process";
// Starts the GPU sandbox before creating a GL context.
pub const GPU_SANDBOX_START_EARLY: &str = "gpu-sandbox-start-early";
// Causes the GPU process to display a dialog on launch.
pub const GPU_STARTUP_DIALOG: &str = "gpu-startup-dialog";
// Prevents creating scrollbars for web content. Useful for taking consistent
// screenshots.
pub const HIDE_SCROLLBARS: &str = "hide-scrollbars";
// Run the GPU process as a thread in the browser process.
pub const IN_PROCESS_GPU: &str = "in-process-gpu";
// Overrides the timeout, in seconds, that a child process waits for a
// connection from the browser before killing itself.
pub const IPC_CONNECTION_TIMEOUT: &str = "ipc-connection-timeout";
// Require dedicated processes for a set of origins, specified as a
// comma-separated list. For example:
// --isolate-origins=https://www.foo.com,https://www.bar.com
pub const ISOLATE_ORIGINS: &str = "isolate-origins";
// Disable latest shipping ECMAScript 6 features.
pub const DISABLE_JAVA_SCRIPT_HARMONY_SHIPPING: &str = "disable-javascript-harmony-shipping";
// Enables experimental Harmony (ECMAScript 6) features.
pub const JAVA_SCRIPT_HARMONY: &str = "javascript-harmony";
// Flag to launch tests in the browser process.
pub const LAUNCH_AS_BROWSER: &str = "as-browser";
// Flag used to load WebUI files directly from disk instead of pak files. Meant
// to be used during local development only (requires a local checkout and
// build), and only works if used along with the GN load_webui_from_disk=true GN
// flag.
/// Declared only when `LOAD_WEBUI_FROM_DISK` is set in the C++ header.
pub const LOAD_WEB_U_IFROM_DISK: &str = "load-webui-from-disk";
// Logs GPU control list decisions when enforcing blocklist rules.
pub const LOG_GPU_CONTROL_LIST_DECISIONS: &str = "log-gpu-control-list-decisions";
// Sets the minimum log level. Valid values are from 0 to 3:
// INFO = 0, WARNING = 1, LOG_ERROR = 2, LOG_FATAL = 3.
pub const LOGGING_LEVEL: &str = "log-level";
// Overrides the default file name to use for general-purpose logging (does not
// affect which events are logged).
pub const LOG_FILE: &str = "log-file";
// Log an error whenever the unload timeout for a render frame is exceeded.
pub const LOG_MISSING_UNLOAD_ACK: &str = "log-missing-unload-ack";
// Allows user to override maximum number of active WebGL contexts per
// renderer process.
pub const MAX_ACTIVE_WEB_GL_CONTEXTS: &str = "max-active-webgl-contexts";
// Sets the maximium decoded image size limitation.
pub const MAX_DECODED_IMAGE_SIZE_MB: &str = "max-decoded-image-size-mb";
// Sets the maximum number of WebMediaPlayers allowed per frame.
pub const MAX_WEB_MEDIA_PLAYER_COUNT: &str = "max-web-media-player-count";
// Indicates the utility process should run with a message loop type of UI.
pub const MESSAGE_LOOP_TYPE_UI: &str = "message-loop-type-ui";
// Set the default result for MockCertVerifier. This only works in test code.
pub const MOCK_CERT_VERIFIER_DEFAULT_RESULT_FOR_TESTING: &str =
    "mock-cert-verifier-default-result-for-testing";
// Use a Mojo-based LocalStorage implementation.
pub const MOJO_LOCAL_STORAGE: &str = "mojo-local-storage";
// Disables the unsandboxed zygote.
// Note: this flag should not be used on most platforms. It is introduced
// because some platforms (e.g. Cast) have very limited memory and binaries
// won't be updated when the browser process is running.
pub const NO_UNSANDBOXED_ZYGOTE: &str = "no-unsandboxed-zygote";
// Disables the use of a zygote process for forking child processes. Instead,
// child processes will be forked and exec'd directly. Note that --no-sandbox
// should also be used together with this flag because the sandbox needs the
// zygote to work.
pub const NO_ZYGOTE: &str = "no-zygote";
// Overrides the language detection result determined based on the page
// contents.
pub const OVERRIDE_LANGUAGE_DETECTION: &str = "override-language-detection";
// Renderer process that runs the non-PPAPI PDF plugin.
pub const PDF_RENDERER: &str = "pdf-renderer";
// Enable the "Process Per Site" process model for all domains. This mode
// consolidates same-site pages so that they share a single process.
//
// More details here:
// - https://www.chromium.org/developers/design-documents/process-models
// - The class comment in site_instance.h, listing the supported process models.
//
// IMPORTANT: This isn't to be confused with --site-per-process (which is about
// isolation, not consolidation). You probably want the other one.
pub const PROCESS_PER_SITE: &str = "process-per-site";
pub const PROCESS_PER_TAB: &str = "process-per-tab";
// The value of this switch determines whether the process is started as a
// renderer or plugin host.  If it's empty, it's the browser.
pub const PROCESS_TYPE: &str = "type";
// Handle to shared memory containing the pseudonymization salt, passed to
// child processes at launch. See https://crbug.com/40850085.
pub const PSEUDONYMIZATION_SALT_HANDLE: &str = "pseudonymization-salt-handle";
// Reduce the minor version number in the User-Agent string. This flag
// implements phase 4 of User-Agent reduction:
// https://blog.chromium.org/2021/09/user-agent-reduction-origin-trial-and-dates.html.
pub const REDUCE_USER_AGENT_MINOR_VERSION: &str = "reduce-user-agent-minor-version";
// Enables remote debug over stdio pipes [in=3, out=4] or over the remote pipes
// specified in the 'remote-debugging-io-pipes' switch.
// Optionally, specifies the format for the protocol messages, can be either
// "JSON" (the default) or "CBOR".
pub const REMOTE_DEBUGGING_PIPE: &str = "remote-debugging-pipe";
// Enables remote debug over HTTP on the specified port.
pub const REMOTE_DEBUGGING_PORT: &str = "remote-debugging-port";
// Enables web socket connections from the specified origins only. '*' allows
// any origin.
pub const REMOTE_ALLOW_ORIGINS: &str = "remote-allow-origins";
pub const RENDERER_CLIENT_ID: &str = "renderer-client-id";
// The contents of this flag are prepended to the renderer command line.
// Useful values might be "valgrind" or "xterm -e gdb --args".
pub const RENDERER_CMD_PREFIX: &str = "renderer-cmd-prefix";
// Causes the process to run as renderer instead of as browser.
pub const RENDERER_PROCESS: &str = "renderer";
// Time the browser launched the renderer process (in TimeTicks).
pub const RENDERER_PROCESS_LAUNCH_TIME_TICKS: &str = "launch-time-ticks";
// Time the browser process requested the GPU channel for the renderer (in
// TimeTicks).
pub const GPU_CHANNEL_REQUEST_START_TIME_TICKS: &str = "gpu-channel-request-start-time-ticks";
// Overrides the default/calculated limit to the number of renderer processes.
// Very high values for this setting can lead to high memory/resource usage
// or instability.
pub const RENDERER_PROCESS_LIMIT: &str = "renderer-process-limit";
// Handle to a browser-owned read-only shared memory region containing
// security-sensitive renderer process capabilities.
pub const RENDERER_PROCESS_SECURITY_STATE_HANDLE: &str = "renderer-process-security-state-handle";
// Causes the renderer process to display a dialog on launch. Passing this flag
// also adds sandbox::policy::kNoSandbox on Windows non-official builds, since
// that's needed to show a dialog.
pub const RENDERER_STARTUP_DIALOG: &str = "renderer-startup-dialog";
// Manual tests only run when --run-manual is specified. This allows writing
// tests that don't run automatically but are still in the same test binary.
// This is useful so that a team that wants to run a few tests doesn't have to
// add a new binary that must be compiled on all builds.
pub const RUN_MANUAL_TESTS_FLAG: &str = "run-manual";
// Causes the process to run as a sandbox IPC subprocess.
pub const SANDBOX_IPC_PROCESS: &str = "sandbox-ipc";
/// Declared only for platforms other than Android in the C++ header.
pub const SHARED_ARRAY_BUFFER_UNRESTRICTED_ACCESS_ALLOWED: &str =
    "shared-array-buffer-unrestricted-access-allowed";
// Describes the file descriptors passed to a child process in the following
// list format:
//
// <file_id>:<descriptor_id>,<file_id>:<descriptor_id>,...
//
// where <file_id> is an ID string from the manifest of the service being
// launched and <descriptor_id> is the numeric identifier of the descriptor for
// the child process can use to retrieve the file descriptor from the
// global descriptor table.
pub const SHARED_FILES: &str = "shared-files";
// Runs the renderer and plugins in the same process as the browser
pub const SINGLE_PROCESS: &str = "single-process";
// Enforces a one-site-per-process security policy:
// * Each renderer process, for its whole lifetime, is dedicated to rendering
// pages for just one site.
// * Thus, pages from different sites are never in the same process.
// * A renderer process's access rights are restricted based on its site.
// * All cross-site navigations force process swaps.
// * <iframe>s are rendered out-of-process whenever the src= is cross-site.
//
// More details here:
// - https://www.chromium.org/developers/design-documents/site-isolation
// - https://www.chromium.org/developers/design-documents/process-models
// - The class comment in site_instance.h, listing the supported process models.
//
// IMPORTANT: this isn't to be confused with --process-per-site (which is about
// process consolidation, not isolation). You probably want this one.
pub const SITE_PER_PROCESS: &str = "site-per-process";
// Disables site isolation.
//
// Note that the opt-in (to site-per-process, isolate-origins, etc.) via
// enterprise policy and/or cmdline takes precedence over the
// kDisableSiteIsolation switch (i.e. the opt-in takes effect despite potential
// presence of kDisableSiteIsolation switch).
//
// Note that for historic reasons the name of the switch misleadingly mentions
// "trials", but the switch also disables the default site isolation that ships
// on desktop since M67.  The name of the switch is preserved for
// backcompatibility of chrome://flags.
pub const DISABLE_SITE_ISOLATION: &str = "disable-site-isolation-trials";
// Specifies if the browser should start in fullscreen mode, like if the user
// had pressed F11 right after startup.
pub const START_FULLSCREEN: &str = "start-fullscreen";
// Specifies if the |StatsCollectionController| needs to be bound in the
// renderer. This binding happens on per-frame basis and hence can potentially
// be a performance bottleneck. One should only enable it when running a test
// that needs to access the provided statistics.
pub const STATS_COLLECTION_CONTROLLER: &str = "enable-stats-collection-bindings";
// Specifies the max number of bytes that should be used by the skia font cache.
// If the cache needs to allocate more, skia will purge previous entries.
pub const SKIA_FONT_CACHE_LIMIT_MB: &str = "skia-font-cache-limit-mb";
// Specifies the max number of bytes that should be used by the skia resource
// cache. The previous entries are purged from the cache when the memory useage
// exceeds this limit.
pub const SKIA_RESOURCE_CACHE_LIMIT_MB: &str = "skia-resource-cache-limit-mb";
// Allows web tests to specify the target device scale for the test cases.
pub const TARGET_DEVICE_SCALE_FOR_TESTING: &str = "target-device-scale-for-testing";
// Type of the current test harness ("browser" or "ui" or "gpu").
pub const TEST_TYPE: &str = "test-type";
// Indicates that this RenderProcess is hosting a Top Chrome WebUI.
pub const TOP_CHROME_WEB_UI: &str = "top-chrome-webui";
// Enable support for touch event feature detection.
pub const TOUCH_EVENT_FEATURE_DETECTION: &str = "touch-events";
// The values the kTouchEventFeatureDetection switch may have, as in
// --touch-events=disabled.
// auto: enabled at startup when an attached touchscreen is present.
pub const TOUCH_EVENT_FEATURE_DETECTION_AUTO: &str = "auto";
// enabled: touch events always enabled.
pub const TOUCH_EVENT_FEATURE_DETECTION_ENABLED: &str = "enabled";
// disabled: touch events are disabled.
pub const TOUCH_EVENT_FEATURE_DETECTION_DISABLED: &str = "disabled";
// Enables debug mode for unbounded windows (draws a red border).
pub const UNBOUNDED_WINDOW_DEBUG: &str = "unbounded-window-debug";
// Replaces the existing codecs supported in peer connection with a single fake
// codec entry that create a fake video encoder and decoder.
pub const USE_FAKE_CODEC_FOR_PEER_CONNECTION: &str = "use-fake-codec-for-peer-connection";
// Bypass the digital-identity-credential OS call. Simulate the user
// accepting the OS-presented dialog.
pub const USE_FAKE_UI_FOR_DIGITAL_IDENTITY: &str = "use-fake-ui-for-digital-identity";
// Bypass the FedCM account selection dialog. If a value is provided for
// this switch, that account ID is selected, otherwise the first account
// is chosen.
pub const USE_FAKE_UI_FOR_FED_CM: &str = "use-fake-ui-for-fedcm";
// Bypass the media stream infobar by selecting the default device for media
// streams (e.g. WebRTC). Works with --use-fake-device-for-media-stream.
// Prefer --auto-accept-camera-and-microphone-capture which does not interact
// with screen/tab capture.
pub const USE_FAKE_UI_FOR_MEDIA_STREAM: &str = "use-fake-ui-for-media-stream";
// Texture target for CHROMIUM_image backed video frame textures.
pub const VIDEO_IMAGE_TEXTURE_TARGET: &str = "video-image-texture-target";
// Switch supplied to the renderer if the feature `kUseContextSnapshot` is
// enabled. A switch is used as at the time the renderer needs this information
// features have not yet been loaded.
/// Declared only for Android builds with both V8 snapshots in the C++ header.
pub const USE_CONTEXT_SNAPSHOT_SWITCH: &str = "use-context-snapshot";
// Use the MockCertVerifier. This only works in test code.
pub const USE_MOCK_CERT_VERIFIER_FOR_TESTING: &str = "use-mock-cert-verifier-for-testing";
// The contents of this flag are prepended to the utility process command line.
// Useful values might be "valgrind" or "xterm -e gdb --args".
pub const UTILITY_CMD_PREFIX: &str = "utility-cmd-prefix";
// Causes the process to run as a utility subprocess.
pub const UTILITY_PROCESS: &str = "utility";
// Causes the utility process to display a dialog on launch.
pub const UTILITY_STARTUP_DIALOG: &str = "utility-startup-dialog";
// This switch indicates the type of a utility process. It does not affect the
// services offered by the process, but is added to the command line to make
// it easier to identify the purpose of the utility process.
pub const UTILITY_SUB_TYPE: &str = "utility-sub-type";
// Crash the Utility process early in start-up, for testing.
pub const UTILITY_IMMEDIATE_CRASH_FOR_TESTING: &str = "utility-immediate-crash-for-testing";
// Causes tests to attempt to verify pixel output.
pub const VERIFY_PIXELS: &str = "browser-ui-tests-verify-pixels";
// Will add kWaitForDebugger to every child processes. If a value is passed, it
// will be used as a filter to determine if the child process should have the
// kWaitForDebugger flag passed on or not.
pub const WAIT_FOR_DEBUGGER_CHILDREN: &str = "wait-for-debugger-children";
// On every navigation a message with the renderer's URL will be logged and the
// renderer will wait for a debugger to be attached or SIGUSR1 to be sent to
// continue execution.
pub const WAIT_FOR_DEBUGGER_ON_NAVIGATION: &str = "wait-for-debugger-on-navigation";
// Flag used by WebUI test runners to wait for debugger to be attached.
pub const WAIT_FOR_DEBUGGER_WEB_UI: &str = "wait-for-debugger-webui";
// Allows trusted remote desktop clients to make WebAuthn requests on behalf of
// other origins. This switch only controls availability of the
// `remoteDesktopClientOverride` extension but doesn't by itself enable any
// origin to use it.
pub const WEB_AUTH_REMOTE_DESKTOP_SUPPORT: &str = "webauthn-remote-desktop-support";
// Set the antialiasing method used for webgl. (none, explicit, implicit)
pub const WEBGL_ANTIALIASING_MODE: &str = "webgl-antialiasing-mode";
// Set a default sample count for webgl if msaa is enabled.
pub const WEBGL_MSAA_SAMPLE_COUNT: &str = "webgl-msaa-sample-count";
// Allows web tests to specify additional web settings for the test cases.
pub const WEB_SETTINGS_FOR_TESTING: &str = "web-settings-for-testing";
// The prefix used when starting the zygote process. (i.e. 'gdb --args')
pub const ZYGOTE_CMD_PREFIX: &str = "zygote-cmd-prefix";
// Causes the process to run as a zygote.
pub const ZYGOTE_PROCESS: &str = "zygote";
// Enables specified backend for the Web OTP API.
pub const WEB_OTP_BACKEND: &str = "web-otp-backend";
// Enables Sms Verification backend for Web OTP API which requires app hash in
// SMS body.
pub const WEB_OTP_BACKEND_SMS_VERIFICATION: &str = "web-otp-backend-sms-verification";
// Enables User Consent backend for Web OTP API.
pub const WEB_OTP_BACKEND_USER_CONSENT: &str = "web-otp-backend-user-consent";
// Enables auto backend selection for Web OTP API.
pub const WEB_OTP_BACKEND_AUTO: &str = "web-otp-backend-auto";
// Disables encryption of RTP Media for WebRTC. When Chrome embeds Content, it
// ignores this switch on its stable and beta channels.
pub const DISABLE_WEB_RTC_ENCRYPTION: &str = "disable-webrtc-encryption";
// Override WebRTC IP handling policy to mimic the behavior when WebRTC IP
// handling policy is specified in Preferences.
pub const FORCE_WEB_RTC_IP_HANDLING_POLICY: &str = "force-webrtc-ip-handling-policy";
// Override the maximum framerate as can be specified in calls to getUserMedia.
// This flag expects a value.  Example: --max-gum-fps=17.5
pub const WEB_RTC_MAX_CAPTURE_FRAMERATE: &str = "max-gum-fps";
// Enable capture and local storage of WebRTC event logs without visiting
// chrome://webrtc-internals. This is useful for automated testing. It accepts
// the path to which the local logs would be stored. Disabling is not possible
// without restarting the browser and relaunching without this flag.
pub const WEB_RTC_LOCAL_EVENT_LOGGING: &str = "webrtc-event-logging";
// This switch disables the ScrollToTextFragment feature.
pub const DISABLE_SCROLL_TO_TEXT_FRAGMENT: &str = "disable-scroll-to-text-fragment";
// Forcibly enable and select the specified runtime for webxr.
// Note that this provides an alternative means of enabling a runtime, and will
// also functionally disable all other runtimes.
pub const WEB_XR_FORCE_RUNTIME: &str = "force-webxr-runtime";
// Tell WebXr to assume that it does not support any runtimes.
pub const WEB_XR_RUNTIME_NONE: &str = "no-xr-runtime";
pub const WEB_XR_RUNTIME_ORIENTATION_SENSORS: &str = "orientation-sensors";
// The following are the runtimes that WebXr supports.
pub const WEB_XR_RUNTIME_AR_CORE: &str = "arcore";
pub const WEB_XR_RUNTIME_CARDBOARD: &str = "cardboard";
pub const WEB_XR_RUNTIME_OPEN_XR: &str = "openxr";
// Disable Media Session API
/// Declared only for Android in the C++ header.
pub const DISABLE_MEDIA_SESSION_API: &str = "disable-media-session-api";
// Disable the locking feature of the screen orientation API.
/// Declared only for Android in the C++ header.
pub const DISABLE_SCREEN_ORIENTATION_LOCK: &str = "disable-screen-orientation-lock";
// Just like kDisableSiteIsolation, but doesn't show the "stability and security
// will suffer" butter bar warning.
/// Declared only for Android in the C++ header.
pub const DISABLE_SITE_ISOLATION_FOR_POLICY: &str = "disable-site-isolation-for-policy";
// Disable timeouts that may cause the browser to die when running slowly. This
// is useful if running with profiling (such as debug malloc).
/// Declared only for Android in the C++ header.
pub const DISABLE_TIMEOUTS_FOR_PROFILING: &str = "disable-timeouts-for-profiling";
// Enable inverting of selection handles so that they are not clipped by the
// viewport boundaries.
/// Declared only for Android in the C++ header.
pub const ENABLE_ADAPTIVE_SELECTION_HANDLE_ORIENTATION: &str =
    "enable-adaptive-selection-handle-orientation";
// Enable drag manipulation of longpress-triggered text selections.
/// Declared only for Android in the C++ header.
pub const ENABLE_LONGPRESS_DRAG_SELECTION: &str = "enable-longpress-drag-selection";
// Prevent the offline indicator from showing.
/// Declared only for Android in the C++ header.
pub const FORCE_ONLINE_CONNECTION_STATE_FOR_INDICATOR: &str =
    "force-online-connection-state-for-indicator";
// Enables remote debug over HTTP on the specified socket name.
/// Declared only for Android in the C++ header.
pub const REMOTE_DEBUGGING_SOCKET_NAME: &str = "remote-debugging-socket-name";
// Block ChildProcessMain thread of the renderer's ChildProcessService until a
// Java debugger is attached.
/// Declared only for Android in the C++ header.
pub const RENDERER_WAIT_FOR_JAVA_DEBUGGER: &str = "renderer-wait-for-java-debugger";
// Disables debug crash dumps for OOPR.
/// Declared only for Android in the C++ header.
pub const DISABLE_OOPR_DEBUG_CRASH_DUMP: &str = "disable-oopr-debug-crash-dump";
// Enables/disables javaless renderers based on value given.
// "enabled" or "disabled" are valid values.
/// Declared only for Android in the C++ header.
pub const JAVALESS_RENDERERS: &str = "javaless-renderers";
// Enable the aggressive flushing of DOM Storage to minimize data loss.
pub const ENABLE_AGGRESSIVE_DOM_STORAGE_FLUSHING: &str = "enable-aggressive-domstorage-flushing";
// Enable indication that browser is controlled by automation.
pub const ENABLE_AUTOMATION: &str = "enable-automation";
// For mobile devices, tests should include a viewport meta tag to specify page
// dimension adjustments. Omitting the tag can lead to automatic resizing to
// the standard mobile fallback size (980), which results in content shrinking
// as it first expands to 980, then scales down to 800 to fit the screen, as
// observed in the issue at https://crrev.com/c/4615623.
// This flag is intended for use in tests that do not include a viewport meta
// tag. When enabled, it ensures the viewport size matches the standard mobile
// fallback size, thereby helping to prevent content resizing in such tests.
/// Declared only for iOS in the C++ header.
pub const PREVENT_RESIZING_CONTENTS_FOR_TESTING: &str = "prevent-resizing-contents-for-testing";
// Allows sending text-to-speech requests to speech-dispatcher, a common
// Linux speech service. Because it's buggy, the user must explicitly
// enable it so that visiting a random webpage can't cause instability.
/// Declared only for Linux in the C++ header.
pub const ENABLE_SPEECH_DISPATCHER: &str = "enable-speech-dispatcher";
// Device scale factor passed to certain processes like renderers, etc.
/// Declared only for Windows in the C++ header.
pub const DEVICE_SCALE_FACTOR: &str = "device-scale-factor";
// Disable the Legacy Window which corresponds to the size of the WebContents.
/// Declared only for Windows in the C++ header.
pub const DISABLE_LEGACY_INTERMEDIATE_WINDOW: &str = "disable-legacy-window";
// DirectWrite FontCache is shared by browser to renderers using shared memory.
// This switch allows us to pass the shared memory handle to the renderer.
/// Declared only for Windows in the C++ header.
pub const FONT_CACHE_SHARED_HANDLE: &str = "font-cache-shared-handle";
// Raise the timer interrupt frequency in all Chrome processes, for experimental
// purposes. This feature is needed because as of Windows 10 2004 the scheduling
// effects of changing the timer interrupt frequency are not global, and this
// lets us prove/disprove whether this matters. See https://crbug.com/1128917
/// Declared only for Windows in the C++ header.
pub const RAISE_TIMER_FREQUENCY: &str = "raise-timer-frequency";
// Causes the second GPU process used for gpu info collection to display a
// dialog on launch.
/// Declared only for Windows in the C++ header.
pub const GPU2_STARTUP_DIALOG: &str = "gpu2-startup-dialog";
// Use high priority for the audio process.
/// Declared only for Windows in the C++ header.
pub const AUDIO_PROCESS_HIGH_PRIORITY: &str = "audio-process-high-priority";
// Specifies pipe names for the incoming and outbound messages on the Windows
// platform. This is a comma separated list of two pipe handles serialized as
// unsigned integers, e.g. "--remote-debugging-io-pipes=3,4".
/// Declared only for Windows in the C++ header.
pub const REMOTE_DEBUGGING_IO_PIPES: &str = "remote-debugging-io-pipes";
// Dumps IPC messages sent from renderer processes to the browser process to
// the given directory. Used primarily to gather samples for IPC fuzzing.
/// Declared only when the IPC fuzzer is enabled in the C++ header.
pub const IPC_DUMP_DIRECTORY: &str = "ipc-dump-directory";
// Specifies the testcase used by the IPC fuzzer.
/// Declared only when the IPC fuzzer is enabled in the C++ header.
pub const IPC_FUZZER_TESTCASE: &str = "ipc-fuzzer-testcase";
#[cfg(test)]
mod tests {
    use super::*;

    /// The first, a middle and the last switch of the C++ `.cc` file, with their
    /// values. The C++ file has 221 definitions; the table is checked by a
    /// script against the source file.
    #[test]
    fn first_middle_and_last_values() {
        assert_eq!(ALLOW_FILE_ACCESS_FROM_FILES, "allow-file-access-from-files");
        assert_eq!(ZYGOTE_PROCESS, "zygote");
        assert_eq!(IPC_FUZZER_TESTCASE, "ipc-fuzzer-testcase");
    }

    /// Two switches with the same name would be read as one by the command line.
    #[test]
    fn a_few_values_are_distinct() {
        let values = [
            ALLOW_FILE_ACCESS_FROM_FILES,
            ALLOW_INSECURE_LOCALHOST,
            ZYGOTE_PROCESS,
            IPC_FUZZER_TESTCASE,
            IPC_DUMP_DIRECTORY,
        ];
        for (i, value) in values.iter().enumerate() {
            assert!(!value.is_empty());
            assert!(!values[i + 1..].contains(value));
        }
    }
}
