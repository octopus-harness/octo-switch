use std::fs;
use std::path::PathBuf;

const LABEL: &str = "com.octoswitch.launcher";

fn plist_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| {
        home.join("Library")
            .join("LaunchAgents")
            .join(format!("{LABEL}.plist"))
    })
}

fn install_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".local").join("bin").join("octo-switch"))
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn build_plist(exe_path: &str) -> String {
    let escaped_exe = escape_xml(exe_path);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{escaped_exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#
    )
}

#[cfg(target_os = "macos")]
pub fn is_enabled() -> bool {
    plist_path().is_some_and(|p| p.exists())
}

#[cfg(not(target_os = "macos"))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(target_os = "macos")]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = plist_path().ok_or_else(|| "Could not determine home directory".to_string())?;

    if enabled {
        let exe = install_path().ok_or_else(|| "Could not determine home directory".to_string())?;
        if !exe.exists() {
            return Err(format!(
                "octo-switch is not installed at {}; install it there first",
                exe.display()
            ));
        }
        let exe_str = exe
            .to_str()
            .ok_or_else(|| "Executable path is not valid UTF-8".to_string())?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create LaunchAgents directory: {e}"))?;
        }
        fs::write(&path, build_plist(exe_str))
            .map_err(|e| format!("Failed to write LaunchAgent plist {}: {e}", path.display()))?;
    } else if let Err(e) = fs::remove_file(&path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(format!(
                "Failed to remove LaunchAgent plist {}: {e}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_enabled(_enabled: bool) -> Result<(), String> {
    Err("Autostart is only supported on macOS".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_plist_contains_exe_and_flags() {
        let plist = build_plist("/Users/x/.local/bin/octo-switch");
        assert!(plist.contains("<string>com.octoswitch.launcher</string>"));
        assert!(plist.contains("<string>/Users/x/.local/bin/octo-switch</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n    <true/>"));
        assert!(plist.contains("<key>KeepAlive</key>\n    <false/>"));
        assert!(plist.contains("<key>LimitLoadToSessionType</key>\n    <string>Aqua</string>"));
        assert!(plist.contains("<key>ProcessType</key>\n    <string>Interactive</string>"));
    }

    #[test]
    fn test_build_plist_escapes_xml() {
        let plist = build_plist("/tmp/octo&x/<bin>");
        assert!(plist.contains("<string>/tmp/octo&amp;x/&lt;bin&gt;</string>"));
    }

    #[test]
    fn test_install_path_suffix() {
        assert!(install_path().unwrap().ends_with(".local/bin/octo-switch"));
    }
}
