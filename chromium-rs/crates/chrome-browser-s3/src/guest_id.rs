// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/guest_os/guest_id.h` and `.cc`.
//!
//! The VM type is the proto enum `vm_tools::apps::VmType`. Its `.proto` file
//! is not in the source tree, so its names and numbers come from the caller,
//! through [`VmTypeNumbers`]. The C++ functions that take a type use a type
//! parameter here for the same reason.
//!
//! `base::Value` pointers that the C++ returns are returned as owned values.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use chrome_browser_s1::guest_os_pref_names::{
    BRUSCHETTA_CONFIG_ID, CONTAINER_COLOR_KEY, CONTAINER_CREATE_OPTIONS, CONTAINER_NAME_KEY,
    CONTAINER_OS_PRETTY_NAME_KEY, CONTAINER_OS_VERSION_KEY, CONTAINER_SHARED_VM_DEVICES_KEY,
    GUEST_OS_CONTAINERS, TERMINAL_LABEL, TERMINAL_POLICY_DISABLED, TERMINAL_SUPPORTED_KEY,
    VM_NAME_KEY, VM_TYPE_KEY,
};
use chrome_browser_s2::guest_os_types::VmType;
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::value::{Dict, Value};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;

/// The names and numbers of `vm_tools::apps::VmType`, which the caller
/// supplies.
pub trait VmTypeNumbers {
    /// `VmType_Name()`: the proto name of `vm_type`.
    fn name(vm_type: VmType) -> &'static str;

    /// `VmType_Parse()`: the type with the proto name `name`.
    fn parse(name: &str) -> Option<VmType>;

    /// The number of `vm_type` in the proto enum, as it is stored in prefs.
    fn to_number(vm_type: VmType) -> i32;

    /// `VmType_MIN`.
    fn min_number() -> i32;

    /// `VmType_MAX`.
    fn max_number() -> i32;

    /// `static_cast<VmType>(number)`, for a number in the range from
    /// [`Self::min_number`] to [`Self::max_number`].
    fn from_number(number: i32) -> VmType;
}

/// The prefs of containers that are copied by `AddContainerToPrefs()` and
/// changed by `UpdateContainerPref()` and `MergeContainerPref()`.
const PROPERTIES_ALLOW_LIST: [&str; 9] = [
    CONTAINER_CREATE_OPTIONS,
    CONTAINER_OS_VERSION_KEY,
    CONTAINER_OS_PRETTY_NAME_KEY,
    CONTAINER_COLOR_KEY,
    TERMINAL_SUPPORTED_KEY,
    TERMINAL_LABEL,
    TERMINAL_POLICY_DISABLED,
    CONTAINER_SHARED_VM_DEVICES_KEY,
    BRUSCHETTA_CONFIG_ID,
];

fn is_allowed_property(key: &str) -> bool {
    PROPERTIES_ALLOW_LIST.contains(&key)
}

/// `FindStr()` on a dictionary.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `FindInt()` on a dictionary.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// Whether the entry `dict` is a dictionary for the container `container_id`.
/// A value that is not a dictionary does not match.
fn entry_matches(dict: &Value, container_id: &GuestId) -> bool {
    match dict.as_dict() {
        Some(entry) => {
            find_str(entry, VM_NAME_KEY) == Some(container_id.vm_name.as_str())
                && find_str(entry, CONTAINER_NAME_KEY) == Some(container_id.container_name.as_str())
        }
        None => false,
    }
}

/// `base::Value::Dict::Merge()`: merges `source` into `target`. Dictionaries
/// under the same key are merged too, and other values are replaced.
fn merge_dict(target: &mut Dict, source: Dict) {
    for (key, value) in source {
        let Value::Dict(new) = value else {
            target.insert(key, value);
            continue;
        };
        if let Some(Value::Dict(old)) = target.get_mut(&key) {
            merge_dict(old, new);
        } else {
            target.insert(key, Value::Dict(new));
        }
    }
}

/// A unique identifier for a container: its VM type, VM name and container
/// name. Comparisons ignore the VM type.
#[derive(Clone, Debug)]
pub struct GuestId {
    pub vm_type: VmType,
    pub vm_name: String,
    pub container_name: String,
}

impl GuestId {
    /// `GuestId(VmType, std::string, std::string)`.
    pub fn new(vm_type: VmType, vm_name: String, container_name: String) -> Self {
        Self {
            vm_type,
            vm_name,
            container_name,
        }
    }

    /// `GuestId(std::string, std::string)`: the VM type is `Unknown`.
    pub fn with_unknown_type(vm_name: String, container_name: String) -> Self {
        Self::new(VmType::Unknown, vm_name, container_name)
    }

    /// `explicit GuestId(const base::Value&)`. A value that is not a
    /// dictionary gives an empty name.
    pub fn from_value<V: VmTypeNumbers>(value: &Value) -> Self {
        let vm_type = vm_type_from_pref::<V>(value);
        let (vm_name, container_name) = match value.as_dict() {
            Some(dict) => (
                find_str(dict, VM_NAME_KEY).unwrap_or("").to_string(),
                find_str(dict, CONTAINER_NAME_KEY).unwrap_or("").to_string(),
            ),
            None => (String::new(), String::new()),
        };
        Self::new(vm_type, vm_name, container_name)
    }

    /// `ToMap()`.
    pub fn to_map(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            (VM_NAME_KEY.to_string(), self.vm_name.clone()),
            (CONTAINER_NAME_KEY.to_string(), self.container_name.clone()),
        ])
    }

    /// `ToDictValue()`. The VM type is stored as its proto number.
    pub fn to_dict_value<V: VmTypeNumbers>(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            VM_TYPE_KEY.to_string(),
            Value::Int(V::to_number(self.vm_type)),
        );
        dict.insert(VM_NAME_KEY.to_string(), Value::String(self.vm_name.clone()));
        dict.insert(
            CONTAINER_NAME_KEY.to_string(),
            Value::String(self.container_name.clone()),
        );
        dict
    }

    /// `Serialize()`: "TYPE_NAME:vm_name:container_name".
    pub fn serialize<V: VmTypeNumbers>(&self) -> String {
        format!(
            "{}:{}:{}",
            V::name(self.vm_type),
            self.vm_name,
            self.container_name
        )
    }

    /// `operator<<`: the type as its number and name, then the names.
    pub fn describe<V: VmTypeNumbers>(&self) -> String {
        format!(
            "(type:{}:{} vm:\"{}\" container:\"{}\")",
            V::to_number(self.vm_type),
            V::name(self.vm_type),
            self.vm_name,
            self.container_name
        )
    }
}

/// Compares the VM name, then the container name.
impl Ord for GuestId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.vm_name
            .cmp(&other.vm_name)
            .then_with(|| self.container_name.cmp(&other.container_name))
    }
}

impl PartialOrd for GuestId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Equality ignores the VM type, as the C++ `operator==` does.
impl PartialEq for GuestId {
    fn eq(&self, other: &Self) -> bool {
        self.vm_name == other.vm_name && self.container_name == other.container_name
    }
}

impl Eq for GuestId {}

/// `Deserialize()`: reads "TYPE_NAME:vm_name:container_name". The container
/// name may be empty, the other two must not be.
pub fn deserialize<V: VmTypeNumbers>(guest_id_string: &str) -> Option<GuestId> {
    let tokens: Vec<&str> = guest_id_string
        .split(':')
        .map(trim_ascii_whitespace)
        .collect();
    let [type_name, vm_name, container_name] = tokens.as_slice() else {
        return None;
    };
    if type_name.is_empty() || vm_name.is_empty() {
        return None;
    }
    let vm_type = V::parse(type_name)?;
    Some(GuestId::new(
        vm_type,
        vm_name.to_string(),
        container_name.to_string(),
    ))
}

/// `MatchContainerDict()`: whether the entry `dict` has the VM name and
/// container name of `container_id`.
pub fn match_container_dict(dict: &Value, container_id: &GuestId) -> bool {
    entry_matches(dict, container_id)
}

/// `GetContainers()`: the containers in the pref that have `vm_type`.
pub fn get_containers<V: VmTypeNumbers>(prefs: &PrefService, vm_type: VmType) -> Vec<GuestId> {
    prefs
        .get_list(GUEST_OS_CONTAINERS)
        .iter()
        .map(GuestId::from_value::<V>)
        .filter(|id| id.vm_type == vm_type)
        .collect()
}

/// `AddContainerToPrefs()`. Nothing is added if the container is there
/// already. Of `properties`, only the allowed keys are copied.
pub fn add_container_to_prefs<V: VmTypeNumbers>(
    prefs: &PrefService,
    container_id: &GuestId,
    properties: Dict,
) {
    ScopedListPrefUpdate::new(prefs, GUEST_OS_CONTAINERS).get(|list| {
        if list
            .iter()
            .any(|dict| match_container_dict(dict, container_id))
        {
            return;
        }
        let mut new_container = container_id.to_dict_value::<V>();
        for (key, value) in properties {
            if is_allowed_property(&key) {
                new_container.insert(key, value);
            }
        }
        list.push(Value::Dict(new_container));
    });
}

/// `RemoveContainerFromPrefs()`: removes the first entry of the container.
pub fn remove_container_from_prefs(prefs: &PrefService, container_id: &GuestId) {
    ScopedListPrefUpdate::new(prefs, GUEST_OS_CONTAINERS).get(|list| {
        if let Some(position) = list
            .iter()
            .position(|dict| match_container_dict(dict, container_id))
        {
            list.remove(position);
        }
    });
}

/// `RemoveVmFromPrefs()`: removes the first entry whose VM type is `vm_type`.
pub fn remove_vm_from_prefs<V: VmTypeNumbers>(prefs: &PrefService, vm_type: VmType) {
    ScopedListPrefUpdate::new(prefs, GUEST_OS_CONTAINERS).get(|list| {
        if let Some(position) = list
            .iter()
            .position(|dict| vm_type_from_pref::<V>(dict) == vm_type)
        {
            list.remove(position);
        }
    });
}

/// `GetContainerPrefValue()`: the value of `key` for the container, if the
/// container is in the pref and has the key.
pub fn get_container_pref_value(
    prefs: &PrefService,
    container_id: &GuestId,
    key: &str,
) -> Option<Value> {
    prefs
        .get_list(GUEST_OS_CONTAINERS)
        .iter()
        .find(|dict| match_container_dict(dict, container_id))
        .and_then(|dict| dict.as_dict())
        .and_then(|dict| dict.get(key).cloned())
}

/// `UpdateContainerPref()`: sets `key` for the first entry of the container.
/// A key that is not allowed is not set.
pub fn update_container_pref(prefs: &PrefService, container_id: &GuestId, key: &str, value: Value) {
    ScopedListPrefUpdate::new(prefs, GUEST_OS_CONTAINERS).get(|list| {
        let Some(entry) = list
            .iter_mut()
            .find(|dict| match_container_dict(dict, container_id))
        else {
            return;
        };
        if !is_allowed_property(key) {
            return;
        }
        if let Some(entry_dict) = entry.as_dict_mut() {
            entry_dict.insert(key.to_string(), value);
        }
    });
}

/// `GetContainerVmType()`: the VM type number of the first container with
/// the VM name `vm_name`, if that entry has one.
pub fn get_container_vm_type(prefs: &PrefService, vm_name: &str) -> Option<i32> {
    prefs
        .get_list(GUEST_OS_CONTAINERS)
        .iter()
        .filter_map(Value::as_dict)
        .find(|dict| find_str(dict, VM_NAME_KEY) == Some(vm_name))
        .and_then(|dict| find_int(dict, VM_TYPE_KEY))
}

/// `UpdateContainerVmType()`: sets the VM type number of the first container
/// with the VM name `container_vm_name`. Returns false if there is none.
pub fn update_container_vm_type(
    prefs: &PrefService,
    vm_type: i32,
    container_vm_name: &str,
) -> bool {
    ScopedListPrefUpdate::new(prefs, GUEST_OS_CONTAINERS).get(|list| {
        let Some(entry) = list.iter_mut().find(|dict| {
            dict.as_dict()
                .is_some_and(|d| find_str(d, VM_NAME_KEY) == Some(container_vm_name))
        }) else {
            return false;
        };
        if let Some(entry_dict) = entry.as_dict_mut() {
            entry_dict.insert(VM_TYPE_KEY.to_string(), Value::Int(vm_type));
        }
        true
    })
}

/// `MergeContainerPref()`: merges `dict` into the value of `key` for the
/// first entry of the container. If the key is not there, it is set.
pub fn merge_container_pref(prefs: &PrefService, container_id: &GuestId, key: &str, dict: Dict) {
    ScopedListPrefUpdate::new(prefs, GUEST_OS_CONTAINERS).get(|list| {
        let Some(entry) = list
            .iter_mut()
            .find(|entry| match_container_dict(entry, container_id))
        else {
            return;
        };
        if !is_allowed_property(key) {
            return;
        }
        if let Some(entry_dict) = entry.as_dict_mut() {
            let mut wrapped = Dict::new();
            wrapped.insert(key.to_string(), Value::Dict(dict));
            merge_dict(entry_dict, wrapped);
        }
    });
}

/// `VmTypeFromPref()`. A value that is not a dictionary gives `Unknown`. A
/// dictionary without a VM type number gives `Termina`. A number outside the
/// range of the proto enum gives `Unknown`.
pub fn vm_type_from_pref<V: VmTypeNumbers>(pref: &Value) -> VmType {
    let Some(dict) = pref.as_dict() else {
        return VmType::Unknown;
    };
    let Some(number) = find_int(dict, VM_TYPE_KEY) else {
        return VmType::Termina;
    };
    if number < V::min_number() || number > V::max_number() {
        return VmType::Unknown;
    }
    V::from_number(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    /// The VM types with numbers for the tests. The C++ tests use the numbers
    /// 0 for TERMINA and 1 for PLUGIN_VM, and the others are made up here. The
    /// C++ test uses `VmType::BAGUETTE`, which is not a variant of the crate's
    /// `VmType`, so `Bruschetta` stands in for it.
    struct FakeVmTypes;

    impl VmTypeNumbers for FakeVmTypes {
        fn name(vm_type: VmType) -> &'static str {
            match vm_type {
                VmType::Unknown => "UNKNOWN",
                VmType::Termina => "TERMINA",
                VmType::Arcvm => "ARCVM",
                VmType::PluginVm => "PLUGIN_VM",
                VmType::Borealis => "BOREALIS",
                VmType::Bruschetta => "BRUSCHETTA",
            }
        }

        fn parse(name: &str) -> Option<VmType> {
            [
                VmType::Unknown,
                VmType::Termina,
                VmType::Arcvm,
                VmType::PluginVm,
                VmType::Borealis,
                VmType::Bruschetta,
            ]
            .into_iter()
            .find(|vm_type| Self::name(*vm_type) == name)
        }

        fn to_number(vm_type: VmType) -> i32 {
            match vm_type {
                VmType::Termina => 0,
                VmType::PluginVm => 1,
                VmType::Bruschetta => 2,
                VmType::Arcvm => 3,
                VmType::Borealis => 4,
                VmType::Unknown => -1,
            }
        }

        fn min_number() -> i32 {
            0
        }

        fn max_number() -> i32 {
            4
        }

        fn from_number(number: i32) -> VmType {
            match number {
                0 => VmType::Termina,
                1 => VmType::PluginVm,
                2 => VmType::Bruschetta,
                3 => VmType::Arcvm,
                4 => VmType::Borealis,
                _ => VmType::Unknown,
            }
        }
    }

    /// A user pref store that keeps its values in memory, as the store of the
    /// prefs crate's own tests does.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A service with the containers pref registered as an empty list.
    fn make_prefs() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            GUEST_OS_CONTAINERS,
            Value::List(Vec::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let store = Rc::new(MemoryPrefStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store));
        factory.create(registry)
    }

    fn set_containers(prefs: &PrefService, json: &str) {
        let list = Value::from_json(json);
        assert!(list.is_some());
        if let Some(list) = list {
            prefs.set(GUEST_OS_CONTAINERS, list);
        }
    }

    const CONTAINERS_JSON: &str = r#"[
        {"vm_name": "vm1", "container_name": "c1"},
        {"vm_name": "vm2", "container_name": "c2"},
        {"vm_name": "vm3"}
    ]"#;

    fn containers_before_update() -> Vec<GuestId> {
        vec![
            GuestId::new(VmType::Termina, "vm1".to_string(), "c1".to_string()),
            GuestId::new(VmType::Termina, "vm2".to_string(), "c2".to_string()),
            GuestId::new(VmType::Termina, "vm3".to_string(), String::new()),
        ]
    }

    #[test]
    fn guest_id_equality() {
        let container1 = GuestId::new(VmType::Termina, "test1".into(), "test2".into());
        let container2 = GuestId::new(VmType::Termina, "test1".into(), "test2".into());
        let container3 = GuestId::new(VmType::Bruschetta, "test2".into(), "test1".into());
        let container4 = GuestId::new(VmType::Borealis, "test1".into(), "test2".into());
        assert!(container1 == container2);
        // Type is ignored for comparisons.
        assert!(container1 == container4);
        assert!(container1 != container3);
        assert!(container2 != container3);
    }

    #[test]
    fn guest_id_from_dict_value() {
        let without_type = Value::Dict(Dict::from([
            (VM_NAME_KEY.to_string(), Value::String("foo".to_string())),
            (
                CONTAINER_NAME_KEY.to_string(),
                Value::String("bar".to_string()),
            ),
        ]));
        let id = GuestId::from_value::<FakeVmTypes>(&without_type);
        assert!(id == GuestId::new(VmType::Termina, "foo".into(), "bar".into()));
        assert_eq!(id.vm_type, VmType::Termina);

        let type_zero = Value::Dict(Dict::from([
            (VM_TYPE_KEY.to_string(), Value::Int(0)),
            (VM_NAME_KEY.to_string(), Value::String("foo".to_string())),
            (
                CONTAINER_NAME_KEY.to_string(),
                Value::String("bar".to_string()),
            ),
        ]));
        let id = GuestId::from_value::<FakeVmTypes>(&type_zero);
        assert!(id == GuestId::new(VmType::Termina, "foo".into(), "bar".into()));
        assert_eq!(id.vm_type, VmType::Termina);

        let type_one = Value::Dict(Dict::from([
            (VM_TYPE_KEY.to_string(), Value::Int(1)),
            (VM_NAME_KEY.to_string(), Value::String("foo".to_string())),
            (
                CONTAINER_NAME_KEY.to_string(),
                Value::String("bar".to_string()),
            ),
        ]));
        let id = GuestId::from_value::<FakeVmTypes>(&type_one);
        assert!(id == GuestId::new(VmType::PluginVm, "foo".into(), "bar".into()));
        assert_eq!(id.vm_type, VmType::PluginVm);
    }

    #[test]
    fn guest_id_from_non_dict_value() {
        let non_dict = Value::String("not a dict value".to_string());
        let id = GuestId::from_value::<FakeVmTypes>(&non_dict);
        assert!(id == GuestId::with_unknown_type(String::new(), String::new()));
        assert_eq!(id.vm_type, VmType::Unknown);
    }

    #[test]
    fn get_containers_lists_containers_of_the_type() {
        let prefs = make_prefs();
        set_containers(&prefs, CONTAINERS_JSON);
        assert_eq!(
            get_containers::<FakeVmTypes>(&prefs, VmType::Termina),
            containers_before_update()
        );
    }

    #[test]
    fn vm_type_from_pref_reads_the_type_number() {
        assert_eq!(
            vm_type_from_pref::<FakeVmTypes>(&Value::String("not-dict".to_string())),
            VmType::Unknown
        );
        let mut dict = Value::Dict(Dict::new());
        assert_eq!(vm_type_from_pref::<FakeVmTypes>(&dict), VmType::Termina);
        if let Some(entries) = dict.as_dict_mut() {
            entries.insert(VM_TYPE_KEY.to_string(), Value::Int(1));
        }
        assert_eq!(vm_type_from_pref::<FakeVmTypes>(&dict), VmType::PluginVm);
        if let Some(entries) = dict.as_dict_mut() {
            entries.insert(VM_TYPE_KEY.to_string(), Value::Int(999));
        }
        assert_eq!(vm_type_from_pref::<FakeVmTypes>(&dict), VmType::Unknown);
    }

    #[test]
    fn round_trip_via_prefs() {
        let prefs = make_prefs();
        let id = GuestId::new(
            VmType::PluginVm,
            "vm_name".to_string(),
            "container_name".to_string(),
        );
        add_container_to_prefs::<FakeVmTypes>(&prefs, &id, Dict::new());
        let list = get_containers::<FakeVmTypes>(&prefs, VmType::PluginVm);
        assert_eq!(list.len(), 1);
        assert_eq!(list.first(), Some(&id));
    }

    #[test]
    fn update_container_vm_type_changes_the_first_match() {
        let prefs = make_prefs();
        set_containers(&prefs, CONTAINERS_JSON);
        assert_eq!(
            get_containers::<FakeVmTypes>(&prefs, VmType::Termina),
            containers_before_update()
        );

        // Bruschetta stands in for BAGUETTE, see FakeVmTypes.
        let updated =
            update_container_vm_type(&prefs, FakeVmTypes::to_number(VmType::Bruschetta), "vm1");
        assert!(updated);
        assert_eq!(
            get_containers::<FakeVmTypes>(&prefs, VmType::Termina),
            vec![
                GuestId::new(VmType::Termina, "vm2".to_string(), "c2".to_string()),
                GuestId::new(VmType::Termina, "vm3".to_string(), String::new()),
            ]
        );
        assert_eq!(
            get_containers::<FakeVmTypes>(&prefs, VmType::Bruschetta),
            vec![GuestId::new(
                VmType::Bruschetta,
                "vm1".to_string(),
                "c1".to_string()
            )]
        );
        assert!(!update_container_vm_type(&prefs, 1, "missing"));
    }

    #[test]
    fn serialize_and_deserialize() {
        let id = GuestId::new(VmType::PluginVm, "vm".to_string(), String::new());
        let text = id.serialize::<FakeVmTypes>();
        assert_eq!(text, "PLUGIN_VM:vm:");
        let parsed = deserialize::<FakeVmTypes>(&text);
        assert_eq!(parsed.map(|p| p.vm_type), Some(VmType::PluginVm));
        assert_eq!(deserialize::<FakeVmTypes>("PLUGIN_VM::c"), None);
        assert_eq!(deserialize::<FakeVmTypes>("NOPE:vm:c"), None);
        assert_eq!(
            id.describe::<FakeVmTypes>(),
            "(type:1:PLUGIN_VM vm:\"vm\" container:\"\")"
        );
    }
}
