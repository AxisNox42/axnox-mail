// Mail view: list (filters, search, multi-select, paging) + reading pane.
// Changes are applied to the UI first and rolled back if the server call fails.
views.mail = (() => {
  const PAGE = 100;
  const m = {
    filter: 'all',
    query: '',
    from: null, // { addr, name } when opened from a contact
    rows: [],
    more: false,
    selected: new Set(), // "acct\nuid"
    open: null, // { accountId, uid }
    body: null,
    allowImages: new Set(),
    original: new Set(), // mails shown in their own (light) colours

    loadSeq: 0,
  };
  const key = (a, u) => `${a}\n${u}`;
  const unkey = (k) => {
    const [a, u] = k.split('\n');
    return [a, Number(u)];
  };
  const rowOf = (a, u) => m.rows.find((r) => r.account_id === a && r.uid === u);

  async function load(append = false) {
    const seq = ++m.loadSeq;
    try {
      const rows = await api.invoke('list_messages', {
        accountId: state.account,
        filter: m.filter,
        query: m.query || null,
        fromAddr: m.from ? m.from.addr : null,
        offset: append ? m.rows.length : 0,
      });
      if (seq !== m.loadSeq) return; // a newer load superseded this one
      m.rows = append ? m.rows.concat(rows) : rows;
      m.more = rows.length === PAGE;
      const live = new Set(m.rows.map((r) => key(r.account_id, r.uid)));
      m.selected.forEach((k) => live.has(k) || m.selected.delete(k));
    } catch (e) {
      showError(errText(e));
    }
    renderList();
  }

  function renderHead() {
    const a = state.account && accountById(state.account);
    $('#list-title').textContent = a ? a.name : '모든 계정';
    $('#from-clear').hidden = !m.from;
    $('#from-label').textContent = m.from ? `보낸 사람: ${m.from.name || m.from.addr}` : '';
    $$('.filters .chip').forEach((c) => c.classList.toggle('active', c.dataset.filter === m.filter));
    const n = m.selected.size;
    $('#bulk').hidden = n === 0;
    $('#bulk-count').textContent = `${n}개 선택`;
  }

  function emptyHtml() {
    if (!state.accounts.length) {
      return `<div class="empty"><p>아직 연결된 계정이 없습니다.</p>
        <button class="btn primary" data-act="go-settings">${ic('plus')}계정 추가</button></div>`;
    }
    if (m.query || m.from || m.filter !== 'all') return '<div class="empty">조건에 맞는 메일이 없습니다.</div>';
    return '<div class="empty">최근 30일 동안 받은 메일이 없습니다.</div>';
  }

  function renderList() {
    renderHead();
    const showAcct = !state.account;
    const html = m.rows
      .map((r) => {
        const a = accountById(r.account_id);
        const k = key(r.account_id, r.uid);
        const isOpen = m.open && m.open.accountId === r.account_id && m.open.uid === r.uid;
        return `<div class="row ${r.seen ? '' : 'unread'} ${isOpen ? 'open' : ''} ${m.selected.has(k) ? 'sel' : ''}" data-k="${esc(k)}">
          <label class="pick" title="선택"><input type="checkbox" ${m.selected.has(k) ? 'checked' : ''}><span></span></label>
          <div class="r-main">
            <div class="r-top">
              <span class="r-from">${r.seen ? '' : '<i class="udot"></i>'}${esc(r.from_name || r.from_addr)}${r.starred_contact ? ic('starFill', 'star') : ''}</span>
              <span class="r-time num">${shortTime(r.date)}</span>
            </div>
            <div class="r-subj">${r.has_attach ? ic('clip', 'clip') : ''}${esc(r.subject)}</div>
            <div class="r-snip">${showAcct && a ? `<i class="cdot" style="--c:${esc(a.color)}"></i><b>${esc(a.name)}</b> · ` : ''}${esc(r.snippet)}</div>
          </div>
        </div>`;
      })
      .join('');
    $('#rows').innerHTML = m.rows.length
      ? html + (m.more ? '<div class="more"><button class="btn sm" data-act="more">더 보기</button></div>' : '')
      : emptyHtml();
  }

  // ---- reading pane ----
  // Dark reading: a light mail is inverted (images re-inverted so photos keep their colours); a mail that
  // is already dark is shown as-is on the app background. `#f3f3ef` inverts to the app's `--bg` #0c0c10.
  const DARK_BG = '#0c0c10';
  const INVERT = 'invert(1) hue-rotate(180deg)';
  const DARK_CSS = `html{background:#f3f3ef;filter:${INVERT}}
    img,video,picture,canvas,iframe,[style*="background-image"],[background]{filter:${INVERT}}`;

  function srcdoc(body, allowImages, original) {
    const img = allowImages ? 'data: cid: https: http:' : 'data: cid:';
    const csp = `default-src 'none'; img-src ${img}; style-src 'unsafe-inline'${allowImages ? ' https: http:' : ''}; font-src data:${allowImages ? ' https:' : ''}`;
    return `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><base target="_blank">
      <style>html{margin:0;padding:0;background:#fff;overflow-y:hidden}body{margin:0;padding:16px;font:14px/1.6 "Pretendard","Segoe UI","Malgun Gothic",sans-serif;color:#1a1a1f;word-break:break-word;overflow-wrap:anywhere}img{max-width:100%;height:auto}table{max-width:100%}</style>
      ${original ? '' : `<style id="ax-dark">${DARK_CSS}</style>`}
      </head><body>${body.html}</body></html>`;
  }

  /** Background the author painted under `el` (null = none, i.e. the default white page). */
  function paintedBg(d, el) {
    for (; el && el !== d.documentElement; el = el.parentElement) {
      const c = d.defaultView.getComputedStyle(el).backgroundColor.match(/[\d.]+/g);
      if (c && (c[3] === undefined || Number(c[3]) > 0.5)) return c.slice(0, 3).map(Number);
    }
    return null;
  }

  /** Samples a grid over the mail; true when most of what you'd see is dark already. */
  function designedDark(d) {
    const w = d.documentElement.scrollWidth;
    const h = Math.min(d.documentElement.scrollHeight, 1600);
    let dark = 0;
    let light = 0;
    for (let i = 1; i <= 6; i++) {
      for (let j = 1; j <= 6; j++) {
        const el = d.elementFromPoint((w * i) / 7, (h * j) / 7);
        if (!el) continue;
        const bg = paintedBg(d, el);
        const lum = bg ? (0.2126 * bg[0] + 0.7152 * bg[1] + 0.0722 * bg[2]) / 255 : 1;
        lum < 0.35 ? dark++ : light++;
      }
    }
    return dark > light;
  }

  const lumOf = (c) => (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255;
  /** The element's own background colour (not inherited), or null when transparent. */
  function ownBg(d, el) {
    const c = d.defaultView.getComputedStyle(el).backgroundColor.match(/[\d.]+/g);
    return c && (c[3] === undefined || Number(c[3]) > 0.5) ? c.slice(0, 3).map(Number) : null;
  }

  function applyDark(d) {
    const style = d.getElementById('ax-dark');
    if (!style || !designedDark(d)) return;
    style.remove();
    d.documentElement.style.background = DARK_BG;
    d.documentElement.style.colorScheme = 'dark'; // dark scrollbars
    // Newsletters often wrap a dark card in a white page/table: clear light wrappers around dark content,
    // keep light boxes that are content themselves (no dark area inside).
    const all = [d.body, ...d.body.querySelectorAll('*')];
    const darkEls = all.filter((el) => {
      const bg = ownBg(d, el);
      return bg && lumOf(bg) < 0.35;
    });
    all.forEach((el) => {
      const bg = ownBg(d, el);
      if (bg && lumOf(bg) >= 0.35 && darkEls.some((x) => x !== el && el.contains(x))) {
        el.style.setProperty('background', 'transparent', 'important');
        el.removeAttribute('bgcolor');
      }
    });
  }

  function fitFrame(f) {
    try {
      const d = f.contentDocument;
      if (!d) return;
      applyDark(d);
      // +20 leaves room for a horizontal scrollbar when a fixed-width newsletter is wider than the pane.
      const wide = d.documentElement.scrollWidth > d.documentElement.clientWidth;
      f.style.height = Math.max(120, d.documentElement.scrollHeight + (wide ? 20 : 0)) + 'px';
      f.classList.add('ready');
      d.addEventListener('click', (e) => {
        const link = e.target.closest && e.target.closest('a[href]');
        if (!link) return;
        e.preventDefault();
        api.invoke('open_link', { url: link.href }).catch((err) => showError(errText(err)));
      });
    } catch (_) {
      /* cross-origin should not happen (allow-same-origin), ignore */
    }
    f.classList.add('ready');
  }

  function renderReader() {
    const el = $('#reader');
    $('#view-mail').classList.toggle('reading', !!m.open);
    if (!m.open) {
      el.innerHTML = `<div class="empty r-empty">${ic('mail')}<p>메일을 선택하세요</p></div>`;
      return;
    }
    const { accountId, uid } = m.open;
    const r = rowOf(accountId, uid);
    const a = accountById(accountId);
    if (!r) {
      el.innerHTML = '<div class="empty r-empty"><p>메일을 찾을 수 없습니다 (다른 곳에서 삭제됨).</p></div>';
      return;
    }
    const b = m.body;
    const k = key(accountId, uid);
    const allow = m.allowImages.has(k) || !!state.settings.show_images;
    // Light theme shows every mail in its own colours; dark theme darkens unless toggled per mail.
    const light = currentTheme() === 'light';
    const original = light || m.original.has(k);
    el.innerHTML = `
      <div class="r-bar">
        <button class="btn ghost sm back" data-act="back" title="목록">${ic('back')}목록</button>
        <div class="actions">
          ${b && b.html && !light ? `<button class="btn sm ${original ? 'primary' : ''}" data-act="colors" title="${original ? '어둡게 보기' : '보낸 사람이 만든 원래 색으로 보기'}">${ic(original ? 'moon' : 'sun')}${original ? '어둡게' : '원본 색'}</button>` : ''}
          <button class="btn sm" data-act="toggle-seen" title="${r.seen ? '안 읽음으로 표시' : '읽음으로 표시'}">${ic(r.seen ? 'mail' : 'mailOpen')}${r.seen ? '안 읽음' : '읽음'}</button>
          <button class="btn sm" data-act="webmail" title="${a ? esc(a.name) : ''} 웹메일에서 열기 (답장은 여기서)">${ic('external')}웹에서 열기</button>
          <button class="btn sm danger" data-act="delete">${ic('trash')}삭제</button>
        </div>
      </div>
      <div class="r-scroll">
        <h1 class="r-h">${esc(r.subject)}</h1>
        <div class="r-meta">
          <div class="avatar" style="--c:${esc(a ? a.color : '')}">${esc((r.from_name || r.from_addr || '?').trim().charAt(0).toUpperCase())}</div>
          <div class="who">
            <div><b>${esc(r.from_name)}</b> <span class="addr">&lt;${esc(r.from_addr)}&gt;</span></div>
            <div class="sub">${a ? `<i class="cdot" style="--c:${esc(a.color)}"></i>${esc(a.name)} · ` : ''}<span class="num">${longTime(r.date)}</span></div>
          </div>
          <button class="btn sm ${r.starred_contact ? 'primary' : ''}" data-act="save-contact" title="${r.starred_contact ? '저장된 연락처' : '연락처에 저장'}">${ic(r.starred_contact ? 'starFill' : 'star')}${r.starred_contact ? '저장됨' : '저장'}</button>
        </div>
        ${b && b.attachments && b.attachments.length ? `<div class="atts">${b.attachments.map((x) => `<span class="att">${ic('clip')}${esc(x.name)} <em class="num">${fmtSize(x.size)}</em></span>`).join('')}</div>` : ''}
        ${b && b.has_remote_images && !allow ? `<div class="imgbar">${ic('image')}<span>외부 이미지를 막았습니다 (추적 방지).</span><button class="btn sm" data-act="images">이미지 표시</button><button class="btn sm ghost" data-act="images-always" title="설정 → 외부 이미지 항상 표시를 켭니다">항상 표시</button></div>` : ''}
        <div class="r-body">${
          !b ? '<div class="loading">불러오는 중…</div>' : b.html ? '<iframe class="mailframe" sandbox="allow-same-origin" title="메일 본문"></iframe>' : `<pre class="plain">${esc(b.text || '(본문 없음)')}</pre>`
        }</div>
      </div>`;
    const f = $('.mailframe', el);
    if (f) {
      f.addEventListener('load', () => fitFrame(f));
      f.srcdoc = srcdoc(b, allow, original);
    }
  }

  async function open(accountId, uid) {
    m.open = { accountId, uid };
    m.body = null;
    if (!rowOf(accountId, uid)) await load();
    renderList();
    renderReader();
    const r = rowOf(accountId, uid);
    const wasUnread = r && !r.seen;
    if (wasUnread) {
      r.seen = true;
      renderList();
    }
    try {
      const body = await api.invoke('get_message', { accountId, uid });
      if (!m.open || m.open.accountId !== accountId || m.open.uid !== uid) return;
      m.body = body;
    } catch (e) {
      if (wasUnread && r) r.seen = false;
      if (m.open && m.open.uid === uid) m.body = { text: `본문을 불러오지 못했습니다.\n${errText(e)}`, attachments: [] };
      showError(errText(e));
      renderList();
    }
    renderReader();
  }

  async function setSeen(keys, seen) {
    const rows = keys.map((k) => rowOf(...unkey(k))).filter(Boolean);
    const before = rows.map((r) => r.seen);
    rows.forEach((r) => (r.seen = seen));
    renderList();
    renderReader();
    try {
      await api.invoke('set_seen', { ids: keys.map(unkey), seen });
    } catch (e) {
      rows.forEach((r, i) => (r.seen = before[i]));
      renderList();
      renderReader();
      showError(errText(e));
    }
  }

  async function remove(keys) {
    const ids = keys.map(unkey);
    const prev = m.rows;
    const gone = new Set(keys);
    m.rows = m.rows.filter((r) => !gone.has(key(r.account_id, r.uid)));
    keys.forEach((k) => m.selected.delete(k));
    if (m.open && gone.has(key(m.open.accountId, m.open.uid))) m.open = null;
    renderList();
    renderReader();
    try {
      await api.invoke('delete_messages', { ids });
    } catch (e) {
      m.rows = prev;
      renderList();
      showError(errText(e));
    }
  }

  async function saveContact() {
    const r = m.open && rowOf(m.open.accountId, m.open.uid);
    if (!r || r.starred_contact) {
      if (r) setView('contacts');
      return;
    }
    try {
      await api.invoke('save_contact', { id: null, name: r.from_name, email: r.from_addr, memo: '' });
      m.rows.filter((x) => x.from_addr === r.from_addr).forEach((x) => (x.starred_contact = true));
      renderList();
      renderReader();
    } catch (e) {
      showError(errText(e));
    }
  }

  // ---- events ----
  let searchTimer;
  $('#search').addEventListener('input', (e) => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      m.query = e.target.value.trim();
      load();
    }, 250);
  });
  $('.filters').addEventListener('click', (e) => {
    const c = e.target.closest('.chip');
    if (!c) return;
    m.filter = c.dataset.filter;
    load();
  });
  $('#from-clear').addEventListener('click', () => {
    m.from = null;
    load();
  });
  $('#rows').addEventListener('click', (e) => {
    const act = e.target.closest('[data-act]');
    if (act && act.dataset.act === 'more') return load(true);
    if (act && act.dataset.act === 'go-settings') return setView('settings');
    const row = e.target.closest('.row');
    if (!row) return;
    const k = row.dataset.k;
    if (e.target.closest('.pick')) {
      e.preventDefault();
      m.selected.has(k) ? m.selected.delete(k) : m.selected.add(k);
      renderList();
      return;
    }
    open(...unkey(k));
  });
  $('#bulk-read').addEventListener('click', () => setSeen([...m.selected], true));
  $('#bulk-unread').addEventListener('click', () => setSeen([...m.selected], false));
  $('#bulk-clear').addEventListener('click', () => {
    m.selected.clear();
    renderList();
  });
  let bulkArm = null;
  $('#bulk-del').addEventListener('click', (e) => {
    const b = e.currentTarget;
    if (bulkArm) {
      clearTimeout(bulkArm);
      bulkArm = null;
      b.classList.remove('confirm');
      remove([...m.selected]);
      return;
    }
    b.classList.add('confirm');
    b.lastChild.textContent = '한 번 더 눌러 삭제';
    bulkArm = setTimeout(() => {
      bulkArm = null;
      b.classList.remove('confirm');
      b.lastChild.textContent = '삭제';
    }, 3000);
  });
  $('#reader').addEventListener('click', (e) => {
    const act = e.target.closest('[data-act]');
    if (!act || !m.open) return;
    const k = key(m.open.accountId, m.open.uid);
    const r = rowOf(m.open.accountId, m.open.uid);
    switch (act.dataset.act) {
      case 'back':
        m.open = null;
        renderList();
        renderReader();
        break;
      case 'toggle-seen':
        if (r) setSeen([k], !r.seen);
        break;
      case 'delete':
        remove([k]);
        break;
      case 'webmail':
        api.invoke('open_webmail', { accountId: m.open.accountId }).catch((err) => showError(errText(err)));
        break;
      case 'images':
        m.allowImages.add(k);
        renderReader();
        break;
      case 'images-always':
        saveSettings({ show_images: true })
          .then(renderReader)
          .catch((err) => showError(errText(err)));
        break;
      case 'colors':
        m.original.has(k) ? m.original.delete(k) : m.original.add(k);
        renderReader();
        break;
      case 'save-contact':
        saveContact();
        break;
    }
  });
  document.addEventListener('keydown', (e) => {
    if (state.view !== 'mail' || e.target.matches('input,textarea,select')) return;
    if (e.key === 'Escape' && m.open) {
      m.open = null;
      renderList();
      renderReader();
    } else if (e.key === 'Delete' && m.open) {
      remove([key(m.open.accountId, m.open.uid)]);
    }
  });

  window.addEventListener('themechange', () => {
    if (m.open) renderReader();
  });

  return {
    render() {
      m.selected.clear();
      if (m.open && state.account && m.open.accountId !== state.account) m.open = null;
      load();
      renderReader();
    },
    refresh() {
      load().then(() => {
        if (m.open && !rowOf(m.open.accountId, m.open.uid)) {
          m.open = null;
          renderReader();
        }
      });
    },
    open,
    setFrom(addr, name) {
      m.from = addr ? { addr, name } : null;
    },
  };
})();
