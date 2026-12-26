# Spec Delta

## Purpose

Extends Typing Mirror's tray-first recovery interface with adaptive light/dark/system theming, strictly local bundled typography and design tokens, a repositionable and resizable non-persisted split-pane Quick Overlay, and modernized Settings, Privacy Gate, and destructive-action workflows.

## ADDED Requirements

### Requirement: Adaptive light, dark, and system theme switching
The system SHALL support `system`, `light`, and `dark` appearance modes defaulting to `system` on first launch, persist the user's choice across restarts, and apply changes immediately to both the Quick Overlay and Settings windows including native window chrome.

#### Scenario: Following OS preference on first launch
- **WHEN** the user launches Typing Mirror with no explicit theme configured
- **THEN** the UI uses `system` mode and matches the operating system's light or dark appearance without flashing the opposite theme on paint

#### Scenario: Switching theme from Settings
- **WHEN** the user selects `Light`, `Dark`, or `System` in Settings
- **THEN** the choice persists immediately without clicking a separate save button, the Settings window and its native titlebar update at once, and the hidden Quick Overlay reflects the new theme on next summon

#### Scenario: OS appearance changes while in system mode
- **WHEN** the theme setting is `system` and the operating system switches between light and dark mode
- **THEN** both open and hidden application windows update automatically to match the new OS appearance

### Requirement: Local-only asset delivery under strict CSP
The system SHALL serve all UI scripts, stylesheets, icons, and fonts from local bundled assets with zero outbound network requests and without requiring inline script execution or relaxing `connect-src 'none'`.

#### Scenario: Loading UI offline without CSP violations
- **WHEN** the Quick Overlay or Settings window loads with no network access
- **THEN** UI typography, monospace typography, icons, styles, and scripts render cleanly with zero blocked-resource or CSP errors

### Requirement: Repositionable and resizable split-pane Quick Overlay
The Quick Overlay SHALL open initially centered at a split-pane layout (`720x460`, minimum `560x380`) with filter controls (`All`, `Pinned`, `Live`) and a full-height preview pane, allow drag-to-reposition and border resizing, collapse gracefully when narrow, and NOT persist position or size to disk.

#### Scenario: Filtering and inspecting recovered entries
- **WHEN** the user opens the Quick Overlay and switches between `All`, `Pinned`, and `Live` filters or navigates entries with arrow keys
- **THEN** the list updates accordingly and the preview pane displays full text, metadata, and `Copy`, `Pin`/`Unpin`, and `Delete` actions for the selected entry

#### Scenario: Repositioning and resizing within a session
- **WHEN** the user drags the overlay to a new location or resizes it, hides it, and summons it again during the same application run
- **THEN** the overlay reopens at that same in-session position and size without losing focus unexpectedly during the drag or resize

#### Scenario: Resetting geometry on application restart
- **WHEN** the user repositions or resizes the Quick Overlay, quits Typing Mirror, and launches it again
- **THEN** the Quick Overlay opens centered at its default `720x460` dimensions because geometry is never persisted

#### Scenario: Narrow overlay responsive layout
- **WHEN** the user resizes the Quick Overlay down toward its minimum `560x380` dimensions
- **THEN** the list and preview remain legible and usable without horizontal clipping or overlapping controls

### Requirement: Safe in-app confirmation for destructive history wipes
The system SHALL require explicit confirmation via a non-blocking in-app dialog before executing `Wipe All History`, clearly warning that pinned entries will also be permanently deleted.

#### Scenario: Canceling Wipe All History
- **WHEN** the user clicks `Wipe All History` and chooses Cancel or presses Escape in the confirmation dialog
- **THEN** the dialog closes and zero entries are deleted

#### Scenario: Confirming Wipe All History
- **WHEN** the user confirms deletion in the `Wipe All History` dialog
- **THEN** all entries (including pinned items) are wiped, the History list and Diagnostics counters refresh, and a non-blocking status toast reports the result

### Requirement: Structured privacy rule editing with validation
The Settings Privacy Gate SHALL provide structured per-rule controls (match-field selector, pattern input, add, and remove) for every rule list, toggle switches for default exclusion groups, policy mode selection cards, and an optional raw bulk-edit toggle, surfacing inline validation errors for invalid patterns.

#### Scenario: Adding and removing a rule visually
- **WHEN** the user selects a match field such as `window_title`, enters `*bank*`, clicks Add, and saves Privacy rules
- **THEN** the rule persists in Rust configuration, takes effect immediately, and renders accurately when Settings is reopened

#### Scenario: Reporting an invalid glob pattern inline
- **WHEN** the user enters an invalid glob pattern (such as an unclosed bracket) and saves Privacy rules
- **THEN** the save is rejected with a clear inline error message and the user's unsaved edits remain intact for correction

### Requirement: Immediate theme preservation across configuration saves
The system SHALL preserve the active persisted theme whenever Privacy, Retention, or Hotkey settings are saved so form submissions never silently revert an immediately applied theme change.

#### Scenario: Changing theme then saving Privacy rules
- **WHEN** the user switches theme to `Dark` and immediately clicks Save on Privacy Rules without reloading Settings
- **THEN** the saved configuration retains `dark` and the UI remains in dark mode
