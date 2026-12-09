use std::collections::HashMap;
use std::process;

use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSRunningApplication, NSWorkspace,
};
use objc2_foundation::MainThreadMarker;

/// Represents a running macOS GUI application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub pid: i32,
    pub name: String,
    pub bundle_id: String,
    pub is_active: bool,
    pub is_hidden: bool,
}

/// Set the current process to `Accessory` activation policy so it does not appear in the Dock or Cmd+Tab.
pub fn hide_from_dock() {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

/// List all running standard GUI applications (`NSApplicationActivationPolicyRegular`),
/// excluding `octo-switch` itself.
pub fn list_running_apps() -> Vec<AppInfo> {
    let self_pid = process::id() as i32;
    let workspace = NSWorkspace::sharedWorkspace();
    let apps = workspace.runningApplications();

    let mut result = Vec::new();
    for app in apps.iter() {
        let pid = app.processIdentifier();
        if pid == self_pid {
            continue;
        }
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            continue;
        }
        let name = app
            .localizedName()
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("PID {pid}"));
        let bundle_id = app
            .bundleIdentifier()
            .map(|s| s.to_string())
            .unwrap_or_default();

        result.push(AppInfo {
            pid,
            name,
            bundle_id,
            is_active: app.isActive(),
            is_hidden: app.isHidden(),
        });
    }
    result
}

/// Find a running application by PID.
fn find_app_by_pid(pid: i32) -> Option<Retained<NSRunningApplication>> {
    let workspace = NSWorkspace::sharedWorkspace();
    let apps = workspace.runningApplications();
    apps.iter().find(|app| app.processIdentifier() == pid)
}

/// Return the PID of the currently frontmost application, excluding `octo-switch` itself.
pub fn frontmost_app_pid() -> Option<i32> {
    let self_pid = process::id() as i32;
    let workspace = NSWorkspace::sharedWorkspace();
    let app = workspace.frontmostApplication()?;
    let pid = app.processIdentifier();
    if pid == self_pid {
        None
    } else {
        Some(pid)
    }
}

/// Bring the application with `pid` to the foreground, unhiding it if necessary.
pub fn activate_app(pid: i32) -> bool {
    let Some(app) = find_app_by_pid(pid) else {
        return false;
    };
    if app.isHidden() {
        app.unhide();
    }
    #[allow(deprecated)]
    let options = NSApplicationActivationOptions::ActivateAllWindows
        | NSApplicationActivationOptions::ActivateIgnoringOtherApps;
    app.activateWithOptions(options)
}

/// Request termination of the application with `pid`.
pub fn quit_app(pid: i32) -> bool {
    let Some(app) = find_app_by_pid(pid) else {
        return false;
    };
    app.terminate()
}

/// Tracks most-recently-used (MRU) order for running applications.
#[derive(Debug, Default)]
pub struct MruTracker {
    /// Maps PID -> monotonic sequence number (higher = more recently active).
    last_seen: HashMap<i32, u64>,
    counter: u64,
}

impl MruTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record whichever app is currently active as the most recent.
    pub fn update(&mut self, apps: &[AppInfo]) {
        for app in apps {
            if app.is_active {
                self.touch(app.pid);
            }
        }
    }

    /// Mark a specific PID as most recently used.
    pub fn touch(&mut self, pid: i32) {
        self.counter += 1;
        self.last_seen.insert(pid, self.counter);
    }

    /// Return the MRU rank for a PID (higher = more recent, 0 = never seen active).
    pub fn rank(&self, pid: i32) -> u64 {
        self.last_seen.get(&pid).copied().unwrap_or(0)
    }
}
