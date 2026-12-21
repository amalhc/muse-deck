# Muse Deck — independent rebuild

An independent implementation inspired by the publicly described product concepts in [moccalatte/muse-deck](https://github.com/moccalatte/muse-deck). This repository is a clean implementation; it does not copy upstream source files or assets.

## Status

**Phase 1: responsive workspace prototype.** Includes account labels, search, filters, selection, pinning, and sleep/wake controls. Native isolated webviews, encrypted vault storage, and real VPN routing are not implemented yet and are not represented as working features.

## Stack

- TypeScript + Vite, no UI framework
- Browser local storage for non-secret UI metadata only
- Tauri 2 / Rust desktop shell planned
- Android implementation planned as a later milestone

## Development

```sh
npm install
npm run dev
npm run typecheck
npm run build
```

## Security

- Never commit passwords, session cookies, VPN configs, private keys, or tokens.
- Never put credentials in browser local storage.
- Account sessions must eventually use separate native webview profiles with no shell IPC access.
- VPN must remain fail-closed: do not show Connected or unblock traffic until tunnel health and exit-IP verification both pass.

See [docs/ROADMAP.md](docs/ROADMAP.md). MIT licensed.
