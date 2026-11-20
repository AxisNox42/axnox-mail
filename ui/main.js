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
  settings: { show_images: false, theme: 'dark' },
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
async function saveSettings(patch) {
  state.settings = await api.invoke('save_settings', { settings: { ...state.settings, ...patch } });
  applyTheme();
  return state.settings;
}

// ---- theme: "dark" | "light" | "system" (follows Windows) ----
const systemLight = window.matchMedia('(prefers-color-scheme: light)');
/** The theme actually shown right now: 'dark' or 'light'. */
function currentTheme() {
  const t = state.settings.theme || 'dark';
  return t === 'system' ? (systemLight.matches ? 'light' : 'dark') : t;
}
function applyTheme() {
  const t = currentTheme();
  if (document.documentElement.dataset.theme === t) return;
  document.documentElement.dataset.theme = t;
  try {
    localStorage.setItem('ax-theme', t);
  } catch (_) {}
  window.dispatchEvent(new Event('themechange'));
}
systemLight.addEventListener('change', applyTheme);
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
