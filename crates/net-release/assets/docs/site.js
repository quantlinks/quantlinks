// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
/* quantlinks documentation site interactions: theme, nav, search, copy, TOC. */
(function () {
  "use strict";

  var root = document.documentElement;
  var body = document.body;

  var skipLink = document.querySelector(".skip");
  var content = document.getElementById("content");
  if (skipLink && content) {
    skipLink.addEventListener("click", function (event) {
      event.preventDefault();
      content.focus();
      content.scrollIntoView({ block: "start" });
    });
  }

  function storedTheme() {
    try {
      return window.localStorage.getItem("quantlinks-docs-theme");
    } catch (_error) {
      return null;
    }
  }

  function systemTheme() {
    if (window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches) {
      return "light";
    }
    return "dark";
  }

  function currentTheme() {
    return root.getAttribute("data-theme") || systemTheme();
  }

  function applyTheme(theme, persist) {
    root.setAttribute("data-theme", theme);
    if (persist) {
      try {
        window.localStorage.setItem("quantlinks-docs-theme", theme);
      } catch (_error) {
        /* Storage can be unavailable in private or embedded contexts. */
      }
    }
    var toggle = document.querySelector(".theme-toggle");
    if (toggle) {
      toggle.setAttribute("aria-pressed", theme === "light" ? "true" : "false");
    }
  }

  var saved = storedTheme();
  if (saved === "light" || saved === "dark") {
    applyTheme(saved, false);
  } else {
    applyTheme(systemTheme(), false);
  }

  var toggle = document.querySelector(".theme-toggle");
  if (toggle) {
    toggle.addEventListener("click", function () {
      applyTheme(currentTheme() === "dark" ? "light" : "dark", true);
    });
  }

  var navToggle = document.querySelector(".nav-toggle");
  var overlay = document.querySelector(".sidebar-overlay");
  function setNav(open) {
    if (!navToggle) {
      return;
    }
    document.body.classList.toggle("nav-open", open);
    navToggle.setAttribute("aria-expanded", open ? "true" : "false");
  }
  if (navToggle) {
    navToggle.addEventListener("click", function () {
      setNav(!document.body.classList.contains("nav-open"));
    });
  }
  if (overlay) {
    overlay.addEventListener("click", function () {
      setNav(false);
    });
  }
  document.querySelectorAll(".sidebar a").forEach(function (link) {
    link.addEventListener("click", function () {
      setNav(false);
    });
  });
  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape") {
      setNav(false);
      hideSearchResults();
    }
  });

  function safeSearchHref(href) {
    if (typeof href !== "string") {
      return "index.html";
    }
    if (!/^(?:index\.html|[a-z0-9-]+\.html|runbooks\/[a-z0-9-]+\.html)$/.test(href)) {
      return "index.html";
    }
    return href;
  }

  function allowedLocale(segment) {
    switch (segment) {
      case "en":
        return "en";
      case "fr":
        return "fr";
      case "zh-CN":
        return "zh-CN";
      case "ar":
        return "ar";
      case "es":
        return "es";
      default:
        return "";
    }
  }

  function currentLocaleBase() {
    var segments = (window.location.pathname || "").split("/");
    var found = -1;
    var locale = "";
    for (var index = 0; index < segments.length; index += 1) {
      var candidate = allowedLocale(segments[index]);
      if (candidate) {
        found = index;
        locale = candidate;
      }
    }
    if (found < 0) {
      return "";
    }
    var depth = segments.length - found - 1;
    var prefix = "";
    for (var level = 0; level < depth; level += 1) {
      prefix += "../";
    }
    return prefix + locale + "/";
  }

  var searchInput = document.getElementById("site-search");
  var searchResults = document.getElementById("search-results");
  var searchStatus = document.getElementById("search-status");
  var searchIndex = Array.isArray(window.__QL_SEARCH_INDEX__) ? window.__QL_SEARCH_INDEX__ : [];
  var localeBase = currentLocaleBase();
  var searchEmptyLabel = body ? body.getAttribute("data-search-empty") || "No matching pages." : "No matching pages.";
  var searchResultsLabel = body ? body.getAttribute("data-search-results") || "Results: {count}" : "Results: {count}";

  function hideSearchResults() {
    if (searchResults) {
      searchResults.hidden = true;
      searchResults.replaceChildren();
    }
    if (searchStatus) {
      searchStatus.textContent = "";
    }
  }

  function snippetFor(entry, query) {
    var source = (entry.text || "").replace(/\s+/g, " ").trim();
    if (!source) {
      return "";
    }
    var lower = source.toLowerCase();
    var at = lower.indexOf(query);
    if (at < 0) {
      return source.slice(0, 118) + (source.length > 118 ? "…" : "");
    }
    var start = Math.max(0, at - 42);
    var end = Math.min(source.length, at + query.length + 78);
    return (start > 0 ? "…" : "") + source.slice(start, end) + (end < source.length ? "…" : "");
  }

  function scoreEntry(entry, query) {
    var title = (entry.title || "").toLowerCase();
    var headings = (entry.headings || []).join(" ").toLowerCase();
    var text = (entry.text || "").toLowerCase();
    var score = 0;
    if (title === query) {
      score += 100;
    } else if (title.indexOf(query) >= 0) {
      score += 60;
    }
    if (headings.indexOf(query) >= 0) {
      score += 25;
    }
    if (text.indexOf(query) >= 0) {
      score += 10;
    }
    if (score === 0) {
      return 0;
    }
    (query.split(/\s+/)).forEach(function (term) {
      if (!term) {
        return;
      }
      if (title.indexOf(term) >= 0) {
        score += 12;
      }
      if (headings.indexOf(term) >= 0) {
        score += 5;
      }
      if (text.indexOf(term) >= 0) {
        score += 2;
      }
    });
    return score;
  }

  function runSearch() {
    if (!searchInput || !searchResults) {
      return;
    }
    var query = searchInput.value.trim().toLowerCase();
    if (!query) {
      hideSearchResults();
      return;
    }
    var matches = [];
    searchIndex.forEach(function (entry) {
      var score = scoreEntry(entry, query);
      if (score > 0) {
        matches.push({ entry: entry, score: score });
      }
    });
    matches.sort(function (a, b) {
      return b.score - a.score;
    });
    var limited = matches.slice(0, 8);
    searchResults.replaceChildren();
    if (limited.length === 0) {
      var empty = document.createElement("p");
      empty.className = "search-empty";
      empty.textContent = searchEmptyLabel;
      searchResults.appendChild(empty);
    } else {
      limited.forEach(function (match) {
        var entry = match.entry;
        var link = document.createElement("a");
        link.className = "search-result";
        link.href = localeBase + safeSearchHref(entry.href);
        var title = document.createElement("span");
        title.className = "search-result-title";
        title.textContent = entry.title || "Documentation";
        var snippet = document.createElement("span");
        snippet.className = "search-result-snippet";
        snippet.textContent = snippetFor(entry, query);
        link.appendChild(title);
        if (snippet.textContent) {
          link.appendChild(snippet);
        }
        searchResults.appendChild(link);
      });
    }
    searchResults.hidden = false;
    if (searchStatus) {
      searchStatus.textContent =
        limited.length === 0
          ? searchEmptyLabel
          : searchResultsLabel.replace("{count}", String(limited.length));
    }
  }

  if (searchInput && searchResults) {
    searchInput.addEventListener("input", runSearch);
    searchInput.addEventListener("focus", function () {
      if (searchInput.value.trim()) {
        runSearch();
      }
    });
    searchInput.addEventListener("keydown", function (event) {
      if ((event.key === "ArrowDown" || event.key === "ArrowUp") && !searchResults.hidden) {
        var links = Array.prototype.slice.call(searchResults.querySelectorAll(".search-result"));
        if (links.length > 0) {
          event.preventDefault();
          (event.key === "ArrowDown" ? links[0] : links[links.length - 1]).focus();
        }
      }
    });
    searchResults.addEventListener("keydown", function (event) {
      var links = Array.prototype.slice.call(searchResults.querySelectorAll(".search-result"));
      if (links.length === 0) {
        return;
      }
      var current = links.indexOf(document.activeElement);
      var target = null;
      if (event.key === "ArrowDown") {
        target = links[current < 0 || current >= links.length - 1 ? 0 : current + 1];
      } else if (event.key === "ArrowUp") {
        if (current <= 0) {
          event.preventDefault();
          searchInput.focus();
          return;
        }
        target = links[current - 1];
      } else if (event.key === "Home") {
        target = links[0];
      } else if (event.key === "End") {
        target = links[links.length - 1];
      } else if (event.key === "Escape") {
        event.preventDefault();
        hideSearchResults();
        searchInput.focus();
        return;
      }
      if (target) {
        event.preventDefault();
        target.focus();
      }
    });
    document.addEventListener("click", function (event) {
      if (!searchInput.contains(event.target) && !searchResults.contains(event.target)) {
        hideSearchResults();
      }
    });
    document.addEventListener("keydown", function (event) {
      var isSlash =
        event.key === "/" &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey;
      var isCommandK =
        (event.metaKey || event.ctrlKey) &&
        !event.altKey &&
        event.key &&
        event.key.toLowerCase() === "k";
      if ((isSlash || isCommandK) && document.activeElement !== searchInput) {
        var tag = document.activeElement && document.activeElement.tagName;
        if (tag !== "INPUT" && tag !== "TEXTAREA") {
          event.preventDefault();
          searchInput.focus();
        }
      }
    });
  }

  var copyLabel = body ? body.getAttribute("data-copy") || "Copy" : "Copy";
  var copiedLabel = body ? body.getAttribute("data-copied") || "Copied" : "Copied";
  var copyStatus = document.getElementById("copy-status");

  function legacyCopy(text) {
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.className = "copy-fallback-area";
    document.body.appendChild(area);
    area.select();
    try {
      document.execCommand("copy");
    } catch (_error) {
      /* Ignore clipboard fallback errors. */
    }
    document.body.removeChild(area);
  }

  document.querySelectorAll("[data-copy-button]").forEach(function (button) {
    var label = button.querySelector(".copy-label");
    if (label) {
      label.textContent = copyLabel;
    }
    button.setAttribute("aria-label", copyLabel);
    button.addEventListener("click", function () {
      var block = button.closest(".code-block");
      var code = block ? block.querySelector("code") : null;
      if (!code) {
        return;
      }
      var text = code.textContent || "";
      var done = function () {
        button.classList.add("is-copied");
        button.setAttribute("aria-label", copiedLabel);
        if (label) {
          label.textContent = copiedLabel;
        }
        if (copyStatus) {
          copyStatus.textContent = copiedLabel;
        }
        window.setTimeout(function () {
          button.classList.remove("is-copied");
          button.setAttribute("aria-label", copyLabel);
          if (label) {
            label.textContent = copyLabel;
          }
          if (copyStatus) {
            copyStatus.textContent = "";
          }
        }, 1600);
      };
      if (navigator.clipboard && window.isSecureContext) {
        navigator.clipboard.writeText(text).then(done, function () {
          legacyCopy(text);
          done();
        });
      } else {
        legacyCopy(text);
        done();
      }
    });
  });

  var tocLinks = Array.prototype.slice.call(document.querySelectorAll(".toc-link"));
  function setActiveToc(active) {
    tocLinks.forEach(function (link) {
      var isActive = link === active;
      link.classList.toggle("is-active", isActive);
      if (isActive) {
        link.setAttribute("aria-current", "location");
      } else {
        link.removeAttribute("aria-current");
      }
    });
  }
  if (tocLinks.length > 0 && "IntersectionObserver" in window) {
    var linkById = {};
    tocLinks.forEach(function (link) {
      var id = link.getAttribute("href");
      if (id && id.charAt(0) === "#") {
        linkById[id.slice(1)] = link;
      }
    });
    var headings = tocLinks
      .map(function (link) {
        var id = link.getAttribute("href");
        return id && id.charAt(0) === "#" ? document.getElementById(id.slice(1)) : null;
      })
      .filter(Boolean);
    var observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          var active = linkById[entry.target.id];
          if (active) {
            setActiveToc(active);
          }
        }
      });
    }, { rootMargin: "-12% 0px -72% 0px", threshold: 0 });
    headings.forEach(function (heading) {
      observer.observe(heading);
    });
    if (headings.length > 0) {
      var first = linkById[headings[0].id];
      if (first) {
        setActiveToc(first);
      }
    }
  }
})();
