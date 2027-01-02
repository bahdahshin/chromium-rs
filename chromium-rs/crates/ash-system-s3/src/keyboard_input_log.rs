// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/diagnostics/keyboard_input_log.{h,cc}`.

use crate::time_now;
use ash_system_s2::diagnostics::async_log::{AsyncLog, SequencedTaskRunner};
use chromium_base::time::Time;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const NEWLINE: &str = "\n";
const DELIMITER: &str = ", ";
const KEYBOARD_INPUT_LOG_FILENAME: &str = "keyboard_input.log";

/// `mojom::KeyEventType` of `ash/webui/diagnostics_ui/mojom/input_data_provider.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEventType {
    Press,
    Release,
}

/// `mojom::KeyEvent` of `ash/webui/diagnostics_ui/mojom/input_data_provider.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// The number of the keyboard's `/dev/input/event*` node.
    pub id: u32,
    pub event_type: KeyEventType,
    /// The evdev key code.
    pub key_code: u32,
    /// The kernel-reported 'physical' scancode.
    pub scan_code: u32,
    /// Position of the key on the top row, or -1 for keys not on the top row.
    pub top_row_position: i32,
}

/// Formats a time as `base::TimeFormatShortDateAndTime` does.
pub trait ShortDateAndTimeFormatter {
    fn format_short_date_and_time(&self, time: Time) -> String;
}

/// Contains information related to a key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPressData {
    pub key_code: u32,
    pub scan_code: u32,
}

impl KeyPressData {
    pub fn new(key_code: u32, scan_code: u32) -> Self {
        Self {
            key_code,
            scan_code,
        }
    }

    /// The `operator<` of the C++, which the sorted set of key presses uses.
    /// It is not a strict weak order, so the set keeps the insertion order of
    /// the C++ as well.
    pub fn less_than(&self, rhs: &KeyPressData) -> bool {
        if self.key_code < rhs.key_code {
            return true;
        }
        self.scan_code < rhs.scan_code
    }
}

/// The keyboard name and the keys that were pressed on it during testing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardLogData {
    pub name: String,
    /// The key presses, sorted by [`KeyPressData::less_than`], with no repeats.
    pub key_press_data: Vec<KeyPressData>,
}

impl KeyboardLogData {
    pub fn new(keyboard_name: &str) -> Self {
        Self {
            name: keyboard_name.to_string(),
            key_press_data: Vec::new(),
        }
    }

    /// Inserts a key press, unless an equal one is already there.
    fn insert(&mut self, key_press: KeyPressData) {
        let position = self
            .key_press_data
            .partition_point(|existing| existing.less_than(&key_press));
        let is_new = match self.key_press_data.get(position) {
            Some(existing) => key_press.less_than(existing),
            None => true,
        };
        if is_new {
            self.key_press_data.insert(position, key_press);
        }
    }
}

/// Records the keys that are pressed while a keyboard is tested in the
/// Diagnostics app.
pub struct KeyboardInputLog {
    log_path: PathBuf,
    log: AsyncLog,
    /// Maps a keyboard id to the keyboard name and the key presses.
    keyboard_log_data_map: BTreeMap<u32, KeyboardLogData>,
    formatter: Box<dyn ShortDateAndTimeFormatter>,
}

impl KeyboardInputLog {
    pub fn new(log_base_path: &Path, formatter: Box<dyn ShortDateAndTimeFormatter>) -> Self {
        let log_path = log_base_path.join(KEYBOARD_INPUT_LOG_FILENAME);
        Self::from_log(log_path.clone(), AsyncLog::new(log_path), formatter)
    }

    /// Like [`KeyboardInputLog::new`], but the writes run on `task_runner`.
    pub fn new_with_task_runner(
        log_base_path: &Path,
        formatter: Box<dyn ShortDateAndTimeFormatter>,
        task_runner: Rc<dyn SequencedTaskRunner>,
    ) -> Self {
        let log_path = log_base_path.join(KEYBOARD_INPUT_LOG_FILENAME);
        let log = AsyncLog::with_task_runner(log_path.clone(), task_runner);
        Self::from_log(log_path, log, formatter)
    }

    fn from_log(
        log_path: PathBuf,
        log: AsyncLog,
        formatter: Box<dyn ShortDateAndTimeFormatter>,
    ) -> Self {
        Self {
            log_path,
            log,
            keyboard_log_data_map: BTreeMap::new(),
            formatter,
        }
    }

    /// Creates an entry for `id`. An id that was already added is not changed.
    pub fn add_keyboard(&mut self, id: u32, name: &str) {
        if self.keyboard_has_been_added(id) {
            return;
        }
        self.keyboard_log_data_map
            .insert(id, KeyboardLogData::new(name));
    }

    /// Stores the key code and scan code of the pressed key. Only the first
    /// press of a key is stored.
    pub fn record_key_press_for_keyboard(&mut self, id: u32, key_event: &KeyEvent) {
        let Some(data) = self.keyboard_log_data_map.get_mut(&id) else {
            return;
        };
        data.insert(KeyPressData::new(key_event.key_code, key_event.scan_code));
    }

    /// Formats the pressed keys for `id`, appends them to the log, and removes
    /// `id`, because the keyboard is no longer observed.
    pub fn create_log_and_remove_keyboard(&mut self, id: u32) {
        let Some(data) = self.keyboard_log_data_map.get(&id) else {
            return;
        };

        let datetime = self.formatter.format_short_date_and_time(time_now());
        let mut output = format!("{datetime} - Key press test - {}{NEWLINE}", data.name);
        for key_press in &data.key_press_data {
            output.push_str(&format!(
                "Key code: {}{DELIMITER}Scan code: {}{NEWLINE}",
                key_press.key_code, key_press.scan_code
            ));
        }
        self.append(output.as_bytes());
        self.keyboard_log_data_map.remove(&id);
    }

    /// Whether `id` was added and not removed yet.
    pub fn keyboard_has_been_added(&self, id: u32) -> bool {
        self.keyboard_log_data_map.contains_key(&id)
    }

    /// The contents of the log.
    pub fn get_log_contents(&self) -> Vec<u8> {
        self.log.get_contents()
    }

    /// The absolute path of the keyboard input log file.
    pub fn get_log_file_path(&self) -> PathBuf {
        self.log_path.clone()
    }

    fn append(&mut self, text: &[u8]) {
        self.log.append(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    const TEMPLATE_KEY_CODE: &str = "Key code: ";
    const LOG_FILE_NAME: &str = "keyboard_input_log";

    /// Returns the non-empty, trimmed lines of the log, as `GetLogLines` does.
    fn get_log_lines(log: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(log)
            .split(NEWLINE)
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// A temporary directory, removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "ash-keyboard-input-log-{}-{unique}",
                std::process::id()
            ));
            let _ = std::fs::create_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct FixedDateTime;

    impl ShortDateAndTimeFormatter for FixedDateTime {
        fn format_short_date_and_time(&self, _time: Time) -> String {
            "1/2/2026, 3:04 AM".to_string()
        }
    }

    fn key_event(key_code: u32, scan_code: u32) -> KeyEvent {
        KeyEvent {
            id: 1,
            event_type: KeyEventType::Press,
            key_code,
            scan_code,
            top_row_position: -1,
        }
    }

    fn expected_key_press_log_line(key_press: &KeyPressData) -> String {
        format!(
            "{TEMPLATE_KEY_CODE}{}, Scan code: {}",
            key_press.key_code, key_press.scan_code
        )
    }

    /// The log writes on a queue that the tests run, so they see the writes.
    fn new_log(dir: &TempDir) -> (KeyboardInputLog, Rc<TaskQueue>) {
        let queue = Rc::new(TaskQueue::default());
        let log = KeyboardInputLog::new_with_task_runner(
            &dir.0.join(LOG_FILE_NAME),
            Box::new(FixedDateTime),
            queue.clone(),
        );
        (log, queue)
    }

    /// Runs the pending writes, then returns the contents of the log.
    fn flushed_contents(log: &KeyboardInputLog, queue: &TaskQueue) -> Vec<u8> {
        queue.run_until_idle();
        log.get_log_contents()
    }

    #[test]
    fn empty() {
        let dir = TempDir::new();
        let (log, queue) = new_log(&dir);
        assert!(!log.get_log_file_path().exists());
        assert!(flushed_contents(&log, &queue).is_empty());
    }

    #[test]
    fn basic() {
        let dir = TempDir::new();
        let (mut log, queue) = new_log(&dir);
        let keyboard_id = 1;
        let keyboard_name = "fancy keyboard";
        let key_press_1 = KeyPressData::new(1, 2);
        let key_press_2 = KeyPressData::new(3, 4);

        log.add_keyboard(keyboard_id, keyboard_name);
        log.record_key_press_for_keyboard(
            keyboard_id,
            &key_event(key_press_1.key_code, key_press_1.scan_code),
        );
        log.record_key_press_for_keyboard(
            keyboard_id,
            &key_event(key_press_2.key_code, key_press_2.scan_code),
        );

        assert!(log.keyboard_has_been_added(keyboard_id));
        log.create_log_and_remove_keyboard(keyboard_id);

        queue.run_until_idle();
        assert!(log.get_log_file_path().exists());
        let log_lines = get_log_lines(&flushed_contents(&log, &queue));
        assert_eq!(log_lines.len(), 3);
        assert!(log_lines[0].find(keyboard_name).is_some());
        assert_eq!(log_lines[1], expected_key_press_log_line(&key_press_1));
        assert_eq!(log_lines[2], expected_key_press_log_line(&key_press_2));
        assert!(!log.keyboard_has_been_added(keyboard_id));
    }

    #[test]
    fn multiple_keyboards_in_log() {
        let dir = TempDir::new();
        let (mut log, queue) = new_log(&dir);
        let keyboard_1_id = 1;
        let keyboard_2_id = 2;
        let keyboard_1_name = "fancy keyboard";
        let keyboard_2_name = "fancier keyboard";
        let keyboard_1_key_press = KeyPressData::new(1, 2);
        let keyboard_2_key_press = KeyPressData::new(3, 4);

        log.add_keyboard(keyboard_1_id, keyboard_1_name);
        log.add_keyboard(keyboard_2_id, keyboard_2_name);
        assert!(log.keyboard_has_been_added(keyboard_1_id));
        assert!(log.keyboard_has_been_added(keyboard_2_id));

        log.record_key_press_for_keyboard(
            keyboard_1_id,
            &key_event(
                keyboard_1_key_press.key_code,
                keyboard_1_key_press.scan_code,
            ),
        );
        log.record_key_press_for_keyboard(
            keyboard_2_id,
            &key_event(
                keyboard_2_key_press.key_code,
                keyboard_2_key_press.scan_code,
            ),
        );
        log.create_log_and_remove_keyboard(keyboard_1_id);
        log.create_log_and_remove_keyboard(keyboard_2_id);

        queue.run_until_idle();
        assert!(log.get_log_file_path().exists());
        let log_lines = get_log_lines(&flushed_contents(&log, &queue));
        assert_eq!(log_lines.len(), 4);
        assert!(log_lines[0].find(keyboard_1_name).is_some());
        assert_eq!(
            log_lines[1],
            expected_key_press_log_line(&keyboard_1_key_press)
        );
        assert!(log_lines[2].find(keyboard_2_name).is_some());
        assert_eq!(
            log_lines[3],
            expected_key_press_log_line(&keyboard_2_key_press)
        );
        assert!(!log.keyboard_has_been_added(keyboard_1_id));
        assert!(!log.keyboard_has_been_added(keyboard_2_id));
    }

    #[test]
    fn duplicate_key_presses_not_stored() {
        let dir = TempDir::new();
        let (mut log, queue) = new_log(&dir);
        let keyboard_id = 1;
        let keyboard_name = "fancy keyboard";
        let key_press_1 = KeyPressData::new(1, 2);
        let key_press_2 = KeyPressData::new(1, 2);

        log.add_keyboard(keyboard_id, keyboard_name);
        log.record_key_press_for_keyboard(
            keyboard_id,
            &key_event(key_press_1.key_code, key_press_1.scan_code),
        );
        log.record_key_press_for_keyboard(
            keyboard_id,
            &key_event(key_press_2.key_code, key_press_2.scan_code),
        );
        log.create_log_and_remove_keyboard(keyboard_id);

        let log_lines = get_log_lines(&flushed_contents(&log, &queue));
        assert_eq!(log_lines.len(), 2);
        assert!(log_lines[0].find(keyboard_name).is_some());
        assert_eq!(log_lines[1], expected_key_press_log_line(&key_press_1));
        assert!(!log.keyboard_has_been_added(keyboard_id));
    }

    #[test]
    fn adding_a_keyboard_twice_keeps_the_first_name() {
        let dir = TempDir::new();
        let (mut log, queue) = new_log(&dir);
        log.add_keyboard(1, "first");
        log.add_keyboard(1, "second");
        log.record_key_press_for_keyboard(1, &key_event(5, 6));
        log.create_log_and_remove_keyboard(1);
        let log_lines = get_log_lines(&flushed_contents(&log, &queue));
        assert!(log_lines[0].find("first").is_some());
        assert!(log_lines[0].find("second").is_none());
    }

    #[test]
    fn key_press_order_is_sorted() {
        let mut data = KeyboardLogData::new("kb");
        data.insert(KeyPressData::new(3, 4));
        data.insert(KeyPressData::new(1, 2));
        data.insert(KeyPressData::new(1, 2));
        assert_eq!(
            data.key_press_data,
            vec![KeyPressData::new(1, 2), KeyPressData::new(3, 4)]
        );
    }
}
