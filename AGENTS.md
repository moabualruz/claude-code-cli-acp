# claude-code-cli-acp agent instructions

## Workflow

- Commands come from `justfile`, `Cargo.toml`, `rust-toolchain.toml` and `npm/package.json`; project config wins over general habits.
- Feature decisions rest on current research: prior art and competitors, the dependencies involved, and how the change maps onto this repository. Persist research that matters to users or maintainers in public docs under `docs/`.
- Pushing a remote branch, publishing a package, creating a release, or opening registry PRs each needs explicit maintainer approval, because they are public and hard to undo.

## Product boundaries

- Build a Rust ACP adapter that drives the real interactive `claude` CLI through a PTY.
- Do not implement the ACP path through Claude Agent SDK.
- Do not depend on `claude -p` for core behavior. `print` mode is this project's replacement for `claude -p`, implemented through the interactive CLI plus transcript extraction.
- Keep `interactive` as a direct pass-through mode, but do not suggest aliasing over the real `claude` binary.
- Track live Claude Code CLI behavior: version, `claude --help` flags, and official docs. Compatibility checks report when repo assumptions need updating (`just doctor-live`, `just drift-live`).

## Architecture rules

- Runtime code names describe responsibility, value, or behavior. Provenance and competitor names belong in docs unless the file is a real third-party integration boundary; attribution lives in `README.md` and `NOTICE.md`.
- Keep ACP, PTY, transcript, compatibility, and CLI surfaces separate. Command handlers hold no business logic.
- Use existing libraries for protocol, PTY, terminal parsing, CLI parsing, tracing, and test harnesses instead of custom implementations.
- Keep Claude-specific behavior in responsibility-named Rust modules and tests.
- Claude transcripts are sensitive plaintext. Do not log transcript text by default; redact or hash where possible.

## Quality gates

- `just ci` is the merge gate: `cargo fmt --check`, clippy with `-D warnings`, `cargo test`, the package dry run, and the npm packaging checks.
- Unit and integration tests may use fixtures, but release acceptance needs the real e2e gate against an installed `claude`: `just real-e2e` (see `docs/real-e2e.md`). Do not claim e2e coverage from fixture tests.
