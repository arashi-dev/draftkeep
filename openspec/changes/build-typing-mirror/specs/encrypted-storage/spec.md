# Spec Delta

## Purpose

Persists live drafts and frozen snapshots exclusively on the local machine in an encrypted full-text-searchable database unlocked via the OS keychain, with retention controls and instant panic-wipe operations.

## ADDED Requirements

### Requirement: Local-only encrypted database keyed by OS keychain
The system SHALL generate a cryptographically random database key on first run, store it in the native OS credential store, encrypt the local database at rest, and make zero outbound network connections.

#### Scenario: First-run database initialization
- **WHEN** the app runs for the first time without an existing key or database
- **THEN** it creates a random key in the OS credential store (Windows Credential Manager, macOS Keychain, or Linux Secret Service) and initializes an encrypted local database unreadable as plaintext on disk

#### Scenario: Subsequent unattended startup
- **WHEN** the app launches on later runs with the OS keychain available
- **THEN** it retrieves the stored key automatically and opens the encrypted database without prompting the user for a passphrase

#### Scenario: Keychain unavailable error handling
- **WHEN** the OS credential store cannot be accessed
- **THEN** the system refuses to fall back to plaintext storage, pauses capture, and reports a clear actionable error state to the UI

### Requirement: Durable writes and full-text search
The system SHALL commit live draft updates durably on every character change and provide full-text search across entry text, application identifier, and window title, filterable by time range and pinned status.

#### Scenario: Searching recovered drafts
- **WHEN** the user searches by a keyword, phrase, app name, or window title
- **THEN** the store returns matching live drafts and immutable snapshots ordered by recency (or relevance) within the encrypted database

### Requirement: Entry pinning and deletion
The system SHALL allow users to pin or unpin individual entries and permanently delete individual entries.

#### Scenario: Pinning protects an entry from retention cleanup
- **WHEN** an entry is pinned and its age exceeds the configured retention window
- **THEN** automated retention cleanup leaves the pinned entry intact while expiring unpinned entries

### Requirement: Configurable retention and storage cap
The system SHALL enforce a configurable auto-expiry retention window (defaulting to 14 days) and configurable maximum database size cap, automatically pruning oldest unpinned entries when thresholds are exceeded.

#### Scenario: Unpinned entries expire automatically
- **WHEN** unpinned entries become older than the configured retention period
- **THEN** retention cleanup deletes those entries and removes them from full-text search results

#### Scenario: Storage cap reached
- **WHEN** the database size exceeds the configured maximum cap
- **THEN** retention cleanup prunes the oldest unpinned entries until usage falls within the cap

### Requirement: Panic wipe actions
The system SHALL provide immediate destructive actions to wipe entries from the last 5 minutes and to wipe all stored history (including search index entries).

#### Scenario: Wipe last 5 minutes
- **WHEN** the user invokes "Wipe last 5 minutes"
- **THEN** all live drafts and snapshots created or updated within the previous 5 minutes are permanently deleted from storage and search results, and active buffers matching wiped state are cleared

#### Scenario: Wipe all history
- **WHEN** the user invokes "Wipe all" and confirms
- **THEN** all drafts and snapshots (including pinned entries) are permanently deleted from storage and search results
