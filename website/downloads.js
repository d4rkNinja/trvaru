/* Trvaru downloads page logic.
 *
 * Data flow (no tokens, no build step, no hard-coded versions):
 *   1. Live data comes from the public GitHub Releases API
 *      (https://api.github.com/repos/d4rkNinja/trvaru/releases), cached in
 *      sessionStorage for 10 minutes to stay well under API rate limits.
 *   2. If the API is unreachable or rate-limited, fall back to the bundled
 *      downloads.json snapshot committed by the release workflow.
 *   3. If both fail, show a graceful error with a direct link to GitHub
 *      Releases (which always works).
 */
(function () {
  "use strict";

  var REPOSITORY = "d4rkNinja/trvaru";
  var API_URL = "https://api.github.com/repos/" + REPOSITORY + "/releases?per_page=30";
  var FALLBACK_URL = "downloads.json";
  var RELEASES_PAGE = "https://github.com/" + REPOSITORY + "/releases";
  var CACHE_KEY = "trvaru-releases-v1";
  var CACHE_TTL_MS = 10 * 60 * 1000;

  var state = {
    releases: [], // normalized: {version, tag, channel, prerelease, publishedAt, notes, assets:[], downloadCount}
    channel: "stable",
    osOverride: "auto",
    archOverride: "auto",
    detected: null, // {os, arch, archReliable}
  };

  /* ---------- OS / architecture detection ---------- */

  function detectPlatform() {
    var uaData = navigator.userAgentData || null;
    var ua = navigator.userAgent || "";
    var platform = "";
    try {
      platform = (navigator.platform || "").toLowerCase();
    } catch (e) {
      platform = "";
    }

    var os = "unknown";
    if (/win/.test(platform) || /windows/.test(ua.toLowerCase())) os = "windows";
    else if (/mac/.test(platform) || /macintosh|mac os x/.test(ua.toLowerCase())) os = "macos";
    else if (/linux|x11|cros/.test(platform) || /linux/.test(ua.toLowerCase())) os = "linux";

    var arch = "unknown";
    var reliable = false;
    if (uaData && typeof uaData.getHighEntropyValues === "function") {
      // High-entropy hint is the reliable signal; resolve asynchronously below.
      arch = "pending";
    } else if (uaData && uaData.platform) {
      var hinted = String(uaData.platform).toLowerCase();
      if (/win/.test(hinted)) os = "windows";
      else if (/mac/.test(hinted)) os = "macos";
      else if (/linux/.test(hinted)) os = "linux";
    }

    if (arch === "unknown") {
      var lowered = ua.toLowerCase();
      if (/aarch64|arm64|arm/.test(lowered)) {
        arch = "aarch64";
      } else if (/x86_64|x64|win64|amd64|intel/.test(lowered)) {
        arch = "x86_64";
      } else if (os === "macos") {
        // Apple Silicon Macs report an Intel-like UA by default (Rosetta);
        // the high-entropy hint below will correct this when available.
        arch = "x86_64";
      }
    }

    return { os: os, arch: arch, archReliable: reliable, uaData: uaData };
  }

  function resolveHighEntropy(detected) {
    if (!detected.uaData || typeof detected.uaData.getHighEntropyValues !== "function") {
      return Promise.resolve(detected);
    }
    return detected.uaData
      .getHighEntropyValues(["architecture", "platform", "bitness"])
      .then(function (values) {
        var arch = String(values.architecture || "").toLowerCase();
        if (arch === "arm") {
          detected.arch = "aarch64";
          detected.archReliable = true;
        } else if (arch === "x86") {
          detected.arch = "x86_64";
          detected.archReliable = true;
        }
        var platform = String(values.platform || "").toLowerCase();
        if (/win/.test(platform)) detected.os = "windows";
        else if (/mac/.test(platform)) detected.os = "macos";
        else if (/linux/.test(platform)) detected.os = "linux";
        return detected;
      })
      .catch(function () {
        return detected;
      });
  }

  function effectiveOs() {
    return state.osOverride !== "auto" ? state.osOverride : state.detected.os;
  }

  function effectiveArch() {
    return state.archOverride !== "auto" ? state.archOverride : state.detected.arch;
  }

  /* ---------- Release data loading ---------- */

  function assetKind(name) {
    var n = name.toLowerCase();
    if (n.endsWith("-setup.exe")) return "nsis-setup";
    if (n.endsWith(".msi.zip")) return "msi-updater";
    if (n.endsWith(".nsis.zip")) return "nsis-updater";
    if (n.endsWith(".msi")) return "msi";
    if (n.endsWith(".app.tar.gz")) return "app-updater";
    if (n.endsWith(".appimage")) return "appimage";
    if (n.endsWith(".deb")) return "deb";
    if (n.endsWith(".rpm")) return "rpm";
    if (n.endsWith(".dmg")) return "dmg";
    if (n.indexOf("-cli.") !== -1) return "cli";
    if (n.indexOf("sha256sums") === 0) return "checksum";
    if (n.endsWith(".spdx.json") || n.endsWith(".cdx.json") || n.indexOf("sbom") !== -1) return "sbom";
    if (n.endsWith(".sig")) return "signature";
    return "other";
  }

  var INSTALLER_KINDS = ["nsis-setup", "msi", "appimage", "deb", "rpm", "dmg"];
  var KIND_LABELS = {
    "nsis-setup": "Windows installer (NSIS)",
    msi: "Windows MSI",
    "nsis-updater": "Windows update bundle",
    "msi-updater": "Windows MSI update bundle",
    appimage: "Linux AppImage",
    deb: "Linux DEB package",
    rpm: "Linux RPM package",
    dmg: "macOS disk image",
    "app-updater": "macOS update bundle",
    cli: "CLI / TUI archive",
    checksum: "SHA-256 checksums",
    sbom: "SBOM",
    signature: "Updater signature",
    other: "Download",
  };

  function normalizeApiRelease(raw) {
    var assets = (raw.assets || []).map(function (a) {
      var kind = assetKind(a.name);
      return {
        name: a.name,
        os: "unknown",
        arch: "unknown",
        kind: kind,
        sizeBytes: typeof a.size === "number" ? a.size : null,
        sha256: null, // API does not expose asset digests
        url: a.browser_download_url,
        installer: INSTALLER_KINDS.indexOf(kind) !== -1,
        updater: kind.endsWith("-updater"),
        downloadCount: typeof a.download_count === "number" ? a.download_count : 0,
      };
    });
    return {
      version: String(raw.tag_name || "").replace(/^v/, ""),
      tag: raw.tag_name || "",
      channel: raw.prerelease ? "beta" : "stable",
      prerelease: !!raw.prerelease,
      publishedAt: raw.published_at || null,
      notes: raw.body || "",
      assets: assets,
      downloadCount: assets.reduce(function (sum, a) { return sum + a.downloadCount; }, 0),
      source: "api",
    };
  }

  function normalizeManifest(manifest) {
    return (manifest.releases || []).map(function (r) {
      var byName = {};
      (r.assets || []).forEach(function (a) { byName[a.name] = a; });
      var assets = (r.assets || []).map(function (a) {
        return {
          name: a.name,
          os: a.os || "unknown",
          arch: a.arch || "unknown",
          kind: a.kind || assetKind(a.name),
          sizeBytes: typeof a.size_bytes === "number" ? a.size_bytes : null,
          sha256: a.sha256 || null,
          url: a.url,
          installer: !!a.installer,
          updater: !!a.updater,
          downloadCount: 0,
        };
      });
      return {
        version: r.version,
        tag: r.tag,
        channel: r.channel,
        prerelease: !!r.prerelease,
        publishedAt: r.published_at || null,
        notes: "",
        assets: assets,
        downloadCount: 0,
        source: "manifest",
        byName: byName,
      };
    });
  }

  function readCache() {
    try {
      var raw = sessionStorage.getItem(CACHE_KEY);
      if (!raw) return null;
      var parsed = JSON.parse(raw);
      if (Date.now() - parsed.at > CACHE_TTL_MS) return null;
      return parsed.releases;
    } catch (e) {
      return null;
    }
  }

  function writeCache(releases) {
    try {
      sessionStorage.setItem(CACHE_KEY, JSON.stringify({ at: Date.now(), releases: releases }));
    } catch (e) {
      /* storage unavailable (private mode): caching is best-effort */
    }
  }

  function mergeManifestChecksums(apiReleases, manifestReleases) {
    var byTag = {};
    manifestReleases.forEach(function (r) { byTag[r.tag] = r; });
    apiReleases.forEach(function (r) {
      var m = byTag[r.tag];
      if (!m) return;
      r.assets.forEach(function (a) {
        var extra = m.byName[a.name];
        if (extra) {
          if (extra.sha256) a.sha256 = extra.sha256;
          a.os = extra.os || a.os;
          a.arch = extra.arch || a.arch;
          a.kind = extra.kind || a.kind;
          a.installer = extra.installer;
          a.updater = extra.updater;
        }
      });
    });
    return apiReleases;
  }

  function fetchJson(url) {
    return fetch(url, { headers: { Accept: "application/vnd.github+json" } }).then(function (res) {
      if (!res.ok) throw new Error("HTTP " + res.status + " from " + url);
      return res.json();
    });
  }

  function loadReleases() {
    var cached = readCache();
    if (cached && cached.length) return Promise.resolve({ releases: cached, stale: false });

    return fetchJson(API_URL)
      .then(function (rawList) {
        var releases = rawList.map(normalizeApiRelease);
        writeCache(releases);
        // Best-effort checksum enrichment from the bundled manifest.
        return fetchJson(FALLBACK_URL)
          .then(function (manifest) {
            return { releases: mergeManifestChecksums(releases, normalizeManifest(manifest)), stale: false };
          })
          .catch(function () {
            return { releases: releases, stale: false };
          });
      })
      .catch(function () {
        return fetchJson(FALLBACK_URL).then(function (manifest) {
          return { releases: normalizeManifest(manifest), stale: true };
        });
      });
  }

  /* ---------- Rendering ---------- */

  function el(id) { return document.getElementById(id); }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&" + "amp;")
      .replace(/</g, "&" + "lt;")
      .replace(/>/g, "&" + "gt;")
      .replace(/"/g, "&" + "quot;");
  }

  function formatBytes(bytes) {
    if (bytes == null || isNaN(bytes)) return "size unknown";
    if (bytes < 1024) return bytes + " B";
    var units = ["KB", "MB", "GB"];
    var value = bytes / 1024;
    var i = 0;
    while (value >= 1024 && i < units.length - 1) {
      value /= 1024;
      i += 1;
    }
    return value.toFixed(1) + " " + units[i];
  }

  function formatCount(n) {
    return Number(n || 0).toLocaleString();
  }

  function assetOsArch(asset) {
    if (asset.os && asset.os !== "unknown") return { os: asset.os, arch: asset.arch };
    var m = asset.name.toLowerCase().match(/-(windows|macos|linux)-(x86_64|aarch64|universal)/);
    if (m) return { os: m[1], arch: m[2] };
    return { os: "unknown", arch: "unknown" };
  }

  function pickForPlatform(assets, os, arch) {
    var installers = assets.filter(function (a) { return a.installer; });
    function score(a) {
      var oa = assetOsArch(a);
      var s = 0;
      if (oa.os === os) s += 10;
      if (oa.arch === arch) s += 5;
      else if (oa.arch === "universal") s += 3;
      if (a.kind === "nsis-setup" || a.kind === "dmg" || a.kind === "appimage") s += 2;
      return s;
    }
    installers.sort(function (a, b) { return score(b) - score(a); });
    var best = installers[0] || null;
    if (!best) return null;
    var oa = assetOsArch(best);
    if (oa.os !== os && os !== "unknown") return null;
    return best;
  }

  function channels() {
    var stable = null;
    var beta = null;
    state.releases.forEach(function (r) {
      if (!stable && r.channel === "stable") stable = r;
      if (!beta && r.channel === "beta") beta = r;
    });
    return { stable: stable, beta: beta };
  }

  function selectedRelease() {
    var ch = channels();
    var primary = state.channel === "beta" ? ch.beta || ch.stable : ch.stable || ch.beta;
    return primary;
  }

  function showNotice(kind, text) {
    el("status-area").innerHTML =
      '<div class="notice ' + kind + '" role="alert">' + escapeHtml(text) + "</div>";
  }

  function clearNotice() {
    el("status-area").innerHTML = "";
  }

  function renderPrimary() {
    var release = selectedRelease();
    var button = el("primary-button");
    var versionEl = el("primary-version");
    var metaEl = el("primary-meta");
    if (!release) {
      versionEl.textContent = "No releases published yet";
      button.classList.add("hidden");
      metaEl.textContent = "Check back soon, or browse GitHub Releases.";
      return;
    }
    versionEl.textContent =
      "Trvaru v" + release.version + " (" + release.channel + ")" +
      (release.publishedAt ? " · " + new Date(release.publishedAt).toLocaleDateString() : "");

    var os = effectiveOs();
    var arch = effectiveArch();
    var pick = pickForPlatform(release.assets, os, arch);
    if (pick) {
      button.href = pick.url;
      var oa = assetOsArch(pick);
      var label = "Download for " + (os === "unknown" ? "your system" : os);
      if (oa.arch && oa.arch !== "unknown") label += " (" + oa.arch.replace("_", " ") + ")";
      button.textContent = label;
      button.classList.remove("hidden");
      metaEl.textContent =
        pick.name + " · " + formatBytes(pick.sizeBytes) +
        (pick.sha256 ? " · SHA-256 " + pick.sha256.slice(0, 12) + "…" : "");
    } else {
      button.classList.add("hidden");
      metaEl.textContent =
        os === "unknown"
          ? "We could not detect your operating system. Choose one above, or browse all downloads below."
          : "No installer for " + os + " (" + arch + ") in v" + release.version + ". Choose a different platform above.";
    }
  }

  function assetRow(asset, release) {
    var oa = assetOsArch(asset);
    var size = asset.sizeBytes != null ? formatBytes(asset.sizeBytes) : escapeHtml(asset.sizeRaw || "—");
    var checksum = asset.sha256
      ? '<code title="' + escapeHtml(asset.sha256) + '">' + escapeHtml(asset.sha256.slice(0, 16)) + "…</code>"
      : "—";
    var counts = asset.downloadCount ? formatCount(asset.downloadCount) : "—";
    return (
      "<tr><td><a href=\"" + escapeHtml(asset.url) + "\" rel=\"noopener\">" + escapeHtml(asset.name) + "</a></td>" +
      "<td>" + escapeHtml(KIND_LABELS[asset.kind] || asset.kind) + "</td>" +
      "<td>" + escapeHtml(oa.os) + " / " + escapeHtml(oa.arch) + "</td>" +
      "<td>" + size + "</td>" +
      "<td>" + checksum + "</td>" +
      "<td>" + counts + "</td></tr>"
    );
  }

  function renderTables() {
    var release = selectedRelease();
    var installersArea = el("installers-area");
    var allArea = el("all-area");
    if (!release) {
      installersArea.innerHTML = '<p class="small">No releases are available yet.</p>';
      allArea.innerHTML = '<p class="small">No releases are available yet.</p>';
      renderHistory();
      return;
    }

    var installers = release.assets.filter(function (a) { return a.installer; });
    if (installers.length) {
      installersArea.innerHTML =
        "<table><thead><tr><th>File</th><th>Type</th><th>Platform</th><th>Size</th><th>SHA-256</th><th>Downloads</th></tr></thead><tbody>" +
        installers.map(function (a) { return assetRow(a, release); }).join("") +
        "</tbody></table>";
    } else {
      installersArea.innerHTML = '<p class="small">This release has no graphical installers; see all downloads below.</p>';
    }

    var rows = release.assets
      .map(function (a) { return assetRow(a, release); })
      .join("");
    var notes = release.notes
      ? "<details><summary>Release notes</summary><div class=\"notes\">" + escapeHtml(release.notes) + "</div></details>"
      : "";
    allArea.innerHTML =
      "<table><thead><tr><th>File</th><th>Type</th><th>Platform</th><th>Size</th><th>SHA-256</th><th>Downloads</th></tr></thead><tbody>" +
      rows +
      "</tbody></table>" +
      notes;

    renderHistory();
  }

  function renderHistory() {
    var area = el("history-area");
    if (!state.releases.length) {
      area.innerHTML = '<p class="small">No previous versions yet.</p>';
      return;
    }
    area.innerHTML = state.releases
      .map(function (r) {
        var assets = r.assets || [];
        var counts = assets.map(function (a) { return a.downloadCount; }).reduce(function (s, n) { return s + (n || 0); }, 0);
        var list = assets
          .filter(function (a) { return a.installer || a.kind === "cli"; })
          .map(function (a) {
            return '<li><a href="' + escapeHtml(a.url) + '" rel="noopener">' + escapeHtml(a.name) + "</a> — " + formatBytes(a.sizeBytes) + "</li>";
          })
          .join("");
        return (
          '<div class="card"><strong>v' + escapeHtml(r.version) + '</strong> <span class="badge">' +
          escapeHtml(r.channel) + '</span> <span class="small">' +
          (r.publishedAt ? new Date(r.publishedAt).toLocaleDateString() : "") +
          " · " + formatCount(counts) + ' downloads</span>' +
          (list ? "<ul>" + list + "</ul>" : '<p class="small">No installer assets recorded.</p>') +
          "</div>"
        );
      })
      .join("");
  }

  function renderTotalDownloads() {
    var live = state.releases.some(function (r) { return r.source === "api"; });
    el("total-downloads").textContent = live
      ? formatCount(state.releases.reduce(function (s, r) { return s + (r.downloadCount || 0); }, 0))
      : "unavailable (showing bundled snapshot)";
  }

  function render() {
    renderPrimary();
    renderTables();
    renderTotalDownloads();
  }

  function renderFailure(message) {
    el("primary-version").textContent = "Downloads unavailable";
    el("primary-button").classList.add("hidden");
    el("primary-meta").innerHTML =
      'See <a href="' + RELEASES_PAGE + '" rel="noopener">GitHub Releases</a> directly.';
    el("installers-area").innerHTML = '<p class="small">Release data could not be loaded.</p>';
    el("all-area").innerHTML = '<p class="small">Release data could not be loaded.</p>';
    el("history-area").innerHTML = '<p class="small">Release data could not be loaded.</p>';
    el("total-downloads").textContent = "unavailable";
    showNotice("err", message + " You can always download from GitHub Releases directly.");
  }

  /* ---------- Wiring ---------- */

  function bindControls() {
    el("channel-select").addEventListener("change", function (e) {
      state.channel = e.target.value;
      render();
    });
    el("os-select").addEventListener("change", function (e) {
      state.osOverride = e.target.value;
      render();
    });
    el("arch-select").addEventListener("change", function (e) {
      state.archOverride = e.target.value;
      render();
    });
  }

  function init() {
    state.detected = detectPlatform();
    bindControls();
    resolveHighEntropy(state.detected).then(function () {
      render();
    });

    loadReleases()
      .then(function (result) {
        state.releases = result.releases || [];
        clearNotice();
        if (result.stale) {
          showNotice(
            "warn",
            "Live release data is temporarily unavailable; showing the bundled downloads snapshot. Links below point at GitHub Releases."
          );
        }
        var ch = channels();
        if (!ch.stable && ch.beta) {
          state.channel = "beta";
          el("channel-select").value = "beta";
        }
        render();
      })
      .catch(function () {
        renderFailure("We could not reach the GitHub Releases API or the bundled downloads snapshot.");
      });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
