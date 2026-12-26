// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Looks up users in the user database. Ports `remoting/base/passwd_utils.{h,cc}`.

use std::path::PathBuf;

use crate::loggable::Loggable;
use crate::sys;

/// Information about a user from the user database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasswdUserInfo {
    pub username: String,
    pub uid: u32,
    pub gid: u32,
    pub home_dir: PathBuf,
    /// The groups of the user, starting with `gid`.
    pub supplementary_gids: Vec<u32>,
    /// The login shell. May be empty.
    pub shell: PathBuf,
}

/// Looks up `username` in the user database.
pub fn get_passwd_user_info(username: &str) -> Result<PasswdUserInfo, Loggable> {
    let Some(entry) = sys::passwd_by_name(username) else {
        return Err(Loggable::new(
            crate::from_here!(),
            format!("User not found: {username}"),
        ));
    };
    let supplementary_gids = sys::group_list(&entry.name, entry.gid);
    Ok(PasswdUserInfo {
        username: entry.name,
        uid: entry.uid,
        gid: entry.gid,
        home_dir: PathBuf::from(entry.dir),
        supplementary_gids,
        shell: PathBuf::from(entry.shell),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys;
    use crate::username::get_username;

    #[test]
    fn get_passwd_user_info_current_process_user() {
        let username = get_username();
        assert!(!username.is_empty());

        let result = get_passwd_user_info(&username);
        let user_info = match &result {
            Ok(user_info) => user_info,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(user_info.username, username);
        assert_eq!(Some(user_info.uid), sys::getuid());
        assert_eq!(Some(user_info.gid), sys::getgid());
        assert!(!user_info.home_dir.as_os_str().is_empty());
        assert!(!user_info.supplementary_gids.is_empty());
        assert!(user_info.supplementary_gids.contains(&user_info.gid));
    }

    #[test]
    fn get_passwd_user_info_nonexistent_user() {
        let result = get_passwd_user_info("nonexistent_user_123456789_test");
        assert!(result.is_err());
    }
}
