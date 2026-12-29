// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/field_info_manager.{h,cc}`.
//!
//! The C++ `OneShotTimer` of each cache entry is a task on the task queue,
//! held by its [`TaskId`]. Restarting a timer cancels the old task and posts a
//! new one; destroying an entry cancels its task.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::signatures::FormSignature;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_manager_constants::SINGLE_USERNAME_TIME_TO_LIVE;
use components_password_manager_s4::common::driver_id::DriverId;
use components_password_manager_s5::form_parsing::password_field_prediction::FormPredictions;
use components_password_manager_s6::psl_matching_helper::is_public_suffix_domain_match;
use net_base_s1::registry_controlled_domain::SuffixSet;
use url_s2::url_util::UrlFunctions;

/// `kFieldInfoCacheSize`.
const FIELD_INFO_CACHE_SIZE: usize = 10;

/// `FieldInfo`: what the password manager knows about one interacted field.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldInfo {
    /// Id of the `PasswordManagerDriver` of the frame of the field.
    pub driver_id: DriverId,
    /// The renderer id of the field.
    pub field_id: FieldRendererId,
    /// Signon realm of the form.
    pub signon_realm: String,
    /// Lowercased field value, as UTF-16 code units (`std::u16string`).
    pub value: Vec<u16>,
    /// Whether the field is likely to be an OTP field.
    pub is_likely_otp: bool,
    /// `type`: the type of the field predicted by the server. Renamed, because
    /// `type` is a Rust keyword.
    pub field_type: FieldType,
    /// Predictions for the form containing the field.
    pub stored_predictions: Option<FormPredictions>,
}

impl FieldInfo {
    /// `FieldInfo(driver_id, field_id, signon_realm, value, is_likely_otp)`.
    /// `value` is lowercased, as `base::i18n::ToLower` does.
    pub fn new(
        driver_id: DriverId,
        field_id: FieldRendererId,
        signon_realm: String,
        value: &[u16],
        is_likely_otp: bool,
    ) -> Self {
        Self {
            driver_id,
            field_id,
            signon_realm,
            value: to_lower_utf16(value),
            is_likely_otp,
            field_type: FieldType::UNKNOWN_TYPE,
            stored_predictions: None,
        }
    }
}

/// Lowercases UTF-16 text, as `base::i18n::ToLower` does for the field value.
///
/// Each code point is lowered on its own. The context rules of ICU, such as the
/// final sigma, are not applied. Unpaired surrogates are kept as they are.
fn to_lower_utf16(text: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len());
    for decoded in char::decode_utf16(text.iter().copied()) {
        match decoded {
            Ok(c) => {
                let mut buffer = [0u16; 2];
                for lower in c.to_lowercase() {
                    out.extend(lower.encode_utf16(&mut buffer).iter());
                }
            }
            Err(error) => out.push(error.unpaired_surrogate()),
        }
    }
    out
}

/// `IsSameField`: the same driver and the same renderer id.
fn is_same_field(lhs: &FieldInfo, rhs: &FieldInfo) -> bool {
    lhs.driver_id == rhs.driver_id && lhs.field_id == rhs.field_id
}

/// If `predictions` contain the field identified by `field_info`, stores them in
/// `field_info` and returns true.
fn stores_predictions_for_info(predictions: &FormPredictions, field_info: &mut FieldInfo) -> bool {
    let field_id = field_info.field_id;
    let Some(field) = predictions
        .fields
        .iter()
        .find(|field| field.renderer_id == field_id)
    else {
        return false;
    };
    field_info.stored_predictions = Some(predictions.clone());
    field_info.field_type = field.field_type;
    true
}

/// `FieldInfoManager::FieldInfoEntry`.
struct FieldInfoEntry {
    field_info: FieldInfo,
    /// The pending `ClearOldestFieldInfoEntry` task of this entry's timer.
    timer: Option<TaskId>,
}

/// The state that the expiry tasks reach through a weak reference.
struct Inner {
    /// `field_info_cache_`: the oldest entry is at the front.
    field_info_cache: VecDeque<FieldInfoEntry>,
    /// `task_runner_`: the queue that the timers run on.
    queue: TaskQueue,
}

impl Inner {
    /// `ClearOldestFieldInfoEntry`: removes the front entry and cancels its timer.
    /// Does nothing when the cache is empty.
    fn clear_oldest_field_info_entry(&mut self) {
        if let Some(entry) = self.field_info_cache.pop_front() {
            if let Some(timer) = entry.timer {
                self.queue.cancel(timer);
            }
        }
    }
}

impl Drop for Inner {
    /// Destroying the entries destroys their timers, which cancels their tasks.
    fn drop(&mut self) {
        for entry in self.field_info_cache.drain(..) {
            if let Some(timer) = entry.timer {
                self.queue.cancel(timer);
            }
        }
    }
}

/// `FieldInfoManager`: manages information about the last user-interacted
/// fields. It keeps the data and erases it once it becomes stale.
pub struct FieldInfoManager {
    inner: Rc<RefCell<Inner>>,
}

impl FieldInfoManager {
    /// `FieldInfoManager(task_runner)`.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                field_info_cache: VecDeque::new(),
                queue: task_queue,
            })),
        }
    }

    /// `AddFieldInfo`: caches `new_info`.
    ///
    /// When the back entry has the same field, only its value is updated. The
    /// timer of the back entry is restarted, as the C++ code does on every call.
    pub fn add_field_info(&self, new_info: &FieldInfo, predictions: Option<&FormPredictions>) {
        let weak = Rc::downgrade(&self.inner);
        let mut guard = self.inner.borrow_mut();
        let inner = &mut *guard;

        let same_field = inner
            .field_info_cache
            .back()
            .is_some_and(|back| is_same_field(&back.field_info, new_info));
        if same_field {
            // The method can be called on every keystroke while the user modifies
            // the field, so the value is updated.
            if let Some(back) = inner.field_info_cache.back_mut() {
                back.field_info.value = new_info.value.clone();
            }
        } else {
            if inner.field_info_cache.len() >= FIELD_INFO_CACHE_SIZE {
                inner.clear_oldest_field_info_entry();
            }
            inner.field_info_cache.push_back(FieldInfoEntry {
                field_info: new_info.clone(),
                timer: None,
            });
        }

        // The timer of the back entry is (re)started. The expiry task holds only a
        // weak reference, so it does nothing once the manager is gone.
        let expiry_target = weak;
        let timer = inner
            .queue
            .post_delayed(SINGLE_USERNAME_TIME_TO_LIVE, move || {
                if let Some(inner) = expiry_target.upgrade() {
                    inner.borrow_mut().clear_oldest_field_info_entry();
                }
            });
        if let Some(back) = inner.field_info_cache.back_mut() {
            if let Some(previous) = back.timer.replace(timer) {
                inner.queue.cancel(previous);
            }
        }

        if let Some(predictions) = predictions {
            if let Some(back) = inner.field_info_cache.back_mut() {
                if back.field_info.stored_predictions.is_none() {
                    stores_predictions_for_info(predictions, &mut back.field_info);
                }
            }
        }
    }

    /// `GetFieldInfo`: the cached info whose signon realm matches `signon_realm`
    /// by the public suffix rules, oldest first.
    ///
    /// If `num_fields_to_consider` is set, only the last that many entries are
    /// considered.
    pub fn get_field_info<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        signon_realm: &str,
        num_fields_to_consider: Option<usize>,
    ) -> Vec<FieldInfo> {
        let inner = self.inner.borrow();
        let size = inner.field_info_cache.len();
        let start_index = match num_fields_to_consider {
            Some(count) if count < size => size - count,
            _ => 0,
        };
        inner
            .field_info_cache
            .range(start_index..)
            .filter(|entry| {
                // Affiliated matches and the PSL extension list are not considered yet
                // by the C++ code either.
                is_public_suffix_domain_match(
                    deps,
                    graph,
                    &entry.field_info.signon_realm,
                    signon_realm,
                )
            })
            .map(|entry| entry.field_info.clone())
            .collect()
    }

    /// `ProcessServerPredictions`: stores the predictions in the entries that do
    /// not have predictions yet, if the driver and a field of the form match.
    ///
    /// The map is visited in key order, as `std::map` does.
    pub fn process_server_predictions(
        &self,
        predictions: &BTreeMap<(FormSignature, DriverId), FormPredictions>,
    ) {
        let mut inner = self.inner.borrow_mut();
        for entry in inner.field_info_cache.iter_mut() {
            let field_info = &mut entry.field_info;
            // Do nothing if predictions are already stored.
            if field_info.stored_predictions.is_some() {
                continue;
            }
            for ((_, driver_id), form_predictions) in predictions {
                if *driver_id != field_info.driver_id {
                    continue;
                }
                if stores_predictions_for_info(form_predictions, field_info) {
                    break;
                }
            }
        }
    }
}

impl KeyedService for FieldInfoManager {}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use components_autofill_s4::field_types::FieldType;
    use components_autofill_s8::signatures::FieldSignature;
    use components_password_manager_s5::form_parsing::password_field_prediction::PasswordFieldPrediction;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::Url;

    const TEST_DOMAIN: &str = "https://firstdomain.com";
    const TEST_FORM_SIGNATURE: FormSignature = FormSignature::new(100);
    const TEST_FIELD_SIGNATURE: FieldSignature = FieldSignature::new(200);
    const TEST_DRIVER_ID: DriverId = DriverId::new(1);
    const TEST_FIELD_ID: FieldRendererId = FieldRendererId::new(1);
    const TEST_FIELD_TYPE: FieldType = FieldType::USERNAME;

    const ANOTHER_DOMAIN: &str = "https://seconddomain.com";
    const ANOTHER_FORM_SIGNATURE: FormSignature = FormSignature::new(300);
    const ANOTHER_FIELD_SIGNATURE: FieldSignature = FieldSignature::new(400);
    const ANOTHER_DRIVER_ID: DriverId = DriverId::new(2);
    const ANOTHER_FIELD_ID: FieldRendererId = FieldRendererId::new(2);
    const ANOTHER_FIELD_TYPE: FieldType = FieldType::PASSWORD;

    /// The public suffix list of the tests: `com` and `org`.
    fn suffixes() -> RuleList {
        RuleList::new(&["com", "org"], &[])
    }

    fn deps() -> Url<'static> {
        Url::default()
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn create_test_predictions(
        form_signature: FormSignature,
        field_signature: FieldSignature,
        renderer_id: FieldRendererId,
        field_type: FieldType,
    ) -> FormPredictions {
        FormPredictions {
            form_signature,
            fields: vec![PasswordFieldPrediction::new(
                renderer_id,
                field_signature,
                field_type,
                false,
            )],
        }
    }

    /// A manager on a queue with mock time, like `TaskEnvironment::MOCK_TIME`.
    fn new_manager() -> (FieldInfoManager, TaskQueue) {
        let queue = TaskQueue::default();
        (FieldInfoManager::new(queue.clone()), queue)
    }

    fn info(driver: DriverId, field: FieldRendererId, realm: &str, value: &str) -> FieldInfo {
        FieldInfo::new(driver, field, realm.to_owned(), &utf16(value), false)
    }

    #[test]
    fn info_added_retrieved_and_expired() {
        let (manager, queue) = new_manager();
        let field = info(TEST_DRIVER_ID, TEST_FIELD_ID, TEST_DOMAIN, "value");
        manager.add_field_info(&field, None);

        let expected = vec![field.clone()];
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None),
            expected
        );
        assert!(manager
            .get_field_info(&deps(), &suffixes(), ANOTHER_DOMAIN, None)
            .is_empty());

        // Check that the info is still accessible.
        queue.fast_forward_by(TimeDelta::from_micros(
            SINGLE_USERNAME_TIME_TO_LIVE.in_micros() / 2,
        ));
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None),
            expected
        );

        // The info should not be accessible anymore.
        queue.fast_forward_by(TimeDelta::from_micros(
            SINGLE_USERNAME_TIME_TO_LIVE.in_micros() / 2,
        ));
        assert!(manager
            .get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None)
            .is_empty());
    }

    #[test]
    fn info_overwritten_with_new_field() {
        let (manager, _queue) = new_manager();
        let mut infos = Vec::new();
        for i in 0..11u64 {
            let value = format!("value{i}");
            infos.push(info(
                TEST_DRIVER_ID,
                FieldRendererId::new(i),
                TEST_DOMAIN,
                &value,
            ));
            manager.add_field_info(infos.last().expect("just pushed"), None);
        }

        // The cache size is 10, so the first info should be dismissed.
        let expected: Vec<FieldInfo> = infos[1..].to_vec();
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None),
            expected
        );
    }

    #[test]
    fn info_updated_with_new_value() {
        let (manager, _queue) = new_manager();
        let info1 = info(TEST_DRIVER_ID, TEST_FIELD_ID, TEST_DOMAIN, "value");
        manager.add_field_info(&info1, None);

        // The value should not be stored twice for the same field.
        let mut info2 = info1.clone();
        info2.value = utf16("new_value");
        manager.add_field_info(&info2, None);

        let expected = vec![info2];
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None),
            expected
        );
    }

    #[test]
    fn field_value_lowercased() {
        let raw_value = utf16("VaLuE");
        let field = FieldInfo::new(
            TEST_DRIVER_ID,
            TEST_FIELD_ID,
            TEST_DOMAIN.to_owned(),
            &raw_value,
            false,
        );
        assert_eq!(field.value, utf16("value"));
    }

    #[test]
    fn info_added_with_predictions() {
        let (manager, _queue) = new_manager();
        let field = info(TEST_DRIVER_ID, TEST_FIELD_ID, TEST_DOMAIN, "value");
        let predictions = create_test_predictions(
            TEST_FORM_SIGNATURE,
            TEST_FIELD_SIGNATURE,
            TEST_FIELD_ID,
            TEST_FIELD_TYPE,
        );
        manager.add_field_info(&field, Some(&predictions));

        let cache = manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache[0].stored_predictions.as_ref(), Some(&predictions));
        assert_eq!(cache[0].field_type, TEST_FIELD_TYPE);
    }

    #[test]
    fn process_server_predictions() {
        let (manager, _queue) = new_manager();
        let field = info(TEST_DRIVER_ID, TEST_FIELD_ID, TEST_DOMAIN, "value");
        manager.add_field_info(&field, None);

        let mut predictions = BTreeMap::new();
        let mut form_prediction = create_test_predictions(
            TEST_FORM_SIGNATURE,
            TEST_FIELD_SIGNATURE,
            TEST_FIELD_ID,
            TEST_FIELD_TYPE,
        );
        // Add another field.
        form_prediction.fields.push(PasswordFieldPrediction::new(
            ANOTHER_FIELD_ID,
            ANOTHER_FIELD_SIGNATURE,
            ANOTHER_FIELD_TYPE,
            false,
        ));
        predictions.insert(
            (TEST_FORM_SIGNATURE, TEST_DRIVER_ID),
            form_prediction.clone(),
        );

        // Add a prediction with the same field id, but a different driver.
        let different_driver_prediction = create_test_predictions(
            ANOTHER_FORM_SIGNATURE,
            ANOTHER_FIELD_SIGNATURE,
            TEST_FIELD_ID,
            ANOTHER_FIELD_TYPE,
        );
        predictions.insert(
            (ANOTHER_FORM_SIGNATURE, ANOTHER_DRIVER_ID),
            different_driver_prediction,
        );

        manager.process_server_predictions(&predictions);

        let cache = manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache[0].stored_predictions.as_ref(), Some(&form_prediction));
        assert_eq!(cache[0].field_type, TEST_FIELD_TYPE);
    }

    #[test]
    fn info_retrieved_for_psl_matched_domain() {
        let (manager, _queue) = new_manager();
        let field = info(
            TEST_DRIVER_ID,
            TEST_FIELD_ID,
            "https://main.domain.com",
            "value",
        );
        manager.add_field_info(&field, None);

        let expected = vec![field.clone()];
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), "https://psl.domain.com", None),
            expected
        );
    }

    #[test]
    fn get_field_info_num_fields_to_consider() {
        let (manager, _queue) = new_manager();
        let info1 = info(
            TEST_DRIVER_ID,
            FieldRendererId::new(1),
            TEST_DOMAIN,
            "value1",
        );
        manager.add_field_info(&info1, None);
        let info2 = info(
            TEST_DRIVER_ID,
            FieldRendererId::new(2),
            TEST_DOMAIN,
            "value2",
        );
        manager.add_field_info(&info2, None);

        // With no limit, both are returned.
        let mut expected = vec![info1.clone(), info2.clone()];
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, None),
            expected
        );

        // With limit 1, only the last one is returned.
        expected = vec![info2.clone()];
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, Some(1)),
            expected
        );

        // With limit 2, both are returned.
        expected = vec![info1, info2.clone()];
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, Some(2)),
            expected
        );

        // With limit 3 (more than available), both are returned.
        assert_eq!(
            manager.get_field_info(&deps(), &suffixes(), TEST_DOMAIN, Some(3)),
            expected
        );
    }
}
