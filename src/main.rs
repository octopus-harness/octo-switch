mod config;
mod macos;

use std::sync::mpsc;

use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use config::{AppConfig, ResolvedTheme};
use macos::{
    activate_app, frontmost_app_pid, hide_from_dock, list_running_apps, quit_app, AppInfo,
    MruTracker,
};

const WINDOW_WIDTH: f32 = 540.0;
const WINDOW_HEIGHT: f32 = 400.0;

fn main() -> eframe::Result<()> {
    let hotkey_manager = GlobalHotKeyManager::new().expect("failed to init GlobalHotKeyManager");
    let hotkey = HotKey::new(Some(Modifiers::CONTROL), Code::Semicolon);
    hotkey_manager
        .register(hotkey)
        .expect("failed to register Ctrl+; global hotkey");

    let open_id = MenuId::new("open");
    let reload_id = MenuId::new("reload");
    let quit_id = MenuId::new("quit");
    let tray_menu = Menu::new();
    let open_item = MenuItem::with_id(open_id.clone(), "Open Switcher (Ctrl+;)", true, None);
    let reload_item = MenuItem::with_id(reload_id.clone(), "Reload Config", true, None);
    let separator = PredefinedMenuItem::separator();
    let quit_item = MenuItem::with_id(quit_id.clone(), "Quit", true, None);
    let _ = tray_menu.append(&open_item);
    let _ = tray_menu.append(&reload_item);
    let _ = tray_menu.append(&separator);
    let _ = tray_menu.append(&quit_item);

    let tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("octo-switch (Ctrl+;)")
        .with_icon(make_tray_icon())
        .with_icon_as_template(true)
        .build()
        .expect("failed to build tray icon");

    #[cfg(target_os = "macos")]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = Some(Box::new(|builder| {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }));
    #[cfg(not(target_os = "macos"))]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = None;

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WINDOW_WIDTH, WINDOW_HEIGHT])
            .with_decorations(false)
            .with_always_on_top()
            .with_visible(false)
            .with_transparent(true),
        event_loop_builder,
        ..Default::default()
    };

    eframe::run_native(
        "octo-switch",
        native_options,
        Box::new(move |cc| {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            hide_from_dock();
            let config = AppConfig::load_or_create();
            let theme = config.theme.resolve();
            configure_theme(&cc.egui_ctx, &theme);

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
                TrayMenuIds {
                    open: open_id,
                    reload: reload_id,
                    quit: quit_id,
                },
                tray_icon,
                hotkey_manager,
                hotkey_rx,
                menu_rx,
                config,
            )))
        }),
    )
}

fn configure_theme(ctx: &egui::Context, theme: &ResolvedTheme) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(theme.text);
    visuals.widgets.noninteractive.fg_stroke.color = theme.text;
    visuals.widgets.noninteractive.bg_stroke.color = theme.border;
    visuals.selection.bg_fill = theme.selection_bg;
    visuals.selection.stroke = egui::Stroke::NONE;
    visuals.extreme_bg_color = theme.background;
    visuals.window_fill = theme.background;
    visuals.panel_fill = theme.background;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, theme.border);

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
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

struct TrayMenuIds {
    open: MenuId,
    reload: MenuId,
    quit: MenuId,
}

struct OctoSwitchApp {
    hotkey_id: u32,
    menu_ids: TrayMenuIds,
    _tray_icon: TrayIcon,
    _hotkey_manager: GlobalHotKeyManager,
    hotkey_rx: mpsc::Receiver<GlobalHotKeyEvent>,
    menu_rx: mpsc::Receiver<MenuEvent>,
    visible: bool,
    has_gained_focus: bool,
    previous_app_pid: Option<i32>,
    query: String,
    selected_idx: usize,
    apps: Vec<AppInfo>,
    mru: MruTracker,
    config: AppConfig,
    theme: ResolvedTheme,
}

impl OctoSwitchApp {
    fn new(
        hotkey_id: u32,
        menu_ids: TrayMenuIds,
        tray_icon: TrayIcon,
        hotkey_manager: GlobalHotKeyManager,
        hotkey_rx: mpsc::Receiver<GlobalHotKeyEvent>,
        menu_rx: mpsc::Receiver<MenuEvent>,
        config: AppConfig,
    ) -> Self {
        let theme = config.theme.resolve();
        let mut mru = MruTracker::new();
        let initial_apps = list_running_apps();
        mru.update(&initial_apps);
        Self {
            hotkey_id,
            menu_ids,
            _tray_icon: tray_icon,
            _hotkey_manager: hotkey_manager,
            hotkey_rx,
            menu_rx,
            visible: false,
            has_gained_focus: false,
            previous_app_pid: None,
            query: String::new(),
            selected_idx: 0,
            apps: initial_apps,
            mru,
            config,
            theme,
        }
    }

    fn reload_config(&mut self, ctx: &egui::Context) {
        self.config = AppConfig::load_or_create();
        self.theme = self.config.theme.resolve();
        configure_theme(ctx, &self.theme);
        self.refresh_apps();
        ctx.request_repaint();
    }

    fn refresh_apps(&mut self) {
        let mut apps = list_running_apps();
        self.mru.update(&apps);
        sort_apps(&mut apps, &self.mru, &self.config);
        self.apps = apps;
    }

    fn show_switcher(&mut self, ctx: &egui::Context) {
        self.previous_app_pid = frontmost_app_pid();
        self.refresh_apps();
        self.query.clear();
        self.selected_idx = 0;
        self.visible = true;
        self.has_gained_focus = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_switcher(&mut self, ctx: &egui::Context, restore_focus: bool) {
        self.visible = false;
        self.has_gained_focus = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        let prev_pid = self.previous_app_pid.take();
        if restore_focus {
            if let Some(pid) = prev_pid {
                activate_app(pid);
            }
        }
    }

    fn filtered_apps(&self) -> Vec<(usize, &AppInfo)> {
        filter_apps(&self.query, &self.apps, &self.config)
    }

    fn activate_pid(&mut self, pid: i32, ctx: &egui::Context) {
        self.mru.touch(pid);
        activate_app(pid);
        self.hide_switcher(ctx, false);
    }
}

impl eframe::App for OctoSwitchApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.hotkey_rx.try_recv() {
            if event.id == self.hotkey_id && event.state == HotKeyState::Pressed {
                if self.visible {
                    self.hide_switcher(ctx, true);
                } else {
                    self.show_switcher(ctx);
                }
            }
        }

        while let Ok(event) = self.menu_rx.try_recv() {
            if event.id == self.menu_ids.open {
                self.show_switcher(ctx);
            } else if event.id == self.menu_ids.reload {
                self.reload_config(ctx);
            } else if event.id == self.menu_ids.quit {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if !self.visible {
            return;
        }

        // Hide when clicking outside the launcher / losing window focus.
        let focused = ctx.input(|i| i.viewport().focused);
        if focused == Some(true) {
            self.has_gained_focus = true;
        } else if self.has_gained_focus && focused == Some(false) {
            self.hide_switcher(ctx, false);
            return;
        }

        // Handle keyboard navigation.
        let filtered_len = self.filtered_apps().len();
        if self.selected_idx >= filtered_len && filtered_len > 0 {
            self.selected_idx = filtered_len - 1;
        }

        let mut enter_pressed = false;
        let mut quit_selected = false;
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
            if i.key_pressed(egui::Key::Enter) {
                enter_pressed = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Q) && filtered_len > 0 {
                quit_selected = true;
            }
        });

        if dismiss {
            self.hide_switcher(ctx, true);
            return;
        }

        if quit_selected {
            if let Some((_, app)) = self.filtered_apps().get(self.selected_idx).copied() {
                let pid = app.pid;
                quit_app(pid);
                self.refresh_apps();
            }
        }

        let mut activated_pid: Option<i32> = None;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(self.theme.background)
                    .stroke(egui::Stroke::new(1.0_f32, self.theme.border))
                    .inner_margin(egui::Margin::same(12))
                    .corner_radius(egui::CornerRadius::same(10)),
            )
            .show(ctx, |ui| {
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .frame(false)
                        .background_color(egui::Color32::TRANSPARENT)
                        .text_color(self.theme.text)
                        .hint_text(
                            egui::RichText::new("Switch to...").color(self.theme.text),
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

                let filtered = filter_apps(&self.query, &self.apps, &self.config);
                if self.selected_idx >= filtered.len() && !filtered.is_empty() {
                    self.selected_idx = filtered.len() - 1;
                }

                if enter_pressed {
                    if let Some((_, app)) = filtered.get(self.selected_idx).copied() {
                        activated_pid = Some(app.pid);
                    }
                }

                if filtered.is_empty() {
                    ui.label(
                        egui::RichText::new("No matching running apps")
                            .color(self.theme.text_dim),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (row_idx, (_, app)) in filtered.iter().enumerate() {
                                let is_selected = row_idx == self.selected_idx;
                                let pin_number = self.config.pin_number(&app.bundle_id);

                                let bg = if is_selected {
                                    self.theme.selection_bg
                                } else {
                                    egui::Color32::TRANSPARENT
                                };

                                let resp = egui::Frame::NONE
                                    .fill(bg)
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            if let Some(num) = pin_number {
                                                ui.colored_label(self.theme.slot, format!("[{num}]"));
                                            }
                                            ui.label(
                                                egui::RichText::new(&app.name)
                                                    .strong()
                                                    .color(self.theme.text)
                                                    .size(15.0),
                                            );
                                        });
                                    })
                                    .response;

                                if is_selected {
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                if resp.interact(egui::Sense::click()).clicked() {
                                    activated_pid = Some(app.pid);
                                }
                            }
                        });
                }
            });

        if let Some(pid) = activated_pid {
            self.activate_pid(pid, ctx);
        }
    }
}

/// Filter running apps by query:
/// - If `query.trim()` is a positive integer `N` and a running app is pinned at slot `N`,
///   return the pinned app(s) at slot `N`.
/// - Otherwise fall back to fuzzy subsequence matching against app name.
fn filter_apps<'a>(
    query: &str,
    apps: &'a [AppInfo],
    config: &AppConfig,
) -> Vec<(usize, &'a AppInfo)> {
    if query.is_empty() {
        return apps.iter().enumerate().collect();
    }

    let trimmed = query.trim();
    if let Ok(slot_num) = trimmed.parse::<usize>() {
        if slot_num > 0 {
            let slot_matches: Vec<(usize, &'a AppInfo)> = apps
                .iter()
                .enumerate()
                .filter(|(_, app)| config.pin_number(&app.bundle_id) == Some(slot_num))
                .collect();
            if !slot_matches.is_empty() {
                return slot_matches;
            }
        }
    }

    let mut matches: Vec<(i32, usize, &'a AppInfo)> = apps
        .iter()
        .enumerate()
        .filter_map(|(i, app)| fuzzy_score(query, &app.name).map(|s| (-s, i, app)))
        .collect();

    matches.sort_by_key(|(neg_score, i, _)| (*neg_score, *i));
    matches.into_iter().map(|(_, i, app)| (i, app)).collect()
}

/// Sort apps: pinned first (by pin number ascending), then by MRU rank descending, then alphabetically by name.
fn sort_apps(apps: &mut [AppInfo], mru: &MruTracker, config: &AppConfig) {
    apps.sort_by(|a, b| {
        let a_pin = config.pin_number(&a.bundle_id);
        let b_pin = config.pin_number(&b.bundle_id);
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
        let config = AppConfig {
            pinned: vec!["com.apple.Notes".to_string()],
            ..Default::default()
        };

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

        sort_apps(&mut apps, &mru, &config);
        assert_eq!(apps[0].name, "Notes");
        assert_eq!(apps[1].name, "Terminal");
        assert_eq!(apps[2].name, "Finder");
    }

    fn make_app(pid: i32, name: &str, bundle_id: &str) -> AppInfo {
        AppInfo {
            pid,
            name: name.into(),
            bundle_id: bundle_id.into(),
            is_active: false,
            is_hidden: false,
        }
    }

    #[test]
    fn filter_apps_selects_pinned_slot_by_number() {
        let config = AppConfig {
            pinned: vec!["com.apple.Safari".to_string()],
            ..Default::default()
        };

        let apps = vec![
            make_app(1, "Safari", "com.apple.Safari"),
            make_app(2, "Antigravity", "com.google.antigravity"),
            make_app(3, "Alacritty", "org.alacritty"),
            make_app(4, "Finder", "com.apple.finder"),
        ];

        let filtered = filter_apps("1", &apps, &config);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].1.name, "Safari");
    }

    #[test]
    fn filter_apps_preserves_config_slot_when_earlier_pin_not_running() {
        let config = AppConfig {
            pinned: vec![
                "com.apple.Safari".to_string(),   // slot 1 (closed)
                "com.apple.Terminal".to_string(), // slot 2 (running)
            ],
            ..Default::default()
        };

        let apps = vec![
            make_app(2, "Terminal", "com.apple.Terminal"),
            make_app(3, "Finder", "com.apple.finder"),
        ];

        let slot_two = filter_apps("2", &apps, &config);
        assert_eq!(slot_two.len(), 1);
        assert_eq!(slot_two[0].1.name, "Terminal");

        let slot_one = filter_apps("1", &apps, &config);
        assert!(slot_one.is_empty());
    }

    #[test]
    fn filter_apps_falls_back_to_fuzzy_when_slot_not_running() {
        let config = AppConfig {
            pinned: vec!["com.apple.Safari".to_string()], // slot 1 (closed)
            ..Default::default()
        };

        let apps = vec![
            make_app(10, "1Password", "com.1password.1password"),
            make_app(11, "Finder", "com.apple.finder"),
        ];

        let filtered = filter_apps("1", &apps, &config);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].1.name, "1Password");
    }

    #[test]
    fn filter_apps_does_not_match_bundle_id() {
        let config = AppConfig::default();
        let apps = vec![
            make_app(1, "Safari", "com.apple.Safari"),
            make_app(2, "Antigravity", "com.google.antigravity"),
            make_app(3, "Finder", "com.apple.finder"),
        ];

        assert!(filter_apps("apple", &apps, &config).is_empty());
        assert!(filter_apps("com.", &apps, &config).is_empty());
        assert!(filter_apps("google", &apps, &config).is_empty());

        let matched = filter_apps("saf", &apps, &config);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].1.name, "Safari");
    }

    #[test]
    fn configure_theme_preserves_separator_stroke_under_light_system_theme() {
        let ctx = egui::Context::default();
        let theme = AppConfig::default().theme.resolve();
        configure_theme(&ctx, &theme);

        let _ = ctx.run(
            egui::RawInput {
                system_theme: Some(egui::Theme::Light),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert_eq!(
                        ui.visuals().widgets.noninteractive.bg_stroke.color,
                        theme.border
                    );
                    assert_eq!(ui.visuals().selection.stroke, egui::Stroke::NONE);
                });
            },
        );
    }
}
