# Spec Delta

## Purpose

Enforces local privacy and safety rules before any captured text reaches draft sessionization or disk storage, ensuring sensitive inputs are never persisted and all policy decisions remain user-configurable.

## ADDED Requirements

### Requirement: Global pause state suppresses all capture
The system SHALL immediately drop all incoming capture updates while paused and SHALL never persist text typed during a paused interval.

#### Scenario: User pauses capture globally
- **WHEN** the user toggles pause via the tray menu or global pause hotkey
- **THEN** the privacy gate discards all subsequent capture updates immediately and updates the reported state to paused until explicitly resumed

### Requirement: Mandatory OS-verified sensitive field exclusion
The system SHALL drop capture updates from any field marked as a password field or secure input by the operating system under default policy, before any content enters the buffer or database.

#### Scenario: Typing into a password input
- **WHEN** a capture event indicates the focused control is a password field or secure input
- **THEN** the event is discarded without buffering, logging, or writing any character to storage

### Requirement: Tiered default capture policy
The system SHALL default to a tiered policy: OS-verified non-password fields are allowed unless excluded by blocklist rules, while unverified hook-fallback fields are blocked unless explicitly included by allowlist rules.

#### Scenario: OS-verified normal chat input
- **WHEN** the user types into an OS-verified non-password field in an app that does not match any blocklist rule
- **THEN** the privacy gate allows the update to flow to draft sessionization

#### Scenario: Unverified hook-fallback application not on allowlist
- **WHEN** the user types into an application whose field cannot be verified via OS accessibility and the app is not on the user's fallback allowlist
- **THEN** the privacy gate drops the update and does not record any characters

#### Scenario: Unverified hook-fallback application explicitly allowed
- **WHEN** the user adds an unverified application to the fallback allowlist
- **THEN** subsequent updates from that application are permitted to flow to draft sessionization

### Requirement: Default sensitive application and context exclusions
The system SHALL ship with enabled-by-default exclusions for known password managers, incognito/private browser windows (matched via window title patterns), and common terminal emulators.

#### Scenario: Typing in a terminal emulator under defaults
- **WHEN** the user types inside a default-excluded terminal emulator (such as a shell running `sudo` or SSH prompts)
- **THEN** the privacy gate drops all updates even if OS accessibility exposes the terminal text as non-password

#### Scenario: Typing in an incognito or private browser window
- **WHEN** the active window title matches a configured private/incognito browsing pattern and the incognito exclusion toggle is enabled
- **THEN** the privacy gate drops all updates for that window

### Requirement: Full user configurability with immediate hot-reload
The system SHALL persist privacy configuration locally and allow users to modify policy mode (tiered, blocklist-only, or allowlist-only), manage app/process/window-title blocklist and allowlist rules, and toggle default exclusions (password managers, terminals, incognito windows, unverified fallback), applying changes without restarting the app.

#### Scenario: User switches policy or adds a blocklist rule
- **WHEN** the user updates a privacy rule or toggles a default exclusion in Settings
- **THEN** the new rule persists across restarts and immediately governs the very next capture event
