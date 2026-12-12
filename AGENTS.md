# Repository Guidelines

## Project Structure

Animood is a floating macOS sticker picker built with Tauri 2 and React 19.

- `src/` contains the TypeScript frontend. Start with `App.tsx` for the picker, `Manager.tsx` for bulk edits, and `library.ts` for library access and search.
- `src-tauri/src/` contains Rust modules for SQLite storage, image conversion, and backups. `insert.m` handles native macOS insertion. Browser previews use a separate IndexedDB library.
- `public/moods/` holds bundled GIFs. Regenerate them with `python3 scripts/moods.py` using Pillow and FFmpeg. Edit source assets outside the generated `dist/` directory.

## Build and Development

Install Node.js 22.18 or later, stable Rust, and Xcode Command Line Tools. Run these commands from the repository root.

1. `npm ci` installs dependencies from the lockfile.
2. `npm run build` type-checks TypeScript and builds the frontend. Run it before desktop development so the app can copy bundled stickers from `dist/`.
3. `npm run tauri dev` launches the desktop app.

Use `npm run dev` for browser preview. Stop one development server before starting the other because both use port 1420.

## Coding Style and Naming

Use two-space indentation, double quotes, and semicolons in TypeScript. Use PascalCase for React components and their files, camelCase for functions, and a `use` prefix for hooks. Keep user-facing text in Traditional Chinese. The build enforces strict TypeScript checks and rejects unused locals and parameters. Follow rustfmt conventions with four-space indentation and snake_case function names in Rust.

## Testing

- `npm test` runs Node’s built-in test runner against `tests/*.test.mjs`. Follow the naming pattern in `search.test.mjs`.
- `cargo test --manifest-path src-tauri/Cargo.toml` runs Rust tests. Add `#[test]` cases alongside the affected module.

Run both suites and the frontend build before submitting. For insertion changes, follow the README’s macOS checks. Verify that ⌥ S opens the picker, insertion returns to the intended field, and denied Accessibility access leaves the sticker available for manual paste.

## Commits and Pull Requests

Follow the history’s imperative English subjects, such as “Convert animated PNG imports to GIF on desktop.” Describe the behavior change, link related issues, list checks performed, and include screenshots for visible UI changes.
