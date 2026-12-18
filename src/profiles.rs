//! Profiles: named sets of settings to switch between — keyboard keys, how books are written
//! (language, writing direction, stylesheet, punctuation…), reading and checking, box editing,
//! and the page workflow. Two come with the app (Japanese vertical and horizontal); a profile
//! can be saved to a file and opened on another computer.

use crate::app::{AppSettings, MUTED, OK};
use crate::model::BookInfo;
use eframe::egui::{self, RichText, Ui};
use serde::{Deserialize, Serialize};

/// One group of settings a profile can hold.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Keys,
    Book,
    Reading,
    Boxes,
    Workflow,
}

impl Part {
    pub const ALL: [Part; 5] = [Part::Keys, Part::Book, Part::Reading, Part::Boxes, Part::Workflow];
    pub fn label(self) -> &'static str {
        match self {
            Part::Keys => "Keyboard keys",
            Part::Book => "Book writing (language, direction, stylesheet, punctuation)",
            Part::Reading => "Reading and checking (PDF resolution, dictionaries, fonts, unsure limit)",
            Part::Boxes => "Box editing (arrow steps, close-up, edge colours)",
            Part::Workflow => "Page workflow steps",
        }
    }
}

/// A named set of settings.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub parts: Vec<Part>,
    /// The settings themselves (only the parts listed are used).
    pub settings: Box<AppSettings>,
    /// Comes with the app: can be used and copied, not changed.
    #[serde(default)]
    pub built_in: bool,
}

/// The current settings as a profile holding `parts`.
pub fn capture(name: &str, parts: &[Part], current: &AppSettings) -> Profile {
    let mut s = current.clone();
    s.profiles.clear();
    s.recent.clear();
    s.profile.clear();
    Profile { name: name.trim().to_string(), parts: parts.to_vec(), settings: Box::new(s), built_in: false }
}

/// Put a profile's parts into the settings. Book writing only changes how books are written:
/// the series details kept for new books (author, publisher…) stay.
pub fn apply(p: &Profile, to: &mut AppSettings) {
    let s = &p.settings;
    for part in &p.parts {
        match part {
            Part::Keys => to.shortcuts = s.shortcuts.clone(),
            Part::Book => {
                let from = s.default_info.clone().unwrap_or_default();
                let mut info = to.default_info.clone().unwrap_or_default();
                info.copy_output_from(&from);
                to.default_info = Some(info);
            }
            Part::Reading => {
                to.pdf_dpi = s.pdf_dpi;
                to.dicts = s.dicts.clone();
                to.conf_limit = s.conf_limit;
                to.emphasis_custom = s.emphasis_custom.clone();
                to.reread_after_resize = s.reread_after_resize;
                to.reread_replace_all_ruby = s.reread_replace_all_ruby;
                to.grid_chars = s.grid_chars;
                to.ui_font = s.ui_font.clone();
                to.book_font = s.book_font.clone();
                to.editor_font = s.editor_font;
            }
            Part::Boxes => {
                to.box_step = s.box_step;
                to.fine_steps = s.fine_steps;
                to.follow_edge = s.follow_edge;
                to.edge_ink = s.edge_ink;
                to.closeup = s.closeup;
                to.check_zoom = s.check_zoom;
            }
            Part::Workflow => to.workflow = s.workflow.clone(),
        }
    }
    to.profile = p.name.clone();
}

/// The profiles that come with the app: how Japanese books are written, vertically or across.
pub fn built_in() -> Vec<Profile> {
    let make = |name: &str, info: BookInfo| {
        let mut s = AppSettings::default();
        s.default_info = Some(info);
        Profile { name: name.into(), parts: vec![Part::Book], settings: Box::new(s), built_in: true }
    };
    let vertical = BookInfo::default();
    let horizontal = BookInfo { vertical: false, auto_tcy: false, ..BookInfo::default() };
    vec![make("日本語・縦書き (Japanese, vertical)", vertical), make("日本語・横書き (Japanese, horizontal)", horizontal)]
}

/// Every profile: the built-in ones, then the person's.
pub fn all(settings: &AppSettings) -> Vec<Profile> {
    let mut v = built_in();
    v.extend(settings.profiles.iter().cloned());
    v
}

/// UI state of the Profiles window.
#[derive(Default)]
pub struct ProfilesUi {
    pub name: String,
    pub parts: Vec<Part>,
}

impl crate::app::App {
    pub fn profiles_ui(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("A profile is a named set of settings: switch between them, keep one per language or way of working, or share one as a file.").color(MUTED));
        if !self.settings.profile.is_empty() {
            ui.label(RichText::new(format!("In use: {}", self.settings.profile)).color(OK));
        }
        ui.separator();
        let mut use_k: Option<Profile> = None;
        let mut remove: Option<usize> = None;
        let mut update: Option<usize> = None;
        let mut save_file: Option<Profile> = None;
        let mut book_now: Option<Profile> = None;
        ui.vertical(|ui| {
            for (k, p) in all(&self.settings).into_iter().enumerate() {
                let own = k.checked_sub(built_in().len());
                ui.vertical(|ui| {
                    ui.label(RichText::new(&p.name).strong());
                    let parts: Vec<&str> = p.parts.iter().map(|x| x.label().split(" (").next().unwrap_or("")).collect();
                    ui.label(RichText::new(format!("{}{}", parts.join(", "), if p.built_in { " · comes with the app" } else { "" })).small().color(MUTED));
                });
                ui.horizontal(|ui| {
                    if ui.button("Use").on_hover_text("Switch to this profile's settings").clicked() {
                        use_k = Some(p.clone());
                    }
                    if p.parts.contains(&Part::Book) && ui.small_button("This book too").on_hover_text("Also write the open book this way (language, direction, stylesheet, punctuation); its title and author stay").clicked() {
                        book_now = Some(p.clone());
                    }
                    if let Some(i) = own {
                        if ui.small_button("Update").on_hover_text("Replace this profile's settings with the current ones").clicked() {
                            update = Some(i);
                        }
                        if ui.small_button("Save as file…").clicked() {
                            save_file = Some(p.clone());
                        }
                        if ui.small_button("×").on_hover_text("Delete this profile").clicked() {
                            remove = Some(i);
                        }
                    }
                });
                ui.add_space(6.0);
            }
        });
        ui.separator();
        ui.label(RichText::new("New profile from the current settings").strong());
        if self.profiles_ui.parts.is_empty() {
            self.profiles_ui.parts = Part::ALL.to_vec();
        }
        for part in Part::ALL {
            let mut on = self.profiles_ui.parts.contains(&part);
            if ui.checkbox(&mut on, part.label()).changed() {
                if on {
                    self.profiles_ui.parts.push(part);
                } else {
                    self.profiles_ui.parts.retain(|x| *x != part);
                }
            }
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.profiles_ui.name).hint_text("name, e.g. 中文 or Left hand").desired_width(220.0));
            let ok = !self.profiles_ui.name.trim().is_empty() && !self.profiles_ui.parts.is_empty();
            if ui.add_enabled(ok, egui::Button::new("Save profile")).clicked() {
                let mut parts = self.profiles_ui.parts.clone();
                parts.sort_by_key(|p| Part::ALL.iter().position(|x| x == p));
                let p = capture(&self.profiles_ui.name, &parts, &self.settings);
                self.settings.profiles.retain(|x| x.name != p.name);
                self.settings.profile = p.name.clone();
                self.settings.profiles.push(p);
                self.settings.save();
                self.notify(format!("Saved the profile 「{}」.", self.profiles_ui.name.trim()));
                self.profiles_ui.name.clear();
            }
            if ui.button("Open a profile file…").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Utsushi profile", &["json"]).pick_file() {
                    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Profile>(&s).map_err(|e| e.to_string())) {
                        Ok(mut p) => {
                            p.built_in = false;
                            self.settings.profiles.retain(|x| x.name != p.name);
                            self.notify(format!("Added the profile 「{}」: press Use to switch to it.", p.name));
                            self.settings.profiles.push(p);
                            self.settings.save();
                        }
                        Err(e) => self.warn(format!("Not a profile file: {e}")),
                    }
                }
            }
        });
        if let Some(p) = use_k {
            self.use_profile(ui.ctx(), &p);
        }
        if let Some(p) = book_now {
            let from = p.settings.default_info.clone().unwrap_or_default();
            self.pr.info.copy_output_from(&from);
            self.book_cache = None;
            self.changed();
            self.notify(format!("This book is now written as in 「{}」.", p.name));
        }
        if let Some(i) = update {
            let parts = self.settings.profiles[i].parts.clone();
            let name = self.settings.profiles[i].name.clone();
            self.settings.profiles[i] = capture(&name, &parts, &self.settings);
            self.settings.save();
            self.notify(format!("Updated the profile 「{name}」."));
        }
        if let Some(i) = remove {
            let p = self.settings.profiles.remove(i);
            if self.settings.profile == p.name {
                self.settings.profile.clear();
            }
            self.settings.save();
        }
        if let Some(p) = save_file {
            if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.utsushi-profile.json", p.name)).add_filter("Utsushi profile", &["json"]).save_file() {
                match std::fs::write(&path, serde_json::to_string_pretty(&p).unwrap_or_default()) {
                    Ok(()) => self.notify(format!("Saved 「{}」 to {}", p.name, path.display())),
                    Err(e) => self.warn(format!("Could not save the profile: {e}")),
                }
            }
        }
    }

    /// Switch to a profile: its settings take effect at once (keys, fonts, dictionaries).
    pub fn use_profile(&mut self, ctx: &egui::Context, p: &Profile) {
        let (fonts, dicts) = ((self.settings.ui_font.clone(), self.settings.book_font.clone()), self.settings.dicts.clone());
        apply(p, &mut self.settings);
        self.settings.save();
        if fonts != (self.settings.ui_font.clone(), self.settings.book_font.clone()) {
            crate::vtext::install_fonts(ctx, &self.settings.ui_font, &self.settings.book_font);
        }
        if dicts != self.settings.dicts {
            self.load_dicts();
        }
        self.notify(format!("Using the profile 「{}」{}.", p.name, if p.parts.contains(&Part::Book) { " (new books are written this way; 「This book too」 changes the open one)" } else { "" }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_brings_back_only_its_parts() {
        let mut s = AppSettings::default();
        s.box_step = 3.0;
        s.pdf_dpi = 200;
        let mut info = BookInfo::default();
        info.author = "さがら総".into();
        s.default_info = Some(info);
        let p = capture("mine", &[Part::Boxes], &s);
        let mut now = AppSettings::default();
        now.pdf_dpi = 400;
        apply(&p, &mut now);
        assert_eq!(now.box_step, 3.0);
        assert_eq!(now.pdf_dpi, 400, "reading settings were not part of the profile");
        assert_eq!(now.profile, "mine");
        // the horizontal profile changes the writing direction, not the series details
        let mut series = AppSettings::default();
        series.default_info = Some(BookInfo { author: "さがら総".into(), ..BookInfo::default() });
        apply(&built_in()[1], &mut series);
        let info = series.default_info.unwrap();
        assert!(!info.vertical);
        assert_eq!(info.author, "さがら総");
        // a profile survives being written to a file and read back
        let back: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.parts, vec![Part::Boxes]);
    }
}
