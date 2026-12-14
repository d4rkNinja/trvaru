"""Installer bundle-type vocabulary shared by updater release tooling.

The Tauri updater looks up ``{os}-{arch}-{bundle_type}`` and only then falls
back to ``{os}-{arch}``. Trvaru emits bundle-qualified entries only, so a
Debian install can never receive AppImage bytes (or vice versa).
"""

from __future__ import annotations

BUNDLE_TYPES = ("app", "appimage", "deb", "rpm", "nsis", "msi")

_SUFFIXES: tuple[tuple[tuple[str, ...], str], ...] = (
    ((".app.tar.gz",), "app"),
    ((".appimage.tar.gz", ".appimage"), "appimage"),
    ((".deb",), "deb"),
    ((".rpm",), "rpm"),
    ((".nsis.zip",), "nsis"),
    ((".msi.zip", ".msi"), "msi"),
    ((".exe",), "nsis"),
)


def bundle_type(filename: str) -> str | None:
    """Bundle type named by an artifact filename, or None when unknown."""
    lower = filename.lower()
    for suffixes, kind in _SUFFIXES:
        if any(lower.endswith(suffix) for suffix in suffixes):
            return kind
    return None


def key_bundle_type(key: str) -> str | None:
    """Bundle type encoded as the final component of a platform key."""
    suffix = key.rsplit("-", 1)[-1]
    return suffix if suffix in BUNDLE_TYPES else None


def validate_entry(key: str, url: str) -> list[str]:
    """Return format problems for one updater platform entry."""
    problems: list[str] = []
    key_kind = key_bundle_type(key)
    if key_kind is None:
        problems.append(
            f"{key}: platform key is not bundle-qualified; format substitution is not allowed"
        )
    filename = url.rsplit("/", 1)[-1]
    artifact_kind = bundle_type(filename)
    if artifact_kind is None:
        problems.append(f"{key}: artifact {filename!r} has no recognized bundle type")
    elif key_kind is not None and artifact_kind != key_kind:
        problems.append(
            f"{key}: artifact {filename!r} is a {artifact_kind} package, not {key_kind}"
        )
    return problems
