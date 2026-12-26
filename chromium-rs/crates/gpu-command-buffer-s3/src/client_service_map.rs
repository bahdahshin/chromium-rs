// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/client_service_map.h`, in `gpu::gles2`.
//!
//! Maps client ids to service ids. Small client ids are kept in a flat array,
//! which grows by doubling up to `MAX_FLAT_ARRAY_SIZE`. Larger ones are kept in
//! a hash map. The C++ template takes `ClientType` and `ServiceType`, which here
//! are types that implement the `MapId` trait.

use std::collections::HashMap;
use std::hash::Hash;

/// An id type of the map, such as `GLuint`, or `size_t` in the tests.
pub trait MapId: Copy + Eq + Hash + Ord + Default {
    /// `std::numeric_limits<T>::max()`.
    const MAX: Self;
    /// The id as an integer, for comparisons with the flat array size.
    fn to_u64(self) -> u64;
    /// The id for an integer, or `None` if it does not fit.
    fn from_u64(value: u64) -> Option<Self>;
}

impl MapId for u32 {
    const MAX: Self = u32::MAX;
    fn to_u64(self) -> u64 {
        u64::from(self)
    }
    fn from_u64(value: u64) -> Option<Self> {
        u32::try_from(value).ok()
    }
}

impl MapId for u64 {
    const MAX: Self = u64::MAX;
    fn to_u64(self) -> u64 {
        self
    }
    fn from_u64(value: u64) -> Option<Self> {
        Some(value)
    }
}

impl MapId for usize {
    const MAX: Self = usize::MAX;
    fn to_u64(self) -> u64 {
        u64::try_from(self).unwrap_or(u64::MAX)
    }
    fn from_u64(value: u64) -> Option<Self> {
        usize::try_from(value).ok()
    }
}

/// `gpu::gles2::ClientServiceMap<ClientType, ServiceType>`.
pub struct ClientServiceMap<C: MapId, S: MapId> {
    invalid_service_id: S,
    client_to_service_array: Vec<S>,
    client_to_service_map: HashMap<C, S>,
}

impl<C: MapId, S: MapId> Default for ClientServiceMap<C, S> {
    /// `ClientServiceMap()`: the invalid id is the largest service id.
    fn default() -> Self {
        Self::with_invalid_service_id(S::MAX)
    }
}

impl<C: MapId, S: MapId> ClientServiceMap<C, S> {
    /// Start with 32 maximum elements in the map, which can grow.
    pub const INITIAL_FLAT_ARRAY_SIZE: usize = 0x20;
    /// Experimental testing suggests that 16k is a reasonable upper limit.
    pub const MAX_FLAT_ARRAY_SIZE: usize = 0x4000;

    /// `ClientServiceMap(invalid_service_id)`.
    pub fn with_invalid_service_id(invalid_service_id: S) -> Self {
        Self {
            invalid_service_id,
            client_to_service_array: vec![invalid_service_id; Self::INITIAL_FLAT_ARRAY_SIZE],
            client_to_service_map: HashMap::new(),
        }
    }

    /// `SetIDMapping(client_id, service_id)`. Debug builds check that the
    /// service id is valid and that the client id is not mapped yet.
    pub fn set_id_mapping(&mut self, client_id: C, service_id: S) {
        debug_assert!(service_id != self.invalid_service_id());
        if client_id.to_u64() < Self::MAX_FLAT_ARRAY_SIZE as u64 {
            let index = client_id.to_u64() as usize;
            if index >= self.client_to_service_array.len() {
                // Resize the array to the next power of 2 above client_id.
                let mut new_size = self.client_to_service_array.len();
                while index >= new_size {
                    new_size *= 2;
                }
                debug_assert!(new_size <= Self::MAX_FLAT_ARRAY_SIZE);
                self.client_to_service_array
                    .resize(new_size, self.invalid_service_id);
            }
            if let Some(slot) = self.client_to_service_array.get_mut(index) {
                debug_assert!(*slot == self.invalid_service_id);
                *slot = service_id;
            }
        } else {
            debug_assert!(!self.client_to_service_map.contains_key(&client_id));
            self.client_to_service_map.insert(client_id, service_id);
        }
    }

    /// `RemoveClientID(client_id)`.
    pub fn remove_client_id(&mut self, client_id: C) {
        if client_id.to_u64() < Self::MAX_FLAT_ARRAY_SIZE as u64 {
            let index = client_id.to_u64() as usize;
            if let Some(slot) = self.client_to_service_array.get_mut(index) {
                *slot = self.invalid_service_id;
            }
        } else {
            self.client_to_service_map.remove(&client_id);
        }
    }

    /// `Clear()`: back to the initial flat array, with no other mappings.
    pub fn clear(&mut self) {
        self.client_to_service_array.clear();
        self.client_to_service_array
            .resize(Self::INITIAL_FLAT_ARRAY_SIZE, self.invalid_service_id);
        self.client_to_service_map.clear();
    }

    /// `GetServiceID(client_id, service_id)`: writes the service id and returns
    /// true if the client id is mapped. Client id 0 is always mapped to the
    /// default service id if it has no mapping.
    pub fn get_service_id(&self, client_id: C, service_id: &mut S) -> bool {
        if client_id.to_u64() >= Self::MAX_FLAT_ARRAY_SIZE as u64 {
            return self.get_service_id_from_map(client_id, Some(service_id));
        }
        let index = client_id.to_u64() as usize;
        if let Some(mapped) = self.client_to_service_array.get(index) {
            if *mapped != self.invalid_service_id {
                *service_id = *mapped;
                return true;
            }
        }
        if client_id == C::default() {
            *service_id = S::default();
            return true;
        }
        false
    }

    /// `HasClientID(client_id)`.
    pub fn has_client_id(&self, client_id: C) -> bool {
        if client_id.to_u64() >= Self::MAX_FLAT_ARRAY_SIZE as u64 {
            return self.get_service_id_from_map(client_id, None);
        }
        if client_id == C::default() {
            return true;
        }
        self.client_to_service_array
            .get(client_id.to_u64() as usize)
            .is_some_and(|mapped| *mapped != self.invalid_service_id)
    }

    /// `GetServiceIDOrInvalid(client_id)`.
    pub fn get_service_id_or_invalid(&self, client_id: C) -> S {
        let mut service_id = S::default();
        if self.get_service_id(client_id, &mut service_id) {
            return service_id;
        }
        self.invalid_service_id
    }

    /// `GetClientID(service_id, client_id)`: finds a client id for the service
    /// id, the lowest one in the flat array first. `client_id` may be `None`.
    /// As in C++, a service id of 0 writes client id 0 even when the result is
    /// false.
    ///
    /// # Panics
    /// Debug builds: if `service_id` is the invalid id.
    pub fn get_client_id(&self, service_id: S, client_id: Option<&mut C>) -> bool {
        debug_assert!(service_id != self.invalid_service_id());
        for (index, mapped) in self.client_to_service_array.iter().enumerate() {
            if *mapped == service_id {
                if let Some(out) = client_id {
                    if let Some(found) = C::from_u64(index as u64) {
                        *out = found;
                    }
                }
                return true;
            }
        }
        for (mapped_client, mapped_service) in &self.client_to_service_map {
            if *mapped_service == service_id {
                if let Some(out) = client_id {
                    *out = *mapped_client;
                }
                return true;
            }
        }
        if service_id == S::default() {
            if let Some(out) = client_id {
                *out = C::default();
            }
        }
        false
    }

    /// `invalid_service_id()`.
    pub fn invalid_service_id(&self) -> S {
        self.invalid_service_id
    }

    /// `ForEach(func)`: calls `func(client_id, service_id)` for every mapping,
    /// the flat array first.
    pub fn for_each(&self, mut func: impl FnMut(C, S)) {
        for (index, mapped) in self.client_to_service_array.iter().enumerate() {
            if *mapped != self.invalid_service_id {
                if let Some(client_id) = C::from_u64(index as u64) {
                    func(client_id, *mapped);
                }
            }
        }
        for (client_id, service_id) in &self.client_to_service_map {
            func(*client_id, *service_id);
        }
    }

    /// `GetServiceIDFromMap(client_id, service_id)`. The client id must be at
    /// least `MAX_FLAT_ARRAY_SIZE`.
    fn get_service_id_from_map(&self, client_id: C, service_id: Option<&mut S>) -> bool {
        debug_assert!(client_id.to_u64() >= Self::MAX_FLAT_ARRAY_SIZE as u64);
        match self.client_to_service_map.get(&client_id) {
            Some(mapped) => {
                if let Some(out) = service_id {
                    *out = *mapped;
                }
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    type MapDataType = usize;
    type ClientServiceMapType = ClientServiceMap<MapDataType, MapDataType>;

    fn get(map: &ClientServiceMapType, client_id: MapDataType) -> Option<MapDataType> {
        let mut service_id = 0;
        map.get_service_id(client_id, &mut service_id)
            .then_some(service_id)
    }

    #[test]
    fn basic_mapping() {
        const CLIENT_ID: MapDataType = 1;
        const SERVICE_ID: MapDataType = 2;
        let mut map = ClientServiceMapType::default();
        map.set_id_mapping(CLIENT_ID, SERVICE_ID);
        assert_eq!(get(&map, CLIENT_ID), Some(SERVICE_ID));
        assert!(map.has_client_id(CLIENT_ID));
        let mut client_id = 0;
        assert!(map.get_client_id(SERVICE_ID, Some(&mut client_id)));
        assert_eq!(CLIENT_ID, client_id);
        // A null output is allowed for GetClientID.
        assert!(map.get_client_id(SERVICE_ID, None));
    }

    #[test]
    fn zero_id() {
        const SERVICE_ID: MapDataType = 2;
        let mut map = ClientServiceMapType::default();
        // The zero client id always maps to the zero service id.
        assert_eq!(get(&map, 0), Some(0));
        // It is possible to update the zero client id.
        map.set_id_mapping(0, SERVICE_ID);
        assert_eq!(get(&map, 0), Some(SERVICE_ID));
    }

    #[test]
    fn invalid_ids() {
        const CLIENT_ID: MapDataType = 1;
        const SERVICE_ID: MapDataType = 2;
        let mut map = ClientServiceMapType::default();
        map.set_id_mapping(CLIENT_ID, SERVICE_ID);
        assert_eq!(SERVICE_ID, map.get_service_id_or_invalid(CLIENT_ID));
        assert_eq!(
            map.invalid_service_id(),
            map.get_service_id_or_invalid(CLIENT_ID + 1)
        );
        // GetClientID returns false if the ID does not exist.
        assert!(!map.get_client_id(SERVICE_ID + 1, None));
    }

    #[test]
    fn update_mapping() {
        const CLIENT_ID: MapDataType = 1;
        const SERVICE_ID: MapDataType = 2;
        const NEW_SERVICE_ID: MapDataType = ClientServiceMapType::MAX_FLAT_ARRAY_SIZE + 10;
        let mut map = ClientServiceMapType::default();
        map.set_id_mapping(CLIENT_ID, SERVICE_ID);
        assert_eq!(SERVICE_ID, map.get_service_id_or_invalid(CLIENT_ID));
        map.remove_client_id(CLIENT_ID);
        map.set_id_mapping(CLIENT_ID, NEW_SERVICE_ID);
        assert_eq!(NEW_SERVICE_ID, map.get_service_id_or_invalid(CLIENT_ID));
    }

    #[test]
    fn remove_mapping() {
        const CLIENT_ID: MapDataType = 1;
        const SERVICE_ID: MapDataType = 2;
        const LARGE_SERVICE_ID: MapDataType = ClientServiceMapType::MAX_FLAT_ARRAY_SIZE + 10;
        let mut map = ClientServiceMapType::default();
        map.set_id_mapping(CLIENT_ID, SERVICE_ID);
        assert!(map.has_client_id(CLIENT_ID));
        map.remove_client_id(CLIENT_ID);
        assert!(!map.has_client_id(CLIENT_ID));
        map.set_id_mapping(CLIENT_ID, SERVICE_ID);
        assert!(map.has_client_id(CLIENT_ID));
        map.clear();
        assert!(!map.has_client_id(CLIENT_ID));
        map.set_id_mapping(CLIENT_ID, LARGE_SERVICE_ID);
        assert!(map.has_client_id(CLIENT_ID));
        map.remove_client_id(CLIENT_ID);
        assert!(!map.has_client_id(CLIENT_ID));
    }

    #[test]
    fn many_ids() {
        const FIRST_CLIENT_ID: MapDataType = 1;
        const FIRST_SERVICE_ID: MapDataType = 2;
        // Cover the transition from a flat array to a hash map.
        const ID_STEP: usize = 100;
        const ID_COUNT: usize = (ClientServiceMapType::MAX_FLAT_ARRAY_SIZE + 10) / ID_STEP;
        let mut map = ClientServiceMapType::default();
        for ii in 0..ID_COUNT {
            map.set_id_mapping(
                FIRST_CLIENT_ID + ii * ID_STEP,
                FIRST_SERVICE_ID + ii * ID_STEP,
            );
        }
        for ii in 0..ID_COUNT {
            assert_eq!(
                FIRST_SERVICE_ID + ii * ID_STEP,
                map.get_service_id_or_invalid(FIRST_CLIENT_ID + ii * ID_STEP)
            );
            let mut client_id = 0;
            assert!(map.get_client_id(FIRST_SERVICE_ID + ii * ID_STEP, Some(&mut client_id)));
            assert_eq!(FIRST_CLIENT_ID + ii * ID_STEP, client_id);
        }
    }

    #[test]
    fn duplicate_service_ids() {
        const FIRST_CLIENT_ID: MapDataType = 1;
        const SECOND_CLIENT_ID: MapDataType = ClientServiceMapType::MAX_FLAT_ARRAY_SIZE + 1000;
        const SERVICE_ID: MapDataType = 2;
        let mut map = ClientServiceMapType::default();
        // Two client ids point to the same service id.
        map.set_id_mapping(FIRST_CLIENT_ID, SERVICE_ID);
        map.set_id_mapping(SECOND_CLIENT_ID, SERVICE_ID);
        assert_eq!(SERVICE_ID, map.get_service_id_or_invalid(FIRST_CLIENT_ID));
        assert_eq!(SERVICE_ID, map.get_service_id_or_invalid(SECOND_CLIENT_ID));
        // GetClientID returns the first client id.
        let mut client_id = 0;
        assert!(map.get_client_id(SERVICE_ID, Some(&mut client_id)));
        assert_eq!(FIRST_CLIENT_ID, client_id);
    }

    #[test]
    fn for_each() {
        let mappings: BTreeSet<(MapDataType, MapDataType)> = [
            (0, 1),
            (10, 10),
            (100, 100),
            (ClientServiceMapType::MAX_FLAT_ARRAY_SIZE - 1, 15),
            (ClientServiceMapType::MAX_FLAT_ARRAY_SIZE, 5),
            (ClientServiceMapType::MAX_FLAT_ARRAY_SIZE + 1000, 50),
        ]
        .into_iter()
        .collect();
        let mut map = ClientServiceMapType::default();
        for &(client_id, service_id) in &mappings {
            map.set_id_mapping(client_id, service_id);
        }
        let mut seen_mappings = BTreeSet::new();
        map.for_each(|client_id, service_id| {
            seen_mappings.insert((client_id, service_id));
        });
        assert_eq!(mappings, seen_mappings);
    }
}
