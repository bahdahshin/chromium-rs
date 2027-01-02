// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/host/glic_skills_manager.h`: the host-scoped
//! object that sends skills to the web client.
//!
//! The header has no `.cc` file, so only the interface is ported, as the trait
//! [`GlicSkillsManager`]. The Mojo handles, the profile, the tab and the skill
//! preview are generated or defined elsewhere, and none is in the tree as a
//! Rust type. The trait takes them as associated types. The skill is the
//! `skills::Skill` of `components/skills/public/skill.h`, and the dialog type is
//! the enum `skills::mojom::SkillsDialogType` of `components/skills/public/skill.mojom`.

use components_on_device_translation_s1::skills_skill::Skill;

/// `skills::mojom::SkillsDialogType`: the type of skills dialog to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SkillsDialogType {
    /// `kAdd`: the add dialog.
    Add = 0,
    /// `kEdit`: the edit dialog.
    Edit = 1,
}

/// `glic::GlicSkillsManager`.
pub trait GlicSkillsManager {
    /// `mojo::PendingReceiver<mojom::SkillsHandler>`.
    type SkillsHandlerReceiver;
    /// `mojo::PendingRemote<mojom::SkillsClient>`.
    type SkillsClientRemote;
    /// `Profile`.
    type Profile: ?Sized;
    /// `tabs::TabInterface`.
    type Tab: ?Sized;
    /// `mojom::SkillPreviewPtr`.
    type SkillPreview;

    /// `Bind`: connects the web client to the skills handler.
    fn bind(&mut self, receiver: Self::SkillsHandlerReceiver, client: Self::SkillsClientRemote);

    /// `UpdateSkillPreviews`: sends the skill previews to the web client.
    /// `updated_tab` is set when the update is due to a change at the tab
    /// level. The outer `Option` is the C++ `std::optional`, and the inner one
    /// is the pointer, which can be null.
    fn update_skill_previews(&mut self, updated_tab: Option<Option<&Self::Tab>>);

    /// `LaunchSkillsDialog`: opens a skills dialog. If no tab is given, the
    /// implementation creates a new tab or window for `profile`.
    fn launch_skills_dialog(
        &mut self,
        profile: &Self::Profile,
        skill: Skill,
        dialog_type: SkillsDialogType,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `ShowManageSkillsUi`: shows the Manage Skills UI.
    fn show_manage_skills_ui(&mut self);

    /// `ShowBrowseSkillsUi`: shows the Browse Skills UI.
    fn show_browse_skills_ui(&mut self);

    /// `NotifyPanelOpenedOrActivated`: a glic panel of this manager was opened
    /// or activated.
    fn notify_panel_opened_or_activated(&mut self);

    /// `NotifyContextualSkillsChanged`: the contextual skill previews changed.
    fn notify_contextual_skills_changed(
        &mut self,
        contextual_skill_previews: Vec<Self::SkillPreview>,
    );
}
