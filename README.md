# Muse Deck — independent rebuild

An independent implementation inspired by the publicly described product concepts in [moccalatte/muse-deck](https://github.com/moccalatte/muse-deck). This repository is a clean implementation; it does not copy upstream source files or assets.

## Status

**Phase 1 foundation:** responsive account workspace UI, local non-secret account labels, search, filters, selection, pinning, sleep/wake controls, and a Tauri 2 / Rust desktop shell.

**Phase 2 implementation committed:** native account windows with a stable, isolated browser profile per account. Windows and macOS use Tauri profile identifiers; Linux uses per-account WebView data directories. Account windows are not granted the shell's Tauri capability. The native account destination is restricted to https://muse.ai.

**Not implemented yet:** VPN routing, WireGuard, kill switch, exit-IP verification, OS keychain integration, Android VPN support, and production release packaging. The route panel is a placeholder and does not claim to protect traffic.

## Stack

- TypeScript + Vite
- Tauri 2 + Rust desktop shell
- Per-account native WebView profiles
- Browser local storage for non-secret workspace metadata only

## Development

```sh
npm install
npm run dev
npm run typecheck
npm run build
```

Desktop shell (requires Rust, Tauri platform prerequisites, and a supported system WebView):

```sh
npm run tauri -- dev
npm run tauri -- build
```

## Security

- Never commit passwords, session cookies, VPN configs, private keys, or tokens.
- Never put credentials in browser local storage or shell frontend state.
- Each native account window uses a separate browser profile.
- External account windows do not receive the shell's Tauri IPC capability.
- VPN must remain fail-closed: do not show Connected or unblock traffic until tunnel health and exit-IP verification both pass.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/ROADMAP.md](docs/ROADMAP.md). MIT licensed.
