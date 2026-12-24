"use strict";

(function () {
  var CENTRE = 512;
  // Ellipse semi-axes in the SVG's own units (same picture as assets/brand/periapsis.svg).
  var SEMI_MAJOR = 300;
  var SEMI_MINOR = 250;
  // Seconds for one orbit on screen.
  var PERIOD = 12;
  // Start a quarter of an orbit in, so the dot does not sit on the periapsis ring at first paint.
  var START = PERIOD / 4;
  var NEWTON_STEPS = 6;
  var ECCENTRICITY = Math.sqrt(SEMI_MAJOR * SEMI_MAJOR - SEMI_MINOR * SEMI_MINOR) / SEMI_MAJOR;

  var RELEASES_URL = "https://api.github.com/repos/khanblair/gmat-rebuild/releases?per_page=1";
  var DOWNLOAD_PREFIX = "https://github.com/khanblair/gmat-rebuild/releases/download/";
  var ASSET_SUFFIX = "-macos-arm64.zip";
  var BYTES_PER_MEGABYTE = 1048576;

  var dot = document.getElementById("orbit-dot");
  var panel = document.getElementById("orbit-panel");
  var reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  // Solve Kepler's equation E - e sin E = M by Newton's method.
  function solveKepler(meanAnomaly) {
    var eccentricAnomaly = meanAnomaly + ECCENTRICITY * Math.sin(meanAnomaly);
    for (var i = 0; i < NEWTON_STEPS; i += 1) {
      eccentricAnomaly -= (eccentricAnomaly - ECCENTRICITY * Math.sin(eccentricAnomaly) - meanAnomaly) /
        (1 - ECCENTRICITY * Math.cos(eccentricAnomaly));
    }
    return eccentricAnomaly;
  }

  // Periapsis sits at x = -a (left of centre), so the dot starts there and moves round the ellipse.
  function placeDot(seconds) {
    var meanAnomaly = (2 * Math.PI * seconds / PERIOD) % (2 * Math.PI);
    var eccentricAnomaly = solveKepler(meanAnomaly);
    dot.setAttribute("cx", String(CENTRE - SEMI_MAJOR * Math.cos(eccentricAnomaly)));
    dot.setAttribute("cy", String(CENTRE + SEMI_MINOR * Math.sin(eccentricAnomaly)));
  }

  var frameId = 0;
  var elapsed = 0;
  var lastFrame = null;

  function tick(now) {
    if (lastFrame !== null) {
      elapsed += now - lastFrame;
    }
    lastFrame = now;
    placeDot(START + elapsed / 1000);
    frameId = window.requestAnimationFrame(tick);
  }

  function startAnimation() {
    if (frameId !== 0 || reducedMotion.matches) {
      return;
    }
    lastFrame = null;
    frameId = window.requestAnimationFrame(tick);
  }

  function stopAnimation() {
    if (frameId !== 0) {
      window.cancelAnimationFrame(frameId);
      frameId = 0;
    }
  }

  placeDot(START);

  reducedMotion.addEventListener("change", function () {
    if (reducedMotion.matches) {
      stopAnimation();
      placeDot(START);
    } else {
      startAnimation();
    }
  });

  // Run the orbit only while its panel is on screen.
  if ("IntersectionObserver" in window) {
    var observer = new IntersectionObserver(function (entries) {
      if (entries[0].isIntersecting) {
        startAnimation();
      } else {
        stopAnimation();
      }
    });
    observer.observe(panel);
  } else {
    startAnimation();
  }

  // Release lookup for the download section. On any failure the fallback link stays.
  var button = document.getElementById("download-button");
  var fallback = document.getElementById("download-fallback");
  var details = document.getElementById("download-details");

  function isSha256Digest(value) {
    return typeof value === "string" && /^sha256:[a-f0-9]{64}$/i.test(value);
  }

  function findAsset(release) {
    var assets = Array.isArray(release.assets) ? release.assets : [];
    for (var i = 0; i < assets.length; i += 1) {
      var name = assets[i] && assets[i].name;
      if (typeof name === "string" && name.endsWith(ASSET_SUFFIX)) {
        return assets[i];
      }
    }
    return null;
  }

  function showRelease(release) {
    var asset = findAsset(release);
    if (!asset) {
      throw new Error("No macOS asset in the release");
    }

    var url = asset.browser_download_url;
    if (typeof url !== "string" || url.indexOf(DOWNLOAD_PREFIX) !== 0) {
      throw new Error("Download URL is not from this repository");
    }

    var tag = typeof release.tag_name === "string" ? release.tag_name : "";
    if (tag === "") {
      throw new Error("Release has no tag");
    }
    var version = tag.charAt(0) === "v" ? tag : "v" + tag;

    var published = new Date(release.published_at);
    if (isNaN(published.getTime())) {
      throw new Error("Release has no valid date");
    }
    var date = published.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });

    if (typeof asset.size !== "number" || !isFinite(asset.size)) {
      throw new Error("Asset has no size");
    }
    var megabytes = (asset.size / BYTES_PER_MEGABYTE).toFixed(1);

    var parts = [asset.name, megabytes + " MB", date];
    if (isSha256Digest(asset.digest)) {
      parts.push("SHA-256 " + asset.digest.slice("sha256:".length));
    }

    button.href = url;
    // A direct file download stays in this tab; only the releases page fallback opens a new one.
    button.removeAttribute("target");
    button.textContent = "Download " + version + " for Mac";
    details.textContent = parts.join(", ");
    details.hidden = false;
    fallback.hidden = true;
  }

  if (button && fallback && details && typeof window.fetch === "function") {
    window
      .fetch(RELEASES_URL, {
        headers: { Accept: "application/vnd.github+json" },
        credentials: "omit"
      })
      .then(function (response) {
        if (!response.ok) {
          throw new Error("Release lookup failed with status " + response.status);
        }
        return response.json();
      })
      .then(function (releases) {
        if (!Array.isArray(releases) || releases.length === 0) {
          throw new Error("No releases found");
        }
        showRelease(releases[0]);
      })
      .catch(function () {
        // Keep the link to the releases page and its line of text.
      });
  }
})();
