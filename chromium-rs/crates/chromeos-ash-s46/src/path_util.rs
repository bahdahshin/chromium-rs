// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/file_manager/path_util.{h,cc}`: the folders
//! of the file manager for a user.
//!
//! The system calls of the C++ code (the command line, the path service, the XDG
//! directories, the session manager and the ChromeOS check) are behind the
//! [`PathEnvironment`] trait. The mount points are the system instance of
//! `ExternalMountPoints`.
//!
//! Where the C++ checks that the home directory is mounted (`CHECK`), the
//! functions return `None`.

use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use chrome_services_s9::external_mount_points::ExternalMountPoints;
use chromium_base::escape::escape_query_param_value;
use components_user_manager_s1::account_id::AccountId;
use components_user_manager_s1::user::User;
use storage_browser_s1::file_path::FilePath;

/// Folder names in the user's home directory.
pub const FOLDER_NAME_DOWNLOADS: &str = "Downloads";
pub const FOLDER_NAME_MY_FILES: &str = "MyFiles";
pub const FOLDER_NAME_SHARE_CACHE: &str = "ShareCache";

/// The system calls that the path functions make.
pub trait PathEnvironment {
    /// `base::SysInfo::IsRunningOnChromeOS()`.
    fn is_running_on_chromeos(&self) -> bool;

    /// Whether the command line has `ash::switches::kUseMyFilesInUserDataDirForTesting`.
    fn has_use_my_files_in_user_data_dir_for_testing_switch(&self) -> bool;

    /// `ash::DIR_USER_DATA`, the directory that holds the home directories.
    fn user_data_dir(&self) -> PathBuf;

    /// `base::DIR_HOME`.
    fn home_dir(&self) -> FilePath;

    /// `base::DIR_USER_DESKTOP`.
    fn user_desktop_dir(&self) -> FilePath;

    /// `base::nix::GetXDGUserDirectory(key, fallback)`: the XDG directory for
    /// `key`, or `$HOME/<fallback>` when it is not set.
    fn xdg_user_directory(&self, key: &str, fallback: &str) -> FilePath;

    /// The account of the primary session, if there is a session manager and a
    /// primary session.
    fn primary_session_account_id(&self) -> Option<AccountId>;
}

/// `ShouldMountPrimaryUserDownloads`. By default, in ChromeOS the MyFiles folder is
/// under the user's data directory. For manual tests and development on Linux, the
/// Downloads folder of the primary user is `$HOME/Downloads`. The switch forces the
/// ChromeOS layout, and is used by browser tests.
fn should_mount_primary_user_downloads(env: &dyn PathEnvironment, user: &User) -> bool {
    if env.has_use_my_files_in_user_data_dir_for_testing_switch() {
        return false;
    }
    if env.is_running_on_chromeos() {
        return false;
    }
    match env.primary_session_account_id() {
        Some(primary) => user.get_account_id() == &primary,
        None => false,
    }
}

/// `GetUserDataDirectory`: the home directory of the user. `None` where the C++
/// checks that the home directory is mounted.
fn get_user_data_directory(env: &dyn PathEnvironment, user: &User) -> Option<FilePath> {
    let path = user.get_path(&env.user_data_dir())?;
    Some(FilePath::from_bytes(path.into_os_string().into_vec()))
}

/// `GetMountPointName`: the folder name and the username hash, escaped.
fn get_mount_point_name(user: &User, folder_name: &str) -> String {
    // To tell the profiles of a multi-profile session apart, the username hash
    // is appended to the folder name.
    escape_query_param_value(
        format!("{folder_name}-{}", user.username_hash()).as_bytes(),
        false,
    )
}

/// `GetDefaultDownloadDirectoryForLinuxChromeOS`. Outside ChromeOS this is the
/// Downloads folder of the user. `None` on ChromeOS, where the C++ checks.
///
/// The C++ computes the value once and keeps it in a static. This computes it on
/// each call.
pub fn get_default_download_directory_for_linux_chromeos(
    env: &dyn PathEnvironment,
) -> Option<FilePath> {
    if env.is_running_on_chromeos() {
        return None;
    }
    // The same as chrome::DIR_DEFAULT_DOWNLOADS on Linux.
    let mut downloads = env.xdg_user_directory("DOWNLOAD", FOLDER_NAME_DOWNLOADS);
    // Avoid $HOME and the desktop directory, as
    // DownloadPrefs::GetDefaultDownloadDirectory() does.
    let home = env.home_dir();
    let desktop = env.user_desktop_dir();
    if downloads == home || downloads == desktop {
        // The same as chrome::DIR_DEFAULT_DOWNLOADS_SAFE on Linux.
        downloads = home.append(FOLDER_NAME_DOWNLOADS.as_bytes());
    }
    Some(downloads)
}

/// `GetDownloadsFolder`: the Downloads folder of the user. `None` where the C++
/// checks that the home directory is mounted.
pub fn get_downloads_folder(env: &dyn PathEnvironment, user: &User) -> Option<FilePath> {
    if let Some(path) = get_overridden_downloads_folder(env, user) {
        return Some(path);
    }
    // <cryptohome>/MyFiles/Downloads.
    Some(
        get_user_data_directory(env, user)?
            .append(FOLDER_NAME_MY_FILES.as_bytes())
            .append(FOLDER_NAME_DOWNLOADS.as_bytes()),
    )
}

/// `GetMyFilesFolder`: the MyFiles folder of the user. `None` where the C++
/// checks that the home directory is mounted.
pub fn get_my_files_folder(env: &dyn PathEnvironment, user: &User) -> Option<FilePath> {
    if let Some(path) = get_overridden_my_files_folder(env, user) {
        return Some(path);
    }
    // <cryptohome>/MyFiles.
    Some(get_user_data_directory(env, user)?.append(FOLDER_NAME_MY_FILES.as_bytes()))
}

/// `GetDownloadsMountPointName`: the canonical mount point name of Downloads.
pub fn get_downloads_mount_point_name(user: &User) -> String {
    get_mount_point_name(user, FOLDER_NAME_DOWNLOADS)
}

/// `GetShareCacheMountPointName`: the canonical mount point name of ShareCache.
pub fn get_share_cache_mount_point_name(user: &User) -> String {
    get_mount_point_name(user, FOLDER_NAME_SHARE_CACHE)
}

/// `GetOverriddenMyFilesFolder`: the MyFiles folder that the tests or the
/// development setup override, if any.
pub fn get_overridden_my_files_folder(env: &dyn PathEnvironment, user: &User) -> Option<FilePath> {
    // Check if the file app has a registered path already. This happens in tests.
    let mut path = FilePath::new();
    if ExternalMountPoints::get_system_instance()
        .get_registered_path(get_downloads_mount_point_name(user).as_bytes(), &mut path)
    {
        return Some(path);
    }
    // Return $HOME/Downloads as the MyFiles folder.
    if should_mount_primary_user_downloads(env, user) {
        return get_default_download_directory_for_linux_chromeos(env);
    }
    None
}

/// `GetOverriddenDownloadsFolder`: the Downloads folder that the tests or the
/// development setup override, if any.
pub fn get_overridden_downloads_folder(env: &dyn PathEnvironment, user: &User) -> Option<FilePath> {
    // Check if the file app has a registered path already. This happens in tests.
    let mut path = FilePath::new();
    if ExternalMountPoints::get_system_instance()
        .get_registered_path(get_downloads_mount_point_name(user).as_bytes(), &mut path)
    {
        return Some(path.append(FOLDER_NAME_DOWNLOADS.as_bytes()));
    }
    // Return $HOME/Downloads as the Downloads folder.
    if should_mount_primary_user_downloads(env, user) {
        return get_default_download_directory_for_linux_chromeos(env);
    }
    None
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use components_user_manager_s1::account_id::AccountId;
    use components_user_manager_s1::user_type::UserType;

    use super::*;

    /// The environment of the tests: ChromeOS is switched on and off by the
    /// test, as the ScopedRunningOnChromeOS of the C++ test does.
    struct FakeEnvironment {
        running_on_chromeos: Cell<bool>,
        user_data_dir: PathBuf,
        home: FilePath,
        desktop: FilePath,
        xdg_downloads: FilePath,
        primary_account: Option<AccountId>,
    }

    impl PathEnvironment for FakeEnvironment {
        fn is_running_on_chromeos(&self) -> bool {
            self.running_on_chromeos.get()
        }
        fn has_use_my_files_in_user_data_dir_for_testing_switch(&self) -> bool {
            false
        }
        fn user_data_dir(&self) -> PathBuf {
            self.user_data_dir.clone()
        }
        fn home_dir(&self) -> FilePath {
            self.home.clone()
        }
        fn user_desktop_dir(&self) -> FilePath {
            self.desktop.clone()
        }
        fn xdg_user_directory(&self, key: &str, _fallback: &str) -> FilePath {
            assert_eq!(key, "DOWNLOAD");
            self.xdg_downloads.clone()
        }
        fn primary_session_account_id(&self) -> Option<AccountId> {
            self.primary_account.clone()
        }
    }

    /// The account of the test user, `user@example.com`.
    fn test_account_id() -> AccountId {
        AccountId::from_user_email("user@example.com")
    }

    /// The test user, logged in as the primary session, with the username hash of
    /// the C++ test.
    fn log_in(env: &mut FakeEnvironment) -> User {
        let account_id = test_account_id();
        let mut user = User::new(&account_id, UserType::Regular, None);
        user.set_username_hash("user@example.com-hash");
        env.primary_account = Some(account_id);
        user
    }

    fn fake_environment() -> FakeEnvironment {
        FakeEnvironment {
            running_on_chromeos: Cell::new(false),
            user_data_dir: PathBuf::from("/home/chronos"),
            home: FilePath::from_utf8_unsafe("/home/user"),
            desktop: FilePath::from_utf8_unsafe("/home/user/Desktop"),
            xdg_downloads: FilePath::from_utf8_unsafe("/home/user/Downloads"),
            primary_account: None,
        }
    }

    #[test]
    fn get_folders() {
        let mut env = fake_environment();
        let user = log_in(&mut env);
        assert!(!user.username_hash().is_empty());
        let user_dir = "/home/chronos/u-user@example.com-hash";

        // Outside ChromeOS, both MyFiles and Downloads are the default download
        // directory of the primary user.
        let default_downloads = get_default_download_directory_for_linux_chromeos(&env);
        assert_eq!(default_downloads, get_my_files_folder(&env, &user));
        assert_eq!(default_downloads, get_downloads_folder(&env, &user));

        // On ChromeOS, they are in the home directory of the user.
        env.running_on_chromeos.set(true);
        assert_eq!(
            Some(FilePath::from_utf8_unsafe(&format!("{user_dir}/MyFiles"))),
            get_my_files_folder(&env, &user)
        );
        assert_eq!(
            Some(FilePath::from_utf8_unsafe(&format!(
                "{user_dir}/MyFiles/Downloads"
            ))),
            get_downloads_folder(&env, &user)
        );

        // A mounted volume gives the folders from the mount points.
        ExternalMountPoints::get_system_instance().register_file_system(
            get_downloads_mount_point_name(&user).as_bytes(),
            storage_browser_s1::file_system_types::FileSystemType::Local,
            sql_s1::file_system_mount_option::FileSystemMountOption::default(),
            &FilePath::from_utf8_unsafe("/media/test/MyFiles"),
        );
        assert_eq!(
            Some(FilePath::from_utf8_unsafe("/media/test/MyFiles")),
            get_my_files_folder(&env, &user)
        );
        assert_eq!(
            Some(FilePath::from_utf8_unsafe("/media/test/MyFiles/Downloads")),
            get_downloads_folder(&env, &user)
        );
        ExternalMountPoints::get_system_instance().revoke_all_file_systems();
    }

    #[test]
    fn get_mount_point_names() {
        let mut env = fake_environment();
        let user = log_in(&mut env);
        // The username hash contains '@', which is escaped.
        assert_eq!("user@example.com-hash", user.username_hash());
        assert_eq!(
            "Downloads-user%40example.com-hash",
            get_downloads_mount_point_name(&user)
        );
        assert_eq!(
            "ShareCache-user%40example.com-hash",
            get_share_cache_mount_point_name(&user)
        );
    }

    #[test]
    fn download_directory_avoids_home_and_desktop() {
        let mut env = fake_environment();
        env.xdg_downloads = env.home.clone();
        assert_eq!(
            Some(FilePath::from_utf8_unsafe("/home/user/Downloads")),
            get_default_download_directory_for_linux_chromeos(&env)
        );
        env.xdg_downloads = env.desktop.clone();
        assert_eq!(
            Some(FilePath::from_utf8_unsafe("/home/user/Downloads")),
            get_default_download_directory_for_linux_chromeos(&env)
        );
    }

    #[test]
    fn default_download_directory_is_none_on_chromeos() {
        let env = fake_environment();
        env.running_on_chromeos.set(true);
        assert_eq!(
            None,
            get_default_download_directory_for_linux_chromeos(&env)
        );
    }

    #[test]
    fn folders_are_none_when_home_is_not_mounted() {
        let mut env = fake_environment();
        env.user_data_dir = PathBuf::from("/home/chronos");
        let user = User::new(&test_account_id(), UserType::Regular, None);
        // No username hash, so there is no home directory.
        assert_eq!(None, get_my_files_folder(&env, &user));
        assert_eq!(None, get_downloads_folder(&env, &user));
    }
}
