mod controller;
mod navigation;

use controller::GamepadManager;
use egui::{FontData, FontDefinitions, FontFamily, Key};
use navigation::NavigationSystem;
pub(crate) use profile_core::{roms, steam};

enum Screen {
    ProfileScreen,
    RootsScreen,
    RAInstancesScreen,
    SettingsScreen,
}
struct Colorscheme {
    background_color: egui::Color32,
    unfocused_button_color: egui::Color32,
    focused_button_color: egui::Color32,
    unfocused_button_text_color: egui::Color32,
    focused_button_text_color: egui::Color32,
    accent_color: egui::Color32,
}

struct AppState {
    fullscreen: bool,
    status_line: String,
    instances: Vec<profile_core::retroarch::RaInstance>,
    selected_idx: usize, // which instance we're managing
    cfg: profile_core::config::AppConfig,
    rom_roots_expanded: Vec<std::path::PathBuf>,
    roms: Vec<profile_core::roms::RomEntry>,
    selected_rom_index: Option<usize>,
    filter: String,
    profiles: Vec<String>,
    selected_profile: Option<usize>,
    new_profile_name: String,
    rename_profile_name: String,
    integration: std::collections::HashMap<roms::GameId, steam::IntegrationStatus>,
    show_only_shortcuts: bool,
    show_rom_select_modal: bool,
    rom_dir_to_add: String,
    fonts: FontDefinitions,
    active_screen: Screen,
    colors: Colorscheme,
    nav_system: navigation::NavigationSystem,
    con_system: Option<controller::GamepadManager>,
    button_pressed: bool,
}

impl AppState {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Deck-friendly scale is optional here
        cc.egui_ctx.set_pixels_per_point(3.0);

        let mut s = Self {
            fullscreen: true,
            status_line: "Initializing...".into(),
            instances: Vec::new(),
            selected_idx: 0,
            cfg: Default::default(),
            rom_roots_expanded: Vec::new(),
            roms: Vec::new(),
            selected_rom_index: None,
            filter: String::new(),
            // Profiles panel state
            profiles: Vec::new(),
            selected_profile: None,
            new_profile_name: String::new(),
            rename_profile_name: String::new(),
            integration: std::collections::HashMap::new(),
            show_only_shortcuts: true, // By default show only ROMs with Steam shortcuts
            show_rom_select_modal: false,
            rom_dir_to_add: String::new(),
            fonts: FontDefinitions::default(),
            active_screen: Screen::ProfileScreen,
            colors: Colorscheme {
                background_color: egui::Color32::from_rgb(0, 0, 0),
                unfocused_button_color: egui::Color32::from_rgb(0, 0, 0),
                focused_button_color: egui::Color32::from_rgb(0xed, 0xb1, 0x83),
                unfocused_button_text_color: egui::Color32::from_rgb(0xf1, 0x51, 0x52),
                focused_button_text_color: egui::Color32::from_rgb(0, 0, 0),
                accent_color: egui::Color32::from_rgb(0xf4, 0xd8, 0xcd),
            },
            nav_system: NavigationSystem::new(),
            con_system: match GamepadManager::new() {
                Ok(g) => Some(g),
                Err(_) => None,
            },
            button_pressed: false,
        };

        if let Err(e) = s.init_core() {
            s.status_line = format!("Init failed: {e:#}");
        } else {
            s.status_line = "Ready".into();
        }
        s
    }

    fn init_core(&mut self) -> anyhow::Result<()> {
        self.instances = profile_core::retroarch::detect_instances();
        if self.instances.is_empty() {
            self.status_line = "No RetroArch instances found".into();
            return Ok(());
        }
        // Prefer Flatpak if present; otherwise first
        self.selected_idx = self
            .instances
            .iter()
            .position(|i| matches!(i.kind, profile_core::retroarch::RaKind::Flatpak))
            .unwrap_or(0);

        let saves = &self.instances[self.selected_idx].saves;
        self.cfg = profile_core::config::load_app_config(saves).unwrap_or_default();
        self.cfg.instance_kind = self.instances[self.selected_idx].kind;
        self.rom_roots_expanded = profile_core::config::expanded_rom_roots(&self.cfg);
        self.selected_rom_index = None; // Start from top by default; TODO Persist between sessions?
        self.refresh_profiles_for_selected();
        self.scan_roms();
        // Init fonts
        self.fonts.font_data.insert(
            "pixel_font".to_owned(),
            std::sync::Arc::new(FontData::from_static(include_bytes!(
                "../data/fs-pixel-sans-unicode-regular.ttf"
            ))),
        );
        match self.fonts.families.get_mut(&FontFamily::Proportional) {
            Some(f) => f.insert(0, "pixel_font".to_owned()),
            None => self.status_line = "Error occured while processing fonts".into(),
        }
        match self.fonts.families.get_mut(&FontFamily::Monospace) {
            Some(f) => f.insert(0, "pixel_font".to_owned()),
            None => self.status_line = "Error occured while processing fonts".into(),
        }
        Ok(())
    }

    fn refresh_profiles_for_selected(&mut self) {
        self.profiles.clear();
        self.selected_profile = None;
        if let Some(rom_idx) = self.selected_rom_index {
            if let Some(rom) = self.roms.get(rom_idx) {
                let inst = &self.instances[self.selected_idx];
                match profile_core::profiles::list_profiles(&inst.saves, &rom.id) {
                    Ok(mut names) => {
                        names.sort_unstable();
                        self.profiles = names;
                        // Preselect active if we can detect it
                        for (i, name) in self.profiles.iter().enumerate() {
                            if profile_core::profiles::is_active_profile(&inst.saves, &rom.id, name)
                            {
                                self.selected_profile = Some(i);
                                self.rename_profile_name = name.clone();
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        self.status_line = format!("List profiles failed: {e:#}");
                    }
                }
            }
        }
    }

    fn scan_roms(&mut self) {
        match profile_core::roms::scan_roms_and_init_profiles(
            &self.cfg,
            &self.instances,
            &self.selected_idx,
        ) {
            Ok((r, i)) => {
                self.roms = r;
                self.integration = i;
            }
            Err(e) => {
                self.status_line = format!("ROM scan and init failed with {e:#}");
            }
        }
        self.status_line = format!("Scanned {} ROMs", self.roms.len());
    }

    fn refresh_integration(&mut self) {
        if self.instances.is_empty() {
            return;
        }
        let inst = &self.instances[self.selected_idx];
        match steam::map_roms_to_shortcuts(&self.roms, inst) {
            Ok(m) => self.integration = m,
            Err(e) => self.status_line = format!("Steam scan failed: {e:#}"),
        }
    }

    fn build_rom_rows(&self) -> Vec<RomRowVM> {
        let filter = self.filter.to_lowercase();
        let mut rows = Vec::new();

        for (i, rom) in self.roms.iter().enumerate() {
            if !filter.is_empty() && !rom.label.to_lowercase().contains(&filter) {
                continue;
            }
            let integration = self.integration.get(&rom.id);
            let has_shortcut = integration.map_or(false, |s| !s.hits.is_empty());
            if self.show_only_shortcuts && !has_shortcut {
                continue;
            }

            // Prefer Steam shortcut name if present
            let title = integration
                .and_then(|s| s.hits.first())
                .map(|h| h.app_name.clone())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| rom.label.clone());

            let subtitle = rom
                .content_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();

            let needs_patch = integration.map_or(false, |s| s.needs_patch);

            rows.push(RomRowVM {
                index: i,
                title,
                subtitle,
                has_shortcut,
                needs_patch,
            });
        }

        // Sort "with shortcut" first, then by title
        rows.sort_by(|a, b| {
            (b.has_shortcut as u8)
                .cmp(&(a.has_shortcut as u8))
                .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        rows
    }

}

struct RomRowVM {
    index: usize,
    title: String,    // Display name - Steam name (if available, else ROM label)
    subtitle: String, // Filename or path for context
    has_shortcut: bool,
    needs_patch: bool,
}

impl eframe::App for AppState {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        // Update the GamePad
        ctx.request_repaint();
        if let Some(x) = self.con_system.as_mut() {
//            x.list_gamepads();
            x.update();
            if let Some(state) = x.get_active_state() {
                if state.button_pressed(gilrs::Button::DPadDown) {

                }
                if state.button_pressed(gilrs::Button::RightTrigger) {
                    if matches!(self.active_screen, Screen::ProfileScreen) {
                        self.active_screen = Screen::RootsScreen;
                    }
                    else if matches!(self.active_screen, Screen::RootsScreen) {
                        self.active_screen = Screen::RAInstancesScreen;
                    }
                    else if matches!(self.active_screen, Screen::RAInstancesScreen) {
                        self.active_screen = Screen::SettingsScreen
                    }
                    else if matches!(self.active_screen, Screen::SettingsScreen) {
                        self.active_screen = Screen::ProfileScreen;
                    }
                }
            }
        }
        ctx.set_fonts(self.fonts.clone());
        ctx.set_visuals(egui::Visuals {
            widgets: (egui::style::Widgets {
                noninteractive: (egui::style::WidgetVisuals {
                    bg_fill: (self.colors.background_color),
                    weak_bg_fill: (self.colors.background_color),
                    bg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                    corner_radius: (egui::CornerRadius::ZERO),
                    expansion: 0.0,
                    fg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                }),
                inactive: (egui::style::WidgetVisuals {
                    bg_fill: (self.colors.background_color),
                    weak_bg_fill: (self.colors.background_color),
                    bg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                    corner_radius: (egui::CornerRadius::ZERO),
                    expansion: 0.0,
                    fg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                }),
                hovered: (egui::style::WidgetVisuals {
                    bg_fill: (self.colors.background_color),
                    weak_bg_fill: (self.colors.background_color),
                    bg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                    corner_radius: (egui::CornerRadius::ZERO),
                    expansion: 0.0,
                    fg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                }),
                active: (egui::style::WidgetVisuals {
                    bg_fill: (self.colors.focused_button_color),
                    weak_bg_fill: (self.colors.focused_button_color),
                    bg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                    corner_radius: (egui::CornerRadius::ZERO),
                    expansion: 0.0,
                    fg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                }),
                open: (egui::style::WidgetVisuals {
                    bg_fill: (self.colors.background_color),
                    weak_bg_fill: (self.colors.background_color),
                    bg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                    corner_radius: (egui::CornerRadius::ZERO),
                    expansion: 0.0,
                    fg_stroke: (egui::Stroke {
                        color: self.colors.accent_color,
                        ..Default::default()
                    }),
                }),
            }),
            window_corner_radius: (egui::CornerRadius::ZERO),
            window_fill: (self.colors.background_color),
            panel_fill: (self.colors.background_color),
            ..Default::default() //            collapsing_header_frame: (),
        });
        // Fullscreen toggle
        if ctx.input(|i| i.key_pressed(eframe::egui::Key::F11)) {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Fullscreen(self.fullscreen));
            // Optional: hide window borders when fullscreen:
            // ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.fullscreen));
        }

        egui::TopBottomPanel::top("top").show_animated(ctx, true, |ui| {
            ui.horizontal_centered(|ui| {
                ui.columns(4, |ui| {
                    ui[0].vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("PROFILES").color(
                                    if matches!(self.active_screen, Screen::ProfileScreen) {
                                        self.colors.focused_button_text_color
                                    } else {
                                        self.colors.unfocused_button_text_color
                                    },
                                ))
                                .frame(true)
                                .selected(matches!(self.active_screen, Screen::ProfileScreen))
                                .corner_radius(0.0)
                                .fill(if matches!(self.active_screen, Screen::ProfileScreen) {
                                    self.colors.focused_button_color
                                } else {
                                    self.colors.unfocused_button_color
                                })
                                .min_size(egui::Vec2::new(ctx.screen_rect().width() / 4.1, 0.0)),
                            )
                            .clicked()
                        {
                            self.active_screen = Screen::ProfileScreen;
                        }
                    });
                    ui[1].vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("ROM DIRECTORIES").color(
                                    if matches!(self.active_screen, Screen::RootsScreen) {
                                        self.colors.focused_button_text_color
                                    } else {
                                        self.colors.unfocused_button_text_color
                                    },
                                ))
                                .frame(true)
                                .selected(matches!(self.active_screen, Screen::RootsScreen))
                                .corner_radius(0.0)
                                .fill(if matches!(self.active_screen, Screen::RootsScreen) {
                                    self.colors.focused_button_color
                                } else {
                                    self.colors.unfocused_button_color
                                })
                                .min_size(egui::Vec2::new(ctx.screen_rect().width() / 4.1, 0.0)),
                            )
                            .clicked()
                        {
                            self.active_screen = Screen::RootsScreen;
                        }
                    });
                    ui[2].vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("RETROARCH INSTANCES").color(
                                        if matches!(self.active_screen, Screen::RAInstancesScreen) {
                                            self.colors.focused_button_text_color
                                        } else {
                                            self.colors.unfocused_button_text_color
                                        },
                                    ),
                                )
                                .frame(true)
                                .selected(matches!(self.active_screen, Screen::RAInstancesScreen))
                                .corner_radius(0.0)
                                .fill(if matches!(self.active_screen, Screen::RAInstancesScreen) {
                                    self.colors.focused_button_color
                                } else {
                                    self.colors.unfocused_button_color
                                })
                                .min_size(egui::Vec2::new(ctx.screen_rect().width() / 4.1, 0.0)),
                            )
                            .clicked()
                        {
                            self.active_screen = Screen::RAInstancesScreen;
                        }
                    });
                    ui[3].vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("SETTINGS & UTILITIES").color(
                                        if matches!(self.active_screen, Screen::SettingsScreen) {
                                            self.colors.focused_button_text_color
                                        } else {
                                            self.colors.unfocused_button_text_color
                                        },
                                    ),
                                )
                                .frame(true)
                                .selected(matches!(self.active_screen, Screen::SettingsScreen))
                                .corner_radius(0.0)
                                .fill(if matches!(self.active_screen, Screen::SettingsScreen) {
                                    self.colors.focused_button_color
                                } else {
                                    self.colors.unfocused_button_color
                                })
                                .min_size(egui::Vec2::new(ctx.screen_rect().width() / 4.1, 0.0)),
                            )
                            .clicked()
                        {
                            self.active_screen = Screen::SettingsScreen
                        }
                    });
                });
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status_line);
        });

        // egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
        //     ui.horizontal(|ui| {
        //     if ui.button("Scan ROMs").clicked() {
        //         // store roms in self
        //         // Initialize profiles ONLY for ROMs that have a Steam shortcut
        //         self.scan_roms();
        //     }
        //     if ui.button("Refresh Steam shortcuts").clicked() {
        //         self.refresh_integration();
        //         // Clear selection if it filters out current selection
        //         if self.show_only_shortcuts {
        //             if let Some(i) = self.selected_rom_index {
        //                 if let Some(rom) = self.roms.get(i) {
        //                     if !self.integration.contains_key(&rom.id) {
        //                         self.selected_rom_index = None;
        //                     }
        //                 }
        //             }
        //         }
        //     }
        //     if ui.button("Patch Steam shortcuts").clicked() {
        //         // Suggest closing Steam
        //         let inst = &self.instances[self.selected_idx];
        //         let vdfs = profile_core::steam::find_shortcuts_files();
        //         let mut total_changed = 0usize;
        //         let mut total_missing = 0usize;

        //         // Ensure defaults + active exist ONLY for ROMs that already have a Steam shortcut
        //         match profile_core::steam::map_roms_to_shortcuts(&self.roms, inst) {
        //             Ok(map) => {
        //                 self.integration = map.clone();
        //                 for rom in &self.roms {
        //                     let has_shortcut = map
        //                         .get(&rom.id)
        //                         .map_or(false, |s| !s.hits.is_empty());
        //                     if has_shortcut {
        //                         if let Err(e) = profile_core::profiles::ensure_default_and_activate_if_missing(
        //                             &inst,
        //                             rom,
        //                         ) {
        //                             self.status_line = format!(
        //                                 "Init default failed for {}: {e:#}",
        //                                 rom.label
        //                             );
        //                         }
        //                     }
        //                 }
        //             }
        //             Err(e) => {
        //                 self.status_line = format!("Steam scan failed: {e:#}");
        //             }
        //         }

        //         for vdf in vdfs {
        //             match profile_core::steam::patch_shortcuts_for_roms(&vdf, &self.roms, inst) {
        //                 Ok(rep) => {
        //                     total_changed += rep.changed;
        //                     total_missing += rep.missing_roms.len();
        //                 }
        //                 Err(e) => {
        //                     self.status_line = format!("Patch failed for {}: {e:#}", vdf.display())
        //                 }
        //             }
        //         }
        //         self.status_line = format!(
        //             "Patched {total_changed} entries; {total_missing} ROMs have no Steam shortcut"
        //         );
        //         self.refresh_integration();
        //     }
        //     });
        // });

        // egui::SidePanel::left("left").show(ctx, |ui| {
        //     ui.heading("RetroArch instance");
        //     for (i, inst) in self.instances.iter().enumerate() {
        //         let label = match inst.kind {
        //             profile_core::retroarch::RaKind::Native => "Native",
        //             _ => "Flatpak",
        //         };
        //         if ui
        //             .selectable_label(
        //                 i == self.selected_idx,
        //                 format!("{label}: {}", inst.base.display()),
        //             )
        //             .clicked()
        //         {
        //             self.selected_idx = i;
        //             // reload cfg for this instance
        //             let saves = &self.instances[self.selected_idx].saves;
        //             self.cfg = profile_core::config::load_app_config(saves).unwrap_or_default();
        //             self.cfg.instance_kind = self.instances[self.selected_idx].kind;
        //             self.rom_roots_expanded = profile_core::config::expanded_rom_roots(&self.cfg);
        //         }
        //     }

        //     ui.separator();
        //     ui.heading("ROM roots");
        //     let mut to_remove: Option<usize> = None;
        //     for (idx, root) in self.cfg.rom_roots.iter().enumerate() {
        //         ui.horizontal(|row| {
        //             row.label(root);
        //             if row.button("Remove").clicked() {
        //                 to_remove = Some(idx);
        //             }
        //         });
        //     }
        //     if let Some(idx) = to_remove {
        //         self.cfg.rom_roots.remove(idx);
        //     }
        //     if ui.button("Add ~/ROM").clicked() {
        //         self.cfg.rom_roots.push("~/ROM".into()); // placeholder; later add a folder picker
        //         let saves = &self.instances[self.selected_idx].saves;
        //         if let Err(e) = profile_core::config::save_app_config(
        //             saves,
        //             self.cfg.clone(),
        //             self.instances[self.selected_idx].kind,
        //         ) {
        //             self.status_line = format!("Save failed: {e:#}");
        //         } else {
        //             self.rom_roots_expanded = profile_core::config::expanded_rom_roots(&self.cfg);
        //             self.status_line = "Config saved".into();
        //         }
        //     }
        //     if ui.button("Add ROM directory").clicked() {
        //         self.rom_dir_to_add = "".to_string();
        //         self.show_rom_select_modal = true;
        //     }
        //     if ui.button("Save config").clicked() {
        //         let saves = &self.instances[self.selected_idx].saves;
        //         if let Err(e) = profile_core::config::save_app_config(
        //             saves,
        //             self.cfg.clone(),
        //             self.instances[self.selected_idx].kind,
        //         ) {
        //             self.status_line = format!("Save failed: {e:#}");
        //         } else {
        //             self.rom_roots_expanded = profile_core::config::expanded_rom_roots(&self.cfg);
        //             self.status_line = "Config saved".into();
        //         }
        //     }
        // });

        // Profiles Menu
        if matches!(self.active_screen, Screen::ProfileScreen) {
            egui::SidePanel::right("profiles_panel").show(ctx, |ui| {
                ui.heading("Profiles");

                // Safely resolve selection, then take owned copies (no &self borrows kept)
                let Some(rom_idx) = self.selected_rom_index else {
                    ui.label("Select a game to manage its profiles.");
                    return;
                };

                // Clone the ROM row so we don't hold &self.roms[...] across the UI
                let rom = match self.roms.get(rom_idx).cloned() {
                    Some(r) => r,
                    None => {
                        ui.label("Invalid selection.");
                        return;
                    }
                };

                // Clone paths we need (PathBuf clone is cheap enough here)
                let inst_saves = self.instances[self.selected_idx].saves.clone();

                // Clone the profile names so we can mutate self while iterating
                let names: Vec<String> = self.profiles.clone();

                // Draw the list without borrowing self.profiles
                egui::ScrollArea::vertical()
                    .id_salt("profiles_scroll")
                    .show(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            let is_selected = self.selected_profile == Some(i);
                            let is_active = profile_core::profiles::is_active_profile(
                                &inst_saves,
                                &rom.id,
                                name,
                            );

                            ui.horizontal(|row| {
                                if row.selectable_label(is_selected, name).clicked() {
                                    self.selected_profile = Some(i);
                                    self.rename_profile_name = name.clone();
                                }
                                if is_active {
                                    row.label(
                                        egui::RichText::new("ACTIVE")
                                            .color(egui::Color32::from_rgb(120, 220, 120))
                                            .monospace(),
                                    );
                                }
                            });
                        }
                    });

                ui.separator();

                // Actions: no outstanding &self borrows here, so we can mutate freely
                if ui.button("Set Active").clicked() {
                    if let Some(i) = self.selected_profile {
                        let name = &names[i];
                        if let Err(e) = profile_core::profiles::activate_profile(
                            &self.instances[self.selected_idx],
                            &rom.id,
                            name,
                        ) {
                            self.status_line = format!("Activate failed: {e:#}");
                        } else {
                            self.status_line = format!("Active -> {}", name);
                            // Refresh underlying self.profiles from disk
                            self.refresh_profiles_for_selected();
                        }
                    } else {
                        self.status_line = "Select a profile first.".into();
                    }
                }

                ui.collapsing("Create new profile", |ui| {
                    ui.horizontal(|row| {
                        row.text_edit_singleline(&mut self.new_profile_name);
                        if row.button("Create").clicked() {
                            let name = self.new_profile_name.trim();
                            if name.is_empty() {
                                self.status_line = "Enter a profile name.".into();
                            } else {
                                match profile_core::profiles::create_profile(
                                    &inst_saves,
                                    &rom,
                                    name,
                                ) {
                                    Ok(_pdir) => {
                                        self.status_line = format!("Created '{}'", name);
                                        self.new_profile_name.clear();
                                        self.refresh_profiles_for_selected();
                                    }
                                    Err(e) => self.status_line = format!("Create failed: {e:#}"),
                                }
                            }
                        }
                    });
                });

                ui.collapsing("Rename selected", |ui| {
                    ui.horizontal(|row| {
                        row.text_edit_singleline(&mut self.rename_profile_name);
                        if row.button("Rename").clicked() {
                            if let Some(i) = self.selected_profile {
                                let old = &names[i];
                                let new = self.rename_profile_name.trim();
                                if new.is_empty() {
                                    self.status_line = "Enter a new name.".into();
                                } else {
                                    match profile_core::profiles::rename_profile(
                                        &inst_saves,
                                        &rom.id,
                                        old,
                                        new,
                                    ) {
                                        Ok(()) => {
                                            self.status_line =
                                                format!("Renamed '{}' -> '{}'", old, new);
                                            self.refresh_profiles_for_selected();
                                        }
                                        Err(e) => {
                                            self.status_line = format!("Rename failed: {e:#}")
                                        }
                                    }
                                }
                            } else {
                                self.status_line = "Select a profile first.".into();
                            }
                        }
                    });
                });

                ui.collapsing("Delete selected", |ui| {
                    if ui.button("Move to Trash").clicked() {
                        if let Some(i) = self.selected_profile {
                            let name = &names[i];
                            match profile_core::profiles::delete_profile_safe(
                                &inst_saves,
                                &rom.id,
                                name,
                            ) {
                                Ok(()) => {
                                    self.status_line = format!("Deleted '{}'", name);
                                    self.refresh_profiles_for_selected();
                                }
                                Err(e) => self.status_line = format!("Delete failed: {e:#}"),
                            }
                        } else {
                            self.status_line = "Select a profile first.".into();
                        }
                    }
                    ui.label("Profiles are moved to Profiles/_trash for safety.");
                });

                ui.separator();

                // Backup/Export selected
                ui.collapsing("Backup/Export", |ui| {
                    if let Some(pi) = self.selected_profile {
                        let name = &self.profiles[pi];
                        if ui.button("Export to backup").clicked() {
                            match profile_core::profiles::backup_profile(&inst_saves, &rom.id, name)
                            {
                                Ok(path) => {
                                    self.status_line = format!("Backup -> {}", path.display())
                                }
                                Err(e) => self.status_line = format!("Backup failed: {e:#}"),
                            }
                        }
                    } else {
                        ui.label("Select a profile to export.");
                    }
                });
            });
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Games");

                // Optional search
                ui.horizontal(|row| {
                    row.label("Filter:");
                    row.text_edit_singleline(&mut self.filter);
                    row.checkbox(&mut self.show_only_shortcuts, "Only Steam shortcuts");
                    if row.button("Refresh Steam").clicked() {
                        self.refresh_integration();
                    }
                });
                let rows = self.build_rom_rows();
                // list from self.roms (store it in AppState)
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // record intent only (don’t mutate `self` here)
                    let mut clicked_idx: Option<usize> = None;

                    for r in &rows {
                        let selected = self.selected_rom_index == Some(r.index);

                        // Draw each row
                        let clicked = ui
                            .horizontal(|row| {
                                let resp = row.selectable_label(selected, &r.title);
                                // Subtitle
                                row.label(egui::RichText::new(&r.subtitle).italics().weak());

                                // Badges
                                if r.needs_patch {
                                    row.label(
                                        egui::RichText::new("needs patch")
                                            .color(egui::Color32::from_rgb(240, 180, 80))
                                            .monospace(),
                                    );
                                } else if r.has_shortcut {
                                    row.label(
                                        egui::RichText::new("ok")
                                            .color(egui::Color32::from_rgb(120, 220, 120))
                                            .monospace(),
                                    );
                                }
                                resp.clicked()
                            })
                            .inner;
                        if clicked {
                            clicked_idx = Some(r.index);
                        }
                    }

                    // After the loop, apply the mutation (now the borrow of self.roms is over)
                    if let Some(i) = clicked_idx {
                        self.selected_rom_index = Some(i);
                        self.refresh_profiles_for_selected();
                    }
                });

                ui.separator();

                // Safely read the selection
                if let Some(idx) = self.selected_rom_index {
                    if let Some(rom) = self.roms.get(idx) {
                        ui.heading("Details");
                        ui.label(format!("Title: {}", rom.label));
                        ui.label(format!("Path: {}", rom.content_path.display()));
                        // TODO Place per-ROM actions here (Set active, Backup, etc.)
                    } else {
                        // Selection became invalid (e.g. after rescan). Clear it.
                        self.selected_rom_index = None;
                    }
                } else {
                    ui.label("Select a game to see details.");
                }
            });
        }

        // ROM directories screen
        if matches!(self.active_screen, Screen::RootsScreen) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("ROM Directories");
                });
                ui.separator();
                if ui.button("Add ROM directory").clicked() {}
                let mut to_remove: Option<usize> = None;
                for (idx, root) in self.cfg.rom_roots.iter().enumerate() {
                    ui.horizontal(|row| {
                        row.label(root);
                        if row.button("Remove").clicked() {
                            to_remove = Some(idx);
                        }
                    });
                }
                if let Some(idx) = to_remove {
                    self.cfg.rom_roots.remove(idx);
                }
            });
        }
        // RA instances screen
        if matches!(self.active_screen, Screen::RAInstancesScreen) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("RetroArch Instances");
                for (i, inst) in self.instances.iter().enumerate() {
                    let label = match inst.kind {
                        profile_core::retroarch::RaKind::Native => "Native",
                        _ => "Flatpak",
                    };
                    if ui
                        .selectable_label(
                            i == self.selected_idx,
                            format!("{label}: {}", inst.base.display()),
                        )
                        .clicked()
                    {
                        self.selected_idx = i;
                        // reload cfg for this instance
                        let saves = &self.instances[self.selected_idx].saves;
                        self.cfg = profile_core::config::load_app_config(saves).unwrap_or_default();
                        self.cfg.instance_kind = self.instances[self.selected_idx].kind;
                        self.rom_roots_expanded =
                            profile_core::config::expanded_rom_roots(&self.cfg);
                    }
                }
            });
        }
        // Settings screen
        if matches!(self.active_screen, Screen::SettingsScreen) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Settings & Utilities");
            });
        }
        if self.show_rom_select_modal {
            egui::Modal::new(egui::Id::new("Modal ROM UI")).show(ctx, |ui| {
                ui.label("ROM directory to be added:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.rom_dir_to_add);
                    if ui.button("Add").clicked() {
                        let rom_dir_to_add = self.rom_dir_to_add.clone();
                        self.cfg.rom_roots.push(rom_dir_to_add.into());
                        let saves = &self.instances[self.selected_idx].saves;
                        if let Err(e) = profile_core::config::save_app_config(
                            saves,
                            self.cfg.clone(),
                            self.instances[self.selected_idx].kind,
                        ) {
                            self.status_line = format!("Save failed: {e:#}");
                        } else {
                            self.rom_roots_expanded =
                                profile_core::config::expanded_rom_roots(&self.cfg);
                            self.status_line = "Config saved".into();
                        }
                        self.show_rom_select_modal = false;
                    }
                });
                ui.add_space(10.0);
                if ui.button("Cancel").clicked() {
                    self.show_rom_select_modal = false;
                }
            });
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_fullscreen(true),
        ..Default::default()
    };
    eframe::run_native(
        "Retro Profiles - Picker",
        options,
        Box::new(|cc| Ok(Box::new(AppState::new(cc)))),
    )
}
