/* quantlinks documentation site interactions: theme, nav, search, copy, TOC. */
(function () {
  "use strict";

  var root = document.documentElement;
  var body = document.body;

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
      case "pseudo":
        return "pseudo";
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
  var searchIndex = Array.isArray(window.__QL_SEARCH_INDEX__) ? window.__QL_SEARCH_INDEX__ : [];
  var localeBase = currentLocaleBase();
  var searchEmptyLabel = body ? body.getAttribute("data-search-empty") || "No matching pages." : "No matching pages.";

  function hideSearchResults() {
    if (searchResults) {
      searchResults.hidden = true;
      searchResults.replaceChildren();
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
  }

  if (searchInput && searchResults) {
    searchInput.addEventListener("input", runSearch);
    searchInput.addEventListener("focus", function () {
      if (searchInput.value.trim()) {
        runSearch();
      }
    });
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "ArrowDown" && !searchResults.hidden) {
        var first = searchResults.querySelector("a");
        if (first) {
          event.preventDefault();
          first.focus();
        }
      }
    });
    document.addEventListener("click", function (event) {
      if (!searchInput.contains(event.target) && !searchResults.contains(event.target)) {
        hideSearchResults();
      }
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "/" && document.activeElement !== searchInput && !event.metaKey && !event.ctrlKey && !event.altKey) {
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

  function legacyCopy(text) {
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.opacity = "0";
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
        if (label) {
          label.textContent = copiedLabel;
        }
        window.setTimeout(function () {
          button.classList.remove("is-copied");
          if (label) {
            label.textContent = copyLabel;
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
          tocLinks.forEach(function (link) {
            link.classList.remove("is-active");
          });
          var active = linkById[entry.target.id];
          if (active) {
            active.classList.add("is-active");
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
        first.classList.add("is-active");
      }
    }
  }
})();
