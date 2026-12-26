# Spec Delta

## Purpose

Captures text input across desktop applications and browsers in real time, preferring OS accessibility state and falling back to low-level keyboard events where supported, while surfacing platform capability and permission state.

## ADDED Requirements

### Requirement: Normalized single-character and text-state capture
The system SHALL emit normalized capture events on single-character input changes, including full text snapshots when available from the OS accessibility layer and reconstructed character updates when operating in keyboard-hook fallback mode.

#### Scenario: Accessibility-backed text entry
- **WHEN** the user types a single character into a focused standard text field whose application exposes accessibility text state
- **THEN** the system emits an accessibility-verified update containing the updated text content, the active application identifier, window title, and a field verification flag set to verified

#### Scenario: Hook-fallback text entry on hook-capable platforms
- **WHEN** the user types a printable character in an application that does not expose accessibility text state on Windows, macOS, or Linux X11
- **THEN** the system translates the keystroke using the active foreground keyboard layout and emits an unverified fallback update associated with the active application and window title

#### Scenario: Non-Latin and multi-layout keyboard input
- **WHEN** the user switches keyboard layouts or commits text via an input method editor (IME)
- **THEN** the system preserves the resulting Unicode characters without corrupting multi-byte characters or assuming an English layout

### Requirement: Sensitive field and secure input signaling
The system SHALL attach password-field and secure-input status to every emitted capture event whenever the operating system reports it.

#### Scenario: OS-reported password field
- **WHEN** focus moves into a text input marked as a password or secure text field by the operating system
- **THEN** the emitted metadata marks the field as sensitive so downstream privacy filtering can drop all text updates without storing them

#### Scenario: OS-level secure keyboard input active
- **WHEN** macOS reports that Secure Event Input is enabled
- **THEN** capture emits a sensitive/secure state indicator and suppresses fallback key capture until Secure Event Input clears

### Requirement: Active focus and boundary event emission
The system SHALL emit normalized boundary signals for focus transitions, window or tab title changes, and submit key presses (such as Enter, Ctrl+Enter, or Cmd+Enter).

#### Scenario: Switching between applications or tabs
- **WHEN** the user moves focus from one application, window, or browser tab to another
- **THEN** the system emits a focus-change signal identifying both the departing and newly focused contexts

#### Scenario: Pressing a submit shortcut
- **WHEN** the user presses Enter, Ctrl+Enter, or Cmd+Enter inside an editable context
- **THEN** the system emits a submit-boundary signal prior to processing any subsequent clearing of the text field

### Requirement: Graceful Wayland degraded mode and permission reporting
The system SHALL report OS capture permissions and active capture mode (full hybrid vs. degraded accessibility-only), and on Linux Wayland v1 SHALL operate in accessibility-only mode without requiring elevated privileges.

#### Scenario: Running on Linux Wayland
- **WHEN** the application starts inside a Linux Wayland session
- **THEN** capture initializes using accessibility events only, does not request elevated system permissions, and reports degraded mode (no hook fallback) to the UI

#### Scenario: Missing macOS accessibility or input monitoring permission
- **WHEN** required macOS accessibility or input monitoring permissions have not been granted
- **THEN** the system does not crash, continues running in a reduced or inactive state, and exposes the exact missing permissions so the UI can guide the user
