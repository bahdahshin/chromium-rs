// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Access to the operating system, without libc. This file has no C++
//! counterpart. It stands for `getuid`, `getgid`, `getenv`, `getpwnam_r`,
//! `getpwuid_r` and `getgrouplist`, and for `base::GetHomeDir`.
//!
//! The user and group databases are read from `/etc/passwd` and `/etc/group`.
//! The NSS sources that libc consults (LDAP and similar) are not used. The ids
//! come from `/proc/self/status`. A missing value gives `None`.

use std::fs;
use std::path::PathBuf;

/// One line of the user database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PasswdEntry {
    pub(crate) name: String,
    pub(crate) uid: u32,
    pub(crate) gid: u32,
    pub(crate) dir: String,
    pub(crate) shell: String,
}

/// Reads the first (real) id of a `Uid:` or `Gid:` line of `/proc/self/status`.
fn read_status_id(label: &str) -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with(label))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// The real user id of this process.
pub(crate) fn getuid() -> Option<u32> {
    read_status_id("Uid:")
}

/// The real group id of this process.
#[cfg(test)]
pub(crate) fn getgid() -> Option<u32> {
    read_status_id("Gid:")
}

/// The value of an environment variable, if it is set.
pub(crate) fn getenv(name: &str) -> Option<String> {
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

/// Reads a database file. A byte that is not UTF-8 becomes U+FFFD, so that one
/// such byte does not hide the whole file.
fn read_lossy(path: &str) -> String {
    fs::read(path)
        .map(|bytes| lossy_text(&bytes))
        .unwrap_or_default()
}

/// The text of `bytes`, with each byte that is not UTF-8 replaced by U+FFFD.
fn lossy_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read_passwd() -> Vec<PasswdEntry> {
    parse_passwd(&read_lossy("/etc/passwd"))
}

/// Parses `/etc/passwd`. Lines that do not have seven fields, or whose ids are
/// not numbers, are skipped.
fn parse_passwd(text: &str) -> Vec<PasswdEntry> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            match fields.as_slice() {
                [name, _password, uid, gid, _gecos, dir, shell] => Some(PasswdEntry {
                    name: name.to_string(),
                    uid: uid.parse().ok()?,
                    gid: gid.parse().ok()?,
                    dir: dir.to_string(),
                    shell: shell.to_string(),
                }),
                _ => None,
            }
        })
        .collect()
}

/// The user database entry with this name. An empty name has none.
pub(crate) fn passwd_by_name(name: &str) -> Option<PasswdEntry> {
    if name.is_empty() {
        return None;
    }
    read_passwd().into_iter().find(|entry| entry.name == name)
}

/// The user database entry with this id.
pub(crate) fn passwd_by_uid(uid: u32) -> Option<PasswdEntry> {
    read_passwd().into_iter().find(|entry| entry.uid == uid)
}

/// The groups of `user`, starting with `primary_gid`, then the groups of
/// `/etc/group` that list `user` as a member, in file order.
pub(crate) fn group_list(user: &str, primary_gid: u32) -> Vec<u32> {
    let mut groups = vec![primary_gid];
    let text = read_lossy("/etc/group");
    for line in text.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if let [_name, _password, gid, members] = fields.as_slice() {
            if members.split(',').any(|member| member == user) {
                if let Ok(gid) = gid.parse::<u32>() {
                    if !groups.contains(&gid) {
                        groups.push(gid);
                    }
                }
            }
        }
    }
    groups
}

/// `base::GetHomeDir` on Linux: `$HOME` if it is set, else the temporary
/// directory (`$TMPDIR`, or `/tmp`).
pub(crate) fn get_home_dir() -> PathBuf {
    if let Some(home) = getenv("HOME").filter(|home| !home.is_empty()) {
        return PathBuf::from(home);
    }
    if let Some(tmp) = getenv("TMPDIR").filter(|tmp| !tmp.is_empty()) {
        return PathBuf::from(tmp);
    }
    PathBuf::from("/tmp")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwd_line_with_replaced_byte_is_kept() {
        // A byte that is not UTF-8 is read as U+FFFD, and the other lines still
        // parse.
        let text =
            lossy_text(b"root:x:0:0:root:/root:/bin/sh\nb\xffb:x:1000:1000::/home/b:/bin/sh\n");
        let entries = parse_passwd(&text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "root");
        assert_eq!(entries[0].uid, 0);
        assert_eq!(entries[1].name, "b\u{FFFD}b");
        assert_eq!(entries[1].uid, 1000);
        assert_eq!(entries[1].dir, "/home/b");
    }

    #[test]
    fn passwd_lines_with_wrong_shape_are_skipped() {
        let text = "short:x:1\nname:x:notanumber:0::/:/bin/sh\nok:x:5:6::/d:/s\n";
        let entries = parse_passwd(text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "ok");
        assert_eq!(entries[0].gid, 6);
    }
}
