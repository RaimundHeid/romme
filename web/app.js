(() => {
  "use strict";

  const app = document.getElementById("app");
  const toastRegion = document.getElementById("toast-region");
  const REGISTRATION_KEY = "romme.registration.v1";
  const RACK_ORDER_KEY = "romme.rackOrder.v1";
  const LANGUAGE_KEY = "romme.language";
  const SUPPORTED_LANGUAGES = ["en", "de"];
  const I18N = window.ROMME_I18N || { en: {}, de: {} };
  let currentLanguage = detectLanguage();
  let preservedDraft = null;

  function detectLanguage() {
    try {
      const stored = window.localStorage.getItem(LANGUAGE_KEY);
      if (stored && SUPPORTED_LANGUAGES.includes(stored)) {
        return stored;
      }
    } catch {
      // Storage can be unavailable; fall back to the browser language.
    }

    const browserLanguage = (navigator.languages?.[0] || navigator.language || "en").toLowerCase();
    return browserLanguage.startsWith("de") ? "de" : "en";
  }

  function t(key, params = {}) {
    const dictionary = I18N[currentLanguage] || I18N.en || {};
    const fallback = (I18N.en && I18N.en[key]) || key;
    let text = dictionary[key] ?? fallback;

    for (const [name, value] of Object.entries(params)) {
      text = text.replaceAll(`{${name}}`, String(value));
    }
    return text;
  }

  function localeCode() {
    return currentLanguage === "de" ? "de-DE" : "en-US";
  }

  function languageSwitchMarkup() {
    return `
      <div class="language-switch" role="group" aria-label="${t("lang.label")}">
        <button
          class="language-option"
          type="button"
          data-language="en"
          aria-pressed="${currentLanguage === "en" ? "true" : "false"}"
          aria-label="${t("lang.switchToEnglish")}"
          lang="en"
        >EN</button>
        <button
          class="language-option"
          type="button"
          data-language="de"
          aria-pressed="${currentLanguage === "de" ? "true" : "false"}"
          aria-label="${t("lang.switchToGerman")}"
          lang="de"
        >DE</button>
      </div>
    `;
  }

  function bindLanguageSwitch() {
    document.querySelectorAll("[data-language]").forEach((button) => {
      button.addEventListener("click", () => changeLanguage(button.dataset.language));
    });
  }

  function captureLanguageDraft() {
    const draft = {};
    const playerName = document.getElementById("player-name");

    if (playerName && playerName.value.trim()) {
      draft.playerName = playerName.value;
    }

    preservedDraft = Object.keys(draft).length > 0 ? draft : null;
    if (preservedDraft) {
      window.setTimeout(() => {
        preservedDraft = null;
      }, 15000);
    }
  }

  function changeLanguage(language) {
    if (!SUPPORTED_LANGUAGES.includes(language) || language === currentLanguage) {
      return;
    }

    captureLanguageDraft();
    currentLanguage = language;
    document.documentElement.lang = currentLanguage;
    try {
      window.localStorage.setItem(LANGUAGE_KEY, currentLanguage);
    } catch {
      // Persistence is optional; the current page still switches language.
    }
    if (toastRegion) {
      toastRegion.replaceChildren();
    }
    route();
  }

  function applyDocumentLanguage() {
    document.documentElement.lang = currentLanguage;
    const description = document.querySelector('meta[name="description"]');
    if (description) {
      description.setAttribute("content", t("meta.description"));
    }
    const skipLink = document.getElementById("skip-link");
    if (skipLink) {
      skipLink.textContent = t("common.skipToContent");
    }
  }

  document.documentElement.lang = currentLanguage;

  const ICONS = {
    plus: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M10 4v12M4 10h12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>',
    restore: '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M9 14 4 9l5-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    check: '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="m5 12.5 4.5 4.5L19 7.5" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    scan: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><path d="M11 5H7a2 2 0 0 0-2 2v4M21 5h4a2 2 0 0 1 2 2v4M11 27H7a2 2 0 0 1-2-2v-4M21 27h4a2 2 0 0 0 2-2v-4M9 16h14" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    arrow: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M4 10h11M11 6l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    clock: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><circle cx="10" cy="10" r="7" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M10 6v4.2l2.8 1.7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>',
    unplug: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><path d="M12 5v6M20 5v6M8 11h16v3a8 8 0 0 1-16 0v-3ZM16 22v5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    trophy: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><path d="M10 5h12v6a6 6 0 0 1-12 0V5Z" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M10 8H6v2a5 5 0 0 0 5 5M22 8h4v2a5 5 0 0 1-5 5M16 17v6M11 27h10M13 23h6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    player: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><circle cx="16" cy="11" r="5" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M6 27c.8-5.2 4.5-8 10-8s9.2 2.8 10 8" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    lock: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><rect x="7" y="14" width="18" height="13" rx="3" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M11 14V10a5 5 0 0 1 10 0v4M16 19v3" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    trash: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M4 6h12M8 6V4h4v2M6 6l.7 10h6.6L14 6M8.3 9v4M11.7 9v4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    tileStack: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><rect x="3.5" y="4" width="8.5" height="12" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.3"/><rect x="8" y="2.5" width="8.5" height="12" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>',
  };

  let teardown = () => {};

  function route() {
    teardown();
    teardown = () => {};
    document.body.dataset.page = "";
    applyDocumentLanguage();

    const path = window.location.pathname.replace(/\/+$/, "") || "/";
    if (path === "/admin") {
      mountAdmin();
    } else if (path === "/player/register") {
      mountRegister();
    } else if (path === "/player" || path === "/player/game") {
      mountGame();
    } else {
      mountNotFound();
    }
  }

  function brandMarkup(href = "/admin", label = t("brand.sessionControl")) {
    return `
      <a class="brand" href="${href}" aria-label="${label}">
        <span class="brand-mark" aria-hidden="true">R</span>
        <span class="brand-name">Romme</span>
      </a>
    `;
  }

  function errorMessage(error, fallback) {
    return fallback || t("errors.generic");
  }

  async function requestJson(url, options = {}) {
    const headers = new Headers(options.headers || {});
    headers.set("Accept", "application/json");
    if (options.body !== undefined && !headers.has("Content-Type")) {
      headers.set("Content-Type", "application/json");
    }

    let response;
    try {
      response = await fetch(url, {
        ...options,
        headers,
        credentials: "same-origin",
        cache: "no-store",
      });
    } catch (cause) {
      const error = new Error(t("errors.network"));
      error.cause = cause;
      throw error;
    }

    let payload = null;
    const text = await response.text();
    if (text) {
      try {
        payload = JSON.parse(text);
      } catch {
        payload = null;
      }
    }

    if (!response.ok) {
      const error = new Error(t("errors.server", { status: response.status }));
      error.status = response.status;
      error.payload = payload;
      throw error;
    }

    return payload;
  }

  function showToast(message, tone = "info") {
    if (!toastRegion) return;
    toastRegion.replaceChildren();

    const toast = document.createElement("div");
    toast.className = `toast toast--${tone}`;
    toast.setAttribute("role", tone === "error" ? "alert" : "status");

    const text = document.createElement("span");
    text.className = "toast-text";
    text.textContent = message;
    toast.appendChild(text);

    const close = document.createElement("button");
    close.type = "button";
    close.className = "toast-close";
    close.setAttribute("aria-label", t("common.dismissNotification"));
    close.textContent = "×";
    close.addEventListener("click", () => toast.remove());
    toast.appendChild(close);

    toastRegion.appendChild(toast);
    window.setTimeout(() => {
      toast.classList.add("is-leaving");
      window.setTimeout(() => toast.remove(), 220);
    }, 4500);
  }

  function titleCaseInitials(name) {
    const words = name.trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) return "?";
    const first = Array.from(words[0])[0] || "";
    const last = words.length > 1 ? Array.from(words[words.length - 1])[0] || "" : "";
    return `${first}${last}`.toLocaleUpperCase();
  }

  function gameInitials(name) {
    const words = name.trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) return "?";
    if (words.length > 1) {
      return `${Array.from(words[0])[0] || ""}${Array.from(words[words.length - 1])[0] || ""}`.toLocaleUpperCase();
    }
    return Array.from(words[0]).slice(0, 2).join("").toLocaleUpperCase();
  }

  function formatTime(date) {
    return date.toLocaleTimeString(localeCode(), { hour: "2-digit", minute: "2-digit" });
  }

  function formatScore(score) {
    const value = Number(score) || 0;
    return value > 0 ? `+${value}` : String(value);
  }

  function formatDuration(totalSeconds) {
    const seconds = Math.max(0, Math.floor(Number(totalSeconds) || 0));
    const minutes = Math.floor(seconds / 60);
    return `${String(minutes).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}`;
  }

  function formatSessionCreated(createdAt) {
    if (!createdAt) return "";
    const date = new Date(Number(createdAt));
    if (Number.isNaN(date.getTime())) return "";
    return date.toLocaleString(localeCode(), {
      dateStyle: "short",
      timeStyle: "short",
    });
  }

  function generateUuid() {
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
      return window.crypto.randomUUID();
    }

    const bytes = new Uint8Array(16);
    if (window.crypto && typeof window.crypto.getRandomValues === "function") {
      window.crypto.getRandomValues(bytes);
    } else {
      for (let index = 0; index < bytes.length; index += 1) {
        bytes[index] = Math.floor(Math.random() * 256);
      }
    }

    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
  }

  function isUuid(value) {
    return (
      typeof value === "string" &&
      /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value)
    );
  }

  function shortSessionId(sessionId) {
    if (!sessionId) return "";
    return sessionId.length > 14
      ? `${sessionId.slice(0, 8)}…${sessionId.slice(-4)}`
      : sessionId;
  }

  function copyText(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      return navigator.clipboard.writeText(text);
    }

    return new Promise((resolve, reject) => {
      const textarea = document.createElement("textarea");
      textarea.value = text;
      textarea.setAttribute("readonly", "");
      textarea.className = "clipboard-fallback";
      document.body.appendChild(textarea);
      textarea.select();

      try {
        const copied = document.execCommand("copy");
        textarea.remove();
        copied ? resolve() : reject(new Error("Copy failed"));
      } catch (error) {
        textarea.remove();
        reject(error);
      }
    });
  }

  function playerStateEndpoint(sessionId, playerId) {
    const params = new URLSearchParams({ sessionId, playerId });
    return `/api/player/state?${params}`;
  }

  const GAME_COLOR_ORDER = { red: 0, blue: 1, black: 2, orange: 3 };

  function tileLabel(tile) {
    if (tile.kind === "joker") {
      return t("game.tileJoker");
    }
    return t("game.tileNumber", {
      color: t(`game.color.${tile.color}`),
      value: tile.value,
    });
  }

  function sortRackRuns(rack) {
    return [...rack].sort((left, right) => {
      const leftJoker = left.kind === "joker";
      const rightJoker = right.kind === "joker";
      if (leftJoker || rightJoker) {
        return leftJoker === rightJoker ? 0 : leftJoker ? 1 : -1;
      }
      return (
        GAME_COLOR_ORDER[left.color] - GAME_COLOR_ORDER[right.color] ||
        left.value - right.value
      );
    });
  }

  function sortRackGroups(rack) {
    return [...rack].sort((left, right) => {
      const leftJoker = left.kind === "joker";
      const rightJoker = right.kind === "joker";
      if (leftJoker || rightJoker) {
        return leftJoker === rightJoker ? 0 : leftJoker ? 1 : -1;
      }
      return (
        left.value - right.value ||
        GAME_COLOR_ORDER[left.color] - GAME_COLOR_ORDER[right.color]
      );
    });
  }

  function applyRackOrder(rack, order) {
    if (!Array.isArray(order) || order.length === 0) {
      return [...rack];
    }

    const byId = new Map(rack.map((tile) => [tile.id, tile]));
    const ordered = [];

    for (const id of order) {
      const tile = byId.get(id);
      if (tile) {
        ordered.push(tile);
        byId.delete(id);
      }
    }
    for (const tile of rack) {
      if (byId.has(tile.id)) {
        ordered.push(tile);
        byId.delete(tile.id);
      }
    }

    return ordered;
  }

  function rackOrderKey(sessionId, playerId) {
    return `${RACK_ORDER_KEY}.${sessionId}.${playerId}`;
  }

  function loadRackOrder(sessionId, playerId) {
    try {
      const raw = window.localStorage.getItem(rackOrderKey(sessionId, playerId));
      const parsed = raw ? JSON.parse(raw) : null;
      return Array.isArray(parsed) ? parsed.filter((id) => typeof id === "string") : [];
    } catch {
      return [];
    }
  }

  function saveRackOrder(sessionId, playerId, rack) {
    try {
      window.localStorage.setItem(
        rackOrderKey(sessionId, playerId),
        JSON.stringify(rack.map((tile) => tile.id)),
      );
    } catch {
      // Sorting still applies for this visit.
    }
  }

  function createTileElement(tile, extraClass = "") {
    const element = document.createElement("div");
    element.className = `game-tile ${extraClass}`.trim();
    element.dataset.tileId = tile.id;
    element.setAttribute("role", "listitem");
    element.setAttribute("aria-label", tileLabel(tile));

    if (tile.kind === "joker") {
      element.classList.add("game-tile--joker");
      const star = document.createElement("span");
      star.className = "game-tile-star";
      star.setAttribute("aria-hidden", "true");
      star.textContent = "★";
      const brand = document.createElement("span");
      brand.className = "game-tile-brand";
      brand.textContent = "JOKER";
      element.append(star, brand);
    } else {
      element.classList.add(`game-tile--${tile.color}`);
      const value = document.createElement("span");
      value.className = "game-tile-value";
      value.textContent = String(tile.value);
      const brand = document.createElement("span");
      brand.className = "game-tile-brand";
      brand.textContent = "Romme";
      element.append(value, brand);
    }

    return element;
  }

  function adminAccessPageMarkup(content) {
    return `
      <div class="page join-page admin-page">
        <div class="ambient ambient--one" aria-hidden="true"></div>
        <div class="ambient ambient--three" aria-hidden="true"></div>

        <header class="join-topbar">
          ${brandMarkup()}
          <div class="join-topbar-actions">${languageSwitchMarkup()}</div>
        </header>

        <main class="join-main" id="main">
          <section class="join-panel card admin-access-panel" aria-live="polite">
            ${content}
          </section>
        </main>

        <footer class="join-footer">
          <span>Romme</span>
          <span>${t("player.memoryOnly")}</span>
        </footer>
      </div>
    `;
  }

  function mountAdminAuthChecking() {
    document.title = t("meta.adminTitle");
    app.innerHTML = adminAccessPageMarkup(`
      <div class="panel-loading" role="status">
        <span class="loading-orbit" aria-hidden="true"><span></span></span>
        <p class="eyebrow">${t("admin.loginEyebrow")}</p>
        <h1 class="panel-title">${t("admin.authCheckingTitle")}</h1>
        <p class="panel-copy">${t("admin.authCheckingCopy")}</p>
      </div>
    `);
    bindLanguageSwitch();
  }

  function mountAdminLogin(initialError = "") {
    document.title = t("meta.adminTitle");
    app.innerHTML = adminAccessPageMarkup(`
      <div class="panel-form">
        <div class="invite-stamp" aria-hidden="true">
          <span class="stamp-ring"></span>
          <span class="stamp-glyph">${ICONS.lock}</span>
        </div>
        <p class="eyebrow">${t("admin.loginEyebrow")}</p>
        <h1 class="panel-title">${t("admin.loginTitle")}</h1>
        <p class="panel-copy">${t("admin.loginCopy")}</p>

        <form class="join-form" id="admin-login-form" novalidate>
          <label class="field-label" for="admin-password">${t("admin.passwordLabel")}</label>
          <input
            class="text-input"
            id="admin-password"
            name="password"
            type="password"
            maxlength="512"
            autocomplete="current-password"
            placeholder="${t("admin.passwordPlaceholder")}"
            aria-describedby="admin-login-error"
            required
          />
          <p class="form-error" id="admin-login-error" role="alert" ${initialError ? "" : "hidden"}></p>
          <button class="btn btn-primary btn-wide" id="admin-login-submit" type="submit">
            <span id="admin-login-label">${t("admin.unlock")}</span>
            <span class="btn-arrow" aria-hidden="true">${ICONS.arrow}</span>
          </button>
        </form>

        <div class="panel-meta">
          <span>${t("admin.loginSecure")}</span>
        </div>
      </div>
    `);
    bindLanguageSwitch();

    const form = document.getElementById("admin-login-form");
    const input = document.getElementById("admin-password");
    const submit = document.getElementById("admin-login-submit");
    const label = document.getElementById("admin-login-label");
    const errorElement = document.getElementById("admin-login-error");
    let disposed = false;

    teardown = () => {
      disposed = true;
    };

    if (initialError) {
      errorElement.textContent = initialError;
    }

    window.setTimeout(() => input.focus(), 60);

    function showError(message) {
      errorElement.textContent = message;
      errorElement.hidden = false;
      input.setAttribute("aria-invalid", "true");
    }

    input.addEventListener("input", () => {
      errorElement.hidden = true;
      errorElement.textContent = "";
      input.removeAttribute("aria-invalid");
    });

    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      if (submit.disabled) return;

      const password = input.value;
      if (!password) {
        showError(t("admin.passwordRequired"));
        input.focus();
        return;
      }

      submit.disabled = true;
      input.disabled = true;
      label.textContent = t("admin.unlocking");
      form.setAttribute("aria-busy", "true");
      errorElement.hidden = true;

      try {
        await requestJson("/api/admin/login", {
          method: "POST",
          body: JSON.stringify({ password }),
        });
        if (disposed) return;
        route();
      } catch (error) {
        if (disposed) return;

        if (error.status === 401) {
          showError(t("admin.loginIncorrect"));
        } else if (error.status === 429) {
          showError(t("admin.loginRateLimited"));
        } else {
          showError(errorMessage(error, t("admin.loginError")));
        }

        submit.disabled = false;
        input.disabled = false;
        label.textContent = t("admin.unlock");
        form.setAttribute("aria-busy", "false");
        input.focus();
        input.select();
      }
    });
  }

  async function mountAdmin() {
    document.body.dataset.page = "admin";
    mountAdminAuthChecking();
    let disposed = false;
    teardown = () => {
      disposed = true;
    };

    try {
      const auth = await requestJson("/api/admin/auth");
      if (disposed) return;
      if (!auth?.authenticated) {
        mountAdminLogin();
        return;
      }

      const data = await requestJson("/api/admin/session");
      if (disposed) return;
      mountAdminConsole(data);
    } catch (error) {
      if (disposed) return;
      if (error.status === 401) {
        mountAdminLogin();
      } else {
        mountAdminLogin(errorMessage(error, t("admin.loginConnectionError")));
      }
    }
  }

  function mountAdminConsole(initialData) {
    document.title = t("meta.adminTitle");

    const initialSession = initialData?.session ?? null;

    app.innerHTML = `
      <div class="page admin-page">
        <div class="ambient ambient--one" aria-hidden="true"></div>
        <div class="ambient ambient--two" aria-hidden="true"></div>

        <header class="topbar">
          <div class="topbar-inner">
            ${brandMarkup()}
            <div class="topbar-actions">
              ${languageSwitchMarkup()}
              <span class="live-pill is-loading" id="session-status">
                <span class="status-dot" aria-hidden="true"></span>
                <span class="status-label" id="session-status-label">${t("admin.status.connecting")}</span>
              </span>
              <button class="btn btn-primary start-button" id="start-session" type="button">
                <span class="btn-plus" id="start-icon">${ICONS.plus}</span>
                <span class="btn-spinner" id="start-spinner" aria-hidden="true" hidden></span>
                <span id="start-label">${t("admin.startNew")}</span>
              </button>
            </div>
          </div>
        </header>

        <main class="admin-main" id="main">
          <div class="admin-hero">
            <section class="intro-block">
              <p class="eyebrow"><span class="eyebrow-line" aria-hidden="true"></span> ${t("admin.hostConsole")}</p>
              <h1>${t("admin.titleLine1")}<br /><em>${t("admin.titleLine2")}</em></h1>
              <p class="lede">${t("admin.lede")}</p>
            </section>

            <aside class="session-picker" id="session-strip" aria-labelledby="session-picker-label" hidden>
              <div class="session-picker-head">
                <span class="session-picker-label" id="session-picker-label">${t("common.session")}</span>
                <span class="session-capacity" id="session-capacity">${t("admin.sessionLiveLabel")}</span>
              </div>
              <code class="session-code" id="session-id"></code>
              <div class="session-picker-foot">
                <span id="session-created"></span>
                <span class="session-expiry-hint">${t("admin.sessionMemory")}</span>
              </div>
            </aside>
          </div>

          <div class="admin-grid">
            <section class="card join-card" aria-labelledby="join-heading">
              <div class="card-heading">
                <div>
                  <p class="card-kicker">${t("admin.step")}</p>
                  <h2 id="join-heading">${t("admin.joinHeading")}</h2>
                </div>
                <span class="scan-chip" id="scan-chip">${t("admin.scanToJoin")}</span>
              </div>

              <div class="qr-stage" id="qr-stage">
                <div class="qr-placeholder" id="qr-placeholder">
                  <span class="scan-glyph">${ICONS.scan}</span>
                  <span id="qr-placeholder-label">${t("admin.qrWaiting")}</span>
                </div>
                <img
                  class="qr-image"
                  id="qr-image"
                  alt="${t("admin.qrAlt")}"
                  width="320"
                  height="320"
                  hidden
                />
              </div>

              <p class="qr-caption" id="qr-caption">${t("admin.qrCaptionChecking")}</p>

              <div class="link-block" id="link-block" hidden>
                <div class="link-label-row">
                  <span class="link-label">${t("admin.registrationLink")}</span>
                  <button class="copy-button" id="copy-link" type="button">${t("common.copyLink")}</button>
                </div>
                <a class="register-link" id="register-link" href="#" target="_blank" rel="noopener"></a>
              </div>
            </section>

            <section class="card players-card" id="players-card" aria-labelledby="players-heading">
              <div class="players-head">
                <div>
                  <p class="card-kicker">${t("admin.liveRoster")}</p>
                  <h2 id="players-heading">${t("admin.players")} <span class="count-badge" id="player-count">0</span></h2>
                </div>
                <button class="sync-state" id="sync-state" type="button" aria-label="${t("admin.sync.refreshTitle")}">
                  <span class="sync-dot" aria-hidden="true"></span>
                  <span id="sync-label">${t("admin.status.connecting")}</span>
                </button>
              </div>

              <div class="timeout-panel">
                <label class="timeout-label" for="turn-timeout-input">${t("admin.turnTimeoutLabel")}</label>
                <div class="timeout-controls">
                  <input
                    class="text-input timeout-input"
                    id="turn-timeout-input"
                    type="number"
                    min="0"
                    max="300"
                    step="1"
                    inputmode="numeric"
                    value="${initialData?.turnTimeoutSeconds ?? 0}"
                  />
                  <button class="btn btn-secondary timeout-save" id="turn-timeout-save" type="button">${t("admin.turnTimeoutSave")}</button>
                </div>
                <span class="timeout-hint">${t("admin.turnTimeoutHint")}</span>
              </div>

              <div class="round-panel" id="round-panel" hidden>
                <div class="round-panel-copy">
                  <p class="card-kicker" id="round-kicker">${t("admin.roundKicker")}</p>
                  <p class="round-panel-title" id="round-title"></p>
                  <p class="round-panel-detail" id="round-detail"></p>
                </div>
              </div>

              <div class="table-shell">
                <table class="players-table" id="players-table" hidden>
                  <thead>
                    <tr>
                      <th scope="col">${t("common.player")}</th>
                      <th scope="col">${t("common.playerUuid")}</th>
                      <th scope="col" class="score-heading">${t("common.score")}</th>
                      <th scope="col" class="remove-heading">${t("admin.removeHeading")}</th>
                    </tr>
                  </thead>
                  <tbody id="players-body"></tbody>
                </table>

                <div class="players-empty" id="players-empty">
                  <div class="empty-illustration" aria-hidden="true">
                    <span class="empty-orbit"></span>
                    <span class="empty-avatar">${ICONS.player}</span>
                  </div>
                  <h3 id="players-empty-title">${t("admin.playersEmptyTitle")}</h3>
                  <p id="players-empty-copy">${t("admin.playersEmptyCopy")}</p>
                </div>
              </div>

              <footer class="players-footer">
                <span class="refresh-note" id="refresh-note">${t("admin.autoUpdates")}</span>
                <span class="privacy-note">${t("admin.memoryOnly")}</span>
              </footer>
            </section>
          </div>
        </main>

        <dialog class="confirm-dialog" id="start-dialog" aria-labelledby="start-dialog-title">
          <div class="dialog-card">
            <span class="panel-stamp panel-stamp--round" aria-hidden="true">${ICONS.plus}</span>
            <p class="eyebrow">${t("admin.startDialogEyebrow")}</p>
            <h2 class="dialog-title" id="start-dialog-title">${t("admin.startDialogTitle")}</h2>
            <p class="dialog-copy">${t("admin.startDialogCopy")}</p>
            <div class="dialog-note">
              <span class="dialog-note-dot" aria-hidden="true"></span>
              ${t("admin.startDialogNote")}
            </div>
            <div class="dialog-actions">
              <button class="btn btn-secondary" id="start-dialog-cancel" type="button">${t("common.cancel")}</button>
              <button class="btn btn-primary" id="start-dialog-confirm" type="button">
                ${t("admin.startDialogConfirm")}
              </button>
            </div>
          </div>
        </dialog>

        <dialog class="confirm-dialog" id="remove-dialog" aria-labelledby="remove-dialog-title">
          <div class="dialog-card">
            <span class="panel-stamp panel-stamp--danger" aria-hidden="true">${ICONS.trash}</span>
            <p class="eyebrow">${t("admin.removeDialogEyebrow")}</p>
            <h2 class="dialog-title" id="remove-dialog-title">${t("admin.remove")}</h2>
            <p class="dialog-copy" id="remove-dialog-copy"></p>
            <div class="dialog-note">
              <span class="dialog-note-dot dialog-note-dot--danger" aria-hidden="true"></span>
              ${t("admin.removeDialogNote")}
            </div>
            <p class="dialog-error" id="remove-dialog-error" role="alert" hidden></p>
            <div class="dialog-actions">
              <button class="btn btn-secondary" id="remove-dialog-cancel" type="button">${t("common.cancel")}</button>
              <button class="btn btn-danger" id="remove-dialog-confirm" type="button">
                ${t("admin.removeDialogConfirm")}
              </button>
            </div>
          </div>
        </dialog>

        <footer class="site-footer">
          <span>${t("admin.footerTagline")}</span>
          <span class="footer-status"><span class="footer-dot" aria-hidden="true"></span> ${t("admin.footerReady")}</span>
        </footer>
      </div>
    `;

    bindLanguageSwitch();

    const refs = {
      startButton: document.getElementById("start-session"),
      startIcon: document.getElementById("start-icon"),
      startSpinner: document.getElementById("start-spinner"),
      startLabel: document.getElementById("start-label"),
      status: document.getElementById("session-status"),
      statusLabel: document.getElementById("session-status-label"),
      sessionStrip: document.getElementById("session-strip"),
      sessionCreated: document.getElementById("session-created"),
      sessionId: document.getElementById("session-id"),
      scanChip: document.getElementById("scan-chip"),
      qrImage: document.getElementById("qr-image"),
      qrPlaceholder: document.getElementById("qr-placeholder"),
      qrPlaceholderLabel: document.getElementById("qr-placeholder-label"),
      qrCaption: document.getElementById("qr-caption"),
      linkBlock: document.getElementById("link-block"),
      registerLink: document.getElementById("register-link"),
      copyButton: document.getElementById("copy-link"),
      playersCard: document.getElementById("players-card"),
      playerCount: document.getElementById("player-count"),
      roundPanel: document.getElementById("round-panel"),
      roundKicker: document.getElementById("round-kicker"),
      roundTitle: document.getElementById("round-title"),
      roundDetail: document.getElementById("round-detail"),
      timeoutInput: document.getElementById("turn-timeout-input"),
      timeoutSave: document.getElementById("turn-timeout-save"),
      playersTable: document.getElementById("players-table"),
      playersBody: document.getElementById("players-body"),
      playersEmpty: document.getElementById("players-empty"),
      playersEmptyTitle: document.getElementById("players-empty-title"),
      playersEmptyCopy: document.getElementById("players-empty-copy"),
      syncState: document.getElementById("sync-state"),
      syncLabel: document.getElementById("sync-label"),
      refreshNote: document.getElementById("refresh-note"),
      startDialog: document.getElementById("start-dialog"),
      startDialogConfirm: document.getElementById("start-dialog-confirm"),
      startDialogCancel: document.getElementById("start-dialog-cancel"),
      removeDialog: document.getElementById("remove-dialog"),
      removeDialogTitle: document.getElementById("remove-dialog-title"),
      removeDialogCopy: document.getElementById("remove-dialog-copy"),
      removeDialogError: document.getElementById("remove-dialog-error"),
      removeDialogCancel: document.getElementById("remove-dialog-cancel"),
      removeDialogConfirm: document.getElementById("remove-dialog-confirm"),
    };

    const state = {
      session: initialSession,
      turnTimeoutSeconds: initialData?.turnTimeoutSeconds ?? 0,
      savingTimeout: false,
      loading: false,
      starting: false,
      startingRound: false,
      syncing: false,
      removing: false,
      pendingRemoval: null,
      error: null,
      timer: null,
      seq: 0,
      finishing: false,
      playersSignature: null,
      lastUpdated: initialSession ? new Date() : null,
      copyTimer: null,
    };

    function applySessionData(data) {
      state.session = data?.session ?? null;
      if (typeof data?.turnTimeoutSeconds === "number") {
        state.turnTimeoutSeconds = data.turnTimeoutSeconds;
        if (document.activeElement !== refs.timeoutInput) {
          refs.timeoutInput.value = String(state.turnTimeoutSeconds);
        }
      }
    }

    function updateStatus() {
      let tone = "is-idle";
      let label = t("admin.status.noActive");

      if (state.starting) {
        tone = "is-loading";
        label = t("admin.status.starting");
      } else if (state.loading || state.syncing) {
        tone = "is-loading";
        label = state.session ? t("admin.status.syncing") : t("admin.status.connecting");
      } else if (state.error) {
        tone = "has-error";
        label = state.session
          ? t("admin.status.syncInterrupted")
          : t("admin.status.connectionIssue");
      } else if (state.session) {
        tone = "is-live";
        label = t("admin.status.live");
      }

      refs.status.className = `live-pill ${tone}`;
      refs.statusLabel.textContent = label;
    }

    function updateSyncState() {
      refs.syncState.classList.remove("has-error", "is-busy");

      if (state.starting) {
        refs.syncLabel.textContent = t("admin.sync.settingUp");
        refs.syncState.classList.add("is-busy");
        refs.syncState.disabled = true;
      } else if (state.loading || state.syncing) {
        refs.syncLabel.textContent = t("admin.sync.refreshing");
        refs.syncState.classList.add("is-busy");
        refs.syncState.disabled = true;
      } else if (state.error) {
        refs.syncLabel.textContent = t("admin.sync.offline");
        refs.syncState.classList.add("has-error");
        refs.syncState.disabled = false;
        refs.syncState.title = errorMessage(state.error, t("admin.serverUnreachable"));
      } else if (state.session) {
        refs.syncLabel.textContent = t("admin.sync.live");
        refs.syncState.disabled = false;
        refs.syncState.title = t("admin.sync.refreshTitle");
      } else {
        refs.syncLabel.textContent = t("admin.sync.ready");
        refs.syncState.disabled = false;
        refs.syncState.title = t("admin.sync.refresh");
      }
    }

    function renderPlayers(players, round) {
      const signature = JSON.stringify({
        players: players.map((player) => ({
          uuid: player.uuid,
          name: player.name,
          score: player.score,
          tileCount: player.tileCount,
          ready: player.ready,
        })),
        hasRound: Boolean(round),
        removing: state.removing,
        startingRound: state.startingRound,
      });
      if (signature === state.playersSignature) return;
      state.playersSignature = signature;

      refs.playerCount.textContent = String(players.length);
      refs.playersTable.hidden = players.length === 0;
      refs.playersEmpty.hidden = players.length > 0;

      const rows = players.map((player, index) => {
        const row = document.createElement("tr");

        const playerCell = document.createElement("td");
        playerCell.className = "col-player";
        const playerElement = document.createElement("div");
        playerElement.className = "player-cell";

        const avatar = document.createElement("span");
        avatar.className = `avatar tone-${index % 5}`;
        avatar.setAttribute("aria-hidden", "true");
        avatar.textContent = titleCaseInitials(player.name);

        const identity = document.createElement("span");
        identity.className = "player-identity";

        const name = document.createElement("span");
        name.className = "player-name";
        name.textContent = player.name;
        name.title = player.name;
        identity.appendChild(name);

        const tileInfo = document.createElement("span");
        tileInfo.className = "player-tile-count";
        if (round) {
          tileInfo.textContent = t("admin.tilesCount", {
            count: player.tileCount,
          });
        } else {
          tileInfo.textContent = player.ready
            ? t("admin.playerReady")
            : t("admin.playerWaiting");
        }
        identity.appendChild(tileInfo);

        playerElement.append(avatar, identity);
        playerCell.appendChild(playerElement);

        const uuidCell = document.createElement("td");
        uuidCell.className = "col-uuid";
        uuidCell.dataset.label = "UUID";
        const uuid = document.createElement("code");
        uuid.className = "uuid";
        uuid.textContent = player.uuid;
        uuid.title = player.uuid;
        uuidCell.appendChild(uuid);

        const scoreCell = document.createElement("td");
        scoreCell.className = "col-score";
        scoreCell.dataset.label = t("common.score");
        const score = document.createElement("span");
        score.className = "score-pill";
        score.textContent = String(player.score);
        scoreCell.appendChild(score);

        const removeCell = document.createElement("td");
        removeCell.className = "col-remove";
        removeCell.dataset.label = t("admin.removeHeading");
        const removeButton = document.createElement("button");
        removeButton.type = "button";
        removeButton.className = "remove-action";
        removeButton.disabled = state.removing || state.startingRound || state.starting;
        removeButton.setAttribute(
          "aria-label",
          t("admin.removePlayerAria", { name: player.name }),
        );
        removeButton.title = t("admin.removePlayerAria", { name: player.name });
        const removeIcon = document.createElement("span");
        removeIcon.className = "remove-action-icon";
        removeIcon.innerHTML = ICONS.trash;
        const removeLabel = document.createElement("span");
        removeLabel.textContent = t("admin.remove");
        removeButton.append(removeIcon, removeLabel);
        removeButton.addEventListener("click", () => openRemoveDialog(player));
        removeCell.appendChild(removeButton);

        row.append(playerCell, uuidCell, scoreCell, removeCell);
        return row;
      });

      refs.playersBody.replaceChildren(...rows);
    }

    function updateRoundPanel() {
      const session = state.session;
      if (!session) {
        refs.roundPanel.hidden = true;
        return;
      }

      refs.roundPanel.hidden = false;
      const round = session.round;

      if (round) {
        refs.roundPanel.classList.add("is-active");
          if (round.finished) {
          refs.roundKicker.textContent = t("admin.roundFinishedKicker");
          refs.roundTitle.textContent = t("admin.roundWinnerTitle", {
            name: round.winnerName ?? round.currentPlayerName,
          });
          refs.roundDetail.textContent = t("admin.roundWinnerDetail", {
            gain: round.winnerGain,
            table: round.tableTileCount,
            pool: round.poolTileCount,
          });
          return;
        }
        refs.roundKicker.textContent = t("admin.roundNumber", { number: round.number });
        refs.roundTitle.textContent = t("admin.turnOf", {
          name: round.currentPlayerName,
        });
        refs.roundDetail.textContent = t("admin.roundStats", {
          players: round.participantCount,
          table: round.tableTileCount,
          pool: round.poolTileCount,
          time: formatDuration(round.turnElapsedSeconds),
        });
        return;
      }

      refs.roundPanel.classList.remove("is-active");

      refs.roundKicker.textContent = t("admin.roundKicker");
      const ready = session.players.filter((player) => player.ready).length;
      if (session.players.length < 2) {
        refs.roundTitle.textContent = t("admin.roundWaiting");
        refs.roundDetail.textContent = t("admin.roundNeedPlayers", {
          count: session.players.length,
        });
      } else {
        refs.roundTitle.textContent = t("admin.waitingForStartTitle");
        refs.roundDetail.textContent = t("admin.waitingForStartDetail", {
          ready,
          count: session.players.length,
        });
      }
    }

    function render() {
      const session = state.session;

      refs.startButton.disabled = state.starting || state.startingRound;
      refs.startButton.classList.toggle("is-loading", state.starting);
      refs.startIcon.hidden = state.starting;
      refs.startSpinner.hidden = !state.starting;
      refs.startLabel.textContent = state.starting ? t("admin.starting") : t("admin.startNew");
      refs.startButton.setAttribute("aria-busy", state.starting ? "true" : "false");

      updateStatus();
      updateSyncState();

      refs.playersCard.setAttribute("aria-busy", state.starting || state.loading ? "true" : "false");

      updateRoundPanel();

      if (state.lastUpdated) {
        refs.refreshNote.textContent = t("admin.updatedNote", { time: formatTime(state.lastUpdated) });
      }

      if (session) {
        refs.sessionStrip.hidden = false;
        refs.sessionId.textContent = session.id;
        refs.sessionId.title = session.id;
        refs.sessionCreated.textContent = t("admin.sessionCreated", {
          date: formatSessionCreated(session.createdAt),
        });

        const qrSource = `${session.qrUrl}?v=${encodeURIComponent(session.id)}`;
        if (refs.qrImage.dataset.session !== session.id) {
          refs.qrImage.dataset.session = session.id;
          refs.qrImage.src = qrSource;
          refs.qrImage.hidden = false;
          refs.qrPlaceholder.hidden = true;
        }

        refs.scanChip.hidden = false;
        refs.linkBlock.hidden = false;
        refs.registerLink.href = session.registerUrl;
        refs.registerLink.textContent = session.registerUrl;
        refs.registerLink.title = session.registerUrl;
        refs.qrCaption.textContent = t("admin.qrCaptionActive");

        refs.playersEmptyTitle.textContent = t("admin.playersEmptySessionTitle");
        refs.playersEmptyCopy.textContent = t("admin.playersEmptySessionCopy");

        renderPlayers(session.players, session.round);
      } else {
        refs.sessionStrip.hidden = true;
        refs.sessionId.textContent = "";
        refs.qrImage.hidden = true;
        refs.qrImage.removeAttribute("src");
        delete refs.qrImage.dataset.session;
        refs.qrPlaceholder.hidden = false;
        refs.scanChip.hidden = true;
        refs.linkBlock.hidden = true;
        refs.registerLink.removeAttribute("href");
        refs.registerLink.textContent = "";
        refs.qrCaption.textContent = state.starting
          ? t("admin.qrCaptionStarting")
          : state.error && !state.loading
            ? t("admin.qrCaptionOffline")
            : state.loading
              ? t("admin.qrCaptionChecking")
              : t("admin.qrCaptionEmpty");
        refs.qrPlaceholderLabel.textContent = state.loading
          ? t("admin.qrChecking")
          : state.error
            ? t("admin.qrInterrupted")
            : t("admin.qrWaiting");

        refs.playersEmptyTitle.textContent = t("admin.playersEmptyTitle");
        refs.playersEmptyCopy.textContent = t("admin.playersEmptyCopy");

        renderPlayers([], null);
      }
    }

    async function refresh({ quiet = false } = {}) {
      if (state.starting) return;
      if (state.syncing && !state.loading) return;

      state.seq += 1;
      const requestSeq = state.seq;
      state.syncing = true;
      state.error = null;
      if (!quiet) render();

      try {
        const data = await requestJson("/api/admin/session");
        if (state.finishing || requestSeq !== state.seq) return;
        applySessionData(data);
        state.lastUpdated = new Date();
      } catch (error) {
        if (state.finishing || requestSeq !== state.seq) return;
        if (error.status === 401) {
          route();
          return;
        }
        state.error = error;
        if (!quiet) {
          showToast(errorMessage(error, t("admin.refreshError")), "error");
        }
      } finally {
        if (!state.finishing && requestSeq === state.seq) {
          state.loading = false;
          state.syncing = false;
          render();
        }
      }
    }

    function closeStartDialog() {
      if (refs.startDialog.open) {
        refs.startDialog.close();
      }
    }

    function closeRemoveDialog() {
      if (refs.removeDialog.open) {
        refs.removeDialog.close();
      }
      state.pendingRemoval = null;
    }

    function requestStartSession() {
      if (state.starting || state.startingRound) return;

      if (!state.session) {
        startSession();
        return;
      }

      refs.startDialogConfirm.disabled = false;
      refs.startDialogCancel.disabled = false;

      if (typeof refs.startDialog.showModal === "function") {
        if (!refs.startDialog.open) {
          refs.startDialog.showModal();
        }
      } else if (window.confirm(t("admin.startDialogTitle"))) {
        startSession();
      }
    }

    function openRemoveDialog(player) {
      state.pendingRemoval = { id: player.uuid, name: player.name };
      refs.removeDialogTitle.textContent = t("admin.removeDialogTitle", {
        name: player.name,
      });
      refs.removeDialogCopy.textContent = t("admin.removeDialogCopy", {
        name: player.name,
      });
      refs.removeDialogError.hidden = true;
      refs.removeDialogError.textContent = "";
      refs.removeDialogConfirm.disabled = false;
      refs.removeDialogCancel.disabled = false;
      refs.removeDialogConfirm.textContent = t("admin.removeDialogConfirm");

      if (typeof refs.removeDialog.showModal === "function") {
        if (!refs.removeDialog.open) {
          refs.removeDialog.showModal();
        }
      } else if (window.confirm(t("admin.removeDialogTitle", { name: player.name }))) {
        confirmRemovePlayer();
      } else {
        state.pendingRemoval = null;
      }
    }

    async function confirmRemovePlayer() {
      if (state.removing || !state.pendingRemoval || !state.session) return;

      const removed = state.pendingRemoval;
      const sessionId = state.session.id;
      state.removing = true;
      refs.removeDialogConfirm.disabled = true;
      refs.removeDialogCancel.disabled = true;
      refs.removeDialogConfirm.textContent = t("admin.removeDialogBusy");
      refs.removeDialogError.hidden = true;

      try {
        const data = await requestJson(`/api/admin/session/players/${removed.id}`, {
          method: "DELETE",
        });
        if (state.finishing) return;

        if (state.session?.id === sessionId) {
          state.seq += 1;
          applySessionData(data);
          state.lastUpdated = new Date();
          state.loading = false;
          state.error = null;
        }
        closeRemoveDialog();
        showToast(
          t(
            data.roundCanceled
              ? "admin.removeRoundCanceled"
              : "admin.removeSuccess",
            { name: removed.name },
          ),
          "success",
        );
      } catch (error) {
        if (state.finishing) return;
        if (error.status === 401) {
          closeRemoveDialog();
          route();
          return;
        }
        if (error.status === 404) {
          closeRemoveDialog();
          showToast(errorMessage(error, t("admin.removeDialogError")), "error");
          refresh();
          return;
        }
        refs.removeDialogError.textContent = errorMessage(
          error,
          t("admin.removeDialogError"),
        );
        refs.removeDialogError.hidden = false;
      } finally {
        if (!state.finishing) {
          state.removing = false;
          refs.removeDialogConfirm.disabled = false;
          refs.removeDialogCancel.disabled = false;
          refs.removeDialogConfirm.textContent = t("admin.removeDialogConfirm");
          render();
        }
      }
    }

    async function saveTurnTimeout() {
      if (state.savingTimeout) return;
      const raw = String(refs.timeoutInput.value ?? "").trim();
      const parsed = Number(raw);
      if (!Number.isInteger(parsed) || parsed < 0 || parsed > 300) {
        showToast(t("admin.turnTimeoutInvalid"), "error");
        return;
      }

      state.savingTimeout = true;
      refs.timeoutSave.disabled = true;
      try {
        const data = await requestJson("/api/admin/settings", {
          method: "PUT",
          body: JSON.stringify({ turnTimeoutSeconds: parsed }),
        });
        if (state.finishing) return;
        state.seq += 1;
        applySessionData(data);
        refs.timeoutInput.value = String(state.turnTimeoutSeconds);
        showToast(
          state.turnTimeoutSeconds === 0
            ? t("admin.turnTimeoutDisabled")
            : t("admin.turnTimeoutSaved", {
                seconds: state.turnTimeoutSeconds,
              }),
          "success",
        );
        render();
      } catch (error) {
        if (state.finishing) return;
        if (error.status === 401) {
          route();
          return;
        }
        showToast(
          t(
            error.payload?.code === "invalidTurnTimeout"
              ? "admin.turnTimeoutInvalid"
              : "admin.turnTimeoutError",
          ),
          "error",
        );
      } finally {
        if (!state.finishing) {
          state.savingTimeout = false;
          refs.timeoutSave.disabled = false;
        }
      }
    }

    async function startSession() {
      if (state.starting) return;

      closeStartDialog();
      state.starting = true;
      state.seq += 1;
      state.syncing = false;
      state.error = null;
      state.playersSignature = null;
      render();

      try {
        const data = await requestJson("/api/admin/session", { method: "POST" });
        if (state.finishing) return;
        state.seq += 1;
        applySessionData(data);
        state.lastUpdated = new Date();
        state.loading = false;
        state.error = null;
        showToast(
          data.terminatedSessionId
            ? t("admin.sessionReplacedToast")
            : t("admin.newSessionToast"),
          "success",
        );
      } catch (error) {
        if (state.finishing) return;
        if (error.status === 401) {
          route();
          return;
        }
        state.error = error;
        showToast(errorMessage(error, t("admin.startError")), "error");
      } finally {
        if (!state.finishing) {
          state.starting = false;
          render();
        }
      }
    }

    async function copyRegistrationLink() {
      if (!state.session) return;

      try {
        await copyText(state.session.registerUrl);
        refs.copyButton.textContent = t("common.copied");
        window.clearTimeout(state.copyTimer);
        state.copyTimer = window.setTimeout(() => {
          refs.copyButton.textContent = t("common.copyLink");
        }, 2000);
      } catch {
        showToast(t("common.copyFailed"), "error");
      }
    }

    refs.startButton.addEventListener("click", requestStartSession);
    refs.timeoutSave.addEventListener("click", saveTurnTimeout);
    refs.timeoutInput.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        saveTurnTimeout();
      }
    });
    refs.copyButton.addEventListener("click", copyRegistrationLink);
    refs.syncState.addEventListener("click", () => refresh());

    refs.startDialogCancel.addEventListener("click", closeStartDialog);
    refs.startDialogConfirm.addEventListener("click", () => {
      startSession();
    });
    refs.startDialog.addEventListener("click", (event) => {
      if (event.target === refs.startDialog && !state.starting) {
        closeStartDialog();
      }
    });
    refs.startDialog.addEventListener("cancel", (event) => {
      if (state.starting) {
        event.preventDefault();
      }
    });
    refs.removeDialogCancel.addEventListener("click", closeRemoveDialog);
    refs.removeDialogConfirm.addEventListener("click", confirmRemovePlayer);
    refs.removeDialog.addEventListener("click", (event) => {
      if (event.target === refs.removeDialog && !state.removing) {
        closeRemoveDialog();
      }
    });
    refs.removeDialog.addEventListener("cancel", (event) => {
      if (state.removing) {
        event.preventDefault();
      }
    });
    refs.removeDialog.addEventListener("close", () => {
      state.pendingRemoval = null;
    });

    refs.qrImage.addEventListener("error", () => {
      if (!state.session) return;
      refs.qrImage.hidden = true;
      refs.qrPlaceholder.hidden = false;
      refs.qrPlaceholderLabel.textContent = t("admin.qrUnavailable");
      refs.qrCaption.textContent = t("admin.qrCaptionUseLink");
    });

    const onVisibilityChange = () => {
      if (!document.hidden) refresh({ quiet: true });
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    state.timer = window.setInterval(() => {
      if (!document.hidden && !state.starting) {
        refresh({ quiet: true });
      }
    }, 3000);

    teardown = () => {
      state.finishing = true;
      window.clearInterval(state.timer);
      window.clearTimeout(state.copyTimer);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };

    render();
  }

  function readRegistrationValue(storageName) {
    try {
      return window[storageName].getItem(REGISTRATION_KEY);
    } catch {
      return null;
    }
  }

  function writeRegistrationValue(storageName, value) {
    try {
      window[storageName].setItem(REGISTRATION_KEY, value);
      return true;
    } catch {
      return false;
    }
  }

  function removeRegistrationValue(storageName) {
    try {
      window[storageName].removeItem(REGISTRATION_KEY);
    } catch {
      // Nothing else to do.
    }
  }

  function parseRegistration(raw) {
    if (!raw) return null;
    try {
      const saved = JSON.parse(raw);
      if (
        saved &&
        isUuid(saved.sessionId) &&
        isUuid(saved.playerId) &&
        typeof saved.name === "string"
      ) {
        return saved;
      }
    } catch {
      // Ignore malformed entries; the player can register again.
    }
    return null;
  }

  /**
   * A registration belongs to one browser tab, not the whole browser profile.
   * That lets several players be tested side by side in one Chrome instance.
   * Older builds stored the registration in localStorage; the first tab that
   * opens claims that entry and moves it into its tab-scoped sessionStorage.
   */
  function loadRegistration(sessionId) {
    const tabRegistration = parseRegistration(
      readRegistrationValue("sessionStorage"),
    );

    if (tabRegistration) {
      if (tabRegistration.sessionId !== sessionId) {
        return null;
      }
      // Remove the pre-multi-tab shared copy once a tab has its own.
      removeRegistrationValue("localStorage");
      return tabRegistration;
    }

    const legacyRegistration = parseRegistration(
      readRegistrationValue("localStorage"),
    );
    if (!legacyRegistration || legacyRegistration.sessionId !== sessionId) {
      return null;
    }

    if (writeRegistrationValue("sessionStorage", JSON.stringify(legacyRegistration))) {
      removeRegistrationValue("localStorage");
    }
    return legacyRegistration;
  }

  function saveRegistration(registration) {
    const serialized = JSON.stringify(registration);
    if (writeRegistrationValue("sessionStorage", serialized)) {
      removeRegistrationValue("localStorage");
    } else {
      // sessionStorage can be unavailable (for example, hardened browser
      // settings); keep the old single-player fallback working.
      writeRegistrationValue("localStorage", serialized);
    }
  }

  function clearRegistration() {
    removeRegistrationValue("sessionStorage");
    removeRegistrationValue("localStorage");
  }

  function mountRegister() {
    document.title = t("meta.joinTitle");

    app.innerHTML = `
      <div class="page join-page">
        <div class="ambient ambient--one" aria-hidden="true"></div>
        <div class="ambient ambient--three" aria-hidden="true"></div>

        <header class="join-topbar">
          ${brandMarkup("/admin", t("brand.sessionControl"))}
          <div class="join-topbar-actions">
            <span class="join-top-note"><span class="live-dot" aria-hidden="true"></span> ${t("player.checkIn")}</span>
            ${languageSwitchMarkup()}
          </div>
        </header>

        <main class="join-main" id="main">
          <section class="join-panel card" id="join-panel" aria-live="polite"></section>
          <p class="join-footnote">${t("player.footnote")}</p>
        </main>

        <footer class="join-footer">
          <span>Romme</span>
          <span>${t("player.memoryOnly")}</span>
        </footer>
      </div>
    `;

    bindLanguageSwitch();

    const panel = document.getElementById("join-panel");
    const sessionId = new URLSearchParams(window.location.search).get("session");
    let disposed = false;
    let statusTimer = null;
    let statusRequestInFlight = false;

    function stopStatusPolling() {
      if (statusTimer !== null) {
        window.clearInterval(statusTimer);
        statusTimer = null;
      }
    }

    teardown = () => {
      disposed = true;
      stopStatusPolling();
    };

    let redirecting = false;

    function sessionStatusUrl() {
      return `/api/player/register/session/${encodeURIComponent(sessionId)}`;
    }

    function playerStateUrl(registration) {
      return playerStateEndpoint(sessionId, registration.playerId);
    }

    function goToGame() {
      if (disposed || redirecting) return;
      redirecting = true;
      stopStatusPolling();
      window.location.assign(`/player/game?session=${encodeURIComponent(sessionId)}`);
    }

    function showRegistrationClosed(error) {
      clearRegistration();
      stopStatusPolling();

      const removed = error?.payload?.code === "playerRemoved";
      renderNotice({
        kicker: removed ? t("player.removedKicker") : t("player.sessionEndedKicker"),
        title: removed ? t("player.removedTitle") : t("player.sessionEndedTitle"),
        description: removed ? t("player.removedCopy") : t("player.sessionEndedCopy"),
        icon: removed ? "unplug" : "clock",
        tone: "expired",
      });
    }

    function startStatusPolling(registration) {
      stopStatusPolling();
      if (!registration?.playerId) return;

      statusTimer = window.setInterval(async () => {
        if (disposed || document.hidden || statusRequestInFlight) return;

        statusRequestInFlight = true;
        try {
          const state = await requestJson(playerStateUrl(registration));
          if (disposed) return;
          if (state.round) {
            goToGame();
          } else {
            updateStartState(state);
          }
        } catch (error) {
          if (disposed) return;
          if (error.status === 404) {
            showRegistrationClosed(error);
          }
        } finally {
          statusRequestInFlight = false;
        }
      }, 2000);
    }

    function updateStartState(state) {
      if (state?.round) {
        goToGame();
        return;
      }

      const button = document.getElementById("start-session-player");
      const label = document.getElementById("start-session-player-label");
      const status = document.getElementById("start-session-status");
      if (!button || !label || !status) return;

      const ready = Boolean(state?.startReady);
      const readyCount = Number(state?.readyCount ?? 0);
      const playerCount = Number(state?.playerCount ?? 0);

      button.hidden = false;
      button.disabled = ready;
      label.textContent = ready
        ? t("player.startWaitingButton")
        : t("player.startSession");

      if (playerCount < 2) {
        status.textContent = t("player.startNeedsPlayers");
      } else if (ready) {
        status.textContent = t("player.startReadyStatus", {
          count: playerCount,
        });
      } else {
        status.textContent = t("player.startWaitingStatus", {
          ready: readyCount,
          count: playerCount,
        });
      }
    }

    async function startLobbySession(registration, button, label) {
      if (button.disabled) return;
      button.disabled = true;
      label.textContent = t("player.startingSession");

      try {
        const state = await requestJson("/api/player/start", {
          method: "POST",
          body: JSON.stringify({
            sessionId: registration.sessionId,
            playerId: registration.playerId,
          }),
        });
        if (disposed) return;
        if (state.round) {
          goToGame();
          return;
        }
        updateStartState(state);
      } catch (error) {
        if (disposed) return;
        if (error.status === 404) {
          showRegistrationClosed(error);
          return;
        }
        showToast(t("player.startError"), "error");
        button.disabled = false;
        label.textContent = t("player.startSession");
      }
    }

    async function leaveLobby(registration) {
      if (!window.confirm(t("player.leaveConfirm"))) return;

      try {
        await requestJson("/api/player/leave", {
          method: "POST",
          body: JSON.stringify({
            sessionId: registration.sessionId,
            playerId: registration.playerId,
          }),
        });
      } catch (error) {
        if (error.status !== 404) {
          showToast(t("player.leaveError"), "error");
          return;
        }
      }

      if (disposed) return;
      clearRegistration();
      stopStatusPolling();
      window.location.assign("/player/register");
    }

    function renderLoading() {
      panel.innerHTML = `
        <div class="panel-loading" role="status">
          <span class="loading-orbit" aria-hidden="true"><span></span></span>
          <p class="eyebrow">${t("player.checkIn")}</p>
          <h1 class="panel-title">${t("player.loadingTitle")}</h1>
          <p class="panel-copy">${t("player.loadingCopy")}</p>
        </div>
      `;
    }

    function renderNotice({ kicker, title, description, icon = "unplug", tone = "muted", action }) {
      panel.innerHTML = `
        <div class="panel-notice">
          <span class="panel-stamp panel-stamp--${tone}">${ICONS[icon] || ICONS.unplug}</span>
          <p class="eyebrow"></p>
          <h1 class="panel-title"></h1>
          <p class="panel-copy"></p>
          <button class="btn btn-secondary panel-action" type="button" hidden></button>
          <p class="panel-help">${t("player.panelHelp")}</p>
        </div>
      `;

      panel.querySelector(".eyebrow").textContent = kicker;
      panel.querySelector(".panel-title").textContent = title;
      panel.querySelector(".panel-copy").textContent = description;

      const actionButton = panel.querySelector(".panel-action");
      if (action) {
        actionButton.hidden = false;
        actionButton.textContent = action.label;
        actionButton.addEventListener("click", action.onClick);
      }
    }

    function renderForm() {
      panel.innerHTML = `
        <div class="panel-form">
          <div class="invite-stamp" aria-hidden="true">
            <span class="stamp-ring"></span>
            <span class="stamp-glyph">${ICONS.player}</span>
          </div>
          <p class="eyebrow">${t("player.eyebrowInvited")}</p>
          <h1 class="panel-title">${t("player.nameTitle")}</h1>
          <p class="panel-copy">${t("player.nameCopy")}</p>

          <form id="join-form" class="join-form" novalidate>
            <label class="field-label" for="player-name">${t("player.nameLabel")}</label>
            <input
              class="text-input"
              id="player-name"
              name="name"
              type="text"
              maxlength="80"
              autocomplete="name"
              autocapitalize="words"
              enterkeyhint="done"
              spellcheck="false"
              placeholder="${t("player.namePlaceholder")}"
              aria-describedby="name-hint form-error"
              required
            />
            <p class="field-hint" id="name-hint">${t("player.nameHint")}</p>
            <p class="form-error" id="form-error" role="alert" hidden></p>

            <button class="btn btn-primary btn-wide" id="join-submit" type="submit">
              <span id="join-submit-label">${t("player.join")}</span>
              <span class="btn-arrow" aria-hidden="true">${ICONS.arrow}</span>
            </button>
          </form>

          <div class="panel-meta">
            <span class="panel-meta-session">
              ${t("common.session")}&nbsp;<code id="form-session"></code>
            </span>
            <span>${t("player.storedForSession")}</span>
          </div>
        </div>
      `;

      const form = document.getElementById("join-form");
      const input = document.getElementById("player-name");
      const submit = document.getElementById("join-submit");
      const submitLabel = document.getElementById("join-submit-label");
      const formError = document.getElementById("form-error");
      const sessionCode = document.getElementById("form-session");

      sessionCode.textContent = shortSessionId(sessionId);
      sessionCode.title = sessionId;

      if (preservedDraft?.playerName) {
        input.value = preservedDraft.playerName;
        preservedDraft.playerName = null;
      }

      window.setTimeout(() => input.focus(), 60);

      function setSubmitting(isSubmitting) {
        submit.disabled = isSubmitting;
        input.disabled = isSubmitting;
        submitLabel.textContent = isSubmitting ? t("player.joining") : t("player.join");
        form.setAttribute("aria-busy", isSubmitting ? "true" : "false");
      }

      function showFormError(message) {
        formError.textContent = message;
        formError.hidden = false;
        input.setAttribute("aria-invalid", "true");
      }

      function clearFormError() {
        formError.hidden = true;
        formError.textContent = "";
        input.removeAttribute("aria-invalid");
      }

      input.addEventListener("input", clearFormError);

      form.addEventListener("submit", async (event) => {
        event.preventDefault();
        if (submit.disabled) return;

        clearFormError();
        const name = input.value.trim().split(/\s+/).filter(Boolean).join(" ");

        if (!name) {
          showFormError(t("player.nameRequired"));
          input.focus();
          return;
        }

        if (Array.from(name).length > 80) {
          showFormError(t("player.nameTooLong"));
          input.focus();
          return;
        }

        setSubmitting(true);

        try {
          const playerId = generateUuid();
          const registration = await requestJson("/api/player/register", {
            method: "POST",
            body: JSON.stringify({
              sessionId,
              playerId,
              name,
            }),
          });

          if (disposed) return;

          const saved = {
            sessionId,
            playerId: registration.playerId,
            name: registration.name,
            score: registration.score,
            greeting: registration.greeting,
            message: registration.message,
          };
          saveRegistration(saved);

          try {
            const state = await requestJson(playerStateUrl(saved));
            if (disposed) return;
            if (state.round) {
              goToGame();
              return;
            }
          } catch (error) {
            if (disposed) return;
            if (error.status === 404) {
              showRegistrationClosed(error);
              return;
            }
          }

          renderSuccess(saved, false);
        } catch (error) {
          if (disposed) return;

          if (error.status === 409) {
            const code = error.payload?.code;

            if (code === "duplicatePlayer") {
              showFormError(t("player.duplicatePlayer"));
              setSubmitting(false);
              input.focus();
              return;
            }

            if (code === "sessionFull") {
              renderNotice({
                kicker: t("player.sessionFullKicker"),
                title: t("player.sessionFullTitle"),
                description: t("player.sessionFullCopy"),
                icon: "clock",
                tone: "expired",
                action: { label: t("common.tryAgain"), onClick: init },
              });
              return;
            }

            clearRegistration();
            renderNotice({
              kicker: t("player.inviteMissingKicker"),
              title: t("player.sessionEndedTitle"),
              description: t("player.sessionEndedCopy"),
              icon: "clock",
              tone: "expired",
            });
            return;
          }

          showFormError(errorMessage(error, t("player.registerError")));
          setSubmitting(false);
          input.focus();
        }
      });
    }

    function renderSuccess(registration, restored) {
      panel.innerHTML = `
        <div class="panel-success">
          <div class="success-mark" aria-hidden="true">${ICONS.check}</div>
          <p class="eyebrow">${t("player.registeredEyebrow")}</p>
          <h1 class="panel-title success-title"></h1>
          <p class="panel-copy success-copy"></p>

          <div class="player-ticket">
            <div class="ticket-player">
              <span class="ticket-label">${t("common.player")}</span>
              <span class="ticket-name"></span>
            </div>
            <div class="ticket-score">
              <span class="ticket-label">${t("common.score")}</span>
              <strong class="ticket-value"></strong>
            </div>
            <div class="ticket-id">
              <span class="ticket-label">${t("player.uuid")}</span>
              <code></code>
            </div>
          </div>

          <p class="success-hint">${t("player.keepOpen")}</p>
          <div class="success-session">
            <span id="success-session-id"></span>
            <span>${t("player.onTheList")}</span>
          </div>

          <div class="player-lobby-actions">
            <button class="btn btn-primary btn-wide" id="start-session-player" type="button">
              <span id="start-session-player-label">${t("player.startSession")}</span>
              <span class="btn-arrow" aria-hidden="true">${ICONS.arrow}</span>
            </button>
            <button class="btn btn-secondary btn-wide" id="leave-session-player" type="button">
              ${t("player.leaveSession")}
            </button>
            <p class="success-hint player-start-status" id="start-session-status"></p>
          </div>
        </div>
      `;

      panel.querySelector(".success-title").textContent = t("player.welcome", {
        name: registration.name,
      });
      panel.querySelector(".success-copy").textContent = t(
        restored ? "player.registeredRestoredCopy" : "player.registeredCopy",
      );
      panel.querySelector(".ticket-name").textContent = registration.name;
      panel.querySelector(".ticket-value").textContent = String(registration.score ?? 0);
      panel.querySelector(".ticket-id code").textContent = registration.playerId;
      panel.querySelector("#success-session-id").textContent = t("player.sessionShort", {
        id: shortSessionId(registration.sessionId),
      });

      const startButton = panel.querySelector("#start-session-player");
      const startLabel = panel.querySelector("#start-session-player-label");
      startButton.addEventListener("click", () =>
        startLobbySession(registration, startButton, startLabel),
      );
      panel
        .querySelector("#leave-session-player")
        .addEventListener("click", () => leaveLobby(registration));

      startStatusPolling(registration);
    }

    async function init() {
      stopStatusPolling();

      if (!sessionId) {
        renderNotice({
          kicker: t("player.inviteMissingKicker"),
          title: t("player.inviteMissingTitle"),
          description: t("player.inviteMissingCopy"),
          icon: "unplug",
          tone: "muted",
        });
        return;
      }

      if (!isUuid(sessionId)) {
        renderNotice({
          kicker: t("player.inviteMissingKicker"),
          title: t("player.invalidTitle"),
          description: t("player.invalidCopy"),
          icon: "unplug",
          tone: "muted",
        });
        return;
      }

      const saved = loadRegistration(sessionId);
      renderLoading();

      try {
        if (saved) {
          const state = await requestJson(playerStateUrl(saved));
          if (disposed) return;
          if (state.round) {
            goToGame();
            return;
          }
        } else {
          await requestJson(sessionStatusUrl());
          if (disposed) return;
        }

        if (saved) {
          renderSuccess(saved, true);
        } else {
          renderForm();
        }
      } catch (error) {
        if (disposed) return;

        if (error.status === 404) {
          showRegistrationClosed(error);
          return;
        }

        if (saved) {
          // The registration already succeeded; a network hiccup should not
          // hide the confirmation.
          renderSuccess(saved, true);
          return;
        }

        renderNotice({
          kicker: t("player.inviteMissingKicker"),
          title: t("player.unreachableTitle"),
          description: t("player.unreachableCopy"),
          icon: "unplug",
          tone: "muted",
          action: { label: t("common.tryAgain"), onClick: init },
        });
      }
    }

    init();
  }

  function gameShellMarkup() {
    return `
      <div class="game-page">
        <header class="game-topbar">
          <div class="game-brand" aria-label="${t("brand.sessionControl")}">
            <span class="game-brand-mark" aria-hidden="true">R</span>
            <span class="game-brand-name">Romme</span>
            <span class="game-round-chip" id="game-round-chip"></span>
          </div>
          <div class="game-topbar-actions">
            <span class="game-session-chip" id="game-session-chip"></span>
            <button class="leave-session-button" id="leave-session" type="button">${t("player.leaveSession")}</button>
            ${languageSwitchMarkup()}
          </div>
        </header>

        <main class="game-layout" id="main">
          <aside class="player-rail" id="player-rail" aria-label="${t("game.playersAria")}"></aside>

          <section class="table-area" id="table-area" aria-label="${t("game.tableAria")}">
            <div class="table-watermark" aria-hidden="true">Romme</div>
            <div class="table-hint" id="table-hint" hidden></div>
            <div class="table-sets" id="table-sets"></div>
            <div class="round-summary" id="round-summary" role="status" hidden>
              <span class="round-summary-icon" id="round-summary-icon" aria-hidden="true"></span>
              <p class="round-summary-kicker" id="round-summary-kicker"></p>
              <h2 id="round-summary-title"></h2>
              <p class="round-summary-copy" id="round-summary-copy"></p>
              <div class="game-final-scores" id="round-summary-scores" hidden></div>
              <div class="next-round-block" id="next-round-block" hidden>
                <button class="btn btn-primary btn-wide" id="start-next-round" type="button">
                  <span id="start-next-round-label">Start next round</span>
                </button>
                <p class="next-round-status" id="next-round-status"></p>
              </div>
            </div>
          </section>

          <aside class="action-rail" aria-label="${t("game.actionsAria")}">
            <div class="action-bottom">
              <div class="pool-pill" title="${t("game.pool")}">
                <span class="pool-icon" aria-hidden="true">${ICONS.tileStack}</span>
                <span class="pool-copy"><span>${t("game.pool")}</span><strong id="pool-count">–</strong></span>
              </div>
              <button class="draw-button" id="draw-tile" type="button" aria-label="${t("game.restoreTurn")}" title="${t("game.restoreTurn")}" hidden>${ICONS.restore}</button>
              <button class="turn-check" id="turn-check" type="button" aria-label="${t("game.finishTurn")}" hidden>${ICONS.check}</button>
            </div>
          </aside>

          <section class="rack-area" id="rack-area">
            <div class="sort-rail">
              <button class="sort-button" id="sort-runs" type="button" aria-label="${t("game.sortRuns")}" title="${t("game.sortRuns")}">
                <span class="sort-digits" aria-hidden="true">789</span>
                <span class="sort-label">${t("game.sortRunsShort")}</span>
              </button>
              <button class="sort-button" id="sort-groups" type="button" aria-label="${t("game.sortGroups")}" title="${t("game.sortGroups")}">
                <span class="sort-digits" aria-hidden="true">777</span>
                <span class="sort-label">${t("game.sortGroupsShort")}</span>
              </button>
            </div>
            <div class="rack" id="rack" role="group" aria-label="${t("game.rackAria")}"></div>
          </section>

          <div class="game-overlay" id="game-overlay" hidden>
            <div class="game-overlay-card" role="status">
              <span class="game-overlay-icon" id="game-overlay-icon" aria-hidden="true"></span>
              <p class="game-overlay-kicker" id="game-overlay-kicker"></p>
              <h2 id="game-overlay-title"></h2>
              <p class="game-overlay-copy" id="game-overlay-copy"></p>
              <div class="game-final-scores" id="game-final-scores" hidden></div>
              <button class="btn btn-primary game-overlay-start" id="overlay-start-round" type="button" hidden>
                <span id="overlay-start-round-label">${t("player.startSession")}</span>
              </button>
              <p class="game-overlay-status" id="overlay-start-round-status" hidden></p>
              <button class="btn btn-primary game-overlay-start" id="overlay-join-round" type="button" hidden>
                ${t("game.joinRoundButton")}
              </button>
              <p class="game-overlay-status" id="overlay-join-round-status" hidden></p>
            </div>
          </div>
        </main>
      </div>
    `;
  }

  function renderGameNotice({ kicker, title, description, icon = "unplug", action }) {
    document.title = t("meta.gameTitle");
    app.innerHTML = `
      <div class="game-page game-page--notice">
        <header class="game-topbar">
          <div class="game-brand" aria-label="${t("brand.sessionControl")}">
            <span class="game-brand-mark" aria-hidden="true">R</span>
            <span class="game-brand-name">Romme</span>
          </div>
          <div class="game-topbar-actions">${languageSwitchMarkup()}</div>
        </header>

        <main class="game-notice-main">
          <section class="game-notice-card">
            <span class="game-notice-icon" id="game-notice-icon" aria-hidden="true"></span>
            <p class="eyebrow" id="game-notice-kicker"></p>
            <h1 id="game-notice-title"></h1>
            <p class="game-notice-copy" id="game-notice-copy"></p>
            <button class="btn btn-secondary" id="game-notice-action" type="button" hidden></button>
          </section>
        </main>
      </div>
    `;
    bindLanguageSwitch();

    document.getElementById("game-notice-icon").innerHTML = ICONS[icon] || ICONS.unplug;
    document.getElementById("game-notice-kicker").textContent = kicker;
    document.getElementById("game-notice-title").textContent = title;
    document.getElementById("game-notice-copy").textContent = description;

    const actionButton = document.getElementById("game-notice-action");
    if (action) {
      actionButton.hidden = false;
      actionButton.textContent = action.label;
      actionButton.addEventListener("click", action.onClick);
    }
  }

  function mountGame() {
    const sessionId = new URLSearchParams(window.location.search).get("session");
    const saved = sessionId && isUuid(sessionId) ? loadRegistration(sessionId) : null;

    if (!sessionId || !isUuid(sessionId)) {
      renderGameNotice({
        kicker: t("player.inviteMissingKicker"),
        title: t("player.invalidTitle"),
        description: t("player.invalidCopy"),
        icon: "unplug",
      });
      return;
    }

    if (!saved) {
      window.location.replace(
        `/player/register?session=${encodeURIComponent(sessionId)}`,
      );
      return;
    }

    document.title = t("meta.gameTitle");
    document.body.dataset.page = "game";
    app.innerHTML = gameShellMarkup();
    bindLanguageSwitch();

    const refs = {
      playerRail: document.getElementById("player-rail"),
      tableArea: document.getElementById("table-area"),
      tableSets: document.getElementById("table-sets"),
      tableHint: document.getElementById("table-hint"),
      roundSummary: document.getElementById("round-summary"),
      roundSummaryIcon: document.getElementById("round-summary-icon"),
      roundSummaryKicker: document.getElementById("round-summary-kicker"),
      roundSummaryTitle: document.getElementById("round-summary-title"),
      roundSummaryCopy: document.getElementById("round-summary-copy"),
      roundSummaryScores: document.getElementById("round-summary-scores"),
      nextRoundBlock: document.getElementById("next-round-block"),
      startNextRound: document.getElementById("start-next-round"),
      startNextRoundLabel: document.getElementById("start-next-round-label"),
      nextRoundStatus: document.getElementById("next-round-status"),
      rack: document.getElementById("rack"),
      rackArea: document.getElementById("rack-area"),
      gameRoundChip: document.getElementById("game-round-chip"),
      gameSessionChip: document.getElementById("game-session-chip"),
      leaveSession: document.getElementById("leave-session"),
      poolCount: document.getElementById("pool-count"),
      sortRuns: document.getElementById("sort-runs"),
      sortGroups: document.getElementById("sort-groups"),
      drawButton: document.getElementById("draw-tile"),
      turnCheck: document.getElementById("turn-check"),
      overlay: document.getElementById("game-overlay"),
      overlayIcon: document.getElementById("game-overlay-icon"),
      overlayKicker: document.getElementById("game-overlay-kicker"),
      overlayTitle: document.getElementById("game-overlay-title"),
      overlayCopy: document.getElementById("game-overlay-copy"),
      overlayScores: document.getElementById("game-final-scores"),
      overlayStartRound: document.getElementById("overlay-start-round"),
      overlayStartRoundLabel: document.getElementById("overlay-start-round-label"),
      overlayStartRoundStatus: document.getElementById("overlay-start-round-status"),
      overlayJoinRound: document.getElementById("overlay-join-round"),
      overlayJoinRoundStatus: document.getElementById("overlay-join-round-status"),
    };

    let disposed = false;
    let data = null;
    let rack = [];
    let rackOrder = loadRackOrder(sessionId, saved.playerId);
    let pollTimer = null;
    let clockTimer = null;
    let requestInFlight = false;
    let turnBase = 0;
    let turnRemainingBase = null;
    let turnTimeoutSeconds = 0;
    let turnTimeoutRefreshSent = false;
    let turnSyncedAt = performance.now();
    let currentTurnPlayerName = "";
    let dragCandidate = null;
    let activeDropTarget = null;
    let selectedTileId = null;
    let isDragging = false;
    let isSaving = false;
    let isChecking = false;
    let stateRevision = 0;
    let lastTableLayoutSignature = null;
    let lastTurnFlashKey = null;
    let turnFlashTimer = null;

    function stopPolling() {
      if (pollTimer !== null) {
        window.clearInterval(pollTimer);
        pollTimer = null;
      }
    }

    function stopClock() {
      if (clockTimer !== null) {
        window.clearInterval(clockTimer);
        clockTimer = null;
      }
    }

    teardown = () => {
      disposed = true;
      stopPolling();
      stopClock();
      cleanupDrag();
      selectedTileId = null;
      window.clearTimeout(turnFlashTimer);
      document.body.style.removeProperty("--game-toast-bottom");
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("resize", onResize);
      if (refs.rack) {
        refs.rack.removeEventListener("pointerdown", onTilePointerDown);
      }
      if (refs.tableSets) {
        refs.tableSets.removeEventListener("pointerdown", onTilePointerDown);
      }
      if (refs.tableArea) {
        refs.tableArea.removeEventListener("click", onTableAreaClick);
      }
    };

    function renderFinalScores(container, scores) {
      container.replaceChildren();
      container.hidden = !scores?.length;
      if (!scores?.length) return;

      container.append(
        ...scores.map((entry) => {
          const row = document.createElement("div");
          row.className = "game-final-score";
          if (entry.isWinner) row.classList.add("is-winner");
          const name = document.createElement("span");
          name.textContent = entry.name;
          const value = document.createElement("strong");
          value.textContent = formatScore(entry.score);
          row.append(name, value);
          return row;
        }),
      );
    }

    function showGameOverlay({
      kicker,
      title,
      copy,
      icon,
      loading = false,
      scores = null,
    }) {
      refs.overlay.hidden = false;
      refs.overlay.classList.toggle("is-loading", loading);
      refs.overlayIcon.innerHTML = icon || "";
      refs.overlayKicker.textContent = kicker;
      refs.overlayTitle.textContent = title;
      refs.overlayCopy.textContent = copy;
      refs.overlayStartRound.hidden = true;
      refs.overlayStartRoundStatus.hidden = true;
      refs.overlayJoinRound.hidden = true;
      refs.overlayJoinRoundStatus.hidden = true;
      renderFinalScores(refs.overlayScores, scores);
    }

    function hideGameOverlay() {
      refs.overlay.hidden = true;
      refs.overlay.classList.remove("is-loading");
      refs.overlayScores.replaceChildren();
      refs.overlayScores.hidden = true;
      refs.overlayStartRound.hidden = true;
      refs.overlayStartRoundStatus.hidden = true;
      refs.overlayJoinRound.hidden = true;
      refs.overlayJoinRoundStatus.hidden = true;
    }

    function showRoundSummary({ title, copy, scores }) {
      refs.roundSummary.hidden = false;
      refs.roundSummaryIcon.innerHTML = ICONS.trophy;
      refs.roundSummaryKicker.textContent = t("game.roundCompleteKicker");
      refs.roundSummaryTitle.textContent = title;
      refs.roundSummaryCopy.textContent = copy;
      renderFinalScores(refs.roundSummaryScores, scores);
    }

    function hideRoundSummary() {
      refs.roundSummary.hidden = true;
      refs.roundSummaryScores.replaceChildren();
      refs.roundSummaryScores.hidden = true;
      refs.nextRoundBlock.hidden = true;
    }

    function updateClockText() {
      if (!data?.round) return;
      const clock = refs.playerRail.querySelector(
        ".player-card.is-current .turn-clock",
      );
      if (!clock) return;

      if (turnTimeoutSeconds > 0 && turnRemainingBase !== null) {
        const elapsed = Math.floor((performance.now() - turnSyncedAt) / 1000);
        const remaining = Math.max(0, turnRemainingBase - elapsed);
        clock.hidden = false;
        clock.textContent = String(remaining);
        clock.classList.toggle("is-warning", remaining <= 10);
        clock.setAttribute(
          "aria-label",
          t("game.turnCountdownAria", {
            name: currentTurnPlayerName,
            seconds: remaining,
          }),
        );
        if (remaining === 0 && !turnTimeoutRefreshSent && !data.round.finished) {
          turnTimeoutRefreshSent = true;
          refresh({ quiet: true });
        }
        return;
      }

      clock.hidden = true;
      clock.classList.remove("is-warning");
    }

    function syncTurnClock(round) {
      turnBase = round?.turnElapsedSeconds ?? 0;
      turnTimeoutSeconds = round?.turnTimeoutSeconds ?? 0;
      turnRemainingBase =
        typeof round?.turnRemainingSeconds === "number"
          ? round.turnRemainingSeconds
          : null;
      turnTimeoutRefreshSent = false;
      turnSyncedAt = performance.now();
      currentTurnPlayerName = round?.currentPlayerName ?? "";
      updateClockText();
    }

    function applyState(next) {
      data = next;
      if (data?.round) {
        rack = applyRackOrder(data.round.rack ?? [], rackOrder);
      } else {
        rack = [];
      }
      if (
        selectedTileId &&
        (!data?.round ||
          data.round.finished ||
          !data.round.isCurrentPlayer ||
          !findTileById(selectedTileId))
      ) {
        selectedTileId = null;
      }
    }

    function renderPlayerRail() {
      const players = Array.isArray(data?.players) ? data.players : [];
      const self = players.find((player) => player.isSelf);
      const ordered = [
        ...players.filter((player) => !player.isSelf),
        ...(self ? [self] : []),
      ];

      const cards = ordered.map((player, index) => {
        const card = document.createElement("div");
        card.className = "player-card";
        if (player.isSelf) card.classList.add("is-self");
        if (player.isCurrentTurn) {
          card.classList.add("is-current");
          if ((data?.round?.turnTimeoutSeconds ?? 0) === 0) {
            card.classList.add("is-flashing");
          }
        }

        const avatarWrap = document.createElement("div");
        avatarWrap.className = "player-avatar-wrap";

        const avatar = document.createElement("span");
        avatar.className = `game-avatar avatar-tone-${index % 5}`;
        avatar.setAttribute("aria-hidden", "true");
        avatar.textContent = gameInitials(player.name);
        avatarWrap.appendChild(avatar);

        if (player.isCurrentTurn) {
          const clock = document.createElement("span");
          clock.className = "turn-clock";
          clock.hidden = (data?.round?.turnTimeoutSeconds ?? 0) === 0;
          clock.textContent =
            typeof data?.round?.turnRemainingSeconds === "number"
              ? String(data.round.turnRemainingSeconds)
              : "";
          avatarWrap.appendChild(clock);
        }

        const namePill = document.createElement("span");
        namePill.className = "player-name-pill";
        namePill.title = player.name;

        const name = document.createElement("span");
        name.className = "player-name-text";
        name.textContent = player.name;
        namePill.appendChild(name);

        const hand = document.createElement("span");
        hand.className = "player-hand";
        const handIcon = document.createElement("span");
        handIcon.className = "player-hand-icon";
        handIcon.innerHTML = ICONS.tileStack;
        const handCount = document.createElement("span");
        handCount.textContent = String(player.tileCount);
        hand.append(handIcon, handCount);
        namePill.appendChild(hand);

        const score = document.createElement("span");
        score.className = "player-score";
        score.textContent = formatScore(player.score);
        score.setAttribute(
          "aria-label",
          t("game.playerScoreAria", {
            name: player.name,
            score: player.score,
          }),
        );
        card.append(avatarWrap, namePill, score);

        if (player.isWinner) {
          card.classList.add("is-winner");
          const winnerBadge = document.createElement("span");
          winnerBadge.className = "player-winner-badge";
          winnerBadge.textContent = t("game.winnerBadge");
          card.appendChild(winnerBadge);
        }
        if (player.isSelf) {
          const badge = document.createElement("span");
          badge.className = "player-self-badge";
          badge.textContent = t("game.you");
          card.appendChild(badge);
        }

        return card;
      });

      refs.playerRail.replaceChildren(...cards);
      updateClockText();
    }

    function tableLocation(table, tileId) {
      for (let setIndex = 0; setIndex < table.length; setIndex += 1) {
        const tileIndex = table[setIndex].findIndex((tile) => tile.id === tileId);
        if (tileIndex !== -1) {
          return { setIndex, tileIndex };
        }
      }
      return null;
    }

    function baseRackTileWidth() {
      const width = window.innerWidth;
      if (width <= 720) {
        return Math.min(44, Math.max(34, width * 0.105));
      }
      if (window.innerHeight <= 700) {
        return Math.min(48, Math.max(34, width * 0.036));
      }
      return Math.min(58, Math.max(38, width * 0.0425));
    }

    const RACK_COLUMNS = 7;

    function rackColumns(count) {
      return Math.max(RACK_COLUMNS, Math.ceil(count / 2));
    }

    function splitRackRows(tiles, columns) {
      return [tiles.slice(0, columns), tiles.slice(columns)];
    }

    function computeRackTileWidth(columns) {
      const baseWidth = baseRackTileWidth();
      const areaStyle = getComputedStyle(refs.rackArea);
      const rackStyle = getComputedStyle(refs.rack);
      const sortRail = refs.rackArea.querySelector(".sort-rail");
      const sortWidth = sortRail ? sortRail.getBoundingClientRect().width : 0;
      const groupGap = parseFloat(areaStyle.columnGap) || 10;
      const availableWidth = Math.max(
        80,
        refs.rackArea.clientWidth -
          parseFloat(areaStyle.paddingLeft) -
          parseFloat(areaStyle.paddingRight) -
          sortWidth -
          groupGap -
          parseFloat(rackStyle.paddingLeft) -
          parseFloat(rackStyle.paddingRight) -
          2,
      );
      const gap = Math.max(2, baseWidth * 0.08);
      const width = Math.min(
        baseWidth,
        (availableWidth - (columns - 1) * gap) / columns,
      );

      return {
        width: Math.max(8, width),
        gap,
      };
    }

    function computeTableLayout(sets, baseWidth) {
      const style = getComputedStyle(refs.tableArea);
      const availableWidth = Math.max(
        80,
        refs.tableArea.clientWidth -
          parseFloat(style.paddingLeft) -
          parseFloat(style.paddingRight),
      );
      const availableHeight = Math.max(
        80,
        refs.tableArea.clientHeight -
          parseFloat(style.paddingTop) -
          parseFloat(style.paddingBottom),
      );
      const tileAspect = 1 / 0.71;
      const gapProfiles = [
        { inner: 0.06, set: 0.6, row: 0.4 },
        { inner: 0.045, set: 0.45, row: 0.32 },
        { inner: 0.03, set: 0.32, row: 0.26 },
      ];

      function attempt(scale, gaps) {
        const tileWidth = baseWidth * scale;
        const tileHeight = tileWidth * tileAspect;
        const innerGap = Math.max(1, tileWidth * gaps.inner);
        const setGap = Math.max(7, tileWidth * gaps.set);
        const rowGap = Math.max(6, tileWidth * gaps.row);
        const widths = sets.map(
          (set) =>
            set.length * tileWidth + Math.max(0, set.length - 1) * innerGap,
        );

        if (widths.some((width) => width > availableWidth + 0.5)) {
          return null;
        }

        const lines = [];
        let currentLine = [];
        let currentWidth = 0;

        for (let index = 0; index < widths.length; index += 1) {
          const width = widths[index];
          const extra = currentLine.length > 0 ? setGap : 0;
          if (
            currentLine.length > 0 &&
            currentWidth + extra + width > availableWidth + 0.5
          ) {
            lines.push(currentLine);
            currentLine = [index];
            currentWidth = width;
          } else {
            currentLine.push(index);
            currentWidth += extra + width;
          }
        }
        if (currentLine.length > 0) {
          lines.push(currentLine);
        }

        const height =
          lines.length * tileHeight + Math.max(0, lines.length - 1) * rowGap;
        if (height > availableHeight + 0.5) {
          return null;
        }

        return {
          tileWidth,
          innerGap,
          setGap,
          rowGap,
          lines,
        };
      }

      // Try full size with progressively tighter arrangements first. Only
      // shrink the tiles when no arrangement fits at their natural size.
      for (const gaps of gapProfiles) {
        const layout = attempt(1, gaps);
        if (layout) {
          return layout;
        }
      }

      const compactGaps = gapProfiles[gapProfiles.length - 1];
      let best = null;
      let low = 0.12;
      let high = 1;

      for (let step = 0; step < 26; step += 1) {
        const middle = (low + high) / 2;
        const layout = attempt(middle, compactGaps);
        if (layout) {
          best = layout;
          low = middle;
        } else {
          high = middle;
        }
      }

      if (best) {
        return best;
      }

      const smallest = baseWidth * 0.12;
      return {
        tileWidth: smallest,
        innerGap: 1,
        setGap: 7,
        rowGap: 6,
        lines: sets.map((_, index) => [index]),
      };
    }

    function renderTable() {
      const sets = data?.round?.table ?? [];
      const baseWidth = baseRackTileWidth();
      const layoutSignature = JSON.stringify({
        sets: sets.map((set) => set.map((tile) => tile.id)),
        width: refs.tableArea.clientWidth,
        height: refs.tableArea.clientHeight,
        baseWidth,
      });

      if (layoutSignature === lastTableLayoutSignature) {
        return;
      }
      lastTableLayoutSignature = layoutSignature;

      refs.tableSets.replaceChildren();

      if (sets.length === 0) {
        refs.tableSets.style.removeProperty("--table-tile-w");
        refs.tableSets.style.removeProperty("--table-inner-gap");
        refs.tableSets.style.removeProperty("--table-set-gap");
        refs.tableSets.style.removeProperty("--table-row-gap");
        return;
      }

      const layout = computeTableLayout(sets, baseWidth);
      refs.tableSets.style.setProperty("--table-tile-w", `${layout.tileWidth}px`);
      refs.tableSets.style.setProperty("--table-inner-gap", `${layout.innerGap}px`);
      refs.tableSets.style.setProperty("--table-set-gap", `${layout.setGap}px`);
      refs.tableSets.style.setProperty("--table-row-gap", `${layout.rowGap}px`);

      const lineElements = layout.lines.map((setIndexes) => {
        const line = document.createElement("div");
        line.className = "table-line";

        for (const setIndex of setIndexes) {
          const setElement = document.createElement("div");
          setElement.className = "table-set";
          setElement.dataset.setIndex = String(setIndex);
          setElement.setAttribute("role", "list");
          setElement.append(
            ...sets[setIndex].map((tile) => createTileElement(tile)),
          );
          line.appendChild(setElement);
        }

        return line;
      });

      refs.tableSets.replaceChildren(...lineElements);
    }

    function renderRack() {
      const columns = rackColumns(rack.length);
      const [topTiles, bottomTiles] = splitRackRows(rack, columns);
      const sizing = computeRackTileWidth(columns);
      refs.rack.style.setProperty("--rack-columns", `${columns}`);
      refs.rack.style.setProperty("--rack-tile-w", `${sizing.width}px`);
      refs.rack.style.setProperty("--rack-tile-gap", `${sizing.gap}px`);

      const rows = [topTiles, bottomTiles].map((tiles) => {
        const row = document.createElement("div");
        row.className = "rack-row";
        row.setAttribute("role", "list");
        row.append(...tiles.map((tile) => createTileElement(tile)));
        return row;
      });
      refs.rack.replaceChildren(...rows);

      const round = data?.round;
      const hasRack = Boolean(round);
      const canSort =
        hasRack &&
        !round.finished &&
        !isSaving &&
        !isChecking &&
        !isDragging;
      refs.sortRuns.disabled = !canSort || rack.length === 0;
      refs.sortGroups.disabled = !canSort || rack.length === 0;
    }

    function applyWrongOrderMarks() {
      const wrong = new Set(data?.round?.wrongOrderTileIds ?? []);
      document.querySelectorAll(".game-tile").forEach((tile) => {
        tile.classList.toggle("is-wrong-order", wrong.has(tile.dataset.tileId));
      });
    }

    function applySelectionMark() {
      document.querySelectorAll(".game-tile").forEach((tile) => {
        const isSelected = Boolean(
          selectedTileId && tile.dataset.tileId === selectedTileId,
        );
        tile.classList.toggle("is-selected", isSelected);
        if (isSelected) {
          tile.setAttribute("aria-pressed", "true");
        } else {
          tile.removeAttribute("aria-pressed");
        }
      });
    }

    function clearSelection() {
      if (!selectedTileId) return;
      selectedTileId = null;
      applySelectionMark();
    }

    function flashTurnStart() {
      const round = data?.round;
      if (!round || round.finished || !round.isCurrentPlayer) return;

      const key = `${round.number}:${round.turnStartedAt}`;
      if (key === lastTurnFlashKey) return;
      lastTurnFlashKey = key;

      window.clearTimeout(turnFlashTimer);
      const tableTiles = refs.tableSets.querySelectorAll(".game-tile");
      tableTiles.forEach((tile) => tile.classList.remove("is-turn-start"));
      // Restart the animation when a new turn begins.
      void refs.tableSets.offsetWidth;
      tableTiles.forEach((tile) => tile.classList.add("is-turn-start"));
      turnFlashTimer = window.setTimeout(() => {
        refs.tableSets
          .querySelectorAll(".game-tile.is-turn-start")
          .forEach((tile) => tile.classList.remove("is-turn-start"));
        turnFlashTimer = null;
      }, 1000);
    }

    function renderTableHint() {
      const round = data?.round;
      const show =
        Boolean(round) &&
        round.isCurrentPlayer &&
        round.initialMeldRequired;
      refs.tableHint.hidden = !show;
      refs.tableHint.textContent = show ? t("game.initialMeldHint") : "";
    }

    function updateCheckButton() {
      const round = data?.round;
      const show = Boolean(round && round.isCurrentPlayer);
      refs.turnCheck.hidden = !show;
      refs.turnCheck.disabled = isChecking || isSaving || isDragging;
      refs.turnCheck.classList.toggle("is-busy", isChecking);
      refs.turnCheck.setAttribute("aria-busy", isChecking ? "true" : "false");

      refs.drawButton.hidden = !show;
      refs.drawButton.disabled =
        !show ||
        isChecking ||
        isSaving ||
        isDragging;
      refs.drawButton.setAttribute(
        "aria-busy",
        isSaving ? "true" : "false",
      );
    }

    function canMoveTiles() {
      return Boolean(
        data?.round &&
          data.round.isCurrentPlayer &&
          !isSaving &&
          !isChecking &&
          !isDragging,
      );
    }

    function findTileById(tileId) {
      const rackTile = rack.find((tile) => tile.id === tileId);
      if (rackTile) {
        return { kind: "rack", tile: rackTile };
      }

      const table = data?.round?.table ?? [];
      const location = tableLocation(table, tileId);
      if (location) {
        return {
          kind: "table",
          tile: table[location.setIndex][location.tileIndex],
        };
      }

      return null;
    }

    function clearDropPreview() {
      refs.tableSets
        .querySelectorAll(".is-drop-before, .is-drop-after, .is-drop-zone")
        .forEach((element) => {
          element.classList.remove(
            "is-drop-before",
            "is-drop-after",
            "is-drop-zone",
          );
        });
      refs.rack
        .querySelectorAll(".is-drop-before, .is-drop-after")
        .forEach((element) => {
          element.classList.remove("is-drop-before", "is-drop-after");
        });
      refs.tableArea.classList.remove("is-drop-zone");
      refs.rackArea.classList.remove("is-drop-zone");
      activeDropTarget = null;
    }

    function nearestTableTile(x, y) {
      let nearest = null;
      let nearestDistance = Infinity;

      refs.tableSets
        .querySelectorAll(".table-set .game-tile")
        .forEach((tileElement) => {
          const rect = tileElement.getBoundingClientRect();
          const dx = Math.max(rect.left - x, 0, x - rect.right);
          const dy = Math.max(rect.top - y, 0, y - rect.bottom);
          const distance = Math.hypot(dx, dy);
          const threshold = Math.max(16, rect.width * 0.8);

          if (distance <= threshold && distance < nearestDistance) {
            nearestDistance = distance;
            nearest = {
              kind: "table-tile",
              tileId: tileElement.dataset.tileId,
              side:
                x < rect.left + rect.width / 2 ? "before" : "after",
              element: tileElement,
            };
          }
        });

      return nearest;
    }

    function findDropTarget(x, y) {
      const elements = document.elementsFromPoint(x, y);

      const tableTile = elements.find(
        (element) =>
          element.classList?.contains("game-tile") &&
          element.closest(".table-set"),
      );
      if (tableTile) {
        const setElement = tableTile.closest(".table-set");
        const rect = tableTile.getBoundingClientRect();
        return {
          kind: "table-tile",
          setId: Number(setElement.dataset.setIndex),
          tileId: tableTile.dataset.tileId,
          side: x < rect.left + rect.width / 2 ? "before" : "after",
          element: tableTile,
        };
      }

      const tableSet = elements.find((element) =>
        element.classList?.contains("table-set"),
      );
      if (tableSet) {
        const tiles = [...tableSet.querySelectorAll(".game-tile")];
        let nearest = null;
        let nearestDistance = Infinity;
        tiles.forEach((tileElement) => {
          const rect = tileElement.getBoundingClientRect();
          const distance = Math.abs(x - (rect.left + rect.width / 2));
          if (distance < nearestDistance) {
            nearestDistance = distance;
            nearest = { element: tileElement, rect };
          }
        });
        if (nearest) {
          return {
            kind: "table-tile",
            tileId: nearest.element.dataset.tileId,
            side:
              x < nearest.rect.left + nearest.rect.width / 2
                ? "before"
                : "after",
            element: nearest.element,
          };
        }
      }

      const rackTile = elements.find(
        (element) =>
          element.classList?.contains("game-tile") &&
          element.closest("#rack"),
      );
      if (rackTile) {
        const rect = rackTile.getBoundingClientRect();
        return {
          kind: "rack-tile",
          tileId: rackTile.dataset.tileId,
          side: x < rect.left + rect.width / 2 ? "before" : "after",
          element: rackTile,
        };
      }

      if (elements.some((element) => element.closest?.("#rack-area"))) {
        return { kind: "rack" };
      }

      if (elements.some((element) => element.closest?.(".table-area"))) {
        return nearestTableTile(x, y) ?? { kind: "table-empty" };
      }

      return null;
    }

    function updateDropPreview(x, y) {
      clearDropPreview();
      const target = findDropTarget(x, y);
      activeDropTarget = target;

      if (!target) {
        return null;
      }

      if (target.kind === "table-tile") {
        target.element.classList.add(
          target.side === "before" ? "is-drop-before" : "is-drop-after",
        );
      } else if (target.kind === "table-set") {
        target.element.classList.add("is-drop-zone");
      } else if (target.kind === "table-empty") {
        refs.tableArea.classList.add("is-drop-zone");
      } else if (target.kind === "rack-tile") {
        target.element.classList.add(
          target.side === "before" ? "is-drop-before" : "is-drop-after",
        );
        refs.rackArea.classList.add("is-drop-zone");
      } else if (target.kind === "rack") {
        refs.rackArea.classList.add("is-drop-zone");
      }

      return target;
    }

    function updateDragGhost(clientX, clientY) {
      if (!dragCandidate?.ghost) return;
      dragCandidate.ghost.style.transform = `translate(${
        clientX - dragCandidate.offsetX
      }px, ${clientY - dragCandidate.offsetY}px)`;
    }

    function activateDrag() {
      if (!dragCandidate || isDragging) return;

      clearSelection();
      isDragging = true;
      refs.sortRuns.disabled = true;
      refs.sortGroups.disabled = true;
      document.querySelector(".game-page")?.classList.add("is-dragging");
      dragCandidate.sourceEl.classList.add("is-drag-source");
      dragCandidate.sourceEl.setAttribute("aria-grabbed", "true");

      const rect = dragCandidate.sourceEl.getBoundingClientRect();
      const ghost = dragCandidate.sourceEl.cloneNode(true);
      ghost.classList.add("drag-ghost");
      ghost.classList.remove(
        "is-drag-source",
        "is-drop-before",
        "is-drop-after",
        "is-invalid",
        "is-selected",
      );
      ghost.removeAttribute("aria-grabbed");
      ghost.style.width = `${rect.width}px`;
      ghost.style.height = `${rect.height}px`;
      ghost.style.setProperty("--tile-w", `${rect.width}px`);
      document.body.appendChild(ghost);
      dragCandidate.ghost = ghost;

      updateCheckButton();
      updateDragGhost(dragCandidate.startX, dragCandidate.startY);
    }

    function cleanupDrag() {
      document.removeEventListener("pointermove", onTilePointerMove);
      document.removeEventListener("pointerup", onTilePointerUp);
      document.removeEventListener("pointercancel", onTilePointerCancel);

      if (dragCandidate?.ghost) {
        dragCandidate.ghost.remove();
      }
      if (dragCandidate?.sourceEl) {
        dragCandidate.sourceEl.classList.remove("is-drag-source");
        dragCandidate.sourceEl.removeAttribute("aria-grabbed");
      }

      document.querySelector(".game-page")?.classList.remove("is-dragging");
      clearDropPreview();
      isDragging = false;
      dragCandidate = null;
      const canSort = rack.length > 0 && !isSaving && !isChecking;
      refs.sortRuns.disabled = !canSort;
      refs.sortGroups.disabled = !canSort;
      updateCheckButton();
    }

    function onTilePointerDown(event) {
      if (!canMoveTiles() || dragCandidate) return;
      if (event.pointerType === "mouse" && event.button !== 0) return;

      const target = event.target;
      if (!(target instanceof Element)) return;
      const tileElement = target.closest(".game-tile");
      if (
        !tileElement ||
        !(
          refs.rack.contains(tileElement) ||
          refs.tableSets.contains(tileElement)
        )
      ) {
        return;
      }

      const found = findTileById(tileElement.dataset.tileId);
      if (!found) return;

      const rect = tileElement.getBoundingClientRect();
      dragCandidate = {
        tile: found.tile,
        kind: found.kind,
        sourceEl: tileElement,
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        offsetX: event.clientX - rect.left,
        offsetY: event.clientY - rect.top,
        ghost: null,
      };

      document.addEventListener("pointermove", onTilePointerMove, {
        passive: false,
      });
      document.addEventListener("pointerup", onTilePointerUp);
      document.addEventListener("pointercancel", onTilePointerCancel);
    }

    function onTilePointerMove(event) {
      if (!dragCandidate || event.pointerId !== dragCandidate.pointerId) return;

      const distance = Math.hypot(
        event.clientX - dragCandidate.startX,
        event.clientY - dragCandidate.startY,
      );

      if (!isDragging) {
        if (distance < 6) return;
        activateDrag();
      }

      event.preventDefault();
      updateDragGhost(event.clientX, event.clientY);
      updateDropPreview(event.clientX, event.clientY);
    }

    function handleTileTap(source) {
      if (!canMoveTiles()) return;

      const tileId = source.tile.id;
      if (!selectedTileId) {
        selectedTileId = tileId;
        applySelectionMark();
        return;
      }

      if (selectedTileId === tileId) {
        clearSelection();
        return;
      }

      if (source.kind === "rack") {
        selectedTileId = tileId;
        applySelectionMark();
        return;
      }

      const selectedSource = findTileById(selectedTileId);
      if (!selectedSource) {
        selectedTileId = tileId;
        applySelectionMark();
        return;
      }

      clearSelection();
      applyDrop(selectedSource, {
        kind: "table-tile",
        tileId,
        side: "after",
        element: source.sourceEl,
      });
    }

    function onTableAreaClick(event) {
      if (!selectedTileId || !canMoveTiles()) return;
      const target = event.target;
      if (!(target instanceof Element)) return;
      // Tile taps are handled directly by onTilePointerUp.
      if (target.closest(".game-tile") || target.closest("#round-summary")) {
        return;
      }

      const source = findTileById(selectedTileId);
      if (!source) {
        clearSelection();
        return;
      }

      const tableSet = target.closest(".table-set");
      if (tableSet) {
        const tiles = [...tableSet.querySelectorAll(".game-tile")];
        if (tiles.length > 0) {
          clearSelection();
          applyDrop(source, {
            kind: "table-tile",
            tileId: tiles[0].dataset.tileId,
            side: "after",
            element: tiles[0],
          });
          return;
        }
      }

      clearSelection();
      applyDrop(source, { kind: "table-empty" });
    }

    function onTilePointerUp(event) {
      if (!dragCandidate || event.pointerId !== dragCandidate.pointerId) return;

      const source = dragCandidate;
      const wasDragging = isDragging;
      let target = null;

      if (wasDragging) {
        target = updateDropPreview(event.clientX, event.clientY);
      }

      cleanupDrag();

      if (wasDragging && target) {
        applyDrop(source, target);
      } else if (!wasDragging) {
        handleTileTap(source);
      }
    }

    function onTilePointerCancel() {
      cleanupDrag();
    }

    const TABLE_COLOR_ORDER = { black: 0, red: 1, blue: 2, orange: 3 };

    function fitAsGroup(tiles) {
      if (tiles.length === 0 || tiles.length > 4) {
        return null;
      }

      const naturals = tiles.filter((entry) => entry.kind !== "joker");
      if (naturals.length > 0) {
        const value = naturals[0].value;
        const colors = new Set();
        for (const entry of naturals) {
          if (entry.value !== value || colors.has(entry.color)) {
            return null;
          }
          colors.add(entry.color);
        }
      }

      return [...tiles].sort((left, right) => {
        const leftOrder =
          left.kind === "joker" ? 4 : TABLE_COLOR_ORDER[left.color];
        const rightOrder =
          right.kind === "joker" ? 4 : TABLE_COLOR_ORDER[right.color];
        return leftOrder - rightOrder;
      });
    }

    function fitAsRun(tiles) {
      if (tiles.length === 0 || tiles.length > 13) {
        return null;
      }

      const naturals = tiles
        .filter((entry) => entry.kind !== "joker")
        .sort((left, right) => left.value - right.value);
      const jokers = tiles.filter((entry) => entry.kind === "joker");

      if (naturals.length === 0) {
        return [...tiles];
      }

      const color = naturals[0].color;
      for (let index = 0; index < naturals.length; index += 1) {
        if (naturals[index].color !== color) {
          return null;
        }
        if (index > 0 && naturals[index].value === naturals[index - 1].value) {
          return null;
        }
      }

      const min = naturals[0].value;
      const max = naturals[naturals.length - 1].value;
      const span = max - min + 1;
      if (span > tiles.length) {
        return null;
      }

      const ordered = [];
      let jokerIndex = 0;
      for (let index = 0; index < naturals.length; index += 1) {
        if (index > 0) {
          const gap = naturals[index].value - naturals[index - 1].value - 1;
          for (let step = 0; step < gap; step += 1) {
            if (jokerIndex >= jokers.length) {
              return null;
            }
            ordered.push(jokers[jokerIndex]);
            jokerIndex += 1;
          }
        }
        ordered.push(naturals[index]);
      }

      const remaining = jokers.slice(jokerIndex);
      const appendCount = Math.min(remaining.length, 13 - max);
      const prependCount = remaining.length - appendCount;
      const leading = remaining.slice(0, prependCount);
      const trailing = remaining.slice(prependCount);

      return [...leading, ...ordered, ...trailing];
    }

    function fitAndOrderSet(existingSet, tile) {
      const candidate = [...existingSet, tile];
      return fitAsRun(candidate) ?? fitAsGroup(candidate);
    }

    function splitRunAtTile(ordered, tile) {
      const firstNaturalIndex = ordered.findIndex(
        (entry) => entry.kind !== "joker",
      );
      if (firstNaturalIndex === -1) {
        return null;
      }

      const firstNatural = ordered[firstNaturalIndex];
      if (firstNatural.color !== tile.color) {
        return null;
      }

      const startValue = firstNatural.value - firstNaturalIndex;
      const matchIndex = tile.value - startValue;
      if (matchIndex < 0 || matchIndex >= ordered.length) {
        return null;
      }

      const existingMatch = ordered[matchIndex];
      if (existingMatch.kind !== "joker" && existingMatch.value !== tile.value) {
        return null;
      }

      const left = ordered.slice(0, matchIndex + 1);
      const right = [tile, ...ordered.slice(matchIndex + 1)];
      if (left.length < 3 || right.length < 3) {
        return null;
      }

      const leftRun = fitAsRun(left);
      const rightRun = fitAsRun(right);
      if (!leftRun || !rightRun) {
        return null;
      }

      return [leftRun, rightRun];
    }

    function splitRunWithTile(existingSet, tile) {
      if (tile.kind === "joker" || existingSet.length < 5) {
        return null;
      }

      const ordered = fitAsRun(existingSet);
      if (!ordered) {
        return null;
      }

      // Preserve the existing run order first so leading jokers stay on the left,
      // then fall back to the canonically ordered run (handles out-of-order runs).
      const direct = splitRunAtTile(existingSet, tile);
      if (direct) {
        return direct;
      }

      return splitRunAtTile(ordered, tile);
    }

    function applyTileToSet(newTable, setIndex, tile) {
      const existingSet = newTable[setIndex];
      const orderedSet = fitAndOrderSet(existingSet, tile);
      if (orderedSet) {
        newTable[setIndex] = orderedSet;
        return;
      }
      const splitSets = splitRunWithTile(existingSet, tile);
      if (splitSets) {
        newTable.splice(setIndex, 1, ...splitSets);
        return;
      }
      newTable.push([tile]);
    }

    function applyDrop(source, target) {
      if (!data?.round || isSaving || isChecking) return;

      if (
        source.kind === "table" &&
        (target.kind === "rack" || target.kind === "rack-tile") &&
        !(data.round.retrievableTileIds ?? []).includes(source.tile.id)
      ) {
        showToast(t("game.notRetrievable"), "error");
        return;
      }

      const newTable = data.round.table.map((set) => [...set]);
      const newRack = [...rack];
      let tile = source.tile;

      if (source.kind === "rack") {
        const index = newRack.findIndex((entry) => entry.id === tile.id);
        if (index === -1) return;
        newRack.splice(index, 1);
      } else {
        const location = tableLocation(newTable, tile.id);
        if (!location) return;
        newTable[location.setIndex].splice(location.tileIndex, 1);
        if (newTable[location.setIndex].length === 0) {
          newTable.splice(location.setIndex, 1);
        }
      }

      if (target.kind === "table-tile") {
        const location = tableLocation(newTable, target.tileId);
        if (!location) return;
        applyTileToSet(newTable, location.setIndex, tile);
      } else if (target.kind === "table-set") {
        const location = tableLocation(newTable, target.anchorTileId);
        if (!location) return;
        applyTileToSet(newTable, location.setIndex, tile);
      } else if (target.kind === "table-empty") {
        newTable.push([tile]);
      } else if (target.kind === "rack-tile") {
        const index = newRack.findIndex(
          (entry) => entry.id === target.tileId,
        );
        if (index === -1) return;
        newRack.splice(index + (target.side === "after" ? 1 : 0), 0, tile);
      } else if (target.kind === "rack") {
        newRack.push(tile);
      }

      const tableIds = newTable.map((set) => set.map((entry) => entry.id));
      const rackIds = newRack.map((entry) => entry.id);
      const previousTableIds = data.round.table.map((set) =>
        set.map((entry) => entry.id),
      );
      const previousRackIds = data.round.rack.map((entry) => entry.id);

      if (
        JSON.stringify(tableIds) === JSON.stringify(previousTableIds) &&
        JSON.stringify(rackIds) === JSON.stringify(previousRackIds)
      ) {
        return;
      }

      stateRevision += 1;
      data.round.table = newTable;
      data.round.rack = newRack;
      rack = newRack;
      rackOrder = rack.map((entry) => entry.id);
      saveRackOrder(sessionId, saved.playerId, rack);

      isSaving = true;
      render();
      persistMove(tableIds, rackIds);
    }

    async function persistMove(tableIds, rackIds) {
      try {
        const state = await requestJson("/api/player/move", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
            table: tableIds,
            rack: rackIds,
          }),
        });
        if (disposed) return;
        applyState(state);
        render();
      } catch (error) {
        if (disposed) return;
        isSaving = false;
        showToast(
          t(
            error.payload?.code === "notRetrievable"
              ? "game.notRetrievable"
              : "game.moveRejected",
          ),
          "error",
        );
        await refresh({ quiet: true });
      } finally {
        if (!disposed && refs.turnCheck?.isConnected) {
          isSaving = false;
          render();
        }
      }
    }

    async function leaveSession() {
      if (!data || isSaving || isChecking || isDragging) return;
      if (!window.confirm(t("player.leaveConfirm"))) return;

      try {
        await requestJson("/api/player/leave", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
          }),
        });
      } catch (error) {
        if (error.status !== 404) {
          showToast(t("player.leaveError"), "error");
          return;
        }
      }

      if (disposed) return;
      clearRegistration();
      stopPolling();
      stopClock();
      window.location.assign("/player/register");
    }

    async function startNextRound() {
      if (!data?.nextRound || data.nextRound.agreed) return;
      refs.startNextRound.disabled = true;

      try {
        const state = await requestJson("/api/player/next-round", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
          }),
        });
        if (disposed) return;
        applyState(state);
        render();
      } catch (error) {
        if (disposed) return;
        if (error.status === 404 || error.status === 409) {
          refresh({ quiet: true });
          return;
        }
        showToast(t("game.nextRoundError"), "error");
        updateNextRoundControls();
      }
    }

    async function joinRound() {
      if (!data?.round || data.round.isParticipant) return;
      refs.overlayJoinRound.disabled = true;

      try {
        const state = await requestJson("/api/player/join", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
          }),
        });
        if (disposed) return;
        applyState(state);
        render();
      } catch (error) {
        if (disposed) return;
        if (error.status === 404 || error.status === 409) {
          refresh({ quiet: true });
          return;
        }
        showToast(t("game.joinRoundError"), "error");
        refs.overlayJoinRound.disabled = false;
      }
    }

    async function startRoundFromGame() {
      if (!data || data.round || isSaving || isChecking) return;
      refs.overlayStartRound.disabled = true;

      try {
        const state = await requestJson("/api/player/start", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
          }),
        });
        if (disposed) return;
        applyState(state);
        render();
      } catch (error) {
        if (disposed) return;
        if (error.status === 409) {
          await refresh({ quiet: true });
          return;
        }
        if (error.status === 404) {
          refresh({ quiet: true });
          return;
        }
        showToast(t("player.startError"), "error");
        refs.overlayStartRound.disabled = Boolean(data?.startReady);
      }
    }

    async function checkTurn() {
      if (
        !data?.round?.isCurrentPlayer ||
        isChecking ||
        isSaving ||
        isDragging
      ) {
        return;
      }

      clearSelection();
      stateRevision += 1;
      isChecking = true;
      updateCheckButton();
      refs.sortRuns.disabled = true;
      refs.sortGroups.disabled = true;

      try {
        const result = await requestJson("/api/player/check", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
          }),
        });
        if (disposed) return;

        if (result.valid) {
          applyState(result.state);
          isChecking = false;
          render();
          if (result.state.round?.finished) {
            showToast(
              t("game.roundWinnerToast", {
                name: result.state.round.winnerName ?? "",
              }),
              "success",
            );
          } else if (result.noPlay) {
            showToast(
              t(
                result.drawnTile
                  ? "game.noPlayDrew"
                  : "game.noPlayPoolEmpty",
                {
                  tile: result.drawnTile
                    ? tileLabel(result.drawnTile)
                    : "",
                  name: result.state.round?.currentPlayerName ?? "",
                },
              ),
              "info",
            );
          } else {
            showToast(
              t("game.turnPassed", {
                name: result.state.round?.currentPlayerName ?? "",
              }),
              "success",
            );
          }
          return;
        }

        if (result.reason === "wrongOrder") {
          applyState(result.state);
          isChecking = false;
          render();
          showToast(t("game.checkWrongOrder"), "info");
          return;
        }

        if (result.reason === "wrongOrderPenalty") {
          applyState(result.state);
          isChecking = false;
          render();
          showToast(
            t(
              result.drawnTile
                ? "game.wrongOrderPenaltyDrew"
                : "game.wrongOrderPenaltyPoolEmpty",
              {
                tile: result.drawnTile ? tileLabel(result.drawnTile) : "",
                name: result.state.round?.currentPlayerName ?? "",
              },
            ),
            "error",
          );
          return;
        }

        highlightInvalidTiles(result.invalidTileIds ?? []);
        const reasonKey =
          result.reason === "initialMeld"
            ? "game.checkInitialMeld"
            : result.reason === "initialMeldMixed"
              ? "game.checkInitialMeldMixed"
              : "game.checkInvalidTable";
        showToast(t(reasonKey), "error");

        await new Promise((resolve) => window.setTimeout(resolve, 950));
        if (disposed) return;

        applyState(result.state);
        document
          .querySelectorAll(".game-tile.is-invalid")
          .forEach((tile) => tile.classList.remove("is-invalid"));
        isChecking = false;
        render();
      } catch (error) {
        if (disposed) return;
        isChecking = false;
        updateCheckButton();
        showToast(t("game.checkError"), "error");
        refresh({ quiet: true });
      }
    }

    async function restoreTurn() {
      if (
        !data?.round?.isCurrentPlayer ||
        isChecking ||
        isSaving ||
        isDragging
      ) {
        return;
      }

      clearSelection();
      stateRevision += 1;
      isSaving = true;
      updateCheckButton();

      try {
        const result = await requestJson("/api/player/restore", {
          method: "POST",
          body: JSON.stringify({
            sessionId,
            playerId: saved.playerId,
          }),
        });
        if (disposed) return;

        applyState(result.state);
        document
          .querySelectorAll(".game-tile.is-invalid")
          .forEach((tile) => tile.classList.remove("is-invalid"));
        showToast(t("game.restoredTurn"), "info");
      } catch (error) {
        if (disposed) return;
        isSaving = false;
        showToast(t("game.restoreError"), "error");
        await refresh({ quiet: true });
      } finally {
        if (!disposed) {
          isSaving = false;
          render();
        }
      }
    }

    function highlightInvalidTiles(tileIds) {
      const invalid = new Set(tileIds);
      document.querySelectorAll(".game-tile").forEach((tileElement) => {
        if (invalid.has(tileElement.dataset.tileId)) {
          tileElement.classList.add("is-invalid");
        }
      });
    }

    function updateLobbyStartControl() {
      const button = refs.overlayStartRound;
      const status = refs.overlayStartRoundStatus;
      if (!button || !status) return;

      if (data?.round) {
        button.hidden = true;
        status.hidden = true;
        return;
      }

      const ready = Boolean(data?.startReady);
      const readyCount = Number(data?.readyCount ?? 0);
      const playerCount = Number(data?.playerCount ?? 0);

      button.hidden = false;
      button.disabled = ready;
      refs.overlayStartRoundLabel.textContent = ready
        ? t("player.startWaitingButton")
        : t("player.startSession");
      status.hidden = false;

      if (playerCount < 2) {
        status.textContent = t("player.startNeedsPlayers");
      } else if (ready) {
        status.textContent = t("player.startReadyStatus", {
          count: playerCount,
        });
      } else {
        status.textContent = t("player.startWaitingStatus", {
          ready: readyCount,
          count: playerCount,
        });
      }
    }

    function updateNextRoundControls() {
      const info = data?.nextRound;
      if (!data?.round?.finished || !info) {
        refs.nextRoundBlock.hidden = true;
        return;
      }

      refs.nextRoundBlock.hidden = false;
      refs.startNextRound.disabled = info.agreed;
      refs.startNextRoundLabel.textContent = info.agreed
        ? t("game.nextRoundWaitingButton")
        : t("game.startNextRound");
      if (info.votes < 2) {
        refs.nextRoundStatus.textContent = t(
          info.agreed
            ? "game.nextRoundNeedTwoReadyStatus"
            : "game.nextRoundNeedTwoStatus",
          {
            votes: info.votes,
            count: info.playerCount,
          },
        );
      } else if (!info.agreed && info.secondsRemaining != null && info.secondsRemaining <= 0) {
        refs.nextRoundStatus.textContent = t("game.nextRoundExpiredStatus");
      } else {
        refs.nextRoundStatus.textContent = t(
          info.agreed ? "game.nextRoundReadyStatus" : "game.nextRoundStatus",
          {
            votes: info.votes,
            count: info.playerCount,
            seconds: info.secondsRemaining ?? 0,
          },
        );
      }
    }

    function updateJoinRoundControl() {
      const round = data?.round;
      const show = Boolean(round && !round.finished && !round.isParticipant);
      refs.overlayJoinRound.hidden = !show;
      refs.overlayJoinRoundStatus.hidden = !show;
      if (show) {
        refs.overlayJoinRoundStatus.textContent = t("game.joinRoundStatus");
      }
    }

    function updateOverlay() {
      const round = data?.round;

      if (round?.finished) {
        hideGameOverlay();
        showRoundSummary({
          title: t("game.roundWinnerTitle", {
            name: round.winnerName ?? round.currentPlayerName,
          }),
          copy: t("game.roundWinnerCopy", {
            gain: round.winnerGain,
          }),
          scores: (data.players ?? []).map((player) => ({
            name: player.name,
            score: player.score,
            isWinner: player.isWinner,
          })),
        });
        updateNextRoundControls();
        return;
      }

      hideRoundSummary();

      if (!round) {
        showGameOverlay({
          kicker: t("game.waitingKicker"),
          title: t("game.waitingHostTitle"),
          copy: t("game.waitingHostCopy"),
          icon: ICONS.clock,
        });
        updateLobbyStartControl();
        return;
      }

      if (!round.isParticipant) {
        showGameOverlay({
          kicker: t("game.joinRoundKicker"),
          title: t("game.joinRoundTitle"),
          copy: t("game.joinRoundCopy"),
          icon: ICONS.player,
        });
        updateJoinRoundControl();
        return;
      }

      hideGameOverlay();
    }

    function positionGameToasts() {
      if (!refs.rackArea || refs.rackArea.hidden) {
        document.body.style.setProperty("--game-toast-bottom", "190px");
        return;
      }
      const top = refs.rackArea.getBoundingClientRect().top;
      const bottom = Math.max(16, window.innerHeight - top + 14);
      document.body.style.setProperty("--game-toast-bottom", `${bottom}px`);
    }

    function render() {
      if (!data || isDragging || isChecking) return;

      const round = data.round;
      refs.gameRoundChip.textContent = round
        ? t("game.roundLabel", { number: round.number })
        : t("game.lobby");
      refs.gameSessionChip.textContent = t("player.sessionShort", {
        id: shortSessionId(data.sessionId),
      });
      refs.poolCount.textContent = round ? String(round.poolTileCount) : "–";
      refs.leaveSession.disabled = isSaving || isChecking || isDragging;
      refs.rackArea.hidden = !round;

      renderPlayerRail();
      renderRack();
      renderTable();
      applyWrongOrderMarks();
      applySelectionMark();
      flashTurnStart();
      renderTableHint();
      updateCheckButton();
      updateOverlay();
      syncTurnClock(round);
      positionGameToasts();
    }

    async function refresh({ quiet = false } = {}) {
      if (
        requestInFlight ||
        disposed ||
        isDragging ||
        dragCandidate ||
        isSaving ||
        isChecking
      ) {
        return;
      }
      requestInFlight = true;
      const revisionAtStart = stateRevision;

      try {
        const state = await requestJson(
          playerStateEndpoint(sessionId, saved.playerId),
        );
        if (stateRevision !== revisionAtStart) {
          return;
        }
        if (
          disposed ||
          isDragging ||
          dragCandidate ||
          isSaving ||
          isChecking
        ) {
          return;
        }
        applyState(state);
        render();
      } catch (error) {
        if (disposed) return;

        if (error.status === 404) {
          stopPolling();
          stopClock();
          data = null;
          clearRegistration();
          const removed = error.payload?.code === "playerRemoved";
          renderGameNotice({
            kicker: removed ? t("player.removedKicker") : t("player.sessionEndedKicker"),
            title: removed ? t("player.removedTitle") : t("player.sessionEndedTitle"),
            description: removed ? t("player.removedCopy") : t("player.sessionEndedCopy"),
            icon: removed ? "unplug" : "clock",
            action: removed
              ? {
                  label: t("game.registerAgain"),
                  onClick: () =>
                    window.location.assign(
                      `/player/register?session=${encodeURIComponent(sessionId)}`,
                    ),
                }
              : undefined,
          });
          return;
        }

        if (!data) {
          stopPolling();
          stopClock();
          renderGameNotice({
            kicker: t("player.inviteMissingKicker"),
            title: t("player.unreachableTitle"),
            description: t("player.unreachableCopy"),
            icon: "unplug",
            action: { label: t("common.tryAgain"), onClick: () => route() },
          });
        } else if (!quiet) {
          showToast(t("player.unreachableCopy"), "error");
        }
      } finally {
        requestInFlight = false;
      }
    }

    function onVisibilityChange() {
      if (!document.hidden) refresh({ quiet: true });
    }

    refs.sortRuns.addEventListener("click", () => {
      if (rack.length === 0) return;
      rack = sortRackRuns(rack);
      rackOrder = rack.map((tile) => tile.id);
      saveRackOrder(sessionId, saved.playerId, rack);
      renderRack();
      applySelectionMark();
    });

    refs.sortGroups.addEventListener("click", () => {
      if (rack.length === 0) return;
      rack = sortRackGroups(rack);
      rackOrder = rack.map((tile) => tile.id);
      saveRackOrder(sessionId, saved.playerId, rack);
      renderRack();
      applySelectionMark();
    });

    refs.turnCheck.addEventListener("click", checkTurn);
    refs.drawButton.addEventListener("click", restoreTurn);
    refs.leaveSession.addEventListener("click", leaveSession);
    refs.overlayStartRound.addEventListener("click", startRoundFromGame);
    refs.overlayJoinRound.addEventListener("click", joinRound);
    refs.startNextRound.addEventListener("click", startNextRound);
    refs.rack.addEventListener("pointerdown", onTilePointerDown);
    refs.tableSets.addEventListener("pointerdown", onTilePointerDown);
    refs.tableArea.addEventListener("click", onTableAreaClick);

    function onResize() {
      positionGameToasts();
      if (!data || isDragging || isChecking) return;
      renderRack();
      renderTable();
    }
    window.addEventListener("resize", onResize);

    document.addEventListener("visibilitychange", onVisibilityChange);
    clockTimer = window.setInterval(updateClockText, 250);

    showGameOverlay({
      kicker: t("game.loadingKicker"),
      title: t("game.loadingTitle"),
      copy: t("game.loadingCopy"),
      icon: '<span class="game-spinner"></span>',
      loading: true,
    });

    pollTimer = window.setInterval(() => {
      if (!document.hidden) refresh({ quiet: true });
    }, 3000);

    refresh();
  }

  function mountNotFound() {
    document.title = t("meta.notFoundTitle");
    app.innerHTML = `
      <div class="page join-page">
        <div class="ambient ambient--one" aria-hidden="true"></div>
        <div class="ambient ambient--three" aria-hidden="true"></div>

        <header class="join-topbar">
          ${brandMarkup()}
          <div class="join-topbar-actions">${languageSwitchMarkup()}</div>
        </header>

        <main class="join-main" id="main">
          <section class="join-panel card">
            <div class="panel-notice">
              <span class="panel-stamp panel-stamp--muted">${ICONS.scan}</span>
              <p class="eyebrow">${t("meta.notFoundTitle")}</p>
              <h1 class="panel-title">${t("notFound.title")}</h1>
              <p class="panel-copy">${t("notFound.copy")}</p>
              <a class="btn btn-secondary panel-action" href="/admin">${t("notFound.cta")}</a>
              <p class="panel-help">${t("notFound.footer")}</p>
            </div>
          </section>
        </main>

        <footer class="join-footer">
          <span>Romme</span>
          <span>${t("player.memoryOnly")}</span>
        </footer>
      </div>
    `;
    bindLanguageSwitch();
  }

  route();
})();
