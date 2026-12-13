# AI Development Workspace --- Product & Engineering Plan

**Status:** Initial product plan\
**Version:** 0.1\
**Date:** 2026-12-12\
**Working title:** TBD\
**Platform:** Windows first; cross-platform architecture for Windows,
macOS, and Linux\
**Stack:** React + TypeScript, Tauri 2, Rust, SQLite

------------------------------------------------------------------------

## 1. Product Vision

Build a desktop AI development workspace focused on **AI conversations,
coding agents, projects, shared context, and heavy engineering
workloads**.

This is **not a VS Code replacement** and is not intended to compete as
a full traditional code editor. The application is a dedicated place to
work with AI systems on real software projects: understand large
codebases, plan complex changes, delegate work to agents, execute native
coding CLIs, inspect modifications, run builds and tests, and preserve
project knowledge across sessions.

The product combines the strongest relevant ideas from Kivo's AI
workspace and terminal implementation with a purpose-built, chat-first
product architecture.

### Product principle

> One project. One shared brain. Any AI agent. Heavy workloads, under
> your control.

### Primary outcomes

Users should be able to:

1.  Open or create a project and let the application understand its
    structure.
2.  Start persistent AI conversations scoped to that project.
3.  Choose a native coding CLI or a direct API model for each
    conversation or task.
4.  Switch providers without losing project-level knowledge.
5.  Run long tasks, monitor progress, interrupt work, and resume
    sessions where supported.
6.  Review file changes, diffs, Git state, build output, and test
    results.
7.  Reuse skills, instructions, context, and tools across compatible
    agents.
8.  Coordinate multiple agents without losing control of shared files or
    project state.

------------------------------------------------------------------------

## 2. Product Boundaries

### In scope

-   Chat-first AI development workspace.
-   Project and workspace management.
-   Native coding-agent CLI integration.
-   Direct API model providers and custom endpoints.
-   Provider-specific session handling and capability detection.
-   PTY-backed interactive terminal sessions.
-   Structured agent conversations where provider protocols support
    them.
-   Persistent conversation and task history.
-   Shared project context and configurable instructions.
-   Skills library and provider-specific skill adaptation.
-   File browsing, previews, diffs, and change review.
-   Git status, diffs, branches, commits, and checkpoints.
-   Build and test command execution.
-   Background tasks and later multi-agent orchestration.
-   MCP integration and external tools.
-   Secure credential storage.

### Explicitly out of scope for the initial product

-   Recreating VS Code's complete editor experience.
-   Building a general-purpose extension marketplace.
-   Reimplementing language servers, debuggers, and every IDE feature.
-   Replacing the user's installed coding CLIs.
-   Guaranteeing identical features across providers.
-   Treating a PTY as a structured agent protocol.
-   Claiming that approval prompts provide OS-level sandboxing.
-   Automatically allowing multiple agents to edit the same files
    concurrently without coordination.

A lightweight code viewer, file preview, diff viewer, and editor for
small changes are useful supporting features, but the application
remains centered on AI work.

------------------------------------------------------------------------

## 3. Reference: What to Learn from Kivo

Reference repository: https://github.com/AchiraStudio/kivo

Kivo is a useful reference for the desktop stack and for practical
native CLI integration. Its relevant implementation areas include:

-   Rust + Tauri desktop backend and React frontend.
-   Native CLI discovery and provider-specific launch construction.
-   PTY process creation, input, resize, output streaming, reattachment,
    and shutdown.
-   Terminal rendering through xterm.js.
-   Agent sessions and conversation persistence.
-   Provider-specific event parsing and runtime management.
-   Permission and approval workflows.
-   Usage information, history import, attachments, and MCP integration.

### Kivo implementation areas to study

  --------------------------------------------------------------------------------------------
  Kivo area                                    Relevance to this       Approach
                                               product                 
  -------------------------------------------- ----------------------- -----------------------
  `src-tauri/src/commands/agent_terminal.rs`   PTY lifecycle, terminal Study and extract
                                               I/O, resize, attach,    generic concepts; do
                                               output buffering        not copy app-specific
                                                                       logic wholesale

  `src-tauri/src/commands/agent.rs`            Provider discovery,     Use as a reference for
                                               launch configuration,   provider adapters and
                                               session and process     runtime lifecycle
                                               management              

  `src/lib/agent.ts`                           Frontend-to-backend     Adapt to the new app's
                                               agent integration       typed API
                                               patterns                

  Approval and policy modules                  User confirmation and   Rebuild around explicit
                                               execution policy        security boundaries and
                                                                       provider capabilities

  Agent workspace audit and overhaul plan      Known limitations,      Use as a checklist;
                                               protocol differences,   re-verify against
                                               and architectural       current provider
                                               direction               versions
  --------------------------------------------------------------------------------------------

### Reusable engineering concepts

-   Use `portable-pty` for interactive terminal processes.
-   Separate process lifecycle from frontend terminal rendering.
-   Stream output as events and support reconnecting to an existing
    session.
-   Keep a bounded output buffer for terminal reattachment.
-   Track process IDs and terminate child process trees correctly.
-   Use provider-specific command builders rather than one generic
    command string.
-   Persist session metadata independently from transient process state.
-   Treat provider protocol parsing as an adapter responsibility.
-   Keep approval, policy, and execution decisions in the Rust backend.

### Do not copy blindly

Kivo contains application-specific workspace paths, MCP integration,
permissions, configuration, and database assumptions. These should not
be imported into the new application without redesign.

The Kivo audit also identified important limitations to account for:

-   A fixed working directory is not suitable; every run must use an
    explicitly selected project/workspace root.
-   PTY output buffering and reattachment need careful handling to avoid
    duplicated or stale terminal content.
-   Provider capabilities differ; cancellation, approvals, session
    resume, and structured events cannot be assumed.
-   Some provider protocol paths may be experimental or incompletely
    verified and should be version-checked at runtime.
-   A CLI running as the current OS user is not sandboxed merely because
    the application displays an approval dialog.
-   Global provider configuration should not be silently mutated to
    inject app-specific MCP or policy settings.
-   Long-running sessions need robust cleanup and recovery behavior.
-   Multiple writers to the same provider session or project files can
    cause lost messages or conflicting edits.

Before reusing any Kivo code, review its current license, file-level
notices, dependencies, and security posture. Preserve required notices
and attribution. Perform a fresh security review rather than assuming
the reference implementation is production-safe.

------------------------------------------------------------------------

## 4. Core User Experience

### 4.1 Main application structure

The application should have four primary areas:

1.  **Project sidebar**
    -   Recent projects.
    -   Pinned projects.
    -   Project conversations.
    -   Tasks and background runs.
    -   Skills and reusable resources.
2.  **Main conversation workspace**
    -   Chat messages.
    -   Streaming responses.
    -   Tool and command activity.
    -   Agent status.
    -   Attachments and referenced files.
    -   Task plans and progress.
    -   Approvals and review requests.
3.  **Context and activity panel**
    -   Active project.
    -   Context sources used by the current conversation.
    -   Active agent and model.
    -   Running tasks.
    -   Changed files.
    -   Git state.
    -   Build and test status.
4.  **Composer**
    -   Prompt input.
    -   Agent/provider selector.
    -   Model and reasoning controls when supported.
    -   Project/file attachments.
    -   Skill selection.
    -   Execution mode and permission summary.

The layout should be customizable, but the default should remain clean
and chat-first.

### 4.2 Conversations

Each conversation should have:

-   A stable ID and title.
-   Project association, optional for general conversations.
-   Provider and model metadata.
-   Session/runtime references where applicable.
-   Message history.
-   Context snapshot or references to context sources.
-   Tool and command events.
-   Approval history.
-   File changes associated with the conversation.
-   Task state and recovery metadata.

Users should be able to create, rename, archive, search, duplicate, and
delete conversations.

Switching providers should create a new provider session or handoff
operation where supported. Do not pretend that a provider-native session
can always be transferred to another provider. Preserve the conversation
transcript and project context so another agent can continue from a
generated handoff summary.

### 4.3 Project hub

The project hub should support:

-   Open existing folder.
-   Create a project folder.
-   Recent and pinned projects.
-   Project metadata and display name.
-   Configurable project root.
-   Git repository detection.
-   Project health and indexing status.
-   Project-specific instructions.
-   Project-level skills.
-   Project conversations and task history.
-   Optional workspace profiles for different branches or worktrees.

Project selection must be explicit. No agent should accidentally run
against the application's own installation directory or a hardcoded
default workspace.

------------------------------------------------------------------------

## 5. Agent and Provider Architecture

### 5.1 Provider adapter model

Build a provider registry with a common internal interface and
provider-specific implementations.

A provider adapter should describe:

-   Provider ID and display name.
-   Installation and executable detection.
-   Version detection.
-   Authentication status where detectable.
-   Available models where discoverable.
-   Launch and configuration options.
-   Supported interaction protocol.
-   Session creation and resume behavior.
-   Streaming/event format.
-   Cancellation behavior.
-   Permission and approval support.
-   Context and attachment support.
-   Usage information, if available.
-   Known limitations and minimum supported version.

Use capability declarations rather than assuming every provider supports
every feature.

Example conceptual capability set:

  -----------------------------------------------------------------------
  Capability                          Meaning
  ----------------------------------- -----------------------------------
  `streaming`                         Incremental output

  `structured_events`                 Typed messages/tool events rather
                                      than terminal text

  `interactive_tui`                   Requires a terminal UI

  `session_resume`                    Provider-native session
                                      continuation

  `cancel`                            Reliable cancellation mechanism

  `approval_requests`                 Structured permission requests

  `model_selection`                   Model can be selected at launch or
                                      runtime

  `reasoning_effort`                  Reasoning level can be configured

  `file_context`                      Files can be attached or referenced

  `usage_reporting`                   Token, quota, or usage information
                                      is available
  -----------------------------------------------------------------------

A capability may be `supported`, `unsupported`, or `unknown`. Do not
expose unverified features as supported.

### 5.2 Initial providers

Recommended integration order:

1.  Claude Code.
2.  OpenAI Codex.
3.  Gemini CLI.
4.  OpenCode.
5.  Custom executable / custom CLI adapter.

The provider list should be extensible. Additional agents can be added
after the adapter contract is stable.

### 5.3 Two execution modes

**Native CLI mode**

-   Uses the user's installed CLI.
-   Respects that CLI's own authentication and provider-specific
    behavior.
-   Supports interactive terminal workflows where necessary.
-   Supports structured protocols where available.
-   Does not require the app to reimplement the provider's agent loop.

**Direct API mode**

-   Calls model APIs from the Rust backend.
-   Supports custom API keys and compatible endpoints.
-   Uses the application's own conversation, tool, context, and
    execution orchestration.
-   Must clearly distinguish model API access from a CLI subscription or
    account entitlement.

These modes should be visibly distinct in the UI and in stored
configuration.

### 5.4 Protocol strategy

Prefer structured protocols for agent conversations when they are stable
and supported. Use PTY for interactive terminal applications and native
TUI workflows.

Do not build the entire agent system around parsing terminal output.
Terminal text is not a reliable substitute for typed tool calls,
permission requests, or session events.

Potential protocol approaches:

-   Provider-native JSONL or app-server protocols.
-   Agent Client Protocol (ACP), where supported and verified.
-   Provider HTTP APIs for direct API mode.
-   PTY for interactive CLI/TUI fallback.

Pin or record tested provider versions. Add runtime compatibility checks
and graceful fallback behavior.

### 5.5 Agent runtime lifecycle

Every run should move through an explicit lifecycle:

`queued → preparing → starting → running → waiting_for_approval → completing → completed`

Other terminal states:

-   `cancelled`
-   `failed`
-   `interrupted`
-   `timed_out`
-   `needs_recovery`

The runtime must handle:

-   Process startup failures.
-   Authentication failures.
-   Invalid model or effort settings.
-   User cancellation.
-   Application shutdown.
-   Child-process cleanup.
-   Lost frontend connections.
-   Provider crashes.
-   Partial output.
-   Session recovery after restart.

A conversation must not be marked completed merely because the PTY
process exited; provider-specific completion events and exit status
should be considered.

------------------------------------------------------------------------

## 6. Terminal and Process Management

The terminal is an important execution surface, but it is not the whole
product.

### 6.1 PTY manager

Create a generic Rust PTY manager responsible for:

-   Creating PTY pairs.
-   Spawning a process with a specified executable and argument list.
-   Setting the working directory.
-   Setting a controlled environment.
-   Reading and streaming output.
-   Writing user input.
-   Resizing the PTY.
-   Maintaining a bounded output buffer.
-   Reattaching terminal views.
-   Tracking process and child-process IDs.
-   Closing sessions and terminating process trees.
-   Reporting exit codes and signals.

Use `portable-pty` as the initial implementation candidate, subject to
platform testing.

### 6.2 Terminal frontend

Use xterm.js for terminal rendering.

Frontend capabilities:

-   Multiple terminal tabs.
-   Terminal session attachment.
-   Input and keyboard shortcuts.
-   Resize handling.
-   Scrollback.
-   Copy/paste.
-   Search within terminal output.
-   Clear terminal.
-   Reconnect after view changes.
-   Distinguish terminal sessions from chat agent sessions.

### 6.3 Process execution rules

-   Always use an explicit project working directory.
-   Avoid shell string concatenation for executable arguments.
-   Use argument arrays and safe command construction.
-   Clearly show the command, executable, working directory, and
    execution mode before high-impact actions.
-   Do not silently run installation scripts.
-   Make command approval policy configurable.
-   Provide cancellation and process-tree cleanup.
-   Preserve output and exit status for task history.
-   Treat shell access as powerful access to the user's account.

### 6.4 Terminal session separation

A terminal session and a structured agent session are different
resources. They may be linked, but must not be conflated.

A terminal can be opened independently for normal shell use. A provider
adapter can also create a PTY-backed agent session when that provider
requires an interactive TUI.

------------------------------------------------------------------------

## 7. Unified Context Engine

The shared context engine is a major product feature.

### 7.1 Context layers

Context should be assembled from distinct scopes:

1.  **Global context**
    -   User-defined preferences.
    -   Global instructions.
    -   Shared skills and defaults.
2.  **Project context**
    -   Project description.
    -   Architecture.
    -   Technology stack.
    -   Project instructions.
    -   Important decisions.
    -   Build and test commands.
3.  **Workspace context**
    -   Active folder or worktree.
    -   Current branch.
    -   Relevant file changes.
    -   Current task state.
4.  **Conversation context**
    -   Conversation history.
    -   Decisions and constraints.
    -   Current plan.
    -   Previous agent handoff summary.
5.  **Task context**
    -   Task description.
    -   Acceptance criteria.
    -   Relevant files.
    -   Dependencies.
    -   Agent assignment and progress.
6.  **Provider context**
    -   Provider-specific instruction files.
    -   Protocol constraints.
    -   Context format and token limits.

### 7.2 Project indexing

Initial indexing should include:

-   File and folder inventory.
-   Language and file-type detection.
-   Git metadata.
-   README and documentation discovery.
-   Existing agent instruction files.
-   Build and test configuration discovery.
-   Ignore rules from `.gitignore` and application configuration.

Later indexing can add:

-   SQLite FTS5 full-text search.
-   Symbol and dependency indexing.
-   Embeddings and semantic retrieval.
-   Incremental indexing through filesystem watchers.
-   Context ranking based on task relevance.

Do not index everything indiscriminately. Exclude generated directories,
build outputs, dependency caches, binaries, secrets, and user-configured
paths.

### 7.3 Context controls

Users should be able to:

-   Inspect which context sources will be sent.
-   Pin important files or instructions.
-   Exclude sensitive paths.
-   Add project notes and decisions.
-   Set context budgets.
-   Clear or regenerate summaries.
-   Choose which context layers a provider receives.
-   Review handoff summaries before switching agents.

Context should be transparent and inspectable, not a hidden black box.

### 7.4 Persistence

Store durable project knowledge separately from raw conversation
transcripts.

Suggested knowledge records:

-   Project overview.
-   Architecture notes.
-   Technical decisions.
-   Coding conventions.
-   Known issues.
-   Milestone status.
-   Active tasks.
-   Handoff summaries.

Generated summaries must remain editable and traceable to their source
conversations or files.

------------------------------------------------------------------------

## 8. Unified Skills System

Create a centralized skills library that can be shared across projects
and compatible agents.

### 8.1 Skill structure

A skill should include:

-   Name and unique ID.
-   Description.
-   Instructions.
-   Optional supporting files.
-   Tags and category.
-   Version.
-   Source and license metadata.
-   Global or project scope.
-   Compatibility metadata.
-   Activation rules.

### 8.2 Skill operations

-   Create a skill.
-   Import a skill.
-   Edit and version a skill.
-   Enable or disable a skill.
-   Assign skills globally or per project.
-   Select skills per conversation or task.
-   Search and filter skills.
-   Export skills.
-   Preview provider-specific output.

### 8.3 Compatibility

Use an open, file-based skill format where practical. Adapt or expose
skills in each provider's supported format.

Do not assume that every CLI reads the same skill directory or
interprets the same frontmatter. Provider adapters should report how a
skill is delivered and whether it is actually available to that
provider.

------------------------------------------------------------------------

## 9. Direct API and BYOK System

### 9.1 Provider support

Initial direct API targets:

-   OpenAI.
-   Anthropic.
-   Google Gemini.
-   OpenAI-compatible endpoints.
-   Ollama or compatible local model servers.

### 9.2 Configuration

Per provider configuration may include:

-   Display name.
-   API base URL.
-   API key.
-   Model ID.
-   Default model.
-   Maximum output tokens.
-   Temperature, if supported.
-   Reasoning effort, if supported.
-   Timeout.
-   Custom headers, with sensitive-value handling.
-   Provider-specific request options.

### 9.3 Credential security

API keys must never be stored in:

-   React localStorage or sessionStorage.
-   Plaintext project configuration.
-   Conversation messages.
-   Ordinary SQLite settings fields.
-   Logs, crash reports, or analytics.

Use the operating system credential vault through a Rust-side credential
abstraction:

-   Windows Credential Manager.
-   macOS Keychain.
-   Linux Secret Service / supported keyring backend.

The frontend should receive only safe metadata such as provider name and
whether a key is configured. Secrets should be retrieved by the Rust
backend only when needed.

Provide key replacement, deletion, connection testing, and redacted
diagnostics.

------------------------------------------------------------------------

## 10. File Operations and Change Review

This is not a full IDE, but users need confidence in what agents change.

### 10.1 File workspace

-   Project file tree.
-   File search.
-   Text and code preview.
-   Markdown preview.
-   Image preview.
-   Open file from a conversation or tool event.
-   Reveal file in the operating system.
-   Copy file path.
-   Basic editor for small text changes, optional.

### 10.2 Change review

-   Detect changed, added, deleted, and renamed files.
-   Display unified diffs.
-   Show changes by conversation/task/agent where attribution is
    available.
-   Compare against Git baseline.
-   Allow users to inspect changes before accepting or committing.
-   Warn when external edits occur during an agent run.
-   Preserve snapshots or checkpoints before risky operations.

Do not claim reliable per-agent attribution if multiple processes write
to the same working tree without isolation.

### 10.3 Git integration

Initial Git features:

-   Detect repository and branch.
-   Show working-tree status.
-   View diffs.
-   Stage and unstage files.
-   Commit with user confirmation.
-   Create and switch branches.
-   Create checkpoints before agent work.
-   Restore from a checkpoint with clear confirmation.

Later:

-   Worktree management.
-   Per-task branches.
-   Conflict detection.
-   Commit suggestions.
-   Pull and push workflows.

------------------------------------------------------------------------

## 11. Heavy Workloads and Agent Orchestration

Multi-agent orchestration should be introduced only after single-agent
execution, session recovery, context, and change review are reliable.

### 11.1 Task system

A task should include:

-   Title and description.
-   Project and workspace.
-   Acceptance criteria.
-   Priority.
-   Dependencies.
-   Assigned provider/agent.
-   Context references.
-   Execution state.
-   Logs and artifacts.
-   Changed files.
-   Review status.

### 11.2 Background runs

Users should be able to:

-   Start a long-running task.
-   Continue using other conversations.
-   See progress and current activity.
-   Open the run's conversation.
-   Cancel a run.
-   Retry a failed run.
-   Resume a recoverable session.
-   Inspect logs, changed files, and test results.

### 11.3 Multi-agent coordination

Potential roles:

-   Planner / architect.
-   Research agent.
-   Implementation agent.
-   Reviewer / tester.

The application should orchestrate explicit task handoffs rather than
simply launching several agents with unrestricted access to the same
directory.

Initial coordination model:

1.  Planner creates a task breakdown.
2.  User reviews and approves the plan.
3.  Tasks are assigned to agents.
4.  Agents work sequentially or in isolated Git worktrees.
5.  Results are collected.
6.  Reviewer checks changes and test results.
7.  User accepts, requests revisions, or rejects the work.

### 11.4 Shared-file safety

Concurrent agents editing the same working tree can overwrite one
another's changes.

Mitigations:

-   One active writer per workspace by default.
-   File-change monitoring.
-   Git checkpoint before execution.
-   Worktree isolation for parallel tasks.
-   Explicit ownership of task workspaces.
-   Conflict detection and review.
-   No automatic merge without user-visible review.

------------------------------------------------------------------------

## 12. MCP and External Tools

Add MCP support after the core runtime is stable.

Capabilities:

-   Add and remove MCP servers.
-   Configure local and remote servers.
-   Manage environment variables and secrets securely.
-   Enable or disable servers per project.
-   Show available tools and resources.
-   Control which agents can access which servers.
-   Require approval for sensitive operations.
-   Display tool activity in the conversation.

MCP configuration should be managed by the application without silently
rewriting unrelated global provider configuration. Prefer scoped
configuration or provider-supported launch-time configuration.

------------------------------------------------------------------------

## 13. Security, Permissions, and Trust

Security is a product requirement, not a later polish task.

### 13.1 Trust boundaries

The application must clearly distinguish:

-   Reading project files.
-   Writing project files.
-   Running shell commands.
-   Installing packages or tools.
-   Accessing the network.
-   Reading environment variables.
-   Accessing credentials.
-   Using MCP tools.
-   Modifying Git state.
-   Deleting or overwriting data.

### 13.2 Approval policy

Provide configurable modes, for example:

-   **Ask every time:** confirm each sensitive action.
-   **Project trusted:** allow selected low-risk operations in a trusted
    project.
-   **Custom:** configure rules by action type and command category.

Never represent an application-level approval policy as a true sandbox.

### 13.3 Additional security requirements

-   Redact secrets from logs and UI.
-   Avoid passing secrets in process arguments where possible.
-   Protect app-local databases and files.
-   Validate paths and prevent path traversal.
-   Restrict file operations to approved roots unless explicitly
    authorized.
-   Avoid executing project scripts automatically on project open.
-   Preview setup scripts before execution.
-   Require confirmation for destructive operations.
-   Keep an auditable activity log.
-   Apply safe defaults for MCP tools.
-   Handle symlinks and junctions carefully.
-   Provide a clear way to stop all active runs.

For stronger isolation, consider OS-level sandboxing, containers, or
separate OS users in a later phase. Do not promise that these are
available until implemented and tested on each platform.

------------------------------------------------------------------------

## 14. Technical Architecture

### 14.1 Frontend

Recommended:

-   React.
-   TypeScript.
-   Vite.
-   Tauri 2.
-   Zustand for local UI/application state.
-   TanStack Query for asynchronous backend data.
-   React Router for navigation.
-   Tailwind CSS or a consistent component system.
-   xterm.js for terminal surfaces.
-   Monaco only for optional code editing/preview features, not as the
    product's core.

Frontend responsibilities:

-   Chat and conversation UI.
-   Project and task navigation.
-   Agent selection and configuration.
-   Streaming presentation.
-   Context inspection.
-   Approval dialogs.
-   Terminal rendering.
-   Diff and file preview.
-   Settings and provider setup.

The frontend must not own process execution, secret handling, or
security decisions.

### 14.2 Rust backend

Rust owns:

-   Project/workspace manager.
-   Provider registry and adapters.
-   Agent runtime and process lifecycle.
-   PTY manager.
-   Structured protocol clients.
-   Conversation persistence.
-   Task orchestration.
-   Context engine and indexing.
-   Skills manager.
-   Credential vault.
-   File operations and filesystem watching.
-   Git integration.
-   MCP management.
-   Permission policy and audit events.
-   Tauri command and event boundary.

### 14.3 Suggested Rust modules

``` text
src-tauri/src/
  app/
    state.rs
    events.rs
    errors.rs

  projects/
    commands.rs
    manager.rs
    scanner.rs
    config.rs

  conversations/
    commands.rs
    service.rs
    repository.rs
    models.rs

  providers/
    mod.rs
    registry.rs
    capabilities.rs
    discovery.rs
    adapters/
      claude_code/
      codex/
      gemini_cli/
      opencode/
      custom_cli/

  runtime/
    manager.rs
    session.rs
    lifecycle.rs
    recovery.rs
    process.rs
    protocol/

  terminal/
    commands.rs
    pty_manager.rs
    session.rs
    buffer.rs

  context/
    manager.rs
    indexer.rs
    retrieval.rs
    summarizer.rs
    sources.rs

  skills/
    commands.rs
    manager.rs
    format.rs
    adapters/

  api/
    providers/
    client.rs
    models.rs

  credentials/
    vault.rs
    commands.rs

  tasks/
    manager.rs
    scheduler.rs
    models.rs
    orchestration.rs

  files/
    commands.rs
    watcher.rs
    diff.rs
    preview.rs

  git/
    commands.rs
    service.rs
    worktrees.rs

  permissions/
    policy.rs
    approvals.rs
    audit.rs

  mcp/
    manager.rs
    config.rs

  database/
    mod.rs
    migrations/
```

This is a target module map, not a requirement to create every file at
project initialization. Keep early milestones small and avoid premature
abstraction.

### 14.4 Suggested dependencies

Evaluate and pin compatible versions during implementation:

-   `tauri` --- desktop shell.
-   `tokio` --- asynchronous runtime.
-   `serde` / `serde_json` --- serialization.
-   `portable-pty` --- interactive PTY.
-   `keyring` --- OS credential storage.
-   `rusqlite` or SQLx --- SQLite persistence.
-   SQLite FTS5 --- full-text search.
-   `notify` --- filesystem watching.
-   `git2` --- Git integration.
-   `reqwest` --- HTTP clients.
-   `uuid` --- stable IDs.
-   `tracing` --- structured logging.
-   `ignore` --- respect ignore files during scanning.

Choose dependencies based on platform support, maintenance status,
license, and security review.

------------------------------------------------------------------------

## 15. Data Model

Initial SQLite entities:

  -----------------------------------------------------------------------
  Entity                              Purpose
  ----------------------------------- -----------------------------------
  `projects`                          Registered project folders and
                                      metadata

  `workspaces`                        Project workspaces, roots,
                                      branches, or worktrees

  `conversations`                     Chat identity and provider
                                      association

  `messages`                          User and assistant messages

  `message_parts`                     Text, attachments, tool calls, and
                                      structured content

  `agent_runs`                        Runtime execution and lifecycle
                                      state

  `provider_sessions`                 Provider-native session identifiers
                                      and metadata

  `terminal_sessions`                 PTY process and terminal metadata

  `tasks`                             Long-running work and orchestration

  `task_dependencies`                 Task relationships

  `context_sources`                   Files, notes, instructions, and
                                      other context references

  `project_knowledge`                 Durable project notes and decisions

  `skills`                            Skill definitions and metadata

  `project_skills`                    Project-to-skill assignments

  `file_changes`                      Observed file changes and task
                                      association

  `approvals`                         User decisions and approval history

  `activity_events`                   Auditable runtime and project
                                      activity

  `provider_configs`                  Non-secret provider configuration

  `index_entries`                     Search/index metadata
  -----------------------------------------------------------------------

Secrets belong in the OS credential vault, not in these tables.

Persist timestamps in UTC and store enough provider/version metadata to
support debugging and recovery.

------------------------------------------------------------------------

## 16. Tauri API and Event Design

Use typed commands and events. Keep payloads versionable and avoid
exposing internal Rust structures directly without a stable API layer.

### Example command groups

**Projects** - `project_list` - `project_open` - `project_register` -
`project_create` - `project_update` - `project_remove` - `project_scan`

**Conversations** - `conversation_create` - `conversation_list` -
`conversation_get` - `conversation_rename` - `conversation_archive` -
`conversation_delete`

**Providers** - `provider_list` - `provider_detect` -
`provider_get_capabilities` - `provider_test` - `provider_configure`

**Agent runtime** - `agent_run_start` - `agent_run_send` -
`agent_run_cancel` - `agent_run_get` - `agent_run_list` -
`agent_run_resume`

**Terminal** - `terminal_open` - `terminal_write` - `terminal_resize` -
`terminal_attach` - `terminal_list` - `terminal_close`

**Context and skills** - `context_inspect` - `context_search` -
`context_reindex` - `skill_list` - `skill_import` - `skill_update` -
`skill_assign`

**Files and Git** - `file_read` - `file_search` - `file_diff` -
`git_status` - `git_diff` - `git_stage` - `git_commit` -
`git_worktree_create`

### Example event groups

-   `agent:status`
-   `agent:message`
-   `agent:tool-start`
-   `agent:tool-update`
-   `agent:tool-end`
-   `agent:approval`
-   `agent:exit`
-   `terminal:output`
-   `terminal:exit`
-   `project:index-progress`
-   `project:file-change`
-   `task:progress`
-   `task:completed`
-   `task:failed`

Events should include stable run/session IDs, sequence numbers where
ordering matters, and timestamps. Support frontend reconnection without
duplicating already-rendered output.

------------------------------------------------------------------------

## 17. Performance and Reliability

The product must remain responsive during heavy tasks.

Requirements:

-   Keep long-running work off the UI thread.
-   Stream output incrementally.
-   Use bounded terminal buffers.
-   Paginate or virtualize long conversations and activity logs.
-   Debounce filesystem events.
-   Perform indexing incrementally.
-   Avoid rescanning the entire project after every change.
-   Limit concurrent indexing and background tasks.
-   Use cancellation tokens for async operations.
-   Make database migrations safe and testable.
-   Recover gracefully after app restart.
-   Preserve partial output from interrupted runs.
-   Avoid loading entire large files into the UI.
-   Provide clear resource and task status.

Do not set arbitrary high concurrency defaults. Start conservatively and
allow configuration after resource measurements.

------------------------------------------------------------------------

## 18. Development Roadmap

The roadmap is ordered to establish a reliable foundation before adding
orchestration complexity.

### Phase 0 --- Product foundation

**Goal:** Establish the application shell and engineering standards.

Deliverables:

-   Tauri 2 + React + TypeScript project.
-   Rust backend structure.
-   App navigation and design system.
-   SQLite database and migrations.
-   Typed frontend/backend API boundary.
-   Structured logging and error handling.
-   Build and release pipeline.
-   Platform capability abstraction.

Acceptance criteria:

-   App launches reliably.
-   Database initializes and migrates.
-   Frontend can call typed Rust commands.
-   Logs are useful and do not expose secrets.
-   CI builds the initial application.

### Phase 1 --- Project hub

**Goal:** Open, register, and manage real development projects.

Deliverables:

-   Open folder dialog.
-   Recent and pinned projects.
-   Project metadata.
-   Project root validation.
-   Basic file tree.
-   Git repository detection.
-   Project configuration and instructions.
-   Safe project scanning and ignore rules.

Acceptance criteria:

-   User can register and reopen a project.
-   Every project has an explicit root.
-   Scanner respects ignore rules and excludes sensitive/generated paths
    by default.
-   No project scripts execute on open.

### Phase 2 --- Generic terminal and process manager

**Goal:** Build a robust reusable PTY foundation inspired by Kivo.

Deliverables:

-   Rust PTY manager.
-   xterm.js terminal UI.
-   Open/write/resize/attach/close.
-   Output streaming and bounded buffer.
-   Session IDs and process tracking.
-   Working-directory selection.
-   Child-process cleanup.
-   Multiple terminal tabs.
-   Terminal recovery behavior.

Acceptance criteria:

-   Interactive shell works on the target OS.
-   Unicode and resizing work.
-   Reattachment does not duplicate output.
-   Closing a session terminates its child process tree.
-   Terminal can start in the selected project root.
-   Failure and exit states are visible.

### Phase 3 --- Provider registry and discovery

**Goal:** Detect installed agent CLIs and define provider contracts.

Deliverables:

-   Provider adapter interface.
-   Executable discovery.
-   Version detection.
-   Authentication status where detectable.
-   Capability metadata.
-   Provider configuration UI.
-   Provider compatibility tests.

Acceptance criteria:

-   Providers can be detected independently.
-   Missing or incompatible CLIs show actionable errors.
-   Unknown capabilities are not presented as supported.
-   Provider-specific code is isolated from generic runtime code.

### Phase 4 --- First native agent integrations

**Goal:** Run coding agents from the application.

Recommended order:

1.  Claude Code.
2.  Codex.
3.  Gemini CLI.

Deliverables:

-   Provider launch builders.
-   Native CLI session creation.
-   Project working directory.
-   Model and effort settings where supported.
-   Structured protocol integration where verified.
-   PTY fallback for interactive workflows.
-   Output/event normalization.
-   Cancellation and resume where supported.
-   Provider version compatibility tests.

Acceptance criteria:

-   User can launch an agent against the selected project.
-   Agent output is visible in the application.
-   Process exit and errors are captured.
-   Provider-specific limitations are documented.
-   No false claim of universal cancellation, approval, or resume
    support.

### Phase 5 --- Chat and conversation persistence

**Goal:** Make the product feel like a complete AI chat workspace.

Deliverables:

-   Chat-first interface.
-   Conversation list and search.
-   Message persistence.
-   Streaming messages.
-   Tool activity rendering.
-   Attachments and file references.
-   Conversation rename/archive/delete.
-   Session-to-conversation linking.
-   Handoff summary generation.

Acceptance criteria:

-   Conversations survive app restarts.
-   Partial responses are retained after interruption.
-   A conversation can be reopened.
-   Provider-native session references are stored safely.
-   Handoff to another provider preserves useful transcript and context
    without pretending to transfer the native session.

### Phase 6 --- Direct API and BYOK

**Goal:** Support direct model APIs independently of native CLI
authentication.

Deliverables:

-   Provider API abstraction.
-   OpenAI, Anthropic, and Gemini API integrations.
-   OpenAI-compatible custom endpoint.
-   Ollama/local endpoint support.
-   OS credential vault.
-   Model configuration and selection.
-   Connection testing.
-   Streaming API responses.
-   Usage and error reporting where available.

Acceptance criteria:

-   Keys never enter frontend persistent storage or ordinary database
    fields.
-   Secrets are redacted from logs.
-   User can add, test, replace, and delete a key.
-   Provider-specific unsupported settings are hidden or disabled.
-   API mode is clearly distinguished from CLI mode.

### Phase 7 --- Unified context and project intelligence

**Goal:** Give agents consistent, inspectable project knowledge.

Deliverables:

-   Project instruction discovery.
-   Project overview and notes.
-   File inventory and full-text indexing.
-   SQLite FTS5 search.
-   Context source selection.
-   Conversation summaries.
-   Durable project knowledge.
-   Context preview and token budgeting.
-   Incremental indexing.

Acceptance criteria:

-   User can inspect context before a run.
-   Excluded paths remain excluded.
-   Context is project-scoped.
-   Summaries are editable and traceable.
-   Context can be adapted per provider.

### Phase 8 --- Unified skills

**Goal:** Reuse capabilities across compatible providers.

Deliverables:

-   Skill library.
-   Import/create/edit/version.
-   Global and project scopes.
-   Enable/disable and assignment.
-   Provider-specific skill delivery.
-   Compatibility status.
-   Skill preview.

Acceptance criteria:

-   Skills can be managed centrally.
-   Provider-specific limitations are visible.
-   The app does not claim a skill is active unless it was actually
    delivered to the agent.

### Phase 9 --- File review and Git

**Goal:** Make agent work understandable and recoverable.

Deliverables:

-   File preview.
-   Changed-file tracking.
-   Diff viewer.
-   Git status and diff.
-   Stage/commit with confirmation.
-   Checkpoint creation.
-   External file-change detection.
-   Basic restore workflow.

Acceptance criteria:

-   Users can inspect changes before committing.
-   Destructive actions require confirmation.
-   External changes during a run are detected.
-   Checkpoints can be identified and restored safely.

### Phase 10 --- Tasks and background execution

**Goal:** Support heavy, long-running engineering work.

Deliverables:

-   Task model and task list.
-   Task plans and acceptance criteria.
-   Background agent runs.
-   Progress/activity timeline.
-   Cancel/retry/recovery.
-   Task artifacts and changed-file association.
-   Run queue and concurrency controls.

Acceptance criteria:

-   Tasks continue while the user navigates elsewhere.
-   User can inspect, cancel, and recover runs.
-   App restart does not silently lose task state.
-   Concurrency limits are enforced.

### Phase 11 --- Multi-agent orchestration

**Goal:** Coordinate multiple agents safely.

Deliverables:

-   Planner and worker roles.
-   Task delegation.
-   Agent handoff.
-   Review agent workflow.
-   Worktree isolation.
-   Conflict detection.
-   Human approval checkpoints.

Acceptance criteria:

-   Parallel tasks use isolated workspaces by default.
-   No silent merge or overwrite.
-   User can inspect each agent's work.
-   Failed tasks do not corrupt unrelated task state.

### Phase 12 --- MCP, polish, and release

**Goal:** Expand integrations and prepare for public use.

Deliverables:

-   MCP server management.
-   Per-project tool permissions.
-   Usage dashboards where supported.
-   Settings and onboarding.
-   Export/import and backup.
-   Crash recovery.
-   Accessibility and keyboard navigation.
-   Installer and auto-update strategy.
-   Documentation and security review.
-   Windows release, followed by macOS/Linux validation.

Acceptance criteria:

-   First-run setup is understandable.
-   Credentials and logs pass security review.
-   Long-running sessions are stable.
-   App can recover from common process and network failures.
-   Release builds are signed where applicable and reproducible.

------------------------------------------------------------------------

## 19. Initial Release Scope

Do not attempt to ship every roadmap feature at once.

### Recommended first usable release

Include:

-   Phase 0: Foundation.
-   Phase 1: Project hub.
-   Phase 2: Generic terminal.
-   Phase 3: Provider registry.
-   Phase 4: At least two reliable native agents.
-   Phase 5: Persistent chat.
-   Phase 6: At least one direct API provider plus secure BYOK
    foundation.

Defer advanced semantic indexing, multi-agent parallel execution,
extensive MCP management, and sophisticated Git worktree orchestration
until the core experience is stable.

### First-release success criteria

A user can:

1.  Open a real software project.
2.  Start a persistent conversation.
3.  Select a supported coding agent.
4.  Run that agent in the correct project directory.
5.  See streaming output and tool activity.
6.  Inspect files and changes.
7.  Close and reopen the application without losing conversation
    history.
8.  Configure a direct API key securely.
9.  Continue work with another provider using a project-aware handoff
    summary.

------------------------------------------------------------------------

## 20. Testing Strategy

### Unit tests

-   Provider capability declarations.
-   Launch argument construction.
-   Project root validation.
-   Context assembly.
-   Credential metadata handling.
-   Task state transitions.
-   Event serialization.
-   Database repositories and migrations.

### Integration tests

-   PTY open/write/resize/attach/close.
-   Process-tree termination.
-   Provider detection.
-   Provider launch and exit handling.
-   Structured protocol parsing.
-   Conversation persistence.
-   API key retrieval and redaction.
-   File watching and indexing.
-   Git diff and checkpoint behavior.

### End-to-end tests

-   First launch and project registration.
-   Start and resume a conversation.
-   Run a native CLI.
-   Interrupt a run.
-   Restart the app and recover state.
-   Review changed files.
-   Configure and test an API provider.
-   Run a long task while navigating to another conversation.

### Manual compatibility matrix

Maintain a test matrix for:

-   Windows versions and shells.
-   macOS and Linux shells.
-   Provider CLI versions.
-   Authentication modes.
-   Provider model/effort options.
-   Protocol and cancellation behavior.
-   Terminal rendering and keyboard behavior.

Never mark a provider capability as verified based only on documentation
when the implementation depends on runtime behavior.

------------------------------------------------------------------------

## 21. Risks and Mitigations

  -----------------------------------------------------------------------
  Risk                                Mitigation
  ----------------------------------- -----------------------------------
  Provider protocols change           Adapter isolation, version checks,
                                      compatibility tests

  CLI capabilities differ             Capability declarations and clear
                                      UI

  PTY parsing is unreliable           Prefer structured protocols for
                                      agent conversations

  Agent edits conflict                Single-writer default, Git
                                      checkpoints, isolated worktrees

  Context becomes too large           Retrieval, summaries, token
                                      budgets, context preview

  API keys leak                       OS credential vault, redaction,
                                      Rust-only secret access

  Process survives app shutdown       Process registry and child-tree
                                      cleanup

  User assumes approval equals        Explicit trust-boundary messaging
  sandbox                             

  Indexing slows large projects       Incremental indexing, ignore rules,
                                      bounded concurrency

  Scope becomes too broad             Ship the first usable release
                                      before orchestration

  Kivo code carries hidden            Extract concepts selectively and
  assumptions                         independently audit reused code
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 22. Design Direction

The application should feel like a premium, focused AI workspace rather
than a traditional IDE.

Design goals:

-   Dark-first, polished desktop UI.
-   Calm visual hierarchy.
-   Chat is the primary surface.
-   Projects and conversations are easy to navigate.
-   Agent activity is visible without overwhelming the user.
-   Complex tasks have clear progress and status.
-   Context is inspectable but not constantly in the way.
-   Terminal and diff views are supporting surfaces.
-   Keyboard-first workflows with accessible controls.
-   Fast startup and responsive interaction.

Avoid copying VS Code's layout just because it is familiar. Build the
interface around the lifecycle of an AI-assisted engineering task.

------------------------------------------------------------------------

## 23. Engineering Rules

1.  Do not begin multi-agent orchestration before single-agent
    reliability is proven.
2.  Do not use PTY text parsing as the primary source of structured
    agent events when a supported protocol exists.
3.  Do not assume every provider supports the same model, effort,
    approval, cancellation, or resume options.
4.  Do not store secrets in frontend storage, ordinary database fields,
    or logs.
5.  Do not run agents in a hardcoded directory.
6.  Do not execute project setup scripts automatically on project open.
7.  Do not allow concurrent agents to modify the same workspace without
    coordination.
8.  Do not claim a task is complete without recording its final state
    and available verification results.
9.  Do not discard partial output when a process fails or is
    interrupted.
10. Do not silently modify global CLI configuration.
11. Keep provider-specific code behind adapters.
12. Keep the Rust backend responsible for execution and security
    decisions.
13. Make long-running operations cancellable and observable.
14. Add tests for every process lifecycle and recovery behavior.
15. Prefer small, verifiable milestones over large unreviewed
    implementation batches.

------------------------------------------------------------------------

## 24. Definition of Done

A feature is complete only when:

-   Its behavior is implemented end-to-end.
-   Loading, empty, success, and failure states are handled.
-   Cancellation and recovery are considered where relevant.
-   Errors are actionable and logged safely.
-   Permissions and trust boundaries are clear.
-   Tests cover important behavior.
-   Documentation is updated.
-   No unrelated provider or project behavior regresses.
-   The feature has been tested in a running desktop application, not
    only compiled.

------------------------------------------------------------------------

## 25. Immediate Next Steps

Start with a short discovery and foundation sprint:

1.  Confirm the product name and supported operating systems.
2.  Create the Tauri 2 + React + TypeScript application shell.
3.  Establish database migrations and typed Tauri APIs.
4.  Define project and conversation data models.
5.  Implement project registration and explicit workspace roots.
6.  Study Kivo's PTY lifecycle and provider code in detail, recording
    reusable patterns and license obligations.
7.  Build a standalone PTY proof of concept before integrating any
    provider.
8.  Define the provider adapter contract and capability model.
9.  Integrate the first native CLI.
10. Validate the complete flow in the running application.

**Do not start by building every screen or every provider. Prove the
project → conversation → agent run → output → persistence loop first.**

That loop is the foundation of the entire product.
