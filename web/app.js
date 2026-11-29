(() => {
  "use strict";

  const app = document.getElementById("app");
  const toastRegion = document.getElementById("toast-region");
  const REGISTRATION_KEY = "romme.registration.v1";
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
    check: '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="m5 12.5 4.5 4.5L19 7.5" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    scan: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><path d="M11 5H7a2 2 0 0 0-2 2v4M21 5h4a2 2 0 0 1 2 2v4M11 27H7a2 2 0 0 1-2-2v-4M21 27h4a2 2 0 0 0 2-2v-4M9 16h14" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    arrow: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M4 10h11M11 6l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    clock: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><circle cx="10" cy="10" r="7" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M10 6v4.2l2.8 1.7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>',
    unplug: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><path d="M12 5v6M20 5v6M8 11h16v3a8 8 0 0 1-16 0v-3ZM16 22v5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    player: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><circle cx="16" cy="11" r="5" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M6 27c.8-5.2 4.5-8 10-8s9.2 2.8 10 8" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    lock: '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><rect x="7" y="14" width="18" height="13" rx="3" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M11 14V10a5 5 0 0 1 10 0v4M16 19v3" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    trash: '<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M4 6h12M8 6V4h4v2M6 6l.7 10h6.6L14 6M8.3 9v4M11.7 9v4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  };

  let teardown = () => {};

  function route() {
    teardown();
    teardown = () => {};
    applyDocumentLanguage();

    const path = window.location.pathname.replace(/\/+$/, "") || "/";
    if (path === "/admin") {
      mountAdmin();
    } else if (path === "/client/register") {
      mountRegister();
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

  function formatTime(date) {
    return date.toLocaleTimeString(localeCode(), { hour: "2-digit", minute: "2-digit" });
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

  function adminAccessPageMarkup(content) {
    return `
      <div class="page join-page">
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
          <span>${t("client.memoryOnly")}</span>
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

              <div class="table-shell">
                <table class="players-table" id="players-table" hidden>
                  <thead>
                    <tr>
                      <th scope="col">${t("common.player")}</th>
                      <th scope="col">${t("common.clientUuid")}</th>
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
      loading: false,
      starting: false,
      syncing: false,
      removing: false,
      pendingRemoval: null,
      error: null,
      timer: null,
      seq: 0,
      finishing: false,
      clientsSignature: null,
      lastUpdated: initialSession ? new Date() : null,
      copyTimer: null,
    };

    function applySessionData(data) {
      state.session = data?.session ?? null;
      state.clientsSignature = null;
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

    function renderPlayers(clients) {
      const signature = JSON.stringify({ clients, removing: state.removing });
      if (signature === state.clientsSignature) return;
      state.clientsSignature = signature;

      refs.playerCount.textContent = String(clients.length);
      refs.playersTable.hidden = clients.length === 0;
      refs.playersEmpty.hidden = clients.length > 0;

      const rows = clients.map((client, index) => {
        const row = document.createElement("tr");

        const playerCell = document.createElement("td");
        playerCell.className = "col-player";
        const player = document.createElement("div");
        player.className = "player-cell";

        const avatar = document.createElement("span");
        avatar.className = `avatar tone-${index % 5}`;
        avatar.setAttribute("aria-hidden", "true");
        avatar.textContent = titleCaseInitials(client.name);

        const identity = document.createElement("span");
        identity.className = "player-identity";

        const name = document.createElement("span");
        name.className = "player-name";
        name.textContent = client.name;
        name.title = client.name;
        identity.appendChild(name);

        player.append(avatar, identity);
        playerCell.appendChild(player);

        const uuidCell = document.createElement("td");
        uuidCell.className = "col-uuid";
        uuidCell.dataset.label = "UUID";
        const uuid = document.createElement("code");
        uuid.className = "uuid";
        uuid.textContent = client.uuid;
        uuid.title = client.uuid;
        uuidCell.appendChild(uuid);

        const scoreCell = document.createElement("td");
        scoreCell.className = "col-score";
        scoreCell.dataset.label = t("common.score");
        const score = document.createElement("span");
        score.className = "score-pill";
        score.textContent = String(client.score);
        scoreCell.appendChild(score);

        const removeCell = document.createElement("td");
        removeCell.className = "col-remove";
        removeCell.dataset.label = t("admin.removeHeading");
        const removeButton = document.createElement("button");
        removeButton.type = "button";
        removeButton.className = "remove-action";
        removeButton.disabled = state.removing;
        removeButton.setAttribute(
          "aria-label",
          t("admin.removeClientAria", { name: client.name }),
        );
        removeButton.title = t("admin.removeClientAria", { name: client.name });
        const removeIcon = document.createElement("span");
        removeIcon.className = "remove-action-icon";
        removeIcon.innerHTML = ICONS.trash;
        const removeLabel = document.createElement("span");
        removeLabel.textContent = t("admin.remove");
        removeButton.append(removeIcon, removeLabel);
        removeButton.addEventListener("click", () => openRemoveDialog(client));
        removeCell.appendChild(removeButton);

        row.append(playerCell, uuidCell, scoreCell, removeCell);
        return row;
      });

      refs.playersBody.replaceChildren(...rows);
    }

    function render() {
      const session = state.session;

      refs.startButton.disabled = state.starting;
      refs.startButton.classList.toggle("is-loading", state.starting);
      refs.startIcon.hidden = state.starting;
      refs.startSpinner.hidden = !state.starting;
      refs.startLabel.textContent = state.starting ? t("admin.starting") : t("admin.startNew");
      refs.startButton.setAttribute("aria-busy", state.starting ? "true" : "false");

      updateStatus();
      updateSyncState();

      refs.playersCard.setAttribute("aria-busy", state.starting || state.loading ? "true" : "false");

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

        renderPlayers(session.clients);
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

        renderPlayers([]);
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
      if (state.starting) return;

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

    function openRemoveDialog(client) {
      state.pendingRemoval = { id: client.uuid, name: client.name };
      refs.removeDialogTitle.textContent = t("admin.removeDialogTitle", {
        name: client.name,
      });
      refs.removeDialogCopy.textContent = t("admin.removeDialogCopy", {
        name: client.name,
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
      } else if (window.confirm(t("admin.removeDialogTitle", { name: client.name }))) {
        confirmRemoveClient();
      } else {
        state.pendingRemoval = null;
      }
    }

    async function confirmRemoveClient() {
      if (state.removing || !state.pendingRemoval || !state.session) return;

      const removed = state.pendingRemoval;
      const sessionId = state.session.id;
      state.removing = true;
      refs.removeDialogConfirm.disabled = true;
      refs.removeDialogCancel.disabled = true;
      refs.removeDialogConfirm.textContent = t("admin.removeDialogBusy");
      refs.removeDialogError.hidden = true;

      try {
        const data = await requestJson(`/api/admin/session/clients/${removed.id}`, {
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
        showToast(t("admin.removeSuccess", { name: removed.name }), "success");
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

    async function startSession() {
      if (state.starting) return;

      closeStartDialog();
      state.starting = true;
      state.seq += 1;
      state.syncing = false;
      state.error = null;
      state.clientsSignature = null;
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
    refs.removeDialogConfirm.addEventListener("click", confirmRemoveClient);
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

  function loadRegistration(sessionId) {
    try {
      const raw = window.localStorage.getItem(REGISTRATION_KEY);
      if (!raw) return null;
      const saved = JSON.parse(raw);
      if (
        saved &&
        saved.sessionId === sessionId &&
        isUuid(saved.clientId) &&
        typeof saved.name === "string"
      ) {
        return saved;
      }
    } catch {
      // Ignore malformed entries; the player can register again.
    }
    return null;
  }

  function saveRegistration(registration) {
    try {
      window.localStorage.setItem(REGISTRATION_KEY, JSON.stringify(registration));
    } catch {
      // Registration still succeeded; only the local restore hint is lost.
    }
  }

  function clearRegistration() {
    try {
      window.localStorage.removeItem(REGISTRATION_KEY);
    } catch {
      // Nothing else to do.
    }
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
            <span class="join-top-note"><span class="live-dot" aria-hidden="true"></span> ${t("client.checkIn")}</span>
            ${languageSwitchMarkup()}
          </div>
        </header>

        <main class="join-main" id="main">
          <section class="join-panel card" id="join-panel" aria-live="polite"></section>
          <p class="join-footnote">${t("client.footnote")}</p>
        </main>

        <footer class="join-footer">
          <span>Romme</span>
          <span>${t("client.memoryOnly")}</span>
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

    function registrationStatusUrl(clientId) {
      const path = `/api/register/session/${encodeURIComponent(sessionId)}`;
      return clientId ? `${path}?${new URLSearchParams({ clientId })}` : path;
    }

    function showRegistrationClosed(error) {
      clearRegistration();
      stopStatusPolling();

      const removed = error?.payload?.code === "clientRemoved";
      renderNotice({
        kicker: removed ? t("client.removedKicker") : t("client.sessionEndedKicker"),
        title: removed ? t("client.removedTitle") : t("client.sessionEndedTitle"),
        description: removed ? t("client.removedCopy") : t("client.sessionEndedCopy"),
        icon: removed ? "unplug" : "clock",
        tone: "expired",
      });
    }

    function startStatusPolling(registration) {
      stopStatusPolling();
      if (!registration?.clientId) return;

      statusTimer = window.setInterval(async () => {
        if (disposed || document.hidden || statusRequestInFlight) return;

        statusRequestInFlight = true;
        try {
          await requestJson(registrationStatusUrl(registration.clientId));
        } catch (error) {
          if (disposed) return;
          if (error.status === 404) {
            showRegistrationClosed(error);
          }
        } finally {
          statusRequestInFlight = false;
        }
      }, 5000);
    }

    function renderLoading() {
      panel.innerHTML = `
        <div class="panel-loading" role="status">
          <span class="loading-orbit" aria-hidden="true"><span></span></span>
          <p class="eyebrow">${t("client.checkIn")}</p>
          <h1 class="panel-title">${t("client.loadingTitle")}</h1>
          <p class="panel-copy">${t("client.loadingCopy")}</p>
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
          <p class="panel-help">${t("client.panelHelp")}</p>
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
          <p class="eyebrow">${t("client.eyebrowInvited")}</p>
          <h1 class="panel-title">${t("client.nameTitle")}</h1>
          <p class="panel-copy">${t("client.nameCopy")}</p>

          <form id="join-form" class="join-form" novalidate>
            <label class="field-label" for="player-name">${t("client.nameLabel")}</label>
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
              placeholder="${t("client.namePlaceholder")}"
              aria-describedby="name-hint form-error"
              required
            />
            <p class="field-hint" id="name-hint">${t("client.nameHint")}</p>
            <p class="form-error" id="form-error" role="alert" hidden></p>

            <button class="btn btn-primary btn-wide" id="join-submit" type="submit">
              <span id="join-submit-label">${t("client.join")}</span>
              <span class="btn-arrow" aria-hidden="true">${ICONS.arrow}</span>
            </button>
          </form>

          <div class="panel-meta">
            <span class="panel-meta-session">
              ${t("common.session")}&nbsp;<code id="form-session"></code>
            </span>
            <span>${t("client.storedForSession")}</span>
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
        submitLabel.textContent = isSubmitting ? t("client.joining") : t("client.join");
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
          showFormError(t("client.nameRequired"));
          input.focus();
          return;
        }

        if (Array.from(name).length > 80) {
          showFormError(t("client.nameTooLong"));
          input.focus();
          return;
        }

        setSubmitting(true);

        try {
          const clientId = generateUuid();
          const registration = await requestJson("/api/register", {
            method: "POST",
            body: JSON.stringify({
              sessionId,
              clientId,
              name,
            }),
          });

          if (disposed) return;

          const saved = {
            sessionId,
            clientId: registration.clientId,
            name: registration.name,
            score: registration.score,
            greeting: registration.greeting,
            message: registration.message,
          };
          saveRegistration(saved);
          renderSuccess(saved, false);
        } catch (error) {
          if (disposed) return;

          if (error.status === 409) {
            clearRegistration();
            renderNotice({
              kicker: t("client.inviteMissingKicker"),
              title: t("client.sessionEndedTitle"),
              description: t("client.sessionEndedCopy"),
              icon: "clock",
              tone: "expired",
            });
            return;
          }

          showFormError(errorMessage(error, t("client.registerError")));
          setSubmitting(false);
          input.focus();
        }
      });
    }

    function renderSuccess(registration, restored) {
      panel.innerHTML = `
        <div class="panel-success">
          <div class="success-mark" aria-hidden="true">${ICONS.check}</div>
          <p class="eyebrow">${t("client.registeredEyebrow")}</p>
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
              <span class="ticket-label">${t("client.uuid")}</span>
              <code></code>
            </div>
          </div>

          <p class="success-hint">${t("client.keepOpen")}</p>
          <div class="success-session">
            <span id="success-session-id"></span>
            <span>${t("client.onTheList")}</span>
          </div>
        </div>
      `;

      panel.querySelector(".success-title").textContent = t("client.welcome", {
        name: registration.name,
      });
      panel.querySelector(".success-copy").textContent = t(
        restored ? "client.registeredRestoredCopy" : "client.registeredCopy",
      );
      panel.querySelector(".ticket-name").textContent = registration.name;
      panel.querySelector(".ticket-value").textContent = String(registration.score ?? 0);
      panel.querySelector(".ticket-id code").textContent = registration.clientId;
      panel.querySelector("#success-session-id").textContent = t("client.sessionShort", {
        id: shortSessionId(registration.sessionId),
      });

      startStatusPolling(registration);
    }

    async function init() {
      stopStatusPolling();

      if (!sessionId) {
        renderNotice({
          kicker: t("client.inviteMissingKicker"),
          title: t("client.inviteMissingTitle"),
          description: t("client.inviteMissingCopy"),
          icon: "unplug",
          tone: "muted",
        });
        return;
      }

      if (!isUuid(sessionId)) {
        renderNotice({
          kicker: t("client.inviteMissingKicker"),
          title: t("client.invalidTitle"),
          description: t("client.invalidCopy"),
          icon: "unplug",
          tone: "muted",
        });
        return;
      }

      const saved = loadRegistration(sessionId);
      renderLoading();

      try {
        await requestJson(registrationStatusUrl(saved?.clientId));
        if (disposed) return;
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
          kicker: t("client.inviteMissingKicker"),
          title: t("client.unreachableTitle"),
          description: t("client.unreachableCopy"),
          icon: "unplug",
          tone: "muted",
          action: { label: t("common.tryAgain"), onClick: init },
        });
      }
    }

    init();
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
          <span>${t("client.memoryOnly")}</span>
        </footer>
      </div>
    `;
    bindLanguageSwitch();
  }

  route();
})();
