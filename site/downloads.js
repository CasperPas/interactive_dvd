// Picks the download for this system and refreshes links, names, sizes and version from the
// latest GitHub release. The HTML as deployed already carries working addresses (filled in at
// deploy time by tools/generate-site-downloads.py), so any failure here (no script, blocked
// API, rate limit, a missing file) leaves the page as it was written.
(function () {
  'use strict';

  var RELEASE_API = 'https://api.github.com/repos/CasperPas/interactive_dvd/releases/latest';
  var DOWNLOAD_PREFIX = 'https://github.com/CasperPas/interactive_dvd/releases/download/';
  var API_TIMEOUT_MS = 8000;

  // The file each download link stands for, matched by the end of the file name.
  var FILES = {
    'windows-msi': /-windows-x86_64\.msi$/,
    'windows-zip': /-windows-x86_64\.zip$/,
    'macos-arm64': /-macos-arm64\.dmg$/,
    'macos-universal': /-macos-universal\.dmg$/,
    'linux-appimage': /-linux-x86_64\.AppImage$/
  };

  // The main button's file and wording for each system the browser reports.
  var MAIN = {
    windows: { file: 'windows-msi', label: 'Download for Windows', note: 'Windows 10 or 11, 64-bit · .msi' },
    mac: { file: 'macos-arm64', label: 'Download for Mac (Apple Silicon)', note: 'macOS 15 or later · .dmg' },
    linux: { file: 'linux-appimage', label: 'Download for Linux', note: 'x86_64 · AppImage' }
  };

  var MOBILE_NOTE = 'InterDVD runs on Windows, macOS and Linux. Open this page on a computer to download it.';

  function byId(id) { return document.getElementById(id); }

  function fileLink(key) {
    return document.querySelector('a[data-file="' + key + '"]');
  }

  function sizeLabel(key) {
    return document.querySelector('[data-size="' + key + '"]');
  }

  // Phones and tablets get the whole list and no main button.
  function detectSystem() {
    var ua = navigator.userAgent || '';
    var iPadOS = /Macintosh/.test(ua) && navigator.maxTouchPoints > 1;
    if (/Android|iPhone|iPad|iPod/.test(ua) || iPadOS) return 'mobile';
    if (/Windows/.test(ua)) return 'windows';
    if (/Macintosh|Mac OS X/.test(ua)) return 'mac';
    if (/Linux|X11|CrOS/.test(ua)) return 'linux';
    return 'other';
  }

  // Show the detected system's group first, and mark it.
  function offerFirst(system) {
    var groups = document.querySelectorAll('.system[data-system]');
    if (!groups.length) return;
    var list = groups[0].parentNode;
    Array.prototype.forEach.call(groups, function (group) {
      var mark = group.querySelector('.your-system');
      if (mark) mark.hidden = group.getAttribute('data-system') !== system;
      if (group.getAttribute('data-system') === system) {
        group.classList.add('is-yours');
        list.insertBefore(group, list.firstChild);
      }
    });
  }

  // True only for a download address of this repository's releases. The address is resolved
  // first, so a '..' segment cannot move it to another path or repository.
  function isOwnDownload(address) {
    try {
      return new URL(address).href.indexOf(DOWNLOAD_PREFIX) === 0;
    } catch (error) {
      return false;
    }
  }

  // Keeps the hero button, its note and the Intel line in step with the file links. Phones get
  // no main button: the list below shows every file. Other systems keep the HTML's "See the downloads".
  function syncHero(system) {
    var button = byId('hero-download');
    var note = byId('hero-note');
    var intel = byId('intel-note');
    var intelLink = byId('intel-link');
    var universal = fileLink('macos-universal');
    if (intelLink && universal) intelLink.href = universal.href;
    if (!button || !note) return;

    var main = MAIN[system];
    var link = main && fileLink(main.file);
    if (link) {
      button.hidden = false;
      button.href = link.href;
      button.textContent = main.label;
      var size = sizeLabel(main.file);
      note.textContent = main.note + ' · ' + (size ? size.textContent : '');
    } else if (system === 'mobile') {
      button.hidden = true;
      note.textContent = MOBILE_NOTE;
    }
    if (intel) intel.hidden = system !== 'mac';
  }

  // Applies a release reply only when every file is found with a GitHub address. A partial
  // reply leaves the page as written, so the version and the links never disagree.
  function applyRelease(release) {
    if (!release || typeof release.tag_name !== 'string' || !Array.isArray(release.assets)) return;

    var found = {};
    var complete = Object.keys(FILES).every(function (key) {
      found[key] = release.assets.filter(function (candidate) {
        return candidate && typeof candidate.name === 'string' &&
          FILES[key].test(candidate.name) &&
          typeof candidate.browser_download_url === 'string' &&
          isOwnDownload(candidate.browser_download_url);
      })[0];
      return Boolean(found[key]);
    });
    if (!complete) return;

    Array.prototype.forEach.call(document.querySelectorAll('[data-version]'), function (node) {
      node.textContent = release.tag_name;
    });

    Object.keys(FILES).forEach(function (key) {
      var asset = found[key];
      var link = fileLink(key);
      if (link) {
        link.href = asset.browser_download_url;
        link.textContent = asset.name;
      }
      var size = sizeLabel(key);
      if (size && typeof asset.size === 'number') {
        size.textContent = (asset.size / 1e6).toFixed(1) + ' MB';
      }
    });

    syncHero(currentSystem);
  }

  function loadRelease() {
    if (typeof fetch !== 'function' || typeof AbortController !== 'function') return;
    var controller = new AbortController();
    var timer = window.setTimeout(function () { controller.abort(); }, API_TIMEOUT_MS);
    fetch(RELEASE_API, { signal: controller.signal })
      .then(function (response) {
        if (!response.ok) throw new Error('HTTP ' + response.status);
        return response.json();
      })
      .then(applyRelease)
      .catch(function () { /* Keep the links as written. */ })
      .then(function () { window.clearTimeout(timer); });
  }

  var currentSystem = detectSystem();
  offerFirst(currentSystem);
  syncHero(currentSystem);
  loadRelease();
})();
