# Trvaru downloads website

Static downloads page deployed to GitHub Pages by
`.github/workflows/pages.yml`. There is no build step and no server: the page
runs entirely in the browser.

## Data flow

GitHub Releases is the single source of truth for Trvaru binaries. The page
(`downloads.js`) loads release data in this order:

1. **Live API** — the public GitHub Releases API
   (`https://api.github.com/repos/d4rkNinja/trvaru/releases`). Responses are
   cached in `sessionStorage` for 10 minutes so repeat visits do not burn API
   rate limits. No token is used or exposed in frontend code.
2. **Bundled snapshot** — `website/downloads.json`, refreshed automatically by
   the release workflow on every publish (see
   `docs/engineering/release-process.md`). Used when the API is unreachable
   or rate-limited, and to enrich live data with SHA-256 checksums (which the
   Releases API does not expose).
3. **Graceful failure** — if both fail, the page shows an error and links
   directly to GitHub Releases.

Because data is fetched live, a newly published release appears on the website
immediately without a redeploy. The page never hard-codes a version.

## Features

- Automatic OS/architecture detection (`navigator.userAgentData` high-entropy
  hints with user-agent fallback) with a prominent recommended download.
- Manual channel (stable/beta), OS, and architecture selectors that override
  detection when it is unreliable (e.g. ARM Windows under emulation, Apple
  Silicon reporting an Intel user agent).
- Per-release tables with real file sizes, SHA-256 checksums, and download
  counts from the API; installers highlighted; release notes; previous
  versions; installation instructions for each platform.

## Local preview

```sh
python3 -m http.server --directory website 8000
# open http://localhost:8000
```

## One-time setup

Enable GitHub Pages once: repository Settings → Pages → Build and deployment →
Source: **GitHub Actions**. Pushes to `main` that touch `website/**` then
deploy automatically.
