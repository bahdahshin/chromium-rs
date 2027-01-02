// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's accessibility, display, compositor and
//! Linux UI code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `ui/accessibility/accessibility_switches.h` and `.cc`: module
//!   `accessibility_switches`.
//! - `ui/accessibility/platform/inspect/ax_property_node.h` and `.cc`: module
//!   `ax_property_node`.
//! - `ui/accessibility/platform/inspect/ax_script_instruction.h` and `.cc`:
//!   module `ax_script_instruction`.
//! - `ui/accessibility/platform/inspect/ax_inspect_scenario.h` and `.cc`:
//!   module `ax_inspect_scenario`.
//! - `ui/accessibility/platform/inspect/ax_optional.h`: module `ax_optional`.
//! - `ui/accessibility/platform/inspect/ax_tree_formatter.h` and `.cc`: module
//!   `ax_tree_formatter`.
//! - `ui/display/display_switches.h` and `.cc`: module `display_switches`.
//! - `ui/compositor/layer_type.h` and `.cc`: module `layer_type`.
//! - `ui/aura/client/transient_window_client.h` and `.cc`: module
//!   `transient_window_client`.
//! - `ui/accelerated_widget_mac/ca_transaction_observer.h`: module
//!   `ca_transaction_observer`, with the observer interfaces only.
//! - `ui/shell_dialogs/selected_file_info.h` and `.cc`: module
//!   `selected_file_info`.
//! - `ui/gtk/gtk_types.h`: module `gtk_types`, with the values only.
//! - `ui/linux/linux_ui_delegate.h` and `.cc`: module `linux_ui_delegate`.
//! - `ui/linux/nav_button_provider.h`: module `nav_button_provider`.
//! - `ui/linux/status_icon_linux.h` and `.cc`: module `status_icon_linux`.
//! - `ui/color/color_metrics.h` and `.cc`: module `color_metrics`.
//! - `ui/color/color_provider_utils_internal.h`: module
//!   `color_provider_utils_internal`.
//! - `ui/message_center/public/cpp/message_center_constants.h`: module
//!   `message_center_constants`.
//! - `ui/message_center/public/cpp/notifier_id.h` and `.cc`: module
//!   `notifier_id`.
//!
//! ## Not ported
//!
//! - The `AX_BASE_EXPORT` and `COMPONENT_EXPORT` macros, which are linkage
//!   only.
//! - `is_variant` and `is_variant_v` of `ax_optional.h`. They select the
//!   `IsNotNull` behaviour for `std::variant` values, which this port does not
//!   use. `AXOptional` models only pointer-like values, with `Option`.
//! - `ui/accessibility/platform/inspect/ax_tree_formatter.h`'s implementations,
//!   which are in other files.
//! - `SelectedFileInfo::file_tags`, which exists only in the macOS build.
//! - The GTK opaque types in `gtk_types.h`, and `GDK_ALT_MASK`. `GDK_ALT_MASK`
//!   is `GDK_MOD1_MASK` from the GDK headers, which are not in the source tree,
//!   so the file `gtk_types.h` is not complete.
//! - The `GdkRGBA` macro of `gtk_types.h`, which only renames a GTK type. Its
//!   ABI guard has no meaning in Rust.
//! - The GTK 4 value of `GSK_RENDER_NODE_MAX_VALUE`, which is `GSK_SUBSURFACE_NODE`
//!   of the GTK 4 headers. Those headers are not in the source tree, so the
//!   value here is the GTK 3 value, 30, and the GTK 4 value is not compared.
//! - The logging of the C++ (`LOG(ERROR)`, `LOG(WARNING)`), which is left out.
//! - The `UmaHistogram*` bucket layout: see `color_metrics`.
//!
//! ## Tests not ported
//!
//! - None. The slice has three test files, and their tests are ported in the
//!   modules `ax_property_node` (5 tests), `ax_script_instruction` (1 test) and
//!   `ax_inspect_scenario` (13 tests). The other files of the slice have no
//!   tests in the slice.
//!
//! ## Differences from the C++
//!
//! - `switches::IsExperimentalAccessibilitySwitchAccessTextEnabled` and
//!   `IsMagnifierDebugDrawRectEnabled` take the `CommandLine`, since the
//!   process command line is not a global here.
//! - `AXPropertyNode` positions are byte offsets into a `&str`. A cut at a
//!   multibyte character boundary is moved back to the character start.
//! - `AXPropertyNode::ChainToLastArgument` appends the node when there is no
//!   argument to chain to, where the C++ reads the empty vector. An assignment
//!   without a value gets no rvalue.
//! - `AXScriptInstruction::AsEvent` and `AsDomKeyString` return an empty string
//!   where the C++ would cut inside a multibyte character.
//! - `AXInspectScenario::from_file` gives `None` for a file that is not UTF-8
//!   text, where the C++ reads bytes. Node filters without `=` are dropped
//!   without the C++ warning.
//! - `AXTreeFormatter` is a trait with associated types for the delegate and
//!   the node. Its two `Format` and other overloads have distinct names.
//!   `MatchesPropertyFilters` and `MatchesNodeFilters` are free functions.
//! - `AXOptional` has no `variant` case, and its `ToString` is `to_text`.
//! - `TransientWindowClient` has one `get_transient_parent` for both overloads.
//!   The process-wide client is a `TransientWindowClientSlot`, since a generic
//!   type cannot be a process-wide static.
//! - `SelectedFileInfo` paths are `PathBuf`, and `display_name` is an
//!   `OsString`, since POSIX file names are byte strings.
//! - `LinuxUiDelegate` is a trait with `Rc<RefCell<...>>` for the instance. The
//!   constructor's registration is `LinuxUiDelegateRegistration`, which is
//!   dropped to unregister.
//! - `StatusIconLinux::Delegate` methods take `&self`, and return references
//!   where the C++ returns `const&`. The tool tip is `&[u16]`.
//! - `color_metrics` records each value as a histogram sample. The UMA bucket
//!   layout, including the exact-linear limit of the cache size, is not
//!   modelled. Times are recorded in milliseconds.
//! - `message_center_constants`: the ChromeOS and other values are separate
//!   constants, with functions that take a platform flag.
//! - `NotifierId` keeps the ChromeOS catalog name in every build. On Linux in
//!   C++ the catalog is not compared, and here it is.
//! - `CATransactionCoordinatorState` keeps the testing flag, and
//!   `CATransactionCoordinator` is a trait. Its `PostCommitObserver` methods
//!   take `&self`, since the observers are shared with `Arc`.
//! - `base::TaskObserver` is a trait of `ca_transaction_observer`, since
//!   `chromium-base` has none. Its `PendingTask` is an associated type, and
//!   `CATransactionCoordinator` extends it.

pub mod accessibility_switches;
pub mod ax_inspect_scenario;
pub mod ax_optional;
pub mod ax_property_node;
pub mod ax_script_instruction;
pub mod ax_tree_formatter;
pub mod ca_transaction_observer;
pub mod color_metrics;
pub mod color_provider_utils_internal;
pub mod display_switches;
pub mod gtk_types;
pub mod layer_type;
pub mod linux_ui_delegate;
pub mod message_center_constants;
pub mod nav_button_provider;
pub mod notifier_id;
pub mod selected_file_info;
pub mod status_icon_linux;
pub mod transient_window_client;
