mod cache;
mod macos;

use std::sync::mpsc;

use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use cache::AppCache;
use macos::{activate_app, hide_from_dock, list_running_apps, quit_app, AppInfo, MruTracker};

const WINDOW_WIDTH: f32 = 540.0;
const WINDOW_HEIGHT: f32 = 400.0;

fn main() -> eframe::Result<()> {
    let hotkey_manager = GlobalHotKeyManager::new().expect("failed to init GlobalHotKeyManager");
    let hotkey = HotKey::new(Some(Modifiers::CONTROL), Code::Semicolon);
    hotkey_manager
        .register(hotkey)
        .expect("failed to register Ctrl+; global hotkey");

    let open_id = MenuId::new("open");
    let quit_id = MenuId::new("quit");
    let tray_menu = Menu::new();
    let open_item = MenuItem::with_id(open_id.clone(), "Open Switcher (Ctrl+;)", true, None);
    let quit_item = MenuItem::with_id(quit_id.clone(), "Quit", true, None);
    let _ = tray_menu.append(&open_item);
    let _ = tray_menu.append(&quit_item);

    let tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("octo-switch (Ctrl+;)")
        .with_icon(make_tray_icon())
        .with_icon_as_template(true)
        .build()
        .expect("failed to build tray icon");

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WINDOW_WIDTH, WINDOW_HEIGHT])
            .with_decorations(false)
            .with_always_on_top()
            .with_visible(false)
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "octo-switch",
        native_options,
        Box::new(move |cc| {
            hide_from_dock();
            configure_theme(&cc.egui_ctx);

            let (hotkey_tx, hotkey_rx) = mpsc::channel();
            let hotkey_ctx = cc.egui_ctx.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |event| {
                let _ = hotkey_tx.send(event);
                hotkey_ctx.request_repaint();
            }));

            let (menu_tx, menu_rx) = mpsc::channel();
            let menu_ctx = cc.egui_ctx.clone();
            MenuEvent::set_event_handler(Some(move |event| {
                let _ = menu_tx.send(event);
                menu_ctx.request_repaint();
            }));

            Ok(Box::new(OctoSwitchApp::new(
                hotkey.id(),
                open_id,
                quit_id,
                tray_icon,
                hotkey_manager,
                hotkey_rx,
                menu_rx,
            )))
        }),
    )
}

const TOKYO_BG: egui::Color32 = egui::Color32::from_rgb(26, 27, 38); // #1a1b26
const TOKYO_SELECTION: egui::Color32 = egui::Color32::from_rgb(40, 52, 87); // #283457
const TOKYO_BORDER: egui::Color32 = egui::Color32::from_rgb(59, 66, 97); // #3b4261
const TOKYO_TEXT: egui::Color32 = egui::Color32::from_rgb(192, 202, 245); // #c0caf5
const TOKYO_TEXT_DIM: egui::Color32 = egui::Color32::from_rgb(86, 95, 137); // #565f89
const TOKYO_SLOT: egui::Color32 = egui::Color32::from_rgb(0x7a, 0xa2, 0xf7); // #7aa2f7
const TOKYO_CATEGORY: egui::Color32 = egui::Color32::from_rgb(0xbb, 0x9a, 0xf7); // #bb9af7

fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TOKYO_TEXT);
    visuals.widgets.noninteractive.fg_stroke.color = TOKYO_TEXT;
    visuals.widgets.noninteractive.bg_stroke.color = TOKYO_BORDER;
    visuals.selection.bg_fill = TOKYO_SELECTION;
    visuals.selection.stroke = egui::Stroke::NONE;
    visuals.extreme_bg_color = TOKYO_BG;
    visuals.window_fill = TOKYO_BG;
    visuals.panel_fill = TOKYO_BG;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, TOKYO_BORDER);
    ctx.set_visuals(visuals);
}

fn make_tray_icon() -> Icon {
    // 18x18 macOS template icon: two overlapping window cards representing app switching.
    let size = 18u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let mut set_px = |x: u32, y: u32| {
        if x < size && y < size {
            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = 0;
            rgba[idx + 1] = 0;
            rgba[idx + 2] = 0;
            rgba[idx + 3] = 255;
        }
    };

    // Back window outline (top-left: 2..11, 2..11)
    for x in 2..=11 {
        set_px(x, 2);
        set_px(x, 3);
    }
    for y in 2..=11 {
        set_px(2, y);
        set_px(3, y);
    }

    // Front window outline (bottom-right: 6..15, 6..15)
    for x in 6..=15 {
        set_px(x, 6);
        set_px(x, 7);
        set_px(x, 14);
        set_px(x, 15);
    }
    for y in 6..=15 {
        set_px(6, y);
        set_px(7, y);
        set_px(14, y);
        set_px(15, y);
    }

    Icon::from_rgba(rgba, size, size).expect("valid tray icon")
}

struct OctoSwitchApp {
    hotkey_id: u32,
    open_menu_id: MenuId,
    quit_menu_id: MenuId,
    _tray_icon: TrayIcon,
    _hotkey_manager: GlobalHotKeyManager,
    hotkey_rx: mpsc::Receiver<GlobalHotKeyEvent>,
    menu_rx: mpsc::Receiver<MenuEvent>,
    visible: bool,
    query: String,
    selected_idx: usize,
    apps: Vec<AppInfo>,
    mru: MruTracker,
    cache: AppCache,
}

impl OctoSwitchApp {
    fn new(
        hotkey_id: u32,
        open_menu_id: MenuId,
        quit_menu_id: MenuId,
        tray_icon: TrayIcon,
        hotkey_manager: GlobalHotKeyManager,
        hotkey_rx: mpsc::Receiver<GlobalHotKeyEvent>,
        menu_rx: mpsc::Receiver<MenuEvent>,
    ) -> Self {
        let mut mru = MruTracker::new();
        let initial_apps = list_running_apps();
        mru.update(&initial_apps);
        Self {
            hotkey_id,
            open_menu_id,
            quit_menu_id,
            _tray_icon: tray_icon,
            _hotkey_manager: hotkey_manager,
            hotkey_rx,
            menu_rx,
            visible: false,
            query: String::new(),
            selected_idx: 0,
            apps: initial_apps,
            mru,
            cache: AppCache::load(),
        }
    }

    fn refresh_apps(&mut self) {
        let mut apps = list_running_apps();
        self.mru.update(&apps);
        sort_apps(&mut apps, &self.mru, &self.cache);
        self.apps = apps;
    }

    fn show_switcher(&mut self, ctx: &egui::Context) {
        self.refresh_apps();
        self.query.clear();
        self.selected_idx = 0;
        self.visible = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_switcher(&mut self, ctx: &egui::Context) {
        self.visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn filtered_apps(&self) -> Vec<(usize, &AppInfo)> {
        let mut matches: Vec<(i32, usize, &AppInfo)> = self
            .apps
            .iter()
            .enumerate()
            .filter_map(|(i, app)| {
                if self.query.is_empty() {
                    Some((0, i, app))
                } else {
                    let score_name = fuzzy_score(&self.query, &app.name);
                    let score_bundle = fuzzy_score(&self.query, &app.bundle_id);
                    score_name.max(score_bundle).map(|s| (-s, i, app))
                }
            })
            .collect();

        if !self.query.is_empty() {
            matches.sort_by_key(|(neg_score, i, _)| (*neg_score, *i));
        }

        matches.into_iter().map(|(_, i, app)| (i, app)).collect()
    }
}

impl eframe::App for OctoSwitchApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.hotkey_rx.try_recv() {
            if event.id == self.hotkey_id && event.state == HotKeyState::Pressed {
                if self.visible {
                    self.hide_switcher(ctx);
                } else {
                    self.show_switcher(ctx);
                }
            }
        }

        while let Ok(event) = self.menu_rx.try_recv() {
            if event.id == self.open_menu_id {
                self.show_switcher(ctx);
            } else if event.id == self.quit_menu_id {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if !self.visible {
            return;
        }

        // Handle keyboard navigation.
        let filtered_len = self.filtered_apps().len();
        if self.selected_idx >= filtered_len && filtered_len > 0 {
            self.selected_idx = filtered_len - 1;
        }

        let mut activate_selected = false;
        let mut quit_selected = false;
        let mut toggle_pin_selected = false;
        let mut dismiss = false;

        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                dismiss = true;
            }
            if i.key_pressed(egui::Key::ArrowDown) && filtered_len > 0 {
                self.selected_idx = (self.selected_idx + 1) % filtered_len;
            }
            if i.key_pressed(egui::Key::ArrowUp) && filtered_len > 0 {
                self.selected_idx = (self.selected_idx + filtered_len - 1) % filtered_len;
            }
            if i.key_pressed(egui::Key::Enter) && filtered_len > 0 {
                activate_selected = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Q) && filtered_len > 0 {
                quit_selected = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::P) && filtered_len > 0 {
                toggle_pin_selected = true;
            }
        });

        if dismiss {
            self.hide_switcher(ctx);
            return;
        }

        if activate_selected {
            if let Some((_, app)) = self.filtered_apps().get(self.selected_idx).copied() {
                let pid = app.pid;
                self.mru.touch(pid);
                activate_app(pid);
                self.hide_switcher(ctx);
                return;
            }
        }

        if quit_selected {
            if let Some((_, app)) = self.filtered_apps().get(self.selected_idx).copied() {
                let pid = app.pid;
                quit_app(pid);
                self.refresh_apps();
            }
        }

        if toggle_pin_selected {
            if let Some((_, app)) = self.filtered_apps().get(self.selected_idx).copied() {
                let bundle_id = app.bundle_id.clone();
                self.cache.toggle_pin(&bundle_id);
                self.cache.save();
                self.refresh_apps();
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(TOKYO_BG)
                    .stroke(egui::Stroke::new(1.0_f32, TOKYO_BORDER))
                    .inner_margin(egui::Margin::same(12))
                    .corner_radius(egui::CornerRadius::same(10)),
            )
            .show(ctx, |ui| {
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .frame(false)
                        .background_color(egui::Color32::TRANSPARENT)
                        .text_color(TOKYO_TEXT)
                        .hint_text(
                            egui::RichText::new(
                                "Switch to app... (Enter: switch, Cmd+P: pin, Cmd+Q: quit)",
                            )
                            .color(TOKYO_TEXT_DIM),
                        )
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Heading),
                );
                search_resp.request_focus();
                if search_resp.changed() {
                    self.selected_idx = 0;
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                let filtered = self.filtered_apps();
                if filtered.is_empty() {
                    ui.label(
                        egui::RichText::new("No matching running apps")
                            .color(TOKYO_TEXT_DIM),
                    );
                } else {
                    let mut clicked_pid: Option<i32> = None;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (row_idx, (_, app)) in filtered.iter().enumerate() {
                                let is_selected = row_idx == self.selected_idx;
                                let pin_number = self.cache.pin_number(&app.bundle_id);

                                let bg = if is_selected {
                                    TOKYO_SELECTION
                                } else {
                                    egui::Color32::TRANSPARENT
                                };

                                let resp = egui::Frame::NONE
                                    .fill(bg)
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            if let Some(num) = pin_number {
                                                ui.colored_label(TOKYO_SLOT, format!("[{num}]"));
                                            }
                                            ui.label(
                                                egui::RichText::new(&app.name)
                                                    .strong()
                                                    .color(TOKYO_TEXT)
                                                    .size(15.0),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(&app.bundle_id)
                                                            .small()
                                                            .color(TOKYO_CATEGORY),
                                                    );
                                                },
                                            );
                                        });
                                    })
                                    .response;

                                if is_selected {
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                if resp.interact(egui::Sense::click()).clicked() {
                                    clicked_pid = Some(app.pid);
                                }
                            }
                        });

                    if let Some(pid) = clicked_pid {
                        self.mru.touch(pid);
                        activate_app(pid);
                        self.hide_switcher(ctx);
                    }
                }
            });
    }
}

/// Sort apps: pinned first (by pin number ascending), then by MRU rank descending, then alphabetically by name.
fn sort_apps(apps: &mut [AppInfo], mru: &MruTracker, cache: &AppCache) {
    apps.sort_by(|a, b| {
        let a_pin = cache.pin_number(&a.bundle_id);
        let b_pin = cache.pin_number(&b.bundle_id);
        match (a_pin, b_pin) {
            (Some(pa), Some(pb)) => pa.cmp(&pb),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => mru
                .rank(b.pid)
                .cmp(&mru.rank(a.pid))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        }
    });
}

/// Lightweight case-insensitive fuzzy subsequence scorer.
fn fuzzy_score(query: &str, target: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = target.to_lowercase().chars().collect();
    let mut qi = 0;
    let mut score = 0i32;
    let mut consecutive = 0i32;

    for (ti, &tc) in t.iter().enumerate() {
        if qi < q.len() && tc == q[qi] {
            score += 10 + consecutive * 5;
            if ti == 0 {
                score += 15;
            }
            consecutive += 1;
            qi += 1;
        } else {
            consecutive = 0;
        }
    }

    if qi == q.len() {
        Some(score)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_score_matches_subsequence() {
        assert!(fuzzy_score("sf", "Safari").is_some());
        assert!(fuzzy_score("term", "Terminal").is_some());
        assert!(fuzzy_score("xyz", "Safari").is_none());
    }

    #[test]
    fn sort_apps_puts_pinned_and_mru_first() {
        let mut cache = AppCache::default();
        cache.toggle_pin("com.apple.Notes");

        let mut mru = MruTracker::new();
        mru.touch(2);

        let mut apps = vec![
            AppInfo {
                pid: 1,
                name: "Finder".into(),
                bundle_id: "com.apple.finder".into(),
                is_active: false,
                is_hidden: false,
            },
            AppInfo {
                pid: 2,
                name: "Terminal".into(),
                bundle_id: "com.apple.Terminal".into(),
                is_active: false,
                is_hidden: false,
            },
            AppInfo {
                pid: 3,
                name: "Notes".into(),
                bundle_id: "com.apple.Notes".into(),
                is_active: false,
                is_hidden: false,
            },
        ];

        sort_apps(&mut apps, &mru, &cache);
        assert_eq!(apps[0].name, "Notes");
        assert_eq!(apps[1].name, "Terminal");
        assert_eq!(apps[2].name, "Finder");
    }
}
