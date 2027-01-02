// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/auto_start_linux.{h,cc}`.
//!
//! The file system and the environment are taken as [`AutostartHost`], so the
//! logic runs the same way on any host. The C++ takes `base::Environment` as a
//! parameter in one method and makes it itself in the others; here the host
//! supplies it in all of them.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// The environment and file operations that the autostart code uses.
pub trait AutostartHost {
    /// `base::Environment::GetVar`: the value of `name`, as bytes, or `None`.
    fn get_var(&self, name: &str) -> Option<Vec<u8>>;
    /// `PathService::Get(DIR_HOME)`, or `None` if it fails.
    fn home_dir(&self) -> Option<PathBuf>;
    /// `base::DirectoryExists`.
    fn directory_exists(&self, path: &Path) -> bool;
    /// `base::CreateDirectory`: creates the directory and its parents.
    fn create_directory(&self, path: &Path) -> bool;
    /// `base::WriteFile`: writes all of `contents`, or returns `false`.
    fn write_file(&self, path: &Path, contents: &[u8]) -> bool;
    /// `base::DeleteFile`: deletes one file or an empty directory.
    fn delete_file(&self, path: &Path) -> bool;
    /// `base::ReadFileToString`: the whole file, or `None`.
    fn read_file_to_string(&self, path: &Path) -> Option<Vec<u8>>;
}

/// `AutoStart`: registers applications to start on user login.
pub struct AutoStart;

/// `base::nix::kDotConfigDir`.
const DOT_CONFIG_DIR: &str = ".config";
/// `base::nix::kXdgConfigHomeEnvVar`.
const XDG_CONFIG_HOME_ENV_VAR: &str = "XDG_CONFIG_HOME";
/// `kAutostart`.
const AUTOSTART: &str = "autostart";

impl AutoStart {
    /// `AddApplication`: writes a desktop entry for the application. `is_terminal_app`
    /// says whether the app runs in a terminal window.
    pub fn add_application(
        host: &dyn AutostartHost,
        autostart_filename: &[u8],
        application_name: &[u8],
        command_line: &[u8],
        is_terminal_app: bool,
    ) -> bool {
        let autostart_directory = Self::get_autostart_directory(host);
        if !host.directory_exists(&autostart_directory)
            && !host.create_directory(&autostart_directory)
        {
            return false;
        }

        let autostart_file = autostart_directory.join(bytes_to_os_str(autostart_filename));
        let terminal: &[u8] = if is_terminal_app { b"true" } else { b"false" };
        let contents = [
            b"[Desktop Entry]\nType=Application\nTerminal=".as_slice(),
            terminal,
            b"\nExec=",
            command_line,
            b"\nName=",
            application_name,
            b"\n",
        ]
        .concat();

        if !host.write_file(&autostart_file, &contents) {
            host.delete_file(&autostart_file);
            return false;
        }
        true
    }

    /// `Remove`: deletes the autostart file.
    pub fn remove(host: &dyn AutostartHost, autostart_filename: &[u8]) -> bool {
        let autostart_file = Self::autostart_file(host, autostart_filename);
        host.delete_file(&autostart_file)
    }

    /// `GetAutostartFileContents`: the whole autostart file, or `None`.
    pub fn get_autostart_file_contents(
        host: &dyn AutostartHost,
        autostart_filename: &[u8],
    ) -> Option<Vec<u8>> {
        let autostart_file = Self::autostart_file(host, autostart_filename);
        host.read_file_to_string(&autostart_file)
    }

    /// `GetAutostartFileValue`: the text after `value_name=` on the first line that
    /// starts with it, or `None`.
    pub fn get_autostart_file_value(
        host: &dyn AutostartHost,
        autostart_filename: &[u8],
        value_name: &[u8],
    ) -> Option<Vec<u8>> {
        let contents = Self::get_autostart_file_contents(host, autostart_filename)?;
        let token = [value_name, b"="].concat();
        contents
            .split(|&byte| byte == b'\n')
            .filter(|line| !line.is_empty())
            .find_map(|line| line.strip_prefix(token.as_slice()))
            .map(<[u8]>::to_vec)
    }

    /// `GetAutostartDirectory`: `$XDG_CONFIG_HOME/autostart`, or
    /// `~/.config/autostart`.
    pub fn get_autostart_directory(host: &dyn AutostartHost) -> PathBuf {
        let xdg_config_home = get_xdg_directory(host, XDG_CONFIG_HOME_ENV_VAR, DOT_CONFIG_DIR);
        xdg_config_home.join(AUTOSTART)
    }

    fn autostart_file(host: &dyn AutostartHost, autostart_filename: &[u8]) -> PathBuf {
        Self::get_autostart_directory(host).join(bytes_to_os_str(autostart_filename))
    }
}

/// `base::nix::GetXDGDirectory`: the value of `env_name` if it is set and not
/// empty, else `$HOME/fallback_dir`. Trailing separators are removed.
pub fn get_xdg_directory(host: &dyn AutostartHost, env_name: &str, fallback_dir: &str) -> PathBuf {
    let path = match host.get_var(env_name) {
        Some(value) if !value.is_empty() => PathBuf::from(bytes_to_os_str(&value)),
        _ => host.home_dir().unwrap_or_default().join(fallback_dir),
    };
    strip_trailing_separators(&path)
}

fn bytes_to_os_str(bytes: &[u8]) -> &OsStr {
    OsStr::from_bytes(bytes)
}

/// `FilePath::StripTrailingSeparators`: removes the separators at the end, but
/// keeps a path that is only `/`.
fn strip_trailing_separators(path: &Path) -> PathBuf {
    let bytes = path.as_os_str().as_bytes();
    let mut end = bytes.len();
    while end > 1 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    PathBuf::from(bytes_to_os_str(&bytes[..end]))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    /// A host with an in-memory file system. `fail_writes` makes `write_file` fail.
    #[derive(Default)]
    struct FakeHost {
        vars: BTreeMap<String, Vec<u8>>,
        home: Option<PathBuf>,
        dirs: RefCell<BTreeSet<PathBuf>>,
        files: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
        fail_writes: bool,
    }

    impl AutostartHost for FakeHost {
        fn get_var(&self, name: &str) -> Option<Vec<u8>> {
            self.vars.get(name).cloned()
        }
        fn home_dir(&self) -> Option<PathBuf> {
            self.home.clone()
        }
        fn directory_exists(&self, path: &Path) -> bool {
            self.dirs.borrow().contains(path)
        }
        fn create_directory(&self, path: &Path) -> bool {
            for ancestor in path.ancestors() {
                self.dirs.borrow_mut().insert(ancestor.to_path_buf());
            }
            true
        }
        fn write_file(&self, path: &Path, contents: &[u8]) -> bool {
            if self.fail_writes {
                return false;
            }
            self.files
                .borrow_mut()
                .insert(path.to_path_buf(), contents.to_vec());
            true
        }
        fn delete_file(&self, path: &Path) -> bool {
            self.files.borrow_mut().remove(path).is_some()
        }
        fn read_file_to_string(&self, path: &Path) -> Option<Vec<u8>> {
            self.files.borrow().get(path).cloned()
        }
    }

    fn host_with_home() -> FakeHost {
        FakeHost {
            home: Some(PathBuf::from("/home/u")),
            ..FakeHost::default()
        }
    }

    #[test]
    fn directory_uses_xdg_config_home_or_home() {
        let mut host = host_with_home();
        assert_eq!(
            AutoStart::get_autostart_directory(&host),
            PathBuf::from("/home/u/.config/autostart")
        );
        host.vars
            .insert("XDG_CONFIG_HOME".to_string(), b"/x/cfg/".to_vec());
        assert_eq!(
            AutoStart::get_autostart_directory(&host),
            PathBuf::from("/x/cfg/autostart")
        );
        // An empty value is the same as no value.
        host.vars.insert("XDG_CONFIG_HOME".to_string(), Vec::new());
        assert_eq!(
            AutoStart::get_autostart_directory(&host),
            PathBuf::from("/home/u/.config/autostart")
        );
    }

    #[test]
    fn xdg_directory_keeps_a_root_separator() {
        let mut host = FakeHost::default();
        host.vars.insert("X".to_string(), b"/".to_vec());
        assert_eq!(get_xdg_directory(&host, "X", "d"), PathBuf::from("/"));
        assert_eq!(get_xdg_directory(&host, "Y", "d"), PathBuf::from("d"));
    }

    #[test]
    fn add_application_writes_desktop_entry() {
        let host = host_with_home();
        assert!(AutoStart::add_application(
            &host,
            b"app.desktop",
            b"My App",
            b"/usr/bin/app --flag",
            true,
        ));
        let contents = AutoStart::get_autostart_file_contents(&host, b"app.desktop");
        assert_eq!(
            contents.as_deref(),
            Some(
                b"[Desktop Entry]\nType=Application\nTerminal=true\nExec=/usr/bin/app --flag\nName=My App\n"
                    .as_slice()
            )
        );
    }

    #[test]
    fn add_application_failed_write_removes_file_and_fails() {
        let mut host = host_with_home();
        host.fail_writes = true;
        assert!(!AutoStart::add_application(&host, b"a", b"n", b"c", false));
        assert!(host.files.borrow().is_empty());
    }

    #[test]
    fn value_lookup_and_remove() {
        let host = host_with_home();
        AutoStart::add_application(&host, b"a.desktop", b"Name", b"run a=b", false);
        assert_eq!(
            AutoStart::get_autostart_file_value(&host, b"a.desktop", b"Exec").as_deref(),
            Some(b"run a=b".as_slice())
        );
        assert_eq!(
            AutoStart::get_autostart_file_value(&host, b"a.desktop", b"Missing"),
            None
        );
        assert_eq!(
            AutoStart::get_autostart_file_value(&host, b"none.desktop", b"Exec"),
            None
        );
        assert!(AutoStart::remove(&host, b"a.desktop"));
        assert!(!AutoStart::remove(&host, b"a.desktop"));
    }

    #[test]
    fn value_bytes_are_kept_when_not_utf8() {
        let host = host_with_home();
        AutoStart::add_application(&host, b"b", b"N", b"\xff\xfe", false);
        assert_eq!(
            AutoStart::get_autostart_file_value(&host, b"b", b"Exec").as_deref(),
            Some(b"\xff\xfe".as_slice())
        );
    }
}
