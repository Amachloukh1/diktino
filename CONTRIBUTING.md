# Contributing

Diktino is a small personal project. Issues and pull requests are welcome.

- Open an issue first for larger changes.
- Keep changes focused; follow the patterns in `AGENTS.md` (audio pipeline, Tauri commands, privacy).
- UI texts are written in German in the code and wrapped in `t('…')`; add the English and French
  translation to `frontend/src/i18n/messages.json` (the same file is used by the Rust side via `tr()`).
- Check before a pull request: `pnpm exec tsc --noEmit` and `pnpm build` in `frontend/`,
  `cargo test --lib` in `frontend/src-tauri/`.
- Never attach real recordings, transcripts or API keys to issues.
