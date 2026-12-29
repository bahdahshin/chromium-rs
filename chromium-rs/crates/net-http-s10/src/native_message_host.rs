// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/messaging/native_message_host.{h,cc}`: the
//! interface of a native messaging host, its client, and the error strings.
//!
//! `NativeMessageHost::Create` is ported in two functions, [`create_process_host`]
//! and [`create_built_in_host`]: the C++ has one of them in each source file, and
//! the build compiles one of the two. The classes and the services that they
//! call are traits here.

use std::any::Any;
use std::path::PathBuf;
use std::rc::Rc;

use crate::SingleThreadTaskRunner;

/// `NativeMessageHost::kFailedToStartError`.
pub const K_FAILED_TO_START_ERROR: &str = "Failed to start native messaging host.";
/// `NativeMessageHost::kInvalidNameError`.
pub const K_INVALID_NAME_ERROR: &str = "Invalid native messaging host name specified.";
/// `NativeMessageHost::kNativeHostExited`.
pub const K_NATIVE_HOST_EXITED: &str = "Native host has exited.";
/// `NativeMessageHost::kNotFoundError`.
pub const K_NOT_FOUND_ERROR: &str = "Specified native messaging host not found.";
/// `NativeMessageHost::kForbiddenError`.
pub const K_FORBIDDEN_ERROR: &str = "Access to the specified native messaging host is forbidden.";
/// `NativeMessageHost::kHostInputOutputError`.
pub const K_HOST_INPUT_OUTPUT_ERROR: &str =
    "Error when communicating with the native messaging host.";

/// `NativeMessageHost::Client`. The callbacks run on the UI thread.
pub trait Client {
    /// Called when the native host sends a message.
    fn post_message_from_native_host(&self, message: &[u8]);
    /// Called when the channel to the native host must be closed.
    fn close_channel(&self, error_message: &str);
}

/// `extensions::NativeMessageHost`.
pub trait NativeMessageHost {
    /// Called when a message is received from `MessageService` (Chrome).
    fn on_message(&mut self, message: &[u8]);

    /// Sets the client to start receiving messages from the native host.
    fn start(&mut self, client: Rc<dyn Client>);

    /// The task runner that the host runs on. The client should only call
    /// `on_message` on this task runner.
    fn task_runner(&self) -> Rc<dyn SingleThreadTaskRunner>;
}

/// `content::BrowserContext` and `Profile`, as far as `Create` uses them.
pub trait BrowserContext {
    /// `Profile::GetPath()`.
    fn profile_path(&self) -> PathBuf;
    /// `extensions::ExtensionSupportsConnectionFromNativeApp(extension_id,
    /// host_id, profile, /* log_errors = */ false)`: the manifest lookup.
    fn supports_connection_from_native_app(&self, extension_id: &str, host_name: &str) -> bool;
}

/// `NativeProcessLauncher`: starts the native host process. Its `Launch` is
/// called by the process host, which is not in this slice.
pub trait NativeProcessLauncher {
    /// `Launch(origin, native_host_name, callback)`.
    fn launch(&self, origin: &str, native_host_name: &str);
}

/// The arguments of `NativeProcessLauncher::CreateDefault`, as `Create` passes
/// them.
pub struct CreateDefaultArgs<'a> {
    /// `allow_user_level_hosts`.
    pub allow_user_level_hosts: bool,
    /// `gfx::NativeView`: the window of the calling page. `None` is the C++
    /// `nullptr`. The window is opaque to this crate.
    pub native_view: Option<Rc<dyn Any>>,
    /// `profile_directory`: empty when the host has no profile directory.
    pub profile_directory: PathBuf,
    /// `require_native_initiated_connections`: `false` in `Create`.
    pub require_native_initiated_connections: bool,
    /// `connect_id`: empty in `Create`.
    pub connect_id: String,
    /// `error_arg`: empty in `Create`.
    pub error_arg: String,
    /// `Profile* profile`: the profile of the browser context.
    pub profile: &'a dyn BrowserContext,
}

/// `NativeProcessLauncher::CreateDefault`.
pub trait NativeProcessLauncherFactory {
    /// Returns the default launcher. An empty `profile_directory` means the
    /// host has no profile directory.
    fn create_default(
        &self,
        allow_user_level_hosts: bool,
        profile_directory: PathBuf,
    ) -> Box<dyn NativeProcessLauncher>;

    /// `CreateDefault` with every argument of the C++. The default body passes
    /// only `allow_user_level_hosts` and `profile_directory` to
    /// [`create_default`](Self::create_default). A factory that uses the window,
    /// the connection flags, the connect id, the error argument or the profile
    /// overrides this method.
    fn create_default_with_args(
        &self,
        args: &CreateDefaultArgs<'_>,
    ) -> Box<dyn NativeProcessLauncher> {
        self.create_default(args.allow_user_level_hosts, args.profile_directory.clone())
    }
}

/// `NativeMessageProcessHost`, the process host class, whose constructor is
/// the only part that `Create` uses. The class is not in this slice.
pub trait NativeMessageProcessHostFactory {
    /// `new NativeMessageProcessHost(source_extension_id, native_host_name,
    /// std::move(launcher))`.
    fn new_process_host(
        &self,
        source_extension_id: &str,
        native_host_name: &str,
        launcher: Box<dyn NativeProcessLauncher>,
    ) -> Box<dyn NativeMessageHost>;
}

/// `NativeMessageProcessHost::CreateWithLauncher`.
pub fn create_with_launcher(
    factory: &dyn NativeMessageProcessHostFactory,
    source_extension_id: &str,
    native_host_name: &str,
    launcher: Box<dyn NativeProcessLauncher>,
) -> Box<dyn NativeMessageHost> {
    factory.new_process_host(source_extension_id, native_host_name, launcher)
}

/// `NativeMessageHost::Create`, as defined in
/// `chrome/browser/extensions/api/messaging/native_message_process_host.cc`.
///
/// The profile directory is the profile path when the host manifest enables
/// connections from the native app, and empty otherwise. The launcher and the
/// host do not fail, so this returns a host in every case, as the C++ does.
pub fn create_process_host(
    browser_context: &dyn BrowserContext,
    launchers: &dyn NativeProcessLauncherFactory,
    hosts: &dyn NativeMessageProcessHostFactory,
    allow_user_level: bool,
    source_extension_id: &str,
    native_host_name: &str,
) -> Box<dyn NativeMessageHost> {
    create_process_host_with_native_view(
        browser_context,
        None,
        launchers,
        hosts,
        allow_user_level,
        source_extension_id,
        native_host_name,
    )
}

/// `NativeMessageHost::Create` of the process host, with the window of the
/// calling page. [`create_process_host`] is this with no window, as for a
/// background page.
pub fn create_process_host_with_native_view(
    browser_context: &dyn BrowserContext,
    native_view: Option<Rc<dyn Any>>,
    launchers: &dyn NativeProcessLauncherFactory,
    hosts: &dyn NativeMessageProcessHostFactory,
    allow_user_level: bool,
    source_extension_id: &str,
    native_host_name: &str,
) -> Box<dyn NativeMessageHost> {
    let profile_directory = if browser_context
        .supports_connection_from_native_app(source_extension_id, native_host_name)
    {
        browser_context.profile_path()
    } else {
        PathBuf::new()
    };
    let launcher = launchers.create_default_with_args(&CreateDefaultArgs {
        allow_user_level_hosts: allow_user_level,
        native_view,
        profile_directory,
        require_native_initiated_connections: false,
        connect_id: String::new(),
        error_arg: String::new(),
        profile: browser_context,
    });
    create_with_launcher(hosts, source_extension_id, native_host_name, launcher)
}

/// A built-in native host: `NativeMessageBuiltInHost` of
/// `native_message_built_in_host.h`.
pub struct BuiltInHost {
    /// The host name.
    pub name: String,
    /// `allowed_origins`: the URL patterns of the extensions that may use it.
    pub allowed_origins: Vec<String>,
    /// `create_function`: `nullptr` in C++ is `None` here.
    pub create_function: fn(&dyn BrowserContext) -> Option<Box<dyn NativeMessageHost>>,
}

/// The table `kBuiltInHosts` and `URLPattern::MatchesSecurityOrigin`.
pub trait BuiltInHostTable {
    /// The entries of `kBuiltInHosts`, in order.
    fn built_in_hosts(&self) -> Vec<BuiltInHost>;
    /// `URLPattern(URLPattern::SCHEME_ALL, pattern).MatchesSecurityOrigin(origin)`.
    fn matches_security_origin(&self, pattern: &str, origin: &str) -> bool;
}

/// `NativeMessageHost::Create`, as defined in
/// `chrome/browser/extensions/api/messaging/native_message_built_in_host.cc`.
///
/// The error is the name of the constant that the C++ writes to
/// `error_message`: [`K_FORBIDDEN_ERROR`] when the host exists but the
/// extension is not in its origins, and [`K_NOT_FOUND_ERROR`] when there is no
/// host of that name.
pub fn create_built_in_host(
    browser_context: &dyn BrowserContext,
    table: &dyn BuiltInHostTable,
    source_extension_id: &str,
    native_host_name: &str,
) -> Result<Option<Box<dyn NativeMessageHost>>, &'static str> {
    // `GURL` lowercases the host of a standard scheme, so the origin is
    // built from the lowercase ID, as the C++ origin is.
    let origin = format!(
        "chrome-extension://{}",
        source_extension_id.to_ascii_lowercase()
    );
    for host in table.built_in_hosts() {
        if host.name == native_host_name {
            let matches = host
                .allowed_origins
                .iter()
                .any(|pattern| table.matches_security_origin(pattern, &origin));
            if matches {
                return Ok((host.create_function)(browser_context));
            }
            return Err(K_FORBIDDEN_ERROR);
        }
    }
    Err(K_NOT_FOUND_ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_strings_match_cpp() {
        assert_eq!(
            K_FAILED_TO_START_ERROR,
            "Failed to start native messaging host."
        );
        assert_eq!(
            K_INVALID_NAME_ERROR,
            "Invalid native messaging host name specified."
        );
        assert_eq!(K_NATIVE_HOST_EXITED, "Native host has exited.");
        assert_eq!(
            K_NOT_FOUND_ERROR,
            "Specified native messaging host not found."
        );
        assert_eq!(
            K_FORBIDDEN_ERROR,
            "Access to the specified native messaging host is forbidden."
        );
        assert_eq!(
            K_HOST_INPUT_OUTPUT_ERROR,
            "Error when communicating with the native messaging host."
        );
    }
}

#[cfg(test)]
mod create_tests {
    use super::*;
    use std::cell::RefCell;

    /// A browser context whose manifest lookup answers `supports`.
    struct Context {
        supports: bool,
    }
    impl BrowserContext for Context {
        fn profile_path(&self) -> PathBuf {
            PathBuf::from("/profile")
        }
        fn supports_connection_from_native_app(&self, _: &str, _: &str) -> bool {
            self.supports
        }
    }

    struct Launcher;
    impl NativeProcessLauncher for Launcher {
        fn launch(&self, _origin: &str, _native_host_name: &str) {}
    }

    /// The arguments of `create_default_with_args` that the test checks: the
    /// user-level flag, whether a window is given, the connect id, the error
    /// argument and the connection flag.
    type FullCall = (bool, bool, String, String, bool);

    /// Records the arguments of each `create_default` call.
    #[derive(Default)]
    struct LauncherFactory {
        calls: RefCell<Vec<(bool, PathBuf)>>,
        full_calls: RefCell<Vec<FullCall>>,
    }
    impl NativeProcessLauncherFactory for LauncherFactory {
        fn create_default(
            &self,
            allow_user_level_hosts: bool,
            profile_directory: PathBuf,
        ) -> Box<dyn NativeProcessLauncher> {
            self.calls
                .borrow_mut()
                .push((allow_user_level_hosts, profile_directory));
            Box::new(Launcher)
        }

        fn create_default_with_args(
            &self,
            args: &CreateDefaultArgs<'_>,
        ) -> Box<dyn NativeProcessLauncher> {
            self.full_calls.borrow_mut().push((
                args.allow_user_level_hosts,
                args.native_view.is_some(),
                args.connect_id.clone(),
                args.error_arg.clone(),
                args.require_native_initiated_connections,
            ));
            self.calls
                .borrow_mut()
                .push((args.allow_user_level_hosts, args.profile_directory.clone()));
            Box::new(Launcher)
        }
    }

    /// A host that does nothing.
    struct Host;
    impl NativeMessageHost for Host {
        fn on_message(&mut self, _message: &[u8]) {}
        fn start(&mut self, _client: Rc<dyn Client>) {}
        fn task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::new(Thread)
        }
    }

    struct Thread;
    impl SingleThreadTaskRunner for Thread {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }
    }

    struct HostFactory;
    impl NativeMessageProcessHostFactory for HostFactory {
        fn new_process_host(
            &self,
            _source_extension_id: &str,
            _native_host_name: &str,
            _launcher: Box<dyn NativeProcessLauncher>,
        ) -> Box<dyn NativeMessageHost> {
            Box::new(Host)
        }
    }

    #[test]
    fn process_host_gets_the_profile_only_when_the_manifest_allows_it() {
        let launchers = LauncherFactory::default();
        create_process_host(
            &Context { supports: true },
            &launchers,
            &HostFactory,
            true,
            "abc",
            "com.example.echo",
        );
        create_process_host(
            &Context { supports: false },
            &launchers,
            &HostFactory,
            false,
            "abc",
            "com.example.echo",
        );
        assert_eq!(
            *launchers.calls.borrow(),
            vec![(true, PathBuf::from("/profile")), (false, PathBuf::new())]
        );
    }

    #[test]
    fn process_host_passes_the_window_and_the_create_arguments_to_the_launcher() {
        let launchers = LauncherFactory::default();
        let window: Rc<dyn Any> = Rc::new(7_u32);
        create_process_host_with_native_view(
            &Context { supports: true },
            Some(window),
            &launchers,
            &HostFactory,
            true,
            "abc",
            "com.example.echo",
        );
        assert_eq!(
            *launchers.full_calls.borrow(),
            vec![(true, true, String::new(), String::new(), false)]
        );
    }

    /// A table with one built-in host, which allows `chrome-extension://abc`.
    struct Table;
    impl BuiltInHostTable for Table {
        fn built_in_hosts(&self) -> Vec<BuiltInHost> {
            vec![
                BuiltInHost {
                    name: "echo".to_string(),
                    allowed_origins: vec!["chrome-extension://abc".to_string()],
                    create_function: |_| Some(Box::new(Host)),
                },
                BuiltInHost {
                    name: "nothing".to_string(),
                    allowed_origins: vec!["chrome-extension://abc".to_string()],
                    create_function: |_| None,
                },
            ]
        }
        fn matches_security_origin(&self, pattern: &str, origin: &str) -> bool {
            pattern == origin
        }
    }

    #[test]
    fn built_in_host_is_created_for_an_allowed_origin() {
        let context = Context { supports: true };
        let host = create_built_in_host(&context, &Table, "abc", "echo");
        assert!(matches!(host, Ok(Some(_))));
    }

    #[test]
    fn built_in_host_without_a_create_function_gives_none() {
        let context = Context { supports: true };
        let host = create_built_in_host(&context, &Table, "abc", "nothing");
        assert!(matches!(host, Ok(None)));
    }

    #[test]
    fn built_in_host_matches_the_origin_of_an_upper_case_id() {
        // GURL gives `chrome-extension://abc` for the ID `ABC`.
        let context = Context { supports: true };
        let host = create_built_in_host(&context, &Table, "ABC", "echo");
        assert!(matches!(host, Ok(Some(_))));
    }

    #[test]
    fn built_in_host_refuses_another_origin_and_unknown_names() {
        let context = Context { supports: true };
        assert_eq!(
            create_built_in_host(&context, &Table, "xyz", "echo").err(),
            Some(K_FORBIDDEN_ERROR)
        );
        assert_eq!(
            create_built_in_host(&context, &Table, "abc", "unknown").err(),
            Some(K_NOT_FOUND_ERROR)
        );
    }
}
