# Spec Delta

## Purpose

Transforms allowed capture events into resilient live drafts updated on every character and immutable snapshots frozen at meaningful boundaries so text survives crashes, reloads, deletions after send, and accidental clears.

## ADDED Requirements

### Requirement: Single-character live draft updates
The system SHALL maintain an active live draft per focused editing context and persist updates on every permitted character change.

#### Scenario: Typing prior to an unexpected crash
- **WHEN** the user types a message character by character and the target application or host process terminates unexpectedly
- **THEN** the latest persisted draft up to the most recently flushed character remains available for recovery on next inspection

### Requirement: Non-empty-to-empty freeze invariant
The system SHALL never overwrite a non-empty live draft with an empty value or sudden destructive shrink without first freezing the pre-change text as an immutable snapshot.

#### Scenario: Message disappears immediately after send or reload
- **WHEN** an active non-empty draft suddenly becomes empty (or drops sharply below its prior length) due to sending a message, reloading a webpage, or select-all-and-delete
- **THEN** the prior non-empty text is frozen as an immutable snapshot before the live draft resets

#### Scenario: Normal single-character backspacing
- **WHEN** the user deletes one or a few characters while editing normally
- **THEN** the live draft updates in place to reflect the edit without spuriously creating a boundary snapshot for every backspace

### Requirement: Boundary-triggered immutable snapshots
The system SHALL freeze the active non-empty draft into an immutable snapshot when any configured boundary occurs: submit key press (Enter, Ctrl+Enter, Cmd+Enter), focus/window/tab switch, sudden clear/large shrink, or idle timeout.

#### Scenario: Remembering a sent message
- **WHEN** the user types text in a chat window and presses Enter to send it, then types a second message in the same window
- **THEN** both the first sent message and the subsequent draft remain separately recoverable as distinct entries

#### Scenario: Switching apps mid-draft
- **WHEN** the user switches focus to another application or tab after typing a non-empty draft
- **THEN** the departing draft is frozen with its application identifier, window title, boundary reason, and timestamps

#### Scenario: Configurable idle timeout
- **WHEN** no typing occurs in the active non-empty draft for the configured idle timeout duration
- **THEN** the system freezes the draft as an immutable snapshot while avoiding duplicate snapshots if the draft has not changed since the last freeze

### Requirement: Suppression of empty and duplicate snapshots
The system SHALL ignore empty or whitespace-only drafts and SHALL NOT emit duplicate consecutive snapshots with identical text for the same context.

#### Scenario: Repeated boundary events without new typing
- **WHEN** a user focuses an empty input or triggers multiple focus/idle events without modifying the draft text
- **THEN** no duplicate or empty snapshot is recorded
