// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/child_process_security_policy.h`.
//!
//! The class is a singleton that may be used on any thread, so every method
//! takes `&self`: the implementation keeps its state behind its own locks.
//! `GetInstance` is not here: it is defined in `child_process_security_policy_impl`.

use content_public_s1::child_process_id::ChildProcessId;
use net_base_s6::file_path::FilePath;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::stand_ins::BrowserContextRef;

/// `ChildProcessSecurityPolicy::IsolatedOriginSource`: how an isolated origin
/// was added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IsolatedOriginSource {
    /// Origins that are hardcoded into the browser.
    BuiltIn,
    /// Origins from the command line, i.e. `--isolate-origins`.
    CommandLine,
    /// Origins configured through field trials.
    FieldTrial,
    /// Origins defined by an administrator, via enterprise policy.
    Policy,
    /// Origins isolated based on user-triggered runtime heuristics.
    UserTriggered,
    /// Origins isolated based on runtime heuristics triggered by web pages,
    /// such as headers.
    WebTriggered,
    /// Origins for testing.
    Test,
}

/// `content::ChildProcessSecurityPolicy`: grants and revokes the security
/// capabilities of child processes. For example, it restricts whether a child
/// process may load `file://` URLs, based on whether the browser has ever
/// commanded it to load them.
pub trait ChildProcessSecurityPolicy {
    /// `ChildProcessSecurityPolicy::RegisterWebSafeScheme`: a scheme that any
    /// child process may request. It cannot be revoked. Also makes
    /// `blob:` and `filesystem:` URLs of the scheme web-safe.
    fn register_web_safe_scheme(&self, scheme: &str);

    /// `ChildProcessSecurityPolicy::RegisterWebSafeIsolatedScheme`: any child
    /// process may request URLs of the scheme, but navigations to it commit
    /// only in processes granted permission.
    fn register_web_safe_isolated_scheme(&self, scheme: &str);

    /// `ChildProcessSecurityPolicy::IsWebSafeScheme`.
    fn is_web_safe_scheme(&self, scheme: &str) -> bool;

    /// `ChildProcessSecurityPolicy::GrantReadFile`: read-only access to a file,
    /// given when the user picks it from an `<input type="file">` element.
    fn grant_read_file(&self, child_id: ChildProcessId, file: &FilePath);

    /// `ChildProcessSecurityPolicy::GrantCreateReadWriteFile`: creation, read
    /// and full write access to a file, including its attributes.
    fn grant_create_read_write_file(&self, child_id: ChildProcessId, file: &FilePath);

    /// `ChildProcessSecurityPolicy::GrantCopyInto`: copy-into permission for a
    /// directory.
    fn grant_copy_into(&self, child_id: ChildProcessId, dir: &FilePath);

    /// `ChildProcessSecurityPolicy::GrantDeleteFrom`: delete permission for a
    /// directory.
    fn grant_delete_from(&self, child_id: ChildProcessId, dir: &FilePath);

    /// `ChildProcessSecurityPolicy::CanRequestURL`: whether the process may
    /// request the URL. Allows requests that may lead to cross-process
    /// navigations or external protocol handlers.
    fn can_request_url(&self, child_id: ChildProcessId, url: &GURL) -> bool;

    /// `ChildProcessSecurityPolicy::CanReadFile`.
    fn can_read_file(&self, child_id: ChildProcessId, file: &FilePath) -> bool;

    /// `ChildProcessSecurityPolicy::CanCreateReadWriteFile`.
    fn can_create_read_write_file(&self, child_id: ChildProcessId, file: &FilePath) -> bool;

    /// `ChildProcessSecurityPolicy::GrantReadFileSystem`: read access to the
    /// isolated file system `filesystem_id`.
    fn grant_read_file_system(&self, child_id: ChildProcessId, filesystem_id: &str);

    /// `ChildProcessSecurityPolicy::GrantWriteFileSystem`: write access to the
    /// isolated file system `filesystem_id`. Gives write access to all its
    /// files.
    fn grant_write_file_system(&self, child_id: ChildProcessId, filesystem_id: &str);

    /// `ChildProcessSecurityPolicy::GrantCreateFileForFileSystem`: create
    /// access in all directories of the file system `filesystem_id`.
    fn grant_create_file_for_file_system(&self, child_id: ChildProcessId, filesystem_id: &str);

    /// `ChildProcessSecurityPolicy::GrantCreateReadWriteFileSystem`: create,
    /// read and write access to the file system `filesystem_id`.
    fn grant_create_read_write_file_system(&self, child_id: ChildProcessId, filesystem_id: &str);

    /// `ChildProcessSecurityPolicy::GrantCopyIntoFileSystem`: copy-into
    /// permission for the file system, without create or write permission.
    fn grant_copy_into_file_system(&self, child_id: ChildProcessId, filesystem_id: &str);

    /// `ChildProcessSecurityPolicy::GrantDeleteFromFileSystem`: delete
    /// permission for the file system, without create or write permission.
    fn grant_delete_from_file_system(&self, child_id: ChildProcessId, filesystem_id: &str);

    /// `ChildProcessSecurityPolicy::GrantCommitOrigin`: the process may commit
    /// URLs with the origin. Rarely needed: navigation grants it already.
    fn grant_commit_origin(&self, child_id: ChildProcessId, origin: &Origin);

    /// `ChildProcessSecurityPolicy::GrantRequestOrigin`.
    fn grant_request_origin(&self, child_id: ChildProcessId, origin: &Origin);

    /// `ChildProcessSecurityPolicy::GrantCommitScheme`.
    fn grant_commit_scheme(&self, child_id: ChildProcessId, scheme: &str);

    /// `ChildProcessSecurityPolicy::GrantRequestScheme`.
    fn grant_request_scheme(&self, child_id: ChildProcessId, scheme: &str);

    /// `ChildProcessSecurityPolicy::CanReadFileSystem`.
    fn can_read_file_system(&self, child_id: ChildProcessId, filesystem_id: &str) -> bool;

    /// `ChildProcessSecurityPolicy::CanReadWriteFileSystem`.
    fn can_read_write_file_system(&self, child_id: ChildProcessId, filesystem_id: &str) -> bool;

    /// `ChildProcessSecurityPolicy::CanCopyIntoFileSystem`.
    fn can_copy_into_file_system(&self, child_id: ChildProcessId, filesystem_id: &str) -> bool;

    /// `ChildProcessSecurityPolicy::CanDeleteFromFileSystem`.
    fn can_delete_from_file_system(&self, child_id: ChildProcessId, filesystem_id: &str) -> bool;

    /// `ChildProcessSecurityPolicy::HasWebUIBindings`: whether the process has
    /// been granted WebUI bindings.
    fn has_web_ui_bindings(&self, child_id: ChildProcessId) -> bool;

    /// `ChildProcessSecurityPolicy::GrantSendMidiMessage`.
    fn grant_send_midi_message(&self, child_id: ChildProcessId);

    /// `ChildProcessSecurityPolicy::GrantSendMidiSysExMessage`.
    fn grant_send_midi_sys_ex_message(&self, child_id: ChildProcessId);

    /// `ChildProcessSecurityPolicy::CanAccessDataForOrigin`: whether the
    /// process may read or modify the data of `origin`, such as passwords,
    /// cookies and localStorage. Runs the "jail" and "citadel" checks, and is
    /// stricter than `hosts_origin`.
    fn can_access_data_for_origin(&self, child_id: ChildProcessId, origin: &Origin) -> bool;

    /// `ChildProcessSecurityPolicy::HostsOrigin`: whether the process has an
    /// instance of `origin`, now or in the past. Validates initiator and
    /// source origins sent by the renderer. Unlike `can_access_data_for_origin`,
    /// it accepts opaque origins.
    fn hosts_origin(&self, child_id: ChildProcessId, origin: &Origin) -> bool;

    /// `ChildProcessSecurityPolicy::AddFutureIsolatedOrigins` for a list of
    /// origins. The origins apply only to browsing instances created after the
    /// call. `browser_context`, when set, limits them to that context.
    fn add_future_isolated_origins(
        &self,
        origins: &[Origin],
        source: IsolatedOriginSource,
        browser_context: Option<&dyn BrowserContextRef>,
    );

    /// `ChildProcessSecurityPolicy::AddFutureIsolatedOrigins` for a string of
    /// comma-separated origins, which may contain wildcards such as
    /// `https://[*.]foo.com`.
    fn add_future_isolated_origins_str(
        &self,
        origins_to_add: &str,
        source: IsolatedOriginSource,
        browser_context: Option<&dyn BrowserContextRef>,
    );

    /// `ChildProcessSecurityPolicy::IsGloballyIsolatedOriginForTesting`.
    fn is_globally_isolated_origin_for_testing(&self, origin: &Origin) -> bool;

    /// `ChildProcessSecurityPolicy::GetIsolatedOrigins`: the isolated origins,
    /// filtered by `source` and by `browser_context` when they are set.
    fn get_isolated_origins(
        &self,
        source: Option<IsolatedOriginSource>,
        browser_context: Option<&dyn BrowserContextRef>,
    ) -> Vec<Origin>;

    /// `ChildProcessSecurityPolicy::IsIsolatedSiteFromSource`: whether the site
    /// of `origin` is isolated, and was added by `source`.
    fn is_isolated_site_from_source(&self, origin: &Origin, source: IsolatedOriginSource) -> bool;

    /// `ChildProcessSecurityPolicy::ClearIsolatedOriginsForTesting`. Not safe
    /// outside tests.
    fn clear_isolated_origins_for_testing(&self);
}
