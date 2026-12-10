<div align="center">

# octo-switch

**A zero-bloat, native Rust macOS app switcher triggered by `Ctrl+;`.**

[![Platform](https://img.shields.io/badge/platform-macOS-000000?style=flat-square&logo=apple&logoColor=white)](https://github.com/octopus-harness/octo-switch)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=black)](https://www.rust-lang.org/)
[![Release](https://img.shields.io/badge/release-v1.1.0-7aa2f7?style=flat-square)](https://github.com/octopus-harness/octo-switch/releases/tag/v1.1.0)

*Instant, keyboard-first application switching for macOS—no Electron, no lag, no mouse required.*

![octo-switch](docs/screenshot.png)

</div>

---

## Why `octo-switch`?

Built for keyboard-driven developers who want `Cmd+Tab` to feel like a modern command palette:

- **Instant & Native** — Written in Rust with `egui` and direct AppKit (`objc2`) bindings. Lives quietly in your menu bar and appears instantaneously on `Ctrl+;`.
- **Fuzzy Search** — Type to filter running macOS applications in real time without lifting your hands from the home row.
- **Pinned Slots** — Pin your core apps (browser, terminal, editor) to 1-based slots (`[1]`, `[2]`, …) and jump to them directly by number.
- **Quit Without Switching** — Close background apps straight from the switcher with `Cmd+Q`.
- **Tokyo Night by Default** — Ships with a crisp borderless UI and full TOML theme customization, with live config reload from the menu bar.

---

## Installation on macOS

### Quick Install (v1.1.0)

```bash
mkdir -p ~/.local/bin && \
curl -fsSL https://github.com/octopus-harness/octo-switch/releases/download/v1.1.0/octo-switch -o ~/.local/bin/octo-switch && \
chmod +x ~/.local/bin/octo-switch
```

### PATH Setup

Ensure `~/.local/bin` is in your `$PATH` (e.g. add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zshrc`).

### macOS Gatekeeper Note

The binary is not notarized. If macOS blocks it on first launch, clear the quarantine attribute:

```bash
xattr -d com.apple.quarantine ~/.local/bin/octo-switch
```

### Building from Source

```bash
git clone https://github.com/octopus-harness/octo-switch.git
cd octo-switch
cargo build --release
# binary: target/release/octo-switch
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+;` | Toggle the app switcher from anywhere |
| `↑` / `↓` | Move selection up / down |
| `<number>` + `Enter` | Switch directly to the running app pinned at slot `<number>` |
| `Enter` | Activate and switch to the selected app |
| `Cmd+Q` | Quit the selected app |
| `Esc` | Dismiss the switcher and return focus to the previous app |

---

## Configuration

`octo-switch` reads its configuration from `~/.config/octo-switch/config.toml` on startup (and whenever you click **Reload Config** in the menu bar icon menu). If the file does not exist, it is created automatically with the default settings below:

```toml
pinned = []

[theme]
background = "#1a1b26"
selection_bg = "#283457"
border = "#414868"
text = "#c0caf5"
text_dim = "#565f89"
slot = "#7aa2f7"
```

### Top-Level Parameters

| Key | Default | Description |
| :--- | :--- | :--- |
| `pinned` | `[]` | Ordered list of pinned macOS bundle identifiers (e.g. `["com.apple.Safari", "com.apple.Terminal"]`). Pinned apps appear at the top of the list with 1-based slot badges (`[1]`, `[2]`, ...) and can be selected by typing their slot number. |

> **Tip:** Find an app's bundle identifier from the terminal with:
> ```sh
> osascript -e 'id of app "app_name"'
> ```

### Theme Parameters (`[theme]`)

`octo-switch` uses the **Tokyo Night** palette by default. Customize UI colors with `#RRGGBB` hex strings under `[theme]` (invalid hex values safely fall back to their defaults):

| Key | Default | Controls |
| :--- | :--- | :--- |
| `background` | `"#1a1b26"` | Switcher window and panel background |
| `selection_bg` | `"#283457"` | Highlighted / selected app row background |
| `border` | `"#414868"` | Switcher window border and separator stroke |
| `text` | `"#c0caf5"` | Primary text, search input/hint text, and app names |
| `text_dim` | `"#565f89"` | Empty-state message |
| `slot` | `"#7aa2f7"` | Pinned slot number badges (`[1]`, `[2]`, ...) |

> **Compatibility with `octox`:** Extra `[theme]` keys from `octox` (such as `text_muted`, `args`, or `category`) are silently ignored so you can share the same `[theme]` block across both configs.

---

## Tech Stack

- **Language:** Rust (2021 edition)
- **UI & Rendering:** `eframe` / `egui` (`glow`)
- **macOS Integration:** `objc2`, `objc2-app-kit`, `objc2-foundation` (`NSWorkspace`, `NSRunningApplication`, `NSApplication`)
- **System Tray & Hotkeys:** `tray-icon`, `global-hotkey`
- **Config:** `serde`, `toml`
