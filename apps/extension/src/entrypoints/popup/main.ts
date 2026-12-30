/**
 * GlyphLog Companion — Extension Popup (TypeScript con WXT)
 * Vanilla TypeScript con tipos en todos los elementos DOM y funciones API.
 */

import { DEFAULT_API_BASE_URL, GUIDE_URL } from '~/config';
import { coverHtml, escapeHtml } from '~/popup-cover';
import { POPUP_COPY, popupErrorMessage } from '~/popup-status';
import { REVOKE_PENDING_KEY } from '~/unpair';

// ─────────────────────────────────────────────────────────────────────────────
// Types
// ─────────────────────────────────────────────────────────────────────────────

interface PopupState {
  token: string | null;
  deviceName: string | null;
  revokePending: boolean;
  apiBaseUrl: string;
  currentEntry: EntryData | null;
  searchTimeout: NodeJS.Timeout | null;
}

interface EntryData {
  id: string;
  title: string;
  type: string;
  status: string;
  rating?: number;
  year?: number;
  cover_image?: string;
  progress_unit?: string;
  progress_total?: number;
  current_progress?: number;
}

interface PaginatedEntriesResponse {
  entries: EntryData[];
  total: number;
}

// ─────────────────────────────────────────────────────────────────────────────
// State
// ─────────────────────────────────────────────────────────────────────────────

const state: PopupState = {
  token: null,
  deviceName: null,
  revokePending: false,
  apiBaseUrl: DEFAULT_API_BASE_URL,
  currentEntry: null,
  searchTimeout: null,
};

// ─────────────────────────────────────────────────────────────────────────────
// DOM Elements
// ─────────────────────────────────────────────────────────────────────────────

const screens = {
  pairing: document.getElementById('screen-pairing') as HTMLDivElement,
  main: document.getElementById('screen-main') as HTMLDivElement,
  detail: document.getElementById('screen-detail') as HTMLDivElement,
  settings: document.getElementById('screen-settings') as HTMLDivElement,
};

const pairingCodeInput = document.getElementById('pairing-code-input') as HTMLInputElement;
const btnPair = document.getElementById('btn-pair') as HTMLButtonElement;
const pairingError = document.getElementById('pairing-error') as HTMLParagraphElement;
const apiUrlInput = document.getElementById('api-url-input') as HTMLInputElement;

const searchInput = document.getElementById('search-input') as HTMLInputElement;
const entriesList = document.getElementById('entries-list') as HTMLDivElement;
const btnSettings = document.getElementById('btn-settings') as HTMLButtonElement;

const btnBack = document.getElementById('btn-back') as HTMLButtonElement;
const detailTitle = document.getElementById('detail-title') as HTMLSpanElement;
const detailType = document.getElementById('detail-type') as HTMLSpanElement;
const detailStatus = document.getElementById('detail-status') as HTMLSpanElement;
const progressBar = document.getElementById('progress-bar') as HTMLDivElement;
const progressText = document.getElementById('progress-text') as HTMLParagraphElement;
const progressValueInput = document.getElementById('progress-value-input') as HTMLInputElement;
const btnIncrement = document.getElementById('btn-increment') as HTMLButtonElement;
const btnDecrement = document.getElementById('btn-decrement') as HTMLButtonElement;
const noteInput = document.getElementById('note-input') as HTMLInputElement;
const btnUpdate = document.getElementById('btn-update') as HTMLButtonElement;
const detailError = document.getElementById('detail-error') as HTMLParagraphElement;

const btnBackSettings = document.getElementById('btn-back-settings') as HTMLButtonElement;
const deviceNameEl = document.getElementById('device-name') as HTMLParagraphElement;
const settingsApiUrlInput = document.getElementById('settings-api-url') as HTMLInputElement;
const btnSaveSettings = document.getElementById('btn-save-settings') as HTMLButtonElement;
const btnUnpair = document.getElementById('btn-unpair') as HTMLButtonElement;
const toastEl = document.getElementById('toast') as HTMLDivElement;
const toastMessageEl = document.getElementById('toast-message') as HTMLSpanElement;
const apiUnavailableEl = document.getElementById('api-unavailable') as HTMLDivElement;
const btnRetryApi = document.getElementById('btn-retry-api') as HTMLButtonElement;
const btnOpenSettingsFromError = document.getElementById('btn-open-settings-from-error') as HTMLButtonElement;
const extensionVersionEl = document.getElementById('extension-version') as HTMLSpanElement;
const guideLink = document.getElementById('guide-link') as HTMLAnchorElement;

// ─────────────────────────────────────────────────────────────────────────────
// Storage Helpers
// ─────────────────────────────────────────────────────────────────────────────

async function loadStorage(): Promise<void> {
  return new Promise((resolve) => {
    const keys = ['device_token', 'device_name', 'api_base_url', REVOKE_PENDING_KEY];
    chrome.storage.local.get(keys, (res) => {
      state.token = res.device_token || null;
      state.deviceName = res.device_name || null;
      state.revokePending = Boolean(res[REVOKE_PENDING_KEY]);
      state.apiBaseUrl = res.api_base_url || DEFAULT_API_BASE_URL;
      resolve();
    });
  });
}

async function saveStorage(data: Record<string, any>): Promise<void> {
  return new Promise((resolve) => {
    chrome.storage.local.set(data, resolve);
  });
}

async function clearStorage(): Promise<void> {
  return new Promise((resolve) => {
    chrome.storage.local.remove(['device_token', 'device_name'], resolve);
  });
}

/** Lo hace el service worker: si el popup se cierra, la revocación sigue. */
async function requestUnpair(): Promise<boolean> {
  return new Promise((resolve) => {
    chrome.runtime.sendMessage({ type: 'UNPAIR' }, (response) => {
      resolve(!chrome.runtime.lastError && response?.revoked === true);
    });
  });
}

function showRevokePending(): void {
  pairingError.textContent = POPUP_COPY.revokePending;
  pairingError.style.display = 'block';
}

// ─────────────────────────────────────────────────────────────────────────────
// UI Navigation
// ─────────────────────────────────────────────────────────────────────────────

function showScreen(screenName: keyof typeof screens): void {
  Object.entries(screens).forEach(([name, el]) => {
    if (el) {
      el.style.display = name === screenName ? 'flex' : 'none';
    }
  });
}

function showToast(message: string): void {
  toastMessageEl.textContent = message;
  toastEl.style.display = 'block';
  setTimeout(() => {
    toastEl.style.display = 'none';
  }, 2500);
}

// ─────────────────────────────────────────────────────────────────────────────
// API Helpers
// ─────────────────────────────────────────────────────────────────────────────

async function apiFetch(
  endpoint: string,
  options: RequestInit = {}
): Promise<any> {
  const url = `${state.apiBaseUrl.replace(/\/+$/, '')}/api/v1${endpoint}`;
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    ...(options.headers as Record<string, string> | undefined),
  };

  if (state.token) {
    headers['Authorization'] = `Bearer ${state.token}`;
  }

  const res = await fetch(url, { ...options, headers });

  if (res.status === 401) {
    await clearStorage();
    state.token = null;
    hideApiUnavailable();
    showScreen('pairing');
    pairingError.textContent = POPUP_COPY.unauthorized;
    pairingError.style.display = 'block';
    throw new Error(POPUP_COPY.unauthorized);
  }

  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(data.detail || `Error (${res.status})`);
  }

  return data;
}

// ─────────────────────────────────────────────────────────────────────────────
// Pairing Handler
// ─────────────────────────────────────────────────────────────────────────────

pairingCodeInput.addEventListener('input', () => {
  const val = pairingCodeInput.value.trim();
  btnPair.disabled = val.length < 6;
});

btnPair.addEventListener('click', async () => {
  pairingError.style.display = 'none';
  btnPair.disabled = true;
  btnPair.textContent = 'Emparejando...';

  state.apiBaseUrl = apiUrlInput.value.trim() || DEFAULT_API_BASE_URL;

  try {
    const res = await apiFetch('/devices/activate', {
      method: 'POST',
      body: JSON.stringify({
        pairing_code: pairingCodeInput.value.trim().toUpperCase(),
        device_name: 'Extensión Chrome',
      }),
    });

    state.token = res.device_token;
    state.deviceName = res.device_name;

    await saveStorage({
      device_token: res.device_token,
      device_name: res.device_name,
      api_base_url: state.apiBaseUrl,
    });
    chrome.storage.local.remove([REVOKE_PENDING_KEY], () => {});

    showToast('¡Emparejado con éxito!');
    showScreen('main');
    fetchEntries();
  } catch (err) {
    pairingError.textContent = popupErrorMessage(err);
    pairingError.style.display = 'block';
  } finally {
    btnPair.disabled = false;
    btnPair.textContent = 'Emparejar';
  }
});

// ─────────────────────────────────────────────────────────────────────────────
// Search & Entries List
// ─────────────────────────────────────────────────────────────────────────────

searchInput.addEventListener('input', () => {
  if (state.searchTimeout) {
    clearTimeout(state.searchTimeout);
  }
  state.searchTimeout = setTimeout(() => {
    fetchEntries(searchInput.value.trim());
  }, 300);
});

async function fetchEntries(query: string = ''): Promise<void> {
  entriesList.innerHTML = '<p class="empty-state">Cargando...</p>';
  hideApiUnavailable();

  try {
    const endpoint = query
      ? `/entries/?search=${encodeURIComponent(query)}&limit=10`
      : '/entries/?limit=10';
    const data = await apiFetch(endpoint) as PaginatedEntriesResponse;

    if (!data.entries || data.entries.length === 0) {
      entriesList.innerHTML = query
        ? '<p class="empty-state">No se encontraron entradas</p>'
        : '<p class="empty-state">Tu colección está vacía</p>';
      return;
    }

    renderEntries(data.entries);
  } catch (err) {
    const message = popupErrorMessage(err);
    if (message === POPUP_COPY.apiUnavailable) {
      showApiUnavailable();
      entriesList.innerHTML = '';
      return;
    }
    entriesList.innerHTML = `<p class="error-text">${message}</p>`;
  }
}

function showApiUnavailable(): void {
  apiUnavailableEl.style.display = 'block';
}

function hideApiUnavailable(): void {
  apiUnavailableEl.style.display = 'none';
}

function renderEntries(entries: EntryData[]): void {
  entriesList.innerHTML = '';
  entries.forEach((entry) => {
    const card = document.createElement('div');
    card.className = 'entry-card';

    const current = entry.current_progress ?? 0;
    const total = entry.progress_total !== null && entry.progress_total !== undefined
      ? entry.progress_total
      : '—';
    const unit = entry.progress_unit || '';

    card.innerHTML = `
      ${coverHtml(entry.cover_image, state.apiBaseUrl)}
      <div class="entry-info">
        <div class="entry-title">${escapeHtml(entry.title)}</div>
        <div class="entry-sub">
          <span class="badge">${entry.type}</span>
          <span>${current} / ${total} ${unit}</span>
        </div>
      </div>
    `;

    card.addEventListener('click', () => openDetail(entry));
    entriesList.appendChild(card);
  });
}

// ─────────────────────────────────────────────────────────────────────────────
// Detail & Progress Update
// ─────────────────────────────────────────────────────────────────────────────

function openDetail(entry: EntryData): void {
  state.currentEntry = entry;
  detailTitle.textContent = entry.title;
  detailType.textContent = entry.type;
  detailStatus.textContent = entry.status;

  const current = entry.current_progress ?? 0;
  const total = entry.progress_total;
  const unit = entry.progress_unit || '';

  progressValueInput.value = String(current);
  progressValueInput.max = entry.type === 'game' || total == null ? '' : String(total);
  progressValueInput.step = entry.type === 'game' ? '0.01' : '1';
  noteInput.value = '';
  detailError.style.display = 'none';

  updateProgressDisplay(current, total, unit);
  showScreen('detail');
}

function updateProgressDisplay(current: number, total: number | undefined, unit: string): void {
  const totalText = total !== null && total !== undefined ? total : '—';
  progressText.textContent = `${current} / ${totalText} ${unit}`;

  if (total !== null && total !== undefined && total > 0) {
    const pct = Math.min(100, Math.round((current / total) * 100));
    progressBar.style.width = `${pct}%`;
  } else {
    progressBar.style.width = '0%';
  }
}

btnIncrement.addEventListener('click', () => {
  let val = progressValueInput.valueAsNumber || 0;
  const max = state.currentEntry?.progress_total;
  if (state.currentEntry?.type === 'game' || max == null || val < max) {
    val = Number((val + 1).toFixed(2));
    progressValueInput.value = String(val);
    updateProgressDisplay(val, max, state.currentEntry?.progress_unit || '');
  }
});

btnDecrement.addEventListener('click', () => {
  let val = progressValueInput.valueAsNumber || 0;
  if (val > 0) {
    val = Math.max(0, Number((val - 1).toFixed(2)));
    progressValueInput.value = String(val);
    updateProgressDisplay(val, state.currentEntry?.progress_total, state.currentEntry?.progress_unit || '');
  }
});

progressValueInput.addEventListener('input', () => {
  const val = progressValueInput.valueAsNumber || 0;
  updateProgressDisplay(val, state.currentEntry?.progress_total, state.currentEntry?.progress_unit || '');
});

btnUpdate.addEventListener('click', async () => {
  if (!state.currentEntry) return;

  detailError.style.display = 'none';
  btnUpdate.disabled = true;
  btnUpdate.textContent = 'Guardando...';

  const newValue = progressValueInput.valueAsNumber || 0;
  const note = noteInput.value.trim() || null;

  try {
    const updatedEntry = await apiFetch(
      `/entries/${state.currentEntry.id}/progress`,
      {
        method: 'POST',
        body: JSON.stringify({
          new_value: newValue,
          note: note,
        }),
      }
    );

    showToast('Progreso actualizado');
    openDetail(updatedEntry);
  } catch (err) {
    detailError.textContent = popupErrorMessage(err);
    detailError.style.display = 'block';
  } finally {
    btnUpdate.disabled = false;
    btnUpdate.textContent = 'Actualizar progreso';
  }
});

btnBack.addEventListener('click', () => {
  showScreen('main');
  fetchEntries(searchInput.value.trim());
});

// ─────────────────────────────────────────────────────────────────────────────
// Settings & Unpair
// ─────────────────────────────────────────────────────────────────────────────

btnSettings.addEventListener('click', () => {
  deviceNameEl.textContent = state.deviceName || 'Extensión Chrome';
  settingsApiUrlInput.value = state.apiBaseUrl;
  showScreen('settings');
});

btnBackSettings.addEventListener('click', () => {
  showScreen('main');
});

btnSaveSettings.addEventListener('click', async () => {
  state.apiBaseUrl = settingsApiUrlInput.value.trim() || DEFAULT_API_BASE_URL;
  await saveStorage({ api_base_url: state.apiBaseUrl });
  showToast('Configuración guardada');
  showScreen('main');
});

btnUnpair.addEventListener('click', async () => {
  if (confirm('¿Seguro que quieres desvincular esta extensión de GlyphLog?')) {
    btnUnpair.disabled = true;
    btnUnpair.textContent = 'Desvinculando...';
    const revoked = await requestUnpair();
    // Por si el service worker no ha llegado a responder: en local se desvincula siempre.
    await clearStorage();
    state.token = null;
    btnUnpair.disabled = false;
    btnUnpair.textContent = 'Desvincular dispositivo';
    pairingError.style.display = 'none';
    if (revoked) {
      showToast('Dispositivo desvinculado');
    } else {
      showRevokePending();
    }
    showScreen('pairing');
  }
});

// ─────────────────────────────────────────────────────────────────────────────
// Initialization
// ─────────────────────────────────────────────────────────────────────────────

btnRetryApi.addEventListener('click', () => {
  if (state.token) {
    fetchEntries(searchInput.value.trim());
  }
});

btnOpenSettingsFromError.addEventListener('click', () => {
  deviceNameEl.textContent = state.deviceName || 'Extensión Chrome';
  settingsApiUrlInput.value = state.apiBaseUrl;
  showScreen('settings');
});

async function init(): Promise<void> {
  await loadStorage();
  apiUrlInput.value = state.apiBaseUrl;
  const manifest = chrome.runtime.getManifest();
  extensionVersionEl.textContent = `GlyphLog Companion v${manifest.version}`;
  guideLink.href = GUIDE_URL;

  if (state.token) {
    showScreen('main');
    fetchEntries();
  } else {
    if (state.revokePending) {
      showRevokePending();
    }
    showScreen('pairing');
  }
}

// Importar CSS
import './popup.css';

init().catch(console.error);
