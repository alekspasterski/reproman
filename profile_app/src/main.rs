mod controller;
mod navigation;

use controller::{Action as PadAction, GamepadManager};
use egui::{FontData, FontDefinitions, FontFamily};
use egui::{FontId, TextStyle};
use navigation::{Dir, NavRegExt, NavigationSystem};
pub(crate) use profile_core::{roms, steam};
use std::sync::{Mutex, MutexGuard};

// Fixed height (in points) for the ROM details panel on the Profile screen
const ROM_DETAILS_PANEL_HEIGHT: f32 = 140.0;
// Navigation layout constants
const ROM_LIST_COL: u16 = 0;
const RIGHT_PANEL_COL: u16 = 3;
const ROM_LIST_ROW_BASE: u16 = 10; // offset to separate header controls from ROM rows

#[derive(Copy, Clone, PartialEq)]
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
    status_line: Mutex<String>,
    instances: Vec<profile_core::retroarch::RaInstance>,
    selected_idx: usize, // which instance we're managing
    cfg: profile_core::config::AppConfig,
    rom_roots_expanded: Vec<std::path::PathBuf>,
    roms: Mutex<Vec<profile_core::roms::RomEntry>>,
    selected_rom_index: Option<usize>,
    filter: String,
    profiles: Vec<String>,
    selected_profile: Option<usize>,
    new_profile_name: String,
    rename_profile_name: String,
    integration: Mutex<std::collections::HashMap<roms::GameId, steam::IntegrationStatus>>,
    show_only_shortcuts: bool,
    show_rom_select_modal: bool,
    show_create_modal: bool,
    show_rename_modal: bool,
    show_delete_modal: bool,
    rom_dir_to_add: String,
    fonts: FontDefinitions,
    active_screen: Screen,
    colors: Colorscheme,
    nav_system: navigation::NavigationSystem,
    con_system: Option<controller::GamepadManager>,
    last_screen: Option<Screen>,
    last_rom_row: Option<u16>,
    pending_focus_right_panel: bool,
    profiles_target_width: f32,
    profiles_width: f32,
    // Shared animation state for side + bottom panels
    panels_anim_from: f32,
    panels_anim_to: f32,
    panels_anim_start: f64,
    panels_anim_duration: f32,
    last_selected_rom_index: Option<usize>,
    // Background ROM scan result channel
    scan_rx: Option<std::sync::mpsc::Receiver<ScanMsg>>,
    ongoing_scan: bool,
}

// Messages from background ROM scan worker
enum ScanMsg {
    Done(
        Vec<profile_core::roms::RomEntry>,
        std::collections::HashMap<roms::GameId, steam::IntegrationStatus>,
    ),
    Error(String),
}

impl AppState {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Deck-friendly scale is optional here
        cc.egui_ctx.set_pixels_per_point(3.0);

        let mut s = Self {
            fullscreen: true,
            status_line: Mutex::new("Initializing...".into()),
            instances: Vec::new(),
            selected_idx: 0,
            cfg: Default::default(),
            rom_roots_expanded: Vec::new(),
            roms: Mutex::new(Vec::new()),
            selected_rom_index: None,
            filter: String::new(),
            // Profiles panel state
            profiles: Vec::new(),
            selected_profile: None,
            new_profile_name: String::new(),
            rename_profile_name: String::new(),
            integration: Mutex::new(std::collections::HashMap::new()),
            show_only_shortcuts: true, // By default show only ROMs with Steam shortcuts
            show_rom_select_modal: false,
            show_create_modal: false,
            show_rename_modal: false,
            show_delete_modal: false,
            rom_dir_to_add: String::new(),
            fonts: FontDefinitions::default(),
            active_screen: Screen::ProfileScreen,
            colors: Colorscheme {
                // OLED-optimized retro palette
                // - True black background to reduce power and increase contrast
                // - Neon accents for retro vibe
                // - Low-alpha fills to avoid large bright areas
                background_color: egui::Color32::from_rgb(0x00, 0x00, 0x00), // pure black
                unfocused_button_color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 0), // transparent (outline-only)
                focused_button_color: egui::Color32::from_rgba_unmultiplied(0x00, 0xFF, 0x99, 22), // soft neon green glow
                unfocused_button_text_color: egui::Color32::from_rgb(0x00, 0xE5, 0xFF), // cyan
                focused_button_text_color: egui::Color32::from_rgb(0x39, 0xFF, 0x14), // neon green
                accent_color: egui::Color32::from_rgb(0x00, 0xFF, 0x99),              // minty green
            },
            nav_system: NavigationSystem::new(),
            con_system: match GamepadManager::new() {
                Ok(g) => Some(g),
                Err(_) => None,
            },
            last_screen: None,
            last_rom_row: None,
            pending_focus_right_panel: false,
            profiles_target_width: 300.0,
            profiles_width: 0.0,
            panels_anim_from: 0.0,
            panels_anim_to: 0.0,
            panels_anim_start: 0.0,
            panels_anim_duration: 0.30, // slowed by ~20%
            last_selected_rom_index: None,
            scan_rx: None,
            ongoing_scan: false,
        };

        if let Err(e) = s.init_core() {
            s.set_status_line(format!("Init failed: {e:#}"));
        } else {
            s.set_status_line("Ready".into());
        }
        s
    }

    // Draw horizontally auto-scrolling text (marquee) if it doesn't fit in the given width.
    fn marquee_text(&self, ui: &mut egui::Ui, _id: egui::Id, text: &str, max_width: f32, color: egui::Color32) {
        let font_id = TextStyle::Body.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font_id, color);
        let text_size = galley.size();
        // If it fits, only allocate the space needed so following widgets (badges) align nicely.
        if text_size.x <= max_width {
            let (rect, _resp) = ui.allocate_exact_size(egui::vec2(text_size.x, text_size.y), egui::Sense::hover());
            ui.painter().galley(rect.left_top(), galley, color);
            return;
        }

        // Otherwise, allocate the full width and animate a scrolling marquee.
        let width = max_width.max(1.0);
        let (rect, _resp) = ui.allocate_exact_size(egui::vec2(width, text_size.y), egui::Sense::hover());
        let painter = ui.painter().with_clip_rect(rect);

        let gap = 32.0f32;
        let total = text_size.x + gap;
        // Tie scroll speed to screen size (points/sec), not pixels.
        // Roughly move ~8% of screen width per second, with a floor for tiny windows.
        let screen_w = ui.ctx().screen_rect().width().max(1.0);
        let speed = (screen_w * 0.08).max(40.0);
        let pause = 1.0f32; // seconds to pause after a full scroll cycle
        let t = ui.input(|i| i.time as f32);
        let cycle = total / speed; // time to move one full cycle
        let period = cycle + pause;
        let tm = t % period;
        let offset = if tm < cycle { tm * speed } else { total };

        let mut x = rect.left() - offset;
        let y = rect.top();
        while x < rect.right() {
            painter.galley(egui::pos2(x, y), galley.clone(), color);
            x += total;
        }
    }

    fn set_status_line(&self, msg: String) {
        match self.status_line.lock() {
            Ok(mut a) => {
                *a = msg.clone();
            }
            Err(e) => {
                *e.into_inner() = msg;
            }
        };
    }

    fn get_roms(&self) -> MutexGuard<'_, Vec<profile_core::roms::RomEntry>> {
        self.roms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_roms(&self, roms: Vec<profile_core::roms::RomEntry>) {
        let guard = self.roms.lock();
        match guard {
            Ok(mut g) => {
                *g = roms;
            }
            Err(e) => {
                *e.into_inner() = roms;
            }
        }
    }

    fn get_integration(
        &self,
    ) -> MutexGuard<'_, std::collections::HashMap<roms::GameId, steam::IntegrationStatus>> {
        self.integration
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_integration(
        &self,
        integration: std::collections::HashMap<roms::GameId, steam::IntegrationStatus>,
    ) {
        let guard = self.integration.lock();
        match guard {
            Ok(mut g) => {
                *g = integration;
            }
            Err(e) => {
                *e.into_inner() = integration;
            }
        }
    }

    fn init_core(&mut self) -> anyhow::Result<()> {
        self.instances = profile_core::retroarch::detect_instances();
        if self.instances.is_empty() {
            self.set_status_line("No RetroArch instances found".into());
            return Ok(());
        }
        // Prefer Flatpak if present; otherwise first
        self.selected_idx = self
            .instances
            .iter()
            .position(|i| matches!(i.kind, profile_core::retroarch::RaKind::Flatpak))
            .unwrap_or(0);

        let saves = &self.instances[self.selected_idx].saves.clone();
        self.cfg = profile_core::config::load_app_config(saves).unwrap_or_default();
        self.cfg.instance_kind = self.instances[self.selected_idx].kind;
        self.rom_roots_expanded = profile_core::config::expanded_rom_roots(&self.cfg);
        self.selected_rom_index = None; // Start from top by default; TODO Persist between sessions?
        self.refresh_profiles_for_selected();
        self.set_roms(profile_core::roms::load_rom_database(saves).unwrap());
        self.refresh_integration();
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
            None => self.set_status_line("Error occured while processing fonts".into()),
        }
        match self.fonts.families.get_mut(&FontFamily::Monospace) {
            Some(f) => f.insert(0, "pixel_font".to_owned()),
            None => self.set_status_line("Error occured while processing fonts".into()),
        }
        Ok(())
    }

    // Compute a shared animation progress [0..1] for panels based on selection visibility.
    fn panels_anim_t(&mut self, ctx: &eframe::egui::Context, visible: bool) -> f32 {
        let target = if visible { 1.0 } else { 0.0 };
        // Start a new animation if target changed
        if (target - self.panels_anim_to).abs() > f32::EPSILON {
            // Current t becomes the new from
            let now_t = self.current_panels_t(ctx);
            self.panels_anim_from = now_t;
            self.panels_anim_to = target;
            self.panels_anim_start = ctx.input(|i| i.time);
        }
        self.current_panels_t(ctx)
    }

    fn current_panels_t(&self, ctx: &eframe::egui::Context) -> f32 {
        let now = ctx.input(|i| i.time);
        let dt =
            ((now - self.panels_anim_start) as f32 / self.panels_anim_duration).clamp(0.0, 1.0);
        // Cubic ease-in-out
        let u = if dt < 0.5 {
            4.0 * dt * dt * dt
        } else {
            1.0 - (-2.0 * dt + 2.0).powi(3) / 2.0
        };
        self.panels_anim_from + (self.panels_anim_to - self.panels_anim_from) * u
    }

    fn refresh_profiles_for_selected(&mut self) {
        self.profiles.clear();
        self.selected_profile = None;
        if let Some(rom_idx) = self.selected_rom_index {
            let rom_id = {
                let roms = self.get_roms();
                if let Some(rom) = roms.get(rom_idx) {
                    rom.id.clone()
                } else {
                    self.set_status_line(format!("List profiles failed"));
                    return;
                }
            };
            let inst = &self.instances[self.selected_idx];
            match profile_core::profiles::list_profiles(&inst.saves, &rom_id) {
                Ok(mut names) => {
                    names.sort_unstable();
                    self.profiles = names;
                    // Preselect active if we can detect it
                    for (i, name) in self.profiles.iter().enumerate() {
                        if profile_core::profiles::is_active_profile(&inst.saves, &rom_id, name) {
                            self.selected_profile = Some(i);
                            self.rename_profile_name = name.clone();
                            break;
                        }
                    }
                }
                Err(e) => {
                    self.set_status_line(format!("List profiles failed: {e:#}"));
                }
            }
        }
    }

    fn scan_roms(&mut self) {
        self.ongoing_scan = true;
        let (tx, rx) = std::sync::mpsc::channel();
        let cfg = self.cfg.clone();
        let instances = self.instances.clone();
        let selected_idx = self.selected_idx;
        let known = self.get_roms().clone();
        self.set_status_line("Scanning ROMs...".into());
        let _ = std::thread::spawn(move || {
            let res = profile_core::roms::scan_roms_and_init_profiles(
                &cfg,
                &instances,
                &selected_idx,
                &known,
            );
            match res {
                Ok((r, i)) => {
                    let _ = tx.send(ScanMsg::Done(r, i));
                }
                Err(e) => {
                    let _ = tx.send(ScanMsg::Error(format!(
                        "ROM scan and init failed with {e:#}"
                    )));
                }
            }
        });
        self.scan_rx = Some(rx);
    }

    fn refresh_integration(&mut self) {
        if self.instances.is_empty() {
            return;
        }
        let inst = &self.instances[self.selected_idx];
        match steam::map_roms_to_shortcuts(&self.get_roms(), inst) {
            Ok(m) => self.set_integration(m),
            Err(e) => self.set_status_line(format!("Steam scan failed: {e:#}")),
        }
    }

    fn build_rom_rows(&self) -> Vec<RomRowVM> {
        let filter = self.filter.to_lowercase();
        let mut rows = Vec::new();

        // 1) Choose exactly one ROM per GameId, preferring one that has a Steam shortcut
        use std::collections::HashMap;
        let roms = self.get_roms();
        let integration_guard = self.get_integration();
        let mut chosen: HashMap<roms::GameId, (usize, bool)> = HashMap::new(); // id -> (index, has_shortcut)

        for (i, rom) in roms.iter().enumerate() {
            let has_shortcut = integration_guard
                .get(&rom.id)
                .map_or(false, |s| !s.hits.is_empty());
            match chosen.get(&rom.id) {
                None => {
                    chosen.insert(rom.id.clone(), (i, has_shortcut));
                }
                Some((_, prev_has_shortcut)) => {
                    // Prefer an entry that has a shortcut
                    if !*prev_has_shortcut && has_shortcut {
                        chosen.insert(rom.id.clone(), (i, has_shortcut));
                    }
                }
            }
        }

        // 2) Build rows from chosen representatives, apply filter/flags, compute titles
        for (id, (i, has_shortcut)) in chosen.into_iter() {
            let rom = &roms[i];
            if !filter.is_empty() && !rom.label.to_lowercase().contains(&filter) {
                continue;
            }
            if self.show_only_shortcuts && !has_shortcut {
                continue;
            }

            let integration = integration_guard.get(&id).cloned();
            // Prefer Steam shortcut name if present
            let title = integration
                .clone()
                .and_then(|s| s.hits.first().cloned())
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
                title: title.to_string(),
                subtitle,
                has_shortcut,
                needs_patch,
                rom: rom.clone(),
            });
        }

        // 3) Sort "with shortcut" first, then by title
        rows.sort_by(|a, b| {
            (b.has_shortcut as u8)
                .cmp(&(a.has_shortcut as u8))
                .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        rows
    }

    fn save_config(&self) -> anyhow::Result<()> {
        profile_core::config::save_app_config(
            &self.instances[self.selected_idx].saves,
            self.cfg.clone(),
            self.instances[self.selected_idx].kind,
        )
    }

    fn patch_rom_shortcuts(&mut self) -> () {
        // Suggest closing Steam
        let inst = &self.instances[self.selected_idx];
        let vdfs = profile_core::steam::find_shortcuts_files();
        let mut total_changed = 0usize;
        let mut total_missing = 0usize;
        {
            let roms = &self.get_roms();

            // Ensure defaults + active exist ONLY for ROMs that already have a Steam shortcut
            match profile_core::steam::map_roms_to_shortcuts(roms, inst) {
                Ok(map) => {
                    self.set_integration(map.clone());
                    for rom in roms.iter() {
                        let has_shortcut = map.get(&rom.id).map_or(false, |s| !s.hits.is_empty());
                        if has_shortcut {
                            if let Err(e) =
                                profile_core::profiles::ensure_default_and_activate_if_missing(
                                    &inst, rom,
                                )
                            {
                                self.set_status_line(format!(
                                    "Init default failed for {}: {e:#}",
                                    rom.label
                                ));
                            }
                        }
                    }
                }
                Err(e) => {
                    self.set_status_line(format!("Steam scan failed: {e:#}"));
                }
            }

            for vdf in vdfs {
                match profile_core::steam::patch_shortcuts_for_roms(&vdf, &roms, inst) {
                    Ok(rep) => {
                        total_changed += rep.changed;
                        total_missing += rep.missing_roms.len();
                    }
                    Err(e) => {
                        self.set_status_line(format!("Patch failed for {}: {e:#}", vdf.display()))
                    }
                }
            }
            self.set_status_line(format!(
                "Patched {total_changed} entries; {total_missing} ROMs have no Steam shortcut"
            ));
        }
        self.refresh_integration();
    }
    // Just one
    fn patch_rom_shortcut(&mut self, rom: &profile_core::roms::RomEntry) -> () {
        let vdfs = profile_core::steam::find_shortcuts_files();
        let inst = &self.instances[self.selected_idx];

        match profile_core::steam::map_roms_to_shortcuts(std::slice::from_ref(&rom), inst) {
            Ok(m) => {
                let has_shortcut = m.get(&rom.id).map_or(false, |s| !s.hits.is_empty());
                if has_shortcut {
                    if let Err(e) =
                        profile_core::profiles::ensure_default_and_activate_if_missing(&inst, &rom)
                    {
                        self.set_status_line(format!(
                            "Init default failed for {}: {e:#}",
                            &rom.label
                        ));
                    }
                }
            }
            Err(e) => {
                self.set_status_line(format!("Steam scan failed: {e:#}"));
            }
        }
        for vdf in vdfs {
            match profile_core::steam::patch_shortcuts_for_roms(
                &vdf,
                std::slice::from_ref(&rom),
                inst,
            ) {
                Ok(a) => {
                    self.set_status_line(format!("Patched {}", rom.label));
                }
                Err(e) => {
                    self.set_status_line(format!("Patch failed for {}: {e:#}", vdf.display()));
                }
            }
        }
        self.refresh_integration();
    }

    fn paint_overlays_in_ui(&mut self, ui: &mut egui::Ui) -> () {
        {
            let focused_stroke = egui::Stroke {
                color: self.colors.accent_color,
                width: 1.2,
            };
            let faint_color = egui::Color32::from_rgba_unmultiplied(
                self.colors.accent_color.r(),
                self.colors.accent_color.g(),
                self.colors.accent_color.b(),
                40,
            );
            let unfocused_stroke = egui::Stroke {
                color: faint_color,
                width: 1.0,
            };
            self.nav_system
                .paint_overlays_in_ui(ui, focused_stroke, unfocused_stroke);
        }
    }
}

struct RomRowVM {
    index: usize,
    title: String,    // Display name - Steam name (if available, else ROM label)
    subtitle: String, // Filename or path for context
    has_shortcut: bool,
    needs_patch: bool,
    rom: profile_core::roms::RomEntry,
}

impl eframe::App for AppState {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        // Apply results from background ROM scan, if any
        if let Some(rx) = &self.scan_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ScanMsg::Done(r, i) => {
                        self.set_roms(r.clone());
                        // Save the roms into a JSON file so that we don't
                        // have to recompute hashes on each boot
                        let saves = &self.instances[self.selected_idx].saves.clone();
                        profile_core::roms::save_rom_database(saves, r);
                        self.set_integration(i);
                        self.set_status_line(format!("Scanned {} ROMs", self.get_roms().len()));
                        self.ongoing_scan = false;
                    }
                    ScanMsg::Error(msg) => {
                        self.set_status_line(msg);
                        self.ongoing_scan = false;
                    }
                }
            }
        }
        // Reset focus if screen changed
        if self.last_screen != Some(self.active_screen) {
            self.nav_system.reset_focus();
            self.last_screen = Some(self.active_screen);
        }
        // Pump any pending synthetic inputs (click press/release) before building UI
        self.nav_system.pump_input(ctx);
        // repaint every frame to process controller repeats
        ctx.request_repaint();
        self.nav_system.begin_frame();
        ctx.set_fonts(self.fonts.clone());
        // Global style and visuals: OLED retro theme
        let mut style = egui::Style {
            spacing: egui::Spacing {
                item_spacing: egui::Vec2::from((7.0, 7.0)),
                ..Default::default()
            },
            visuals: egui::Visuals {
                dark_mode: true,
                override_text_color: Some(egui::Color32::from_rgb(170, 240, 210)), // soft greenish text
                hyperlink_color: self.colors.accent_color,
                faint_bg_color: egui::Color32::from_rgb(10, 10, 10),
                extreme_bg_color: self.colors.background_color,
                widgets: egui::style::Widgets {
                    noninteractive: egui::style::WidgetVisuals {
                        bg_fill: self.colors.unfocused_button_color,
                        weak_bg_fill: self.colors.focused_button_color,
                        bg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 1.0,
                        },
                        corner_radius: egui::CornerRadius::same(0),
                        expansion: 0.0,
                        fg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 1.0,
                        },
                    },
                    inactive: egui::style::WidgetVisuals {
                        bg_fill: self.colors.background_color,
                        weak_bg_fill: self.colors.background_color,
                        bg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 0.0,
                        },
                        corner_radius: egui::CornerRadius::same(0),
                        expansion: 0.0,
                        fg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 1.0,
                        },
                    },
                    hovered: egui::style::WidgetVisuals {
                        bg_fill: self.colors.background_color,
                        weak_bg_fill: self.colors.focused_button_color,
                        bg_stroke: egui::Stroke {
                            color: self.colors.background_color,
                            width: 0.0,
                        },
                        corner_radius: egui::CornerRadius::same(0),
                        expansion: 0.0,
                        fg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 1.0,
                        },
                    },
                    active: egui::style::WidgetVisuals {
                        bg_fill: self.colors.focused_button_color,
                        weak_bg_fill: self.colors.focused_button_color,
                        bg_stroke: egui::Stroke {
                            color: self.colors.background_color,
                            width: 0.0,
                        },
                        corner_radius: egui::CornerRadius::same(0),
                        expansion: 0.0,
                        fg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 1.0,
                        },
                    },
                    open: egui::style::WidgetVisuals {
                        bg_fill: self.colors.background_color,
                        weak_bg_fill: self.colors.background_color,
                        bg_stroke: egui::Stroke {
                            color: self.colors.background_color,
                            width: 0.0,
                        },
                        corner_radius: egui::CornerRadius::same(0),
                        expansion: 0.0,
                        fg_stroke: egui::Stroke {
                            color: self.colors.accent_color,
                            width: 1.0,
                        },
                    },
                },
                selection: egui::style::Selection {
                    bg_fill: egui::Color32::from_rgba_unmultiplied(0x00, 0xFF, 0x99, 60),
                    stroke: egui::Stroke {
                        color: self.colors.accent_color,
                        width: 1.0,
                    },
                },
                window_corner_radius: egui::CornerRadius::ZERO,
                window_fill: self.colors.background_color,
                panel_fill: self.colors.background_color,
                ..Default::default()
            },
            ..Default::default()
        };

        // Retro-friendly text sizes (scaled by pixels_per_point above)
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(22.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(18.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(18.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(18.0, FontFamily::Monospace),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(14.0, FontFamily::Proportional),
        );

        ctx.set_style(style);

        // Subtle scanline background for retro feel (very low alpha for OLED)
        {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let rect = ctx.screen_rect();
            let color = egui::Color32::from_rgba_unmultiplied(0x00, 0xFF, 0x99, 10); // faint mint
            let stroke = egui::Stroke::new(1.0, color);
            let mut y = rect.top();
            let step = 3.0; // points (scaled by pixels_per_point)
            while y < rect.bottom() {
                painter.line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    stroke,
                );
                y += step;
            }
        }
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
            let label_text = self.status_line.try_lock();
            match label_text {
                Ok(txt) => {
                    ui.label(txt.clone());
                }
                Err(e) => {
                    ui.label("".to_string());
                }
            }
        });

        // Profiles Menu
        if matches!(self.active_screen, Screen::ProfileScreen) {
            // Shared animation progress for side + bottom panels (slower by ~20%)
            let panel_visible = self.selected_rom_index.is_some();
            let shared_t = self.panels_anim_t(ctx, panel_visible);

            // Bottom panel: animated height
            let details_h = ROM_DETAILS_PANEL_HEIGHT * shared_t;
            if details_h > 1.0 {
                egui::TopBottomPanel::bottom("rom_details_panel")
                    .resizable(false)
                    .max_height(details_h)
                    .show_separator_line(true)
                    .show(ctx, |ui| {
                        // Use cached selection while animating out so content doesn't vanish instantly
                        let display_idx = self.selected_rom_index.or(self.last_selected_rom_index);
                        if let Some(idx) = display_idx {
                            if let Some(rom) = self.get_roms().get(idx) {
                                ui.heading("Details");
                                ui.label(format!("Title: {}", rom.label));
                                ui.horizontal(|row| {
                                    row.label("Path:");
                                    let w = row.available_width();
                                    let id = egui::Id::new(("marquee_path", &rom.id));
                                    let text = rom.content_path.display().to_string();
                                    let color = row.visuals().text_color();
                                    self.marquee_text(row, id, &text, w, color);
                                });
                            }
                        }
                    });
            }
            // When fully collapsed and nothing selected, drop the cache
            if shared_t == 0.0 && self.selected_rom_index.is_none() {
                self.last_selected_rom_index = None;
            }

            // Slide-in profiles panel: visible only when a ROM is selected; width animates
            // Smooth width towards the content-driven target
            let min_w = 260.0f32;
            let max_w = 520.0f32;
            let desired = self.profiles_target_width.clamp(min_w, max_w);
            self.profiles_width = self.profiles_width + (desired - self.profiles_width) * 0.2;
            let panel_w = self.profiles_width * shared_t;

            if panel_w > 1.0 {
                egui::SidePanel::right("profiles_panel")
                    .resizable(false)
                    .min_width(panel_w)
                    .max_width(panel_w)
                    .show(ctx, |ui| {
                        ui.heading("Profiles");

                        // Safely resolve selection, then take owned copies (no &self borrows kept)
                        let Some(rom_idx) = self.selected_rom_index else {
                            ui.label("Select a game to manage its profiles.");
                            return;
                        };

                        // Clone the ROM row so we don't hold &self.roms[...] across the UI
                        let rom = match self.get_roms().get(rom_idx).cloned() {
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
                            .max_width(25.)
                            .show(ui, |ui| {
                                for (i, name) in names.iter().enumerate() {
                                    let is_selected = self.selected_profile == Some(i);
                                    let is_active = profile_core::profiles::is_active_profile(
                                        &inst_saves,
                                        &rom.id,
                                        name,
                                    );

                                    ui.horizontal(|row| {
                                        let resp = row.selectable_label(is_selected, name);
                                        let clicked = resp.clicked();
                                        resp.nav(&mut self.nav_system, 3, i as u16);
                                        if clicked {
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

                                // (Overlays for this area are now painted once at the panel level)
                            });

                        ui.separator();

                        // Actions: no outstanding &self borrows here, so we can mutate freely
                        let set_active_resp = ui.button("Set Active");
                        set_active_resp.nav(
                            &mut self.nav_system,
                            RIGHT_PANEL_COL,
                            (names.len() + 0) as u16,
                        );
                        if set_active_resp.clicked() {
                            if let Some(i) = self.selected_profile {
                                let name = &names[i];
                                if let Err(e) = profile_core::profiles::activate_profile(
                                    &self.instances[self.selected_idx],
                                    &rom.id,
                                    name,
                                ) {
                                    self.set_status_line(format!("Activate failed: {e:#}"));
                                } else {
                                    self.set_status_line(format!("Active -> {}", name));
                                    // Refresh underlying self.profiles from disk
                                    self.refresh_profiles_for_selected();
                                }
                            } else {
                                self.set_status_line("Select a profile first.".into());
                            }
                        }

                        let cr_create = ui.button("Create new profile");
                        cr_create.nav(
                            &mut self.nav_system,
                            RIGHT_PANEL_COL,
                            (names.len() + 1) as u16,
                        );
                        if cr_create.clicked() {
                            self.show_create_modal = true;
                        }

                        let rename_button = ui.button("Rename selected");
                        rename_button.nav(
                            &mut self.nav_system,
                            RIGHT_PANEL_COL,
                            (names.len() + 3) as u16,
                        );
                        if rename_button.clicked() {
                            if let Some(i) = self.selected_profile {
                                // Pre-fill with current name and show modal
                                self.rename_profile_name = names[i].clone();
                                self.show_rename_modal = true;
                            } else {
                                self.set_status_line("Select a profile first.".into());
                            }
                        }

                        let del_open = ui.button("Delete selected");
                        del_open.nav(
                            &mut self.nav_system,
                            RIGHT_PANEL_COL,
                            (names.len() + 5) as u16,
                        );
                        if del_open.clicked() {
                            if self.selected_profile.is_some() {
                                self.show_delete_modal = true;
                            } else {
                                self.set_status_line("Select a profile first.".into());
                            }
                        }

                        ui.separator();

                        // Backup/Export selected
                        let cr_backup = ui.collapsing("Backup/Export", |ui| {
                            if let Some(pi) = self.selected_profile {
                                let name = &self.profiles[pi];
                                let export_resp = ui.button("Export to backup");
                                export_resp.nav(
                                    &mut self.nav_system,
                                    RIGHT_PANEL_COL,
                                    (names.len() + 6) as u16,
                                );
                                if export_resp.clicked() {
                                    match profile_core::profiles::backup_profile(
                                        &inst_saves,
                                        &rom.id,
                                        name,
                                    ) {
                                        Ok(path) => self.set_status_line(format!(
                                            "Backup -> {}",
                                            path.display()
                                        )),
                                        Err(e) => {
                                            self.set_status_line(format!("Backup failed: {e:#}"))
                                        }
                                    }
                                }
                            } else {
                                ui.label("Select a profile to export.");
                            }
                        });
                        cr_backup.header_response.nav(
                            &mut self.nav_system,
                            RIGHT_PANEL_COL,
                            (names.len() + 6) as u16 - 1,
                        );

                        // Update desired width based on content this frame (animate in subsequent frames)
                        self.profiles_target_width = ui.min_size().x.max(min_w).min(max_w);
                        self.paint_overlays_in_ui(ui);
                    });
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Games");

                // Optional search
                ui.horizontal(|row| {
                    row.label("Filter:");
                    let filter_resp = row.text_edit_singleline(&mut self.filter);
                    filter_resp.nav_text(&mut self.nav_system, ROM_LIST_COL, 0);
                });
                ui.horizontal(|row| {
                    let chk_resp =
                        row.checkbox(&mut self.show_only_shortcuts, "Only Steam shortcuts");
                    chk_resp.nav(&mut self.nav_system, 0, 1);
                    let refresh_btn = row.button("Refresh Steam");
                    refresh_btn.nav(&mut self.nav_system, 1, 1);
                    if refresh_btn.clicked() {
                        self.refresh_integration();
                    }
                    let patch_button = row.button("Patch Steam shortcuts");
                    patch_button.nav(&mut self.nav_system, 2, 1);
                    if patch_button.clicked() {
                        self.patch_rom_shortcuts();
                    }
                    // Paint overlays for header controls, clipped to this header row
                    self.paint_overlays_in_ui(row);
                });
                ui.separator();
                let rows = self.build_rom_rows();
                // list from self.roms (store it in AppState)
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // record intent only (don’t mutate `self` here)
                    let mut clicked_idx: Option<usize> = None;

                    let rom_row_base: u16 = ROM_LIST_ROW_BASE;
                    for (vis_row, r) in rows.iter().enumerate() {
                        let selected = self.selected_rom_index == Some(r.index);
                        // Draw each row
                        let clicked = ui
                            .horizontal(|row| {
                                let resp = row.selectable_label(selected, &r.title);
                                // Subtitle (auto-scroll if truncated). Reserve space for badges to the right
                                let badge_reserve = 140.0; // approximate width needed for badges
                                let sub_w = (row.available_width() - badge_reserve)
                                    .max(100.0)
                                    .min(420.0);
                                let weak = row.visuals().weak_text_color();
                                let sub_id = egui::Id::new(("marquee_subtitle", r.index));
                                self.marquee_text(row, sub_id, &r.subtitle, sub_w, weak);
                                row.add_space(6.0);

                                // Badges
                                if r.needs_patch {
                                    let sl = row.selectable_label(
                                        false,
                                        egui::RichText::new("needs patch")
                                            .color(egui::Color32::from_rgb(240, 180, 80))
                                            .monospace(),
                                    );
                                    // Add to nav
                                    sl.nav(
                                        &mut self.nav_system,
                                        ROM_LIST_COL + 1,
                                        rom_row_base + vis_row as u16,
                                    );
                                    if sl.clicked() {
                                        self.patch_rom_shortcut(&r.rom);
                                    }
                                } else if r.has_shortcut {
                                    row.label(
                                        egui::RichText::new("ok")
                                            .color(egui::Color32::from_rgb(120, 220, 120))
                                            .monospace(),
                                    );
                                }
                                let clicked = resp.clicked();
                                // Register for controller nav in ROM list column (offset rows to avoid clashes with header controls)
                                resp.nav(
                                    &mut self.nav_system,
                                    ROM_LIST_COL,
                                    rom_row_base + vis_row as u16,
                                );
                                clicked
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

                    // Ensure the currently focused game row stays visible when navigating with controller
                    if let Some(node) = self.nav_system.current_node() {
                        // Only auto-scroll for the games list (ROM list column, rows at/after rom_row_base)
                        if node.col == ROM_LIST_COL && node.row >= rom_row_base {
                            let viewport = ui.clip_rect();
                            if !viewport.contains_rect(node.rect) {
                                ui.scroll_to_rect(node.rect, None);
                            }
                        }
                    }

                    // Paint overlays for the ROM list, clipped to this scroll area
                    self.paint_overlays_in_ui(ui);
                });

                // Details moved to dedicated bottom panel with fixed size
            });
        }

        // ROM directories screen
        if matches!(self.active_screen, Screen::RootsScreen) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("ROM Directories");
                });
                ui.separator();
                let add_btn = ui.button("Add ROM directory");
                add_btn.nav(&mut self.nav_system, 0, 0);
                if add_btn.clicked() {
                    self.show_rom_select_modal = true;
                }
                let mut to_remove: Option<usize> = None;
                let iterboi = self.cfg.rom_roots.clone();
                for (idx, root) in iterboi.iter().enumerate() {
                    ui.horizontal(|row| {
                        row.label(root);
                        let rem = row.button("Remove");
                        rem.nav(&mut self.nav_system, 0, (idx + 1) as u16);
                        if rem.clicked() {
                            to_remove = Some(idx);
                        }
                    });
                }
                if let Some(idx) = to_remove {
                    self.cfg.rom_roots.remove(idx);
                    match self.save_config() {
                        Ok(()) =>  {
                            // Update expanded roots and rescan after config change
                            self.rom_roots_expanded =
                                profile_core::config::expanded_rom_roots(&self.cfg);
                            // Rescan all dirs now that config is updated
                            self.scan_roms();
                        },
                        Err(e) => {
                            self.set_status_line(format!("Error writing config: {e}"));
                        },
                    }
                }
                self.paint_overlays_in_ui(ui);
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
                    let resp = ui.selectable_label(
                        i == self.selected_idx,
                        format!("{label}: {}", inst.base.display()),
                    );
                    let clicked = resp.clicked();
                    let _ = resp.nav(&mut self.nav_system, 0, i as u16);
                    if clicked {
                        self.selected_idx = i;
                        // reload cfg for this instance
                        let saves = &self.instances[self.selected_idx].saves;
                        self.cfg = profile_core::config::load_app_config(saves).unwrap_or_default();
                        self.cfg.instance_kind = self.instances[self.selected_idx].kind;
                        self.rom_roots_expanded =
                            profile_core::config::expanded_rom_roots(&self.cfg);
                    }
                }
                self.paint_overlays_in_ui(ui);
            });
        }
        // Settings screen
        if matches!(self.active_screen, Screen::SettingsScreen) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Settings & Utilities");
                self.paint_overlays_in_ui(ui);
            });
        }
        if self.show_rom_select_modal {
            egui::Modal::new(egui::Id::new("Modal ROM UI")).show(ctx, |ui| {
                self.nav_system.begin_frame();
                ui.label("ROM directory to be added:");
                ui.horizontal(|ui| {
                    let text = ui.text_edit_singleline(&mut self.rom_dir_to_add);
                    text.nav(&mut self.nav_system, 99, 0);
                    let add = ui.button("Add");
                    add.nav(&mut self.nav_system, 100, 0);
                    if add.clicked() {
                        let rom_dir_to_add = self.rom_dir_to_add.clone();
                        self.cfg.rom_roots.push(rom_dir_to_add.into());
                        // TODO No guard in case there is no RetroArch instace
                        let saves = &self.instances[self.selected_idx].saves;
                        if let Err(e) = profile_core::config::save_app_config(
                            saves,
                            self.cfg.clone(),
                            self.instances[self.selected_idx].kind,
                        ) {
                            self.set_status_line(format!("Save failed: {e:#}"));
                        } else {
                            self.rom_roots_expanded =
                                profile_core::config::expanded_rom_roots(&self.cfg);
                            self.set_status_line("Config saved".into());
                        }
                        // Rescan all dirs
                        self.refresh_integration();
                        self.scan_roms();
                        self.show_rom_select_modal = false;
                    }
                });
                ui.add_space(10.0);
                let cancel = ui.button("Cancel");
                cancel.nav(&mut self.nav_system, 99, 1);
                if cancel.clicked() {
                    self.show_rom_select_modal = false;
                }
                self.paint_overlays_in_ui(ui);
            });
        }

        if self.show_create_modal {
            egui::Modal::new(egui::Id::new("Modal Create Profile")).show(ctx, |ui| {
                let Some(rom_idx) = self.selected_rom_index else {
                    self.set_status_line("No ROM selected.".into());
                    self.show_create_modal = false;
                    return;
                };
                let rom = self.get_roms()[rom_idx].clone();
                self.nav_system.begin_frame();
                ui.horizontal(|row| {
                    let text_resp = row.text_edit_singleline(&mut self.new_profile_name);
                    text_resp.nav(&mut self.nav_system, 1, 1 as u16);
                    let create_resp = row.button("Create");
                    create_resp.nav(&mut self.nav_system, 2, 1 as u16);
                    let cancel_resp = row.button("Cancel");
                    cancel_resp.nav(&mut self.nav_system, 3, 1 as u16);
                    if cancel_resp.clicked() {
                        self.show_create_modal = false;
                    }
                    if create_resp.clicked() {
                        let name = self.new_profile_name.trim();
                        if name.is_empty() {
                            self.set_status_line("Enter a profile name.".into());
                        } else {
                            match profile_core::profiles::create_profile(
                                &self.instances[self.selected_idx].saves,
                                &rom,
                                name,
                            ) {
                                Ok(_pdir) => {
                                    self.set_status_line(format!("Created '{}'", name));
                                    self.new_profile_name.clear();
                                    self.refresh_profiles_for_selected();
                                }
                                Err(e) => self.set_status_line(format!("Create failed: {e:#}")),
                            }
                            self.show_create_modal = false;
                        }
                    }
                });
                self.paint_overlays_in_ui(ui);
            });
        }

        if self.show_rename_modal {
            egui::Modal::new(egui::Id::new("Modal Rename Profile")).show(ctx, |ui| {
                let Some(rom_idx) = self.selected_rom_index else {
                    self.set_status_line("No ROM selected.".into());
                    self.show_rename_modal = false;
                    return;
                };
                let Some(pi) = self.selected_profile else {
                    self.set_status_line("Select a profile first.".into());
                    self.show_rename_modal = false;
                    return;
                };

                self.nav_system.begin_frame();
                ui.horizontal(|row| {
                    let text_resp = row.text_edit_singleline(&mut self.rename_profile_name);
                    text_resp.nav(&mut self.nav_system, 1, 2 as u16);
                    let rename_resp = row.button("Rename");
                    rename_resp.nav(&mut self.nav_system, 2, 2 as u16);
                    let cancel_resp = row.button("Cancel");
                    cancel_resp.nav(&mut self.nav_system, 3, 2 as u16);
                    if cancel_resp.clicked() {
                        self.show_rename_modal = false;
                    }
                    if rename_resp.clicked() {
                        let new_name = self.rename_profile_name.trim().to_string();
                        if new_name.is_empty() {
                            self.set_status_line("Enter a new name.".into());
                        } else {
                            let old = self.profiles[pi].clone();
                            let rom_id = &self.get_roms()[rom_idx].id.clone();
                            match profile_core::profiles::rename_profile(
                                &self.instances[self.selected_idx].saves,
                                &rom_id,
                                &old,
                                &new_name,
                            ) {
                                Ok(()) => {
                                    self.set_status_line(format!(
                                        "Renamed '{}' -> '{}'",
                                        old, new_name
                                    ));
                                    self.refresh_profiles_for_selected();
                                    // Re-select the renamed profile if present
                                    if let Some(pos) =
                                        self.profiles.iter().position(|n| n == &new_name)
                                    {
                                        self.selected_profile = Some(pos);
                                    }
                                }
                                Err(e) => self.set_status_line(format!("Rename failed: {e:#}")),
                            }
                            self.show_rename_modal = false;
                        }
                    }
                });
                self.paint_overlays_in_ui(ui);
            });
        }

        if self.show_delete_modal {
            egui::Modal::new(egui::Id::new("Modal Delete Profile")).show(ctx, |ui| {
                let Some(rom_idx) = self.selected_rom_index else {
                    self.set_status_line("No ROM selected.".into());
                    self.show_delete_modal = false;
                    return;
                };
                let Some(pi) = self.selected_profile else {
                    self.set_status_line("Select a profile first.".into());
                    self.show_delete_modal = false;
                    return;
                };
                let inst_saves = self.instances[self.selected_idx].saves.clone();
                let rom_id = self.get_roms()[rom_idx].id.clone();
                let prof_name = self.profiles[pi].clone();

                ui.label(format!("Are you sure you want to delete '{}'?", prof_name));
                ui.label("Profiles are moved to Profiles/_trash for safety.");
                ui.add_space(6.0);
                self.nav_system.begin_frame();
                ui.horizontal(|row| {
                    let delete_btn =
                        egui::Button::new("Delete").fill(egui::Color32::from_rgb(180, 60, 60));
                    let delete_resp = row.add(delete_btn);
                    delete_resp.nav(&mut self.nav_system, 1, 3 as u16);
                    if delete_resp.clicked() {
                        match profile_core::profiles::delete_profile_safe(
                            &inst_saves,
                            &rom_id,
                            &prof_name,
                        ) {
                            Ok(()) => {
                                self.set_status_line(format!("Deleted '{}'", prof_name));
                                self.show_delete_modal = false;
                                self.refresh_profiles_for_selected();
                                self.selected_profile = None;
                            }
                            Err(e) => {
                                self.set_status_line(format!("Delete failed: {e:#}"));
                                self.show_delete_modal = false;
                            }
                        }
                    }
                    let cancel = row.button("Cancel");
                    cancel.nav(&mut self.nav_system, 2, 3 as u16);
                    if cancel.clicked() {
                        self.show_delete_modal = false;
                    }
                });
                self.paint_overlays_in_ui(ui);
            });
        }

        // Show "Scanning..." modal.
        if self.ongoing_scan {
            egui::Modal::new(egui::Id::new("Modal ROM Scan")).show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.label("ROM scan is underway...")
                });
            });
        }

        // Per-panel overlays were already painted to respect stacking & clipping

        // If a previous frame requested jumping focus to the right panel, try until success
        if self.pending_focus_right_panel {
            let before = self.nav_system.current_node();
            self.nav_system.focus_first_in_col(ctx, RIGHT_PANEL_COL);
            let after = self.nav_system.current_node();
            if after.is_some() && after.as_ref().unwrap().col == RIGHT_PANEL_COL {
                self.pending_focus_right_panel = false; // success
            }
        }

        // After UI build, ensure focus exists and process gamepad actions
        self.nav_system.ensure_some_focus(ctx);
        if let Some(gp) = self.con_system.as_mut() {
            for a in gp.take_actions() {
                match a {
                    PadAction::Up => self.nav_system.move_dir(ctx, Dir::Up),
                    PadAction::Down => self.nav_system.move_dir(ctx, Dir::Down),
                    PadAction::Left => self.nav_system.move_dir(ctx, Dir::Left),
                    PadAction::Right => self.nav_system.move_dir(ctx, Dir::Right),
                    PadAction::Activate => {
                        if self.active_screen == Screen::ProfileScreen {
                            if let Some(node) = self.nav_system.current_node() {
                                // If a ROM entry is focused in the list, update selection immediately and jump to right panel
                                if node.col == ROM_LIST_COL && node.row >= ROM_LIST_ROW_BASE {
                                    self.last_rom_row = Some(node.row);
                                    let vis_idx = (node.row - ROM_LIST_ROW_BASE) as usize;
                                    let rows = self.build_rom_rows();
                                    if vis_idx < rows.len() {
                                        let rom_idx = rows[vis_idx].index;
                                        let was_none = self.selected_rom_index.is_none();
                                        self.selected_rom_index = Some(rom_idx);
                                        self.last_selected_rom_index = Some(rom_idx);
                                        self.refresh_profiles_for_selected();
                                        if was_none {
                                            // Right panel controls were not registered this frame; focus next frame
                                            self.pending_focus_right_panel = true;
                                        } else {
                                            // Right panel is already present; move focus now
                                            self.nav_system
                                                .focus_first_in_col(ctx, RIGHT_PANEL_COL);
                                        }
                                    }
                                    continue;
                                }
                            }
                        }
                        // Default activation
                        self.nav_system.request_activate();
                    }
                    PadAction::Back => {
                        if self.active_screen == Screen::ProfileScreen {
                            if let Some(node) = self.nav_system.current_node() {
                                if node.col != ROM_LIST_COL {
                                    // Return focus to ROM list; prefer last focused row
                                    if let Some(row) = self.last_rom_row {
                                        if !self.nav_system.focus_exact(ctx, ROM_LIST_COL, row) {
                                            self.nav_system.focus_first_in_col(ctx, ROM_LIST_COL);
                                        }
                                    } else {
                                        self.nav_system.focus_first_in_col(ctx, ROM_LIST_COL);
                                    }
                                    // Hide the profiles side panel by clearing selection
                                    self.selected_rom_index = None;
                                    self.selected_profile = None;
                                    continue;
                                }
                            }
                        }
                        // Default: ESC/back
                        self.nav_system.back(ctx)
                    }
                    PadAction::NextTab => self.active_screen = next_screen(self.active_screen),
                    PadAction::PrevTab => self.active_screen = prev_screen(self.active_screen),
                }
            }
        }
    }
}

fn next_screen(s: Screen) -> Screen {
    match s {
        Screen::ProfileScreen => Screen::RootsScreen,
        Screen::RootsScreen => Screen::RAInstancesScreen,
        Screen::RAInstancesScreen => Screen::SettingsScreen,
        Screen::SettingsScreen => Screen::ProfileScreen,
    }
}

fn prev_screen(s: Screen) -> Screen {
    match s {
        Screen::ProfileScreen => Screen::SettingsScreen,
        Screen::RootsScreen => Screen::ProfileScreen,
        Screen::RAInstancesScreen => Screen::RootsScreen,
        Screen::SettingsScreen => Screen::RAInstancesScreen,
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
