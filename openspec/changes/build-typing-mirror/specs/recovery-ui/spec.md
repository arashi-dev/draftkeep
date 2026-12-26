# Spec Delta

## Purpose

Provides a lightweight, tray-first desktop experience for monitoring capture status, quickly searching and copying recovered text via a global hotkey overlay, and managing full history, privacy rules, retention, and platform diagnostics.

## ADDED Requirements

### Requirement: System tray presence and global pause control
The system SHALL run persistently in the system tray with a visually distinct icon for active versus paused state, a tray menu (open Quick Overlay, open History/Settings, Pause/Resume, Wipe last 5 minutes, Quit), and a configurable global hotkey to toggle pause/resume.

#### Scenario: Toggling pause via global hotkey
- **WHEN** the user presses the global pause/resume hotkey
- **THEN** capture toggles between active and paused immediately and the tray icon reflects the new state

### Requirement: Compact Quick Overlay search and copy workflow
The system SHALL expose a configurable global hotkey that toggles a compact floating Quick Overlay for instant keyboard-driven recovery without disrupting the active workflow.

#### Scenario: Searching and copying a lost message
- **WHEN** the user summons the Quick Overlay, types a search query, selects a result with arrow keys or mouse, and presses Enter
- **THEN** the selected entry's full text is copied to the system clipboard and the overlay hides immediately

#### Scenario: Dismissing overlay without copying
- **WHEN** the user presses Escape or clicks outside the Quick Overlay
- **THEN** the overlay hides without modifying the system clipboard

#### Scenario: Quick pin and delete actions
- **WHEN** the user triggers pin/unpin or delete on an item inside the Quick Overlay
- **THEN** the item's state updates immediately via Rust IPC and reflects accurately across subsequent searches

### Requirement: On-demand Settings and Full History window
The system SHALL open a separate Settings & Full History window only when requested and destroy its webview when closed to minimize idle memory usage.

#### Scenario: Closing the Settings and History window
- **WHEN** the user closes the Settings & Full History window
- **THEN** the window's webview is closed and freed while background capture and tray monitoring continue uninterrupted

#### Scenario: Configuring all safety, retention, and hotkey options
- **WHEN** the user edits privacy rules, policy mode, default exclusions, idle timeout, retention period, storage cap, autostart toggle, or global hotkeys in Settings
- **THEN** changes are validated and persisted in Rust, take effect immediately, and surface clear inline feedback if a hotkey conflicts or input is invalid

### Requirement: Permission onboarding and degraded-mode diagnostics
The system SHALL display clear status indicators and actionable guidance whenever OS permissions are missing, the OS keychain is unavailable, or the platform runs in degraded mode (such as Linux Wayland AT-SPI2-only mode).

#### Scenario: Linux Wayland status notice
- **WHEN** the user opens Settings or status diagnostics on Linux Wayland
- **THEN** the UI displays that capture is running in accessibility-only mode without hook fallback and explains that elevated permissions are not required

#### Scenario: Self-exclusion from capture
- **WHEN** the user types inside Typing Mirror's own Quick Overlay search box or Settings window
- **THEN** Typing Mirror does not capture or record its own UI inputs
