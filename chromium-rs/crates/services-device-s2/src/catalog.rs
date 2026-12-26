// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/service_manager/catalog.h` and `catalog.cc`.
//!
//! The C++ maps point into the manifests that the catalog owns. Rust cannot
//! keep such references next to the owner, so each map holds the path of the
//! manifest instead: the index of a top-level manifest, followed by the indices
//! of the packaged services. [`Catalog::get_manifest`] follows the path.

use std::collections::BTreeMap;

use services_service_manager_public_cpp_1::manifest::Manifest;

/// A path to a manifest: the index in the top-level list, then the index in
/// each `packaged_services` list below it.
type ManifestPath = Vec<usize>;

/// `CreateManifestMap()`. Maps each service name to the manifest that
/// provides it, at any depth. The paths are relative to `manifests`. A later
/// entry replaces an earlier one with the same name, as `map[name] = ...` does.
fn create_manifest_map(manifests: &[Manifest]) -> BTreeMap<String, ManifestPath> {
    let mut map = BTreeMap::new();
    for (index, manifest) in manifests.iter().enumerate() {
        map.insert(manifest.service_name.clone(), vec![index]);
        for (name, path) in create_manifest_map(&manifest.packaged_services) {
            map.insert(name, prefixed(index, path));
        }
    }
    map
}

/// `CreateParentManifestMap()`. Maps each packaged service name to the path of
/// the manifest that packages it. The paths are relative to `manifests`.
fn create_parent_manifest_map(manifests: &[Manifest]) -> BTreeMap<String, ManifestPath> {
    let mut map = BTreeMap::new();
    for (index, parent) in manifests.iter().enumerate() {
        for child in &parent.packaged_services {
            map.insert(child.service_name.clone(), vec![index]);
        }
        for (name, path) in create_parent_manifest_map(&parent.packaged_services) {
            map.insert(name, prefixed(index, path));
        }
    }
    map
}

fn prefixed(index: usize, path: ManifestPath) -> ManifestPath {
    let mut result = Vec::with_capacity(path.len() + 1);
    result.push(index);
    result.extend(path);
    result
}

/// Follows `path` from the top-level list. `None` if a step does not exist,
/// which cannot happen for a path made by this module.
fn resolve<'a>(manifests: &'a [Manifest], path: &[usize]) -> Option<&'a Manifest> {
    let (first, rest) = path.split_first()?;
    let mut current = manifests.get(*first)?;
    for index in rest {
        current = current.packaged_services.get(*index)?;
    }
    Some(current)
}

/// `service_manager::Catalog`.
pub struct Catalog {
    /// The set of all top-level manifests known to the Service Manager.
    manifests: Vec<Manifest>,
    /// Maps each service name to its manifest, packaged or not.
    manifest_map: BTreeMap<String, ManifestPath>,
    /// Maps each packaged service name to the manifest that packages it.
    parent_manifest_map: BTreeMap<String, ManifestPath>,
}

impl Catalog {
    /// Constructs a catalog over `manifests`, which are copied.
    pub fn new(manifests: &[Manifest]) -> Self {
        let manifests = manifests.to_vec();
        let manifest_map = create_manifest_map(&manifests);
        let parent_manifest_map = create_parent_manifest_map(&manifests);
        Self {
            manifests,
            manifest_map,
            parent_manifest_map,
        }
    }

    /// `GetManifest()`: the manifest of the service `service_name`, or `None`
    /// if no service has that name.
    pub fn get_manifest(&self, service_name: &str) -> Option<&Manifest> {
        let path = self.manifest_map.get(service_name)?;
        resolve(&self.manifests, path)
    }

    /// `GetParentManifest()`: the manifest of the parent of `service_name`, or
    /// `None` if the service is not packaged within another.
    pub fn get_parent_manifest(&self, service_name: &str) -> Option<&Manifest> {
        let path = self.parent_manifest_map.get(service_name)?;
        resolve(&self.manifests, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(name: &str, packaged: Vec<Manifest>) -> Manifest {
        Manifest {
            service_name: name.to_string(),
            packaged_services: packaged,
            ..Manifest::default()
        }
    }

    #[test]
    fn finds_top_level_and_packaged_manifests() {
        let catalog = Catalog::new(&[
            manifest("a", vec![manifest("a1", vec![manifest("a11", Vec::new())])]),
            manifest("b", Vec::new()),
        ]);
        assert_eq!(
            catalog.get_manifest("a").map(|m| m.service_name.as_str()),
            Some("a")
        );
        assert_eq!(
            catalog.get_manifest("a11").map(|m| m.service_name.as_str()),
            Some("a11")
        );
        assert_eq!(
            catalog.get_manifest("b").map(|m| m.service_name.as_str()),
            Some("b")
        );
        assert!(catalog.get_manifest("missing").is_none());
    }

    #[test]
    fn parent_of_a_packaged_service() {
        let catalog = Catalog::new(&[
            manifest("a", vec![manifest("a1", vec![manifest("a11", Vec::new())])]),
            manifest("b", Vec::new()),
        ]);
        assert_eq!(
            catalog
                .get_parent_manifest("a1")
                .map(|m| m.service_name.as_str()),
            Some("a")
        );
        assert_eq!(
            catalog
                .get_parent_manifest("a11")
                .map(|m| m.service_name.as_str()),
            Some("a1")
        );
        assert!(catalog.get_parent_manifest("a").is_none());
        assert!(catalog.get_parent_manifest("b").is_none());
    }

    #[test]
    fn a_later_manifest_with_the_same_name_wins() {
        // The packaged "x" of "a" replaces the top-level "x" of the earlier
        // entry, as the C++ map assignment does.
        let catalog = Catalog::new(&[
            manifest("x", Vec::new()),
            manifest("a", vec![manifest("x", Vec::new())]),
        ]);
        let found = catalog.get_manifest("x");
        assert!(found.is_some());
        assert_eq!(
            catalog
                .get_parent_manifest("x")
                .map(|m| m.service_name.as_str()),
            Some("a")
        );
    }
}
