# Muse Deck — independent rebuild

An independent implementation inspired by the publicly described product concepts in [moccalatte/muse-deck](https://github.com/moccalatte/muse-deck). This repository is a clean implementation; it does not copy upstream source files or assets.

## Status

**Phase 1 foundation committed:** responsive account workspace UI, local non-secret account labels, search, filters, selection, pinning, sleep/wake controls, and a minimal Tauri 2 / Rust desktop shell scaffold.

**Not implemented yet:** real Muse authentication, isolated native account webviews, encrypted credential vault, WireGuard tunnel, exit-IP verification, and Android-specific VPN integration. The route panel is intentionally labelled as a preview and does not claim to protect traffic.

## Stack

- TypeScript + Vite, no UI framework
- Tauri 2 + Rust desktop shell scaffold
- Browser local storage for non-secret UI metadata only
- Android implementation planned as a later milestone

## Development

```sh
npm install
npm run dev
npm run typecheck
npm run build
```

Desktop shell (requires Tauri 2 platform prerequisites):

```sh
npm run tauri -- dev
npm run tauri -- build
```

## Security

- Never commit passwords, session cookies, VPN configs, private keys, or tokens.
- Never put credentials in browser local storage.
- Account sessions must eventually use separate native webview profiles with no shell IPC access.
- VPN must remain fail-closed: do not show Connected or unblock traffic until tunnel health and exit-IP verification both pass.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/ROADMAP.md](docs/ROADMAP.md). MIT licensed.
