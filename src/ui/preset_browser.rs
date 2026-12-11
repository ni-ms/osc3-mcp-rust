use crate::SineParams;
use crate::ai::preset::{self, PresetData, PresetEntry, PresetProvenance};
use std::path::PathBuf;
use std::sync::Arc;
use vizia_plug::vizia::prelude::*;

#[derive(Lens, Clone)]
pub struct PresetBrowserState {
    params: Arc<SineParams>,
    entries: Vec<PresetEntry>,
    filtered: Vec<PresetEntry>,
    search: String,
    category_filter: String,
    provenance_filter: String,
    status: String,
    save_name: String,
    save_category: String,
    save_tags: String,
    busy: bool,
    loaded: bool,
    refreshing: bool,
}

pub enum PresetBrowserEvent {
    Refresh,
    /// Sent each time the tab is built; scans only the first time.
    EnsureLoaded,
    EntriesLoaded(Vec<PresetEntry>),
    SearchChanged(String),
    CategoryFilterChanged(String),
    ProvenanceFilterChanged(String),
    Load(PresetEntry),
    PresetLoaded(Result<Box<PresetData>, String>, String),
    ToggleFavorite(PresetEntry),
    FavoriteDone(Result<Vec<PresetEntry>, String>),
    SaveNameChanged(String),
    SaveCategoryChanged(String),
    SaveTagsChanged(String),
    SaveCurrent,
    SaveDone(Result<Vec<PresetEntry>, String>, String),
}

impl PresetBrowserState {
    pub fn new(params: Arc<SineParams>) -> Self {
        Self {
            params,
            entries: Vec::new(),
            filtered: Vec::new(),
            search: String::new(),
            category_filter: "All".to_string(),
            provenance_filter: "All".to_string(),
            status: "Ready".to_string(),
            save_name: String::new(),
            save_category: String::new(),
            save_tags: String::new(),
            busy: false,
            loaded: false,
            refreshing: false,
        }
    }

    fn presets_dir(&self) -> PathBuf {
        preset::presets_dir()
    }

    fn spawn_refresh(cx: &mut EventContext) {
        let dir = preset::presets_dir();
        let mut proxy = cx.get_proxy();
        std::thread::spawn(move || {
            let entries = preset::list_browser_entries_in(&dir);
            let _ = proxy.emit(PresetBrowserEvent::EntriesLoaded(entries));
        });
    }

    fn recompute_filtered(&mut self) {
        self.filtered = filtered_entries_for(
            &self.entries,
            &self.search,
            &self.category_filter,
            &self.provenance_filter,
        );
    }

    fn apply_preset(&self, cx: &mut EventContext, data: &PresetData) -> Result<(), String> {
        let writes = data.writes(&self.params)?;
        for write in writes {
            write.emit(&self.params, &mut |event| cx.emit(event))?;
        }
        Ok(())
    }

    fn load_entry(&mut self, cx: &mut EventContext, entry: PresetEntry) {
        if self.busy {
            return;
        }
        self.busy = true;
        let name = entry.name.clone();
        self.status = format!("Loading '{name}'...");
        let dir = self.presets_dir();
        let mut proxy = cx.get_proxy();
        std::thread::spawn(move || {
            let result = preset::load_entry(&entry, &dir).map(Box::new);
            let _ = proxy.emit(PresetBrowserEvent::PresetLoaded(result, name));
        });
    }

    fn toggle_favorite(&mut self, cx: &mut EventContext, entry: PresetEntry) {
        let dir = self.presets_dir();
        let new_value = !entry.favorite;
        let mut proxy = cx.get_proxy();
        std::thread::spawn(move || {
            let result = preset::set_favorite_in(&dir, &entry, new_value)
                .map(|_| preset::list_browser_entries_in(&dir));
            let _ = proxy.emit(PresetBrowserEvent::FavoriteDone(result));
        });
    }

    fn save_current(&mut self, cx: &mut EventContext) {
        let name = self.save_name.trim().to_string();
        if name.is_empty() {
            self.status = "Preset name is required".to_string();
            return;
        }
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = format!("Saving '{name}'...");
        let dir = self.presets_dir();
        let params = self.params.clone();
        let category = self.save_category.trim().to_string();
        let tags: Vec<String> = self
            .save_tags
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut proxy = cx.get_proxy();
        std::thread::spawn(move || {
            let result = preset::save_with_meta_in(
                &dir,
                &params,
                &name,
                tags,
                category,
                PresetProvenance::User,
            )
            .map(|_| preset::list_browser_entries_in(&dir));
            let _ = proxy.emit(PresetBrowserEvent::SaveDone(result, name));
        });
    }
}

impl Model for PresetBrowserState {
    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|event, _| match event {
            PresetBrowserEvent::Refresh => {
                if !self.refreshing {
                    self.refreshing = true;
                    Self::spawn_refresh(cx);
                }
            }
            PresetBrowserEvent::EnsureLoaded => {
                if !self.loaded && !self.refreshing {
                    self.refreshing = true;
                    Self::spawn_refresh(cx);
                }
            }
            PresetBrowserEvent::EntriesLoaded(entries) => {
                self.loaded = true;
                self.refreshing = false;
                self.entries = entries.clone();
                self.status = format!("{} presets", self.entries.len());
                self.busy = false;
                self.recompute_filtered();
            }
            PresetBrowserEvent::SearchChanged(v) => {
                self.search = v.clone();
                self.recompute_filtered();
            }
            PresetBrowserEvent::CategoryFilterChanged(v) => {
                self.category_filter = v.clone();
                self.recompute_filtered();
            }
            PresetBrowserEvent::ProvenanceFilterChanged(v) => {
                self.provenance_filter = v.clone();
                self.recompute_filtered();
            }
            PresetBrowserEvent::Load(entry) => self.load_entry(cx, entry.clone()),
            PresetBrowserEvent::PresetLoaded(result, name) => {
                self.busy = false;
                match result {
                    Ok(data) => match self.apply_preset(cx, data) {
                        Ok(()) => self.status = format!("Loaded '{name}'"),
                        Err(err) => self.status = format!("Apply failed: {err}"),
                    },
                    Err(err) => self.status = format!("Load failed: {err}"),
                }
            }
            PresetBrowserEvent::ToggleFavorite(entry) => self.toggle_favorite(cx, entry.clone()),
            PresetBrowserEvent::FavoriteDone(result) => match result {
                Ok(entries) => {
                    self.entries = entries.clone();
                    self.status = format!("{} presets", self.entries.len());
                    self.recompute_filtered();
                }
                Err(err) => self.status = format!("Favorite failed: {err}"),
            },
            PresetBrowserEvent::SaveNameChanged(v) => self.save_name = v.clone(),
            PresetBrowserEvent::SaveCategoryChanged(v) => self.save_category = v.clone(),
            PresetBrowserEvent::SaveTagsChanged(v) => self.save_tags = v.clone(),
            PresetBrowserEvent::SaveCurrent => self.save_current(cx),
            PresetBrowserEvent::SaveDone(result, name) => {
                self.busy = false;
                match result {
                    Ok(entries) => {
                        self.entries = entries.clone();
                        self.status = format!("Saved '{name}'");
                        self.recompute_filtered();
                    }
                    Err(err) => self.status = format!("Save failed: {err}"),
                }
            }
        });
    }
}

fn filtered_entries_for(
    entries: &[PresetEntry],
    search: &str,
    category_filter: &str,
    provenance_filter: &str,
) -> Vec<PresetEntry> {
    let cat = category_filter.to_lowercase();
    let prov = provenance_filter.to_lowercase();
    entries
        .iter()
        .filter(|e| e.matches_query(search))
        .filter(|e| {
            if cat == "all" || cat.is_empty() {
                true
            } else {
                e.category.to_lowercase() == cat
            }
        })
        .filter(|e| match prov.as_str() {
            "all" | "" => true,
            "factory" => e.provenance == PresetProvenance::Factory,
            "user" => e.provenance == PresetProvenance::User,
            "ai" | "ai_generated" => e.provenance == PresetProvenance::AiGenerated,
            "audio copy" | "audio_copy" => e.provenance == PresetProvenance::AudioCopy,
            _ => true,
        })
        .cloned()
        .collect()
}

fn categories_for(entries: &[PresetEntry]) -> Vec<String> {
    let mut cats = vec!["All".to_string()];
    let mut seen = std::collections::BTreeSet::new();
    for e in entries {
        let c = e.category.trim();
        if !c.is_empty() {
            let key = c.to_lowercase();
            if seen.insert(key) {
                cats.push(c.to_string());
            }
        }
    }
    cats
}

pub fn preset_browser_panel(cx: &mut Context) {
    // Scan once; rebuilding the tab must not start another scan, or a
    // rebuild on load would loop forever.
    cx.emit(PresetBrowserEvent::EnsureLoaded);

    VStack::new(cx, |cx| {
        HStack::new(cx, |cx| {
            Label::new(cx, "PRESETS").class("glass-title");
            Element::new(cx).width(Stretch(1.0));
            Button::new(cx, |cx| Label::new(cx, "Refresh"))
                .class("browser-btn")
                .on_press(|cx| cx.emit(PresetBrowserEvent::Refresh));
        })
        .class("card-header");

        HStack::new(cx, |cx| {
            Textbox::new(cx, PresetBrowserState::search)
                .class("browser-search")
                .placeholder("Search presets…")
                .width(Stretch(1.0))
                .on_edit(|cx, text| cx.emit(PresetBrowserEvent::SearchChanged(text)));

            // Category filter
            Dropdown::new(
                cx,
                |cx| {
                    Button::new(cx, |cx| {
                        HStack::new(cx, |cx| {
                            Label::new(cx, PresetBrowserState::category_filter).font_size(10.0);
                            Label::new(cx, "▼")
                                .font_size(8.0)
                                .color(Color::rgb(148, 163, 184));
                        })
                        .gap(Pixels(6.0))
                        .alignment(Alignment::Center)
                        .padding_left(Pixels(10.0))
                        .padding_right(Pixels(10.0))
                    })
                    .class("dropdown-trigger")
                    .width(Pixels(120.0))
                    .height(Pixels(26.0))
                    .on_press(|cx| cx.emit(PopupEvent::Switch));
                },
                |cx| {
                    Binding::new(cx, PresetBrowserState::entries, |cx, entries| {
                        let cats = categories_for(&entries.get(cx));
                        VStack::new(cx, |cx| {
                            for cat in cats {
                                let label = cat.clone();
                                let label_for_press = label.clone();
                                Button::new(cx, move |cx| Label::new(cx, &label))
                                    .class("dropdown-option")
                                    .width(Stretch(1.0))
                                    .height(Pixels(24.0))
                                    .on_press(move |cx| {
                                        cx.emit(PresetBrowserEvent::CategoryFilterChanged(
                                            label_for_press.clone(),
                                        ));
                                        cx.emit(PopupEvent::Close);
                                    });
                            }
                        })
                        .class("dropdown-list")
                        .height(Auto);
                    });
                },
            )
            .class("synth-dropdown")
            .show_arrow(false)
            .placement(Placement::Bottom);

            // Provenance filter
            Dropdown::new(
                cx,
                |cx| {
                    Button::new(cx, |cx| {
                        HStack::new(cx, |cx| {
                            Label::new(cx, PresetBrowserState::provenance_filter).font_size(10.0);
                            Label::new(cx, "▼")
                                .font_size(8.0)
                                .color(Color::rgb(148, 163, 184));
                        })
                        .gap(Pixels(6.0))
                        .alignment(Alignment::Center)
                        .padding_left(Pixels(10.0))
                        .padding_right(Pixels(10.0))
                    })
                    .class("dropdown-trigger")
                    .width(Pixels(110.0))
                    .height(Pixels(26.0))
                    .on_press(|cx| cx.emit(PopupEvent::Switch));
                },
                |cx| {
                    VStack::new(cx, |cx| {
                        for opt in ["All", "Factory", "User", "AI", "Audio Copy"] {
                            let label = opt.to_string();
                            let label_for_press = label.clone();
                            Button::new(cx, move |cx| Label::new(cx, &label))
                                .class("dropdown-option")
                                .width(Stretch(1.0))
                                .height(Pixels(24.0))
                                .on_press(move |cx| {
                                    cx.emit(PresetBrowserEvent::ProvenanceFilterChanged(
                                        label_for_press.clone(),
                                    ));
                                    cx.emit(PopupEvent::Close);
                                });
                        }
                    })
                    .class("dropdown-list")
                    .height(Auto);
                },
            )
            .class("synth-dropdown")
            .show_arrow(false)
            .placement(Placement::Bottom);
        })
        .gap(Pixels(8.0))
        .height(Auto)
        .alignment(Alignment::Center);

        Binding::new(cx, PresetBrowserState::filtered, |cx, filtered| {
            let entries = filtered.get(cx);
            ScrollView::new(cx, move |cx| {
                VStack::new(cx, |cx| {
                    if entries.is_empty() {
                        Label::new(cx, "No presets found.").class("browser-empty");
                    } else {
                        for entry in &entries {
                            let e_load = entry.clone();
                            let e_fav = entry.clone();
                            let fav = entry.favorite;
                            let name = entry.name.clone();
                            let cat = if entry.category.is_empty() {
                                "Uncategorized".to_string()
                            } else {
                                entry.category.clone()
                            };
                            let prov = entry.provenance.label().to_string();
                            let tags = if entry.tags.is_empty() {
                                String::new()
                            } else {
                                entry.tags.join(", ")
                            };
                            HStack::new(cx, move |cx| {
                                Button::new(cx, move |cx| {
                                    Label::new(cx, if fav { "★" } else { "☆" }).class("browser-fav")
                                })
                                .class("browser-fav-btn")
                                .width(Pixels(28.0))
                                .on_press(move |cx| {
                                    cx.emit(PresetBrowserEvent::ToggleFavorite(e_fav.clone()));
                                });

                                Button::new(cx, move |cx| {
                                    HStack::new(cx, move |cx| {
                                        Label::new(cx, &name)
                                            .class("browser-name")
                                            .width(Stretch(1.0));
                                        Label::new(cx, &cat).class("browser-meta");
                                        Label::new(cx, &prov).class("browser-prov");
                                        if !tags.is_empty() {
                                            Label::new(cx, &tags).class("browser-tags");
                                        }
                                    })
                                    .gap(Pixels(8.0))
                                    .alignment(Alignment::Left)
                                    .width(Stretch(1.0))
                                    .height(Stretch(1.0))
                                    .padding_left(Pixels(4.0))
                                })
                                .class("browser-row")
                                .width(Stretch(1.0))
                                .on_press(move |cx| {
                                    cx.emit(PresetBrowserEvent::Load(e_load.clone()));
                                });
                            })
                            .class("browser-row-wrap")
                            .gap(Pixels(4.0))
                            .height(Pixels(30.0))
                            .alignment(Alignment::Center);
                        }
                    }
                })
                .gap(Pixels(4.0))
                .padding(Pixels(4.0));
            })
            .class("browser-list")
            .height(Stretch(1.0));
        });

        HStack::new(cx, |cx| {
            Textbox::new(cx, PresetBrowserState::save_name)
                .class("browser-search")
                .placeholder("Preset name")
                .width(Pixels(180.0))
                .on_edit(|cx, t| cx.emit(PresetBrowserEvent::SaveNameChanged(t)));
            Textbox::new(cx, PresetBrowserState::save_category)
                .class("browser-search")
                .placeholder("Category")
                .width(Pixels(120.0))
                .on_edit(|cx, t| cx.emit(PresetBrowserEvent::SaveCategoryChanged(t)));
            Textbox::new(cx, PresetBrowserState::save_tags)
                .class("browser-search")
                .placeholder("Tags, comma separated")
                .width(Stretch(1.0))
                .on_edit(|cx, t| cx.emit(PresetBrowserEvent::SaveTagsChanged(t)));
            Button::new(cx, |cx| Label::new(cx, "Save Current"))
                .class("browser-btn")
                .on_press(|cx| cx.emit(PresetBrowserEvent::SaveCurrent));
        })
        .gap(Pixels(8.0))
        .height(Auto)
        .alignment(Alignment::Center);

        Label::new(cx, PresetBrowserState::status).class("browser-status");
    })
    .class("glass-card")
    .class("browser-root")
    .gap(Pixels(8.0))
    .width(Stretch(1.0))
    .height(Stretch(1.0))
    .min_width(Pixels(0.0))
    .min_height(Pixels(0.0));
}
