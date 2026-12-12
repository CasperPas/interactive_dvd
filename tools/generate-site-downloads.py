#!/usr/bin/env python3
"""Fills the download placeholders in site/index.html from the latest release.

The committed index.html carries no version or file name: every download
address, file name, size and release tag is a placeholder (%%TAG%%,
%%URL_WINDOWS_MSI%%, %%NAME_WINDOWS_MSI%%, %%SIZE_WINDOWS_MSI%%, ...).
The Pages workflow copies site/ to a staging folder and runs this script
on the copy, so the deployed page always names the latest published
release; nothing about a release is edited by hand. The page script
(site/downloads.js) refreshes the same fields in the browser as a second
line of defence.

Usage: generate-site-downloads.py INDEX_HTML [--repo OWNER/REPO]
GH_TOKEN (optional) authenticates the GitHub API call.
Exits non-zero — writing nothing — when the API reply is incomplete or
any placeholder would remain unreplaced.
"""

import argparse
import json
import os
import re
import sys
import urllib.request

# Suffix of each release asset, keyed as in site/downloads.js FILES.
FILES = {
    "WINDOWS_MSI": "-windows-x86_64.msi",
    "WINDOWS_ZIP": "-windows-x86_64.zip",
    "MACOS_ARM64": "-macos-arm64.dmg",
    "MACOS_UNIVERSAL": "-macos-universal.dmg",
    "LINUX_APPIMAGE": "-linux-x86_64.AppImage",
}

PLACEHOLDER = re.compile(r"%%[A-Z0-9_]+%%")


def fetch_latest(repo):
    url = f"https://api.github.com/repos/{repo}/releases/latest"
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "InterDVD-site-generator",
        },
    )
    token = os.environ.get("GH_TOKEN")
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def replacements(release):
    tag = release.get("tag_name")
    assets = release.get("assets") or []
    if not isinstance(tag, str) or not assets:
        raise ValueError("latest-release reply has no tag or assets")
    values = {"TAG": tag}
    for key, suffix in FILES.items():
        matches = [a for a in assets if str(a.get("name", "")).endswith(suffix)]
        if len(matches) != 1:
            raise ValueError(f"expected exactly one asset ending {suffix!r}, found {len(matches)}")
        asset = matches[0]
        values[f"URL_{key}"] = asset["browser_download_url"]
        values[f"NAME_{key}"] = asset["name"]
        values[f"SIZE_{key}"] = f"{asset['size'] / 1e6:.1f} MB"
    return values


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("index", help="path to the index.html to fill in place")
    parser.add_argument("--repo", default="CasperPas/interactive_dvd")
    args = parser.parse_args(argv)

    try:
        values = replacements(fetch_latest(args.repo))
    except Exception as error:  # network, HTTP, malformed reply: fail the deploy loudly
        print(f"error: cannot build download links: {error}", file=sys.stderr)
        return 1

    with open(args.index, encoding="utf-8", newline="") as handle:
        text = handle.read()
    for key, value in values.items():
        text = text.replace(f"%%{key}%%", value)
    leftover = PLACEHOLDER.findall(text)
    if leftover:
        print(f"error: unreplaced placeholders: {', '.join(sorted(set(leftover)))}", file=sys.stderr)
        return 1

    with open(args.index, "w", encoding="utf-8", newline="") as handle:
        handle.write(text)
    print(f"filled download links for {values['TAG']}: {len(FILES)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
