// App shell: navigation (all / one account / contacts / settings), window controls, error banner,
// sync status. Views register in `views` and expose render(); Rust events trigger refreshes.
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const pad2 = (n) => String(n).padStart(2, '0');

/** List time: today → 14:20, this year → 11월 4일, older → 2025.03.02 */
function shortTime(unix) {
  const d = new Date(unix * 1000);
  const now = new Date();
  if (d.toDateString() === now.toDateString()) return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  if (d.getFullYear() === now.getFullYear()) return `${d.getMonth() + 1}월 ${d.getDate()}일`;
  return `${d.getFullYear()}.${pad2(d.getMonth() + 1)}.${pad2(d.getDate())}`;
}
function longTime(unix) {
  const d = new Date(unix * 1000);
  const wd = ['일', '월', '화', '수', '목', '금', '토'][d.getDay()];
  return `${d.getFullYear()}년 ${d.getMonth() + 1}월 ${d.getDate()}일 (${wd}) ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
function fmtSize(n) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

const state = {
  view: 'mail',
  account: null, // null = all accounts
  accounts: [],
  checking: false,
  lastCheck: null,
  settings: { show_images: false, theme: 'dark', font: '', zoom: 100 },
};

async function loadSettings() {
  try {
    state.settings = await api.invoke('get_settings');
  } catch (e) {
    showError(errText(e));
  }
  applyTheme();
}

/** Save one or more settings fields; keeps `state.settings` current for every view. */
// Saves run one after another and each builds on the previous result, so two quick changes (a click
// plus Ctrl+0, say) never overwrite each other with a stale copy.
let settingsQueue = Promise.resolve();
function saveSettings(patch) {
  const run = settingsQueue.then(async () => {
    state.settings = await api.invoke('save_settings', { settings: { ...state.settings, ...patch } });
    applyTheme();
    return state.settings;
  });
  settingsQueue = run.catch(() => {});
  return run;
}

// ---- theme: "dark" | "light" | "system" (follows the OS) ----
const systemLight = window.matchMedia('(prefers-color-scheme: light)');
/** The theme actually shown right now: 'dark' or 'light'. */
function currentTheme() {
  const t = state.settings.theme || 'dark';
  return t === 'system' ? (systemLight.matches ? 'light' : 'dark') : t;
}
const ZOOMS = [80, 90, 100, 110, 125, 150, 175];
const DEFAULT_FONT = '"Pretendard","Segoe UI","Malgun Gothic","Apple SD Gothic Neo",system-ui,sans-serif';
/** CSS font-family value for the app and for mail without its own font. */
function fontStack() {
  const f = (state.settings.font || '').replace(/["'`\\;{}<>]/g, '');
  return f ? `"${f}",${DEFAULT_FONT}` : DEFAULT_FONT;
}
function applyTheme() {
  document.documentElement.style.setProperty('--font-ui', fontStack());
  const t = currentTheme();
  if (document.documentElement.dataset.theme === t) return;
  document.documentElement.dataset.theme = t;
  try {
    localStorage.setItem('ax-theme', t);
  } catch (_) {}
  window.dispatchEvent(new Event('themechange'));
}
systemLight.addEventListener('change', applyTheme);

/** One step bigger (+1) / smaller (-1), or back to 100% (0). Rust applies the zoom on save. */
let zoomWanted = null; // last requested step, so fast Ctrl+wheel steps add up before saves return
function stepZoom(dir) {
  const cur = zoomWanted || state.settings.zoom || 100;
  let i = ZOOMS.indexOf(cur);
  if (i < 0) i = ZOOMS.indexOf(100);
  const next = dir === 0 ? 100 : ZOOMS[Math.min(ZOOMS.length - 1, Math.max(0, i + dir))];
  if (next === cur) return;
  zoomWanted = next;
  saveSettings({ zoom: next })
    .then(() => window.dispatchEvent(new Event('settingschange')))
    .catch((e) => showError(errText(e)))
    .finally(() => {
      if (zoomWanted === next) zoomWanted = null;
    });
}
window.addEventListener('keydown', (e) => {
  if (!e.ctrlKey || e.altKey) return;
  const dir = e.key === '=' || e.key === '+' ? 1 : e.key === '-' ? -1 : e.key === '0' ? 0 : null;
  if (dir === null) return;
  e.preventDefault();
  stepZoom(dir);
});
window.addEventListener(
  'wheel',
  (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    stepZoom(e.deltaY < 0 ? 1 : -1);
  },
  { passive: false },
);
const views = {};

function accountById(id) {
  return state.accounts.find((a) => a.id === id);
}

function showError(msg) {
  $('#errtext').textContent = msg;
  $('#errbar').hidden = false;
}
function clearError() {
  $('#errbar').hidden = true;
}

function renderNav() {
  const total = state.accounts.reduce((n, a) => n + a.unread, 0);
  $('#cnt-all').textContent = total || '';
  $('#acct-list').innerHTML = state.accounts
    .map((a) => {
      const bad = a.status === 'auth' || a.status === 'offline';
      const title = bad ? `${a.name} — ${a.error || ''}` : `${a.name} (${a.email})`;
      return `<button class="tab acct" data-view="mail" data-account="${esc(a.id)}" title="${esc(title)}">
        <i class="cdot ${bad ? 'bad' : ''}" style="--c:${esc(a.color)}"></i><span>${esc(a.name)}</span>
        <em class="cnt num">${a.unread || ''}</em></button>`;
    })
    .join('');
  $$('.nav .tab').forEach((t) => {
    const acct = t.dataset.account || null;
    const on = t.dataset.view === state.view && (state.view !== 'mail' || acct === state.account);
    t.classList.toggle('active', on);
  });
  renderStatus();
}

function renderStatus() {
  const bad = state.accounts.filter((a) => a.status === 'auth' || a.status === 'offline');
  const st = $('#status');
  st.classList.toggle('bad', bad.length > 0 && !state.checking);
  $('.dot', st).classList.toggle('live', state.checking);
  let text;
  if (state.checking) text = '확인 중…';
  else if (bad.length) text = bad.length === state.accounts.length ? '연결 안 됨' : `${bad.length}개 계정 오류`;
  else if (state.lastCheck) {
    const d = new Date(state.lastCheck * 1000);
    text = `마지막 확인 ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  } else text = state.accounts.length ? '확인 전' : '계정 없음';
  $('#status-text').textContent = text;
  st.title = bad.map((a) => `${a.name}: ${a.error}`).join('\n');
}

async function loadAccounts() {
  try {
    state.accounts = await api.invoke('list_accounts');
    const checks = state.accounts.map((a) => a.last_check).filter(Boolean);
    if (checks.length) state.lastCheck = Math.max(...checks);
    state.checking = state.accounts.some((a) => a.status === 'syncing');
    if (state.account && !accountById(state.account)) state.account = null;
  } catch (e) {
    showError(errText(e));
  }
  renderNav();
}

function setView(name, account = state.account) {
  state.view = name;
  state.account = name === 'mail' ? account : state.account;
  $$('.page').forEach((p) => p.classList.toggle('active', p.id === 'view-' + name));
  renderNav();
  const v = views[name];
  if (v && v.render) v.render();
}

/** Mail view filtered to one sender (from the contacts page). */
function showFrom(addr, name) {
  views.mail.setFrom(addr, name);
  setView('mail', null);
}

async function showWarnings() {
  try {
    const w = await api.invoke('take_warnings');
    if (w && w.length) showError(w.join(' '));
  } catch (_) {
    /* best effort */
  }
}

function init() {
  hydrateIcons();
  const win = api.win();
  $('#btn-min').addEventListener('click', () => win.minimize());
  $('#btn-max').addEventListener('click', () => win.toggleMaximize());
  $('#btn-close').addEventListener('click', () => win.close());
  $('#errclose').addEventListener('click', clearError);
  $('#btn-check').addEventListener('click', () => {
    state.checking = true;
    renderStatus();
    api.invoke('check_now');
  });
  $('.nav').addEventListener('click', (e) => {
    const t = e.target.closest('.tab');
    if (!t) return;
    if (t.dataset.view === 'mail') views.mail.setFrom(null);
    setView(t.dataset.view, t.dataset.account || null);
  });

  api.listen('check-started', () => {
    state.checking = true;
    renderStatus();
  });
  api.listen('sync-status', (e) => {
    const v = e.payload;
    const i = state.accounts.findIndex((a) => a.id === v.id);
    if (i >= 0) state.accounts[i] = v;
    state.checking = state.accounts.some((a) => a.status === 'syncing');
    if (v.last_check) state.lastCheck = Math.max(state.lastCheck || 0, v.last_check);
    renderNav();
  });
  api.listen('mail-updated', async () => {
    await loadAccounts();
    if (state.view === 'mail') views.mail.refresh();
  });
  api.listen('open-message', (e) => {
    const p = e.payload || {};
    views.mail.setFrom(null);
    setView('mail', null);
    if (p.accountId) views.mail.open(p.accountId, p.uid);
  });

  showWarnings();
  Promise.all([loadAccounts(), loadSettings()]).then(() => setView('mail', null));
}

window.addEventListener('DOMContentLoaded', init);
