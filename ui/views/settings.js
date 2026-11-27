// Settings: accounts (add / edit / re-enter password / remove), check interval, notifications, autostart.
views.settings = (() => {
  const root = $('#view-settings');
  const COLORS = ['#a0b4ff', '#8fd9b0', '#ffd68a', '#ff9fc4', '#9fe3ff', '#c9a8ff'];
  const HELP = {
    gmail: {
      steps: ['Google 계정에서 2단계 인증을 켭니다.', '아래 링크에서 앱 비밀번호를 만듭니다 (앱 이름은 아무거나, 예: AxNox Mail).', '나온 16자리 비밀번호를 여기에 붙여 넣습니다. IMAP은 Gmail에서 기본으로 켜져 있습니다.'],
      links: [['앱 비밀번호 만들기', 'https://myaccount.google.com/apppasswords']],
    },
    naver: {
      steps: ['네이버 메일 → 환경설정 → POP3/IMAP 설정에서 IMAP/SMTP 사용을 켭니다.', '2단계 인증을 쓰면 네이버 내정보 → 보안설정 → 2단계 인증 관리 → 애플리케이션 비밀번호에서 새로 만듭니다. 안 쓰면 네이버 비밀번호를 그대로 씁니다.', '이메일은 아이디@naver.com 형식으로 입력합니다.'],
      links: [
        ['네이버 메일 열기', 'https://mail.naver.com/'],
        ['네이버 내정보', 'https://nid.naver.com/'],
      ],
    },
  };
  const s = { fonts: null, fontOpen: false, fontQuery: '', settings: null, adding: false, provider: 'gmail', editing: null, busy: false, armed: null, msg: null };

  async function load() {
    try {
      s.settings = state.settings = await api.invoke('get_settings');
    } catch (e) {
      showError(errText(e));
    }
    render();
  }

  function statusPill(a) {
    if (a.status === 'auth') return '<span class="pill bad">로그인 실패</span>';
    if (a.status === 'offline') return '<span class="pill bad">연결 안 됨</span>';
    if (a.status === 'syncing') return '<span class="pill work">확인 중</span>';
    if (a.status === 'ok') return '<span class="pill ok">정상</span>';
    return '<span class="pill">확인 전</span>';
  }

  function colorPicker(name, cur) {
    return `<div class="swatches">${COLORS.map((c) => `<label class="sw" style="--c:${c}"><input type="radio" name="${name}" value="${c}" ${c === cur ? 'checked' : ''}><span></span></label>`).join('')}</div>`;
  }

  function accountCard(a) {
    if (s.editing === a.id) {
      return `<form class="acct-card card editing" data-form="edit" data-id="${esc(a.id)}">
        <div class="ac-head"><i class="cdot" style="--c:${esc(a.color)}"></i><b>${esc(a.email)}</b></div>
        <div class="grid2">
          <label><span class="label">표시 이름</span><input name="name" value="${esc(a.name)}"></label>
          <label><span class="label">새 앱 비밀번호 (바꿀 때만)</span><input name="password" type="password" autocomplete="new-password" placeholder="비워 두면 그대로"></label>
        </div>
        <span class="label">색</span>${colorPicker('color', a.color)}
        <label class="toggle-row"><input type="checkbox" name="notify" ${a.notify ? 'checked' : ''}><span class="tg"></span>이 계정의 새 메일 알림</label>
        <div class="f-actions">
          <button type="button" class="btn ghost" data-act="cancel-edit">취소</button>
          <button type="submit" class="btn primary" ${s.busy ? 'disabled' : ''}>${s.busy ? '확인 중…' : '저장'}</button>
        </div>
      </form>`;
    }
    return `<div class="acct-card card" data-id="${esc(a.id)}">
      <div class="ac-head">
        <i class="cdot" style="--c:${esc(a.color)}"></i>
        <div class="ac-name"><b>${esc(a.name)}</b><span class="addr">${esc(a.email)} · ${a.provider === 'gmail' ? 'Gmail' : '네이버'}</span></div>
        ${statusPill(a)}
      </div>
      ${a.error ? `<div class="ac-err">${esc(a.error)}</div>` : ''}
      <div class="ac-actions">
        <span class="note">${a.notify ? '알림 켬' : '알림 끔'}</span>
        <button class="btn sm" data-act="edit">${ic('edit')}${a.status === 'auth' ? '비밀번호 다시 입력' : '편집'}</button>
        <button class="btn sm danger ${s.armed === a.id ? 'confirm' : ''}" data-act="remove">${ic('trash')}${s.armed === a.id ? '한 번 더 눌러 삭제' : '삭제'}</button>
      </div>
    </div>`;
  }

  function addForm() {
    const h = HELP[s.provider];
    return `<form class="acct-card card editing" data-form="add">
      <div class="seg">
        <button type="button" class="${s.provider === 'gmail' ? 'on' : ''}" data-act="prov" data-p="gmail">Gmail</button>
        <button type="button" class="${s.provider === 'naver' ? 'on' : ''}" data-act="prov" data-p="naver">네이버</button>
      </div>
      <ol class="help">${h.steps.map((x) => `<li>${esc(x)}</li>`).join('')}</ol>
      <div class="help-links">${h.links.map(([t, u]) => `<button type="button" class="btn sm" data-act="link" data-url="${esc(u)}">${ic('external')}${esc(t)}</button>`).join('')}</div>
      <div class="grid2">
        <label><span class="label">이메일</span><input name="email" type="email" required placeholder="${s.provider === 'gmail' ? 'name@gmail.com' : 'id@naver.com'}" autocomplete="off"></label>
        <label><span class="label">앱 비밀번호</span><input name="password" type="password" required autocomplete="new-password"></label>
      </div>
      <label><span class="label">표시 이름 (선택)</span><input name="name" placeholder="${s.provider === 'gmail' ? '회사 Gmail' : '네이버'}"></label>
      <span class="label">색</span>${colorPicker('color', COLORS[state.accounts.length % COLORS.length])}
      ${s.msg ? `<div class="form-msg ${s.msg.ok ? 'ok' : 'bad'}">${esc(s.msg.text)}</div>` : ''}
      <div class="f-actions">
        <button type="button" class="btn ghost" data-act="cancel-add">취소</button>
        <button type="button" class="btn" data-act="test" ${s.busy ? 'disabled' : ''}>연결 테스트</button>
        <button type="submit" class="btn primary" ${s.busy ? 'disabled' : ''}>${s.busy ? '연결 중…' : '추가'}</button>
      </div>
    </form>`;
  }

  // Wording that differs between Windows and macOS.
  const MAC = document.documentElement.classList.contains('mac');
  const OS = MAC
    ? { vault: '키체인', notify: '알림', start: '로그인할 때 메뉴 막대에서 실행', resident: '창을 닫아도 메뉴 막대에서 계속 확인합니다. 완전히 끄려면 메뉴 막대 아이콘 → 종료.', system: '시스템: macOS 설정(화면 모드)을' }
    : { vault: 'Windows 자격 증명 관리자', notify: 'Windows 알림', start: 'Windows 시작 시 트레이에서 실행', resident: '창을 닫아도 트레이에서 계속 확인합니다. 완전히 끄려면 트레이 아이콘 → 종료.', system: '시스템: Windows 설정(앱 모드)을' };

  function render() {
    const st = s.settings || { interval_min: 3, notify: true, notify_contacts_only: false, autostart: false };
    root.innerHTML = `
      <div class="page-head"><div><h2>설정</h2><p>비밀번호는 ${OS.vault}에만 저장됩니다.</p></div></div>
      <div class="set-sec">
        <div class="sec-head"><span class="label">계정</span>${s.adding ? '' : `<button class="btn sm primary" data-act="add">${ic('plus')}계정 추가</button>`}</div>
        ${s.adding ? addForm() : ''}
        ${state.accounts.map(accountCard).join('')}
        ${!state.accounts.length && !s.adding ? '<div class="empty">Gmail이나 네이버 계정을 추가하세요.</div>' : ''}
      </div>
      <div class="set-sec">
        <span class="label">확인 · 알림</span>
        <div class="card set-card">
          <div class="set-row"><span>새 메일 확인 간격</span>
            <select id="interval">${[1, 3, 5, 10, 30].map((n) => `<option value="${n}" ${n === st.interval_min ? 'selected' : ''}>${n}분</option>`).join('')}</select></div>
          <label class="toggle-row"><input type="checkbox" id="notify" ${st.notify ? 'checked' : ''}><span class="tg"></span>새 메일이 오면 ${OS.notify}</label>
          <label class="toggle-row ${st.notify ? '' : 'dim'}"><input type="checkbox" id="contacts-only" ${st.notify_contacts_only ? 'checked' : ''} ${st.notify ? '' : 'disabled'}><span class="tg"></span>저장한 연락처의 메일만 알림</label>
          <label class="toggle-row"><input type="checkbox" id="autostart" ${st.autostart ? 'checked' : ''}><span class="tg"></span>${OS.start}</label>
          <p class="note">${OS.resident}</p>
        </div>
      </div>
      <div class="set-sec">
        <span class="label">화면</span>
        <div class="card set-card">
          <div class="set-row"><span>테마</span>
            <div class="seg" id="theme">${[['dark', '다크'], ['light', '라이트'], ['system', '시스템']].map(([v, t]) => `<button type="button" class="${(st.theme || 'dark') === v ? 'on' : ''}" data-act="theme" data-t="${v}">${t}</button>`).join('')}</div></div>
          <p class="note">${OS.system} 따라 자동으로 바뀝니다. 라이트에서는 메일을 보낸 사람이 만든 원래 색으로 보여 줍니다.</p>
          <div class="set-row"><span>글꼴</span>
            <div class="actions">
              ${st.font ? '<button type="button" class="btn sm ghost" data-act="font-reset">기본으로</button>' : ''}
              <button type="button" class="btn sm ${s.fontOpen ? 'primary' : ''}" data-act="font-open"><span class="font-cur" style="font-family:${esc(fontStack())}">${esc(fontLabel(st.font))}</span>${ic('search')}</button>
            </div></div>
          ${s.fontOpen ? fontPicker() : ''}
          <div class="set-row"><span>화면 크기</span>
            <div class="zoom">
              <button type="button" class="btn sm" data-act="zoom" data-d="-1" title="작게 (Ctrl -)" ${(st.zoom || 100) <= ZOOMS[0] ? 'disabled' : ''}>−</button>
              <span class="num">${st.zoom || 100}%</span>
              <button type="button" class="btn sm" data-act="zoom" data-d="1" title="크게 (Ctrl +)" ${(st.zoom || 100) >= ZOOMS[ZOOMS.length - 1] ? 'disabled' : ''}>+</button>
              ${(st.zoom || 100) !== 100 ? '<button type="button" class="btn sm ghost" data-act="zoom" data-d="0" title="Ctrl 0">100%로</button>' : ''}
            </div></div>
          <p class="note">메일 본문까지 함께 커집니다. Ctrl + 마우스 휠, Ctrl + / − / 0 으로도 바꿀 수 있습니다.</p>
        </div>
      </div>
      <div class="set-sec">
        <span class="label">메일 보기</span>
        <div class="card set-card">
          <label class="toggle-row"><input type="checkbox" id="show-images" ${st.show_images ? 'checked' : ''}><span class="tg"></span>외부 이미지 항상 표시</label>
          <p class="note">끄면 메일을 열 때마다 이미지를 막고 "이미지 표시"를 눌러야 보입니다. 광고 메일이 열람 여부를 알 수 있는 추적 이미지도 막아 줍니다.</p>
        </div>
      </div>`;
    if (s.adding) {
      const em = root.querySelector('[data-form=add] input[name=email]');
      if (em && !em.value) em.focus();
    }
  }

  function fontLabel(name) {
    if (!name) return '기본 (Pretendard · 맑은 고딕)';
    const f = (s.fonts || []).find((x) => x.name === name);
    return f ? f.label : name;
  }

  function fontMatches() {
    const q = s.fontQuery.trim().toLowerCase();
    return (s.fonts || []).filter((f) => !q || f.label.toLowerCase().includes(q) || f.name.toLowerCase().includes(q));
  }

  function fontRows() {
    if (!s.fonts) return '<div class="loading">글꼴 목록을 읽는 중…</div>';
    const list = fontMatches();
    if (!list.length) return '<div class="empty">맞는 글꼴이 없습니다.</div>';
    const cur = (s.settings || {}).font || '';
    const rows = list.slice(0, 300).map(
      (f) => `<button type="button" class="font-opt ${f.name === cur ? 'on' : ''}" data-act="font-pick" data-name="${esc(f.name)}">
        <span style="font-family:'${esc(f.name.replace(/'/g, ''))}'">${esc(f.label)}</span>${f.label !== f.name ? `<em>${esc(f.name)}</em>` : ''}${f.name === cur ? ic('check') : ''}</button>`,
    );
    return rows.join('') + (list.length > 300 ? `<p class="note">${list.length - 300}개 더 있음 — 검색어를 더 입력하세요.</p>` : '');
  }

  function fontPicker() {
    return `<div class="font-pick">
      <input class="search" id="font-q" placeholder="글꼴 검색 (예: 나눔, Noto, 고딕)" value="${esc(s.fontQuery)}" autocomplete="off" spellcheck="false">
      <div class="font-list" id="font-list">${fontRows()}</div>
      <p class="note">${s.fonts ? `설치된 글꼴 ${s.fonts.length}개 · ` : ''}글꼴 이름이 그 글꼴 모양으로 보입니다.</p>
    </div>`;
  }

  function focusFontSearch() {
    const q = $('#font-q', root);
    if (q) {
      q.focus();
      q.setSelectionRange(q.value.length, q.value.length);
    }
  }

  async function openFonts() {
    s.fontOpen = !s.fontOpen;
    render();
    if (!s.fontOpen) return;
    focusFontSearch();
    if (s.fonts) return;
    try {
      s.fonts = await api.invoke('list_fonts');
    } catch (err) {
      s.fonts = [];
      showError(errText(err));
    }
    render();
    focusFontSearch();
  }

  async function setFont(name) {
    try {
      s.settings = await saveSettings({ font: name });
      clearError();
    } catch (err) {
      showError(errText(err));
    }
    const top = ($('#font-list', root) || {}).scrollTop || 0;
    render();
    const l = $('#font-list', root);
    if (l) l.scrollTop = top;
  }

  async function saveForm() {
    try {
      s.settings = await saveSettings({
        interval_min: Number($('#interval', root).value),
        notify: $('#notify', root).checked,
        notify_contacts_only: $('#contacts-only', root).checked,
        autostart: $('#autostart', root).checked,
        show_images: $('#show-images', root).checked,
      });
      clearError();
    } catch (e) {
      showError(errText(e));
    }
    render();
  }

  function formVals(f) {
    const fd = new FormData(f);
    return { email: (fd.get('email') || '').trim(), password: fd.get('password') || '', name: fd.get('name') || '', color: fd.get('color') || '', notify: !!fd.get('notify') };
  }

  async function busy(fn) {
    s.busy = true;
    render();
    try {
      await fn();
    } finally {
      s.busy = false;
      render();
    }
  }

  // App passwords have no spaces; Google shows them as "abcd efgh ijkl mnop". Drop spaces as typed/pasted
  // (Rust strips them again before use).
  root.addEventListener('input', (e) => {
    const t = e.target;
    if (t.id === 'font-q') {
      s.fontQuery = t.value;
      $('#font-list', root).innerHTML = fontRows();
      return;
    }
    if (t.name !== 'password' || !/\s/.test(t.value)) return;
    const pos = t.selectionStart - (t.value.slice(0, t.selectionStart).match(/\s/g) || []).length;
    t.value = t.value.replace(/\s+/g, '');
    t.setSelectionRange(pos, pos);
  });

  root.addEventListener('change', (e) => {
    if (e.target.matches('#interval,#notify,#contacts-only,#autostart,#show-images')) saveForm();
  });

  root.addEventListener('submit', async (e) => {
    e.preventDefault();
    const f = e.target;
    const v = formVals(f);
    if (f.dataset.form === 'add') {
      s.msg = null;
      await busy(async () => {
        try {
          await api.invoke('add_account', { provider: s.provider, email: v.email, password: v.password, name: v.name, color: v.color });
          s.adding = false;
          clearError();
          await loadAccounts();
        } catch (err) {
          s.msg = { ok: false, text: errText(err) };
          s.keep = v;
        }
      });
      restore();
    } else if (f.dataset.form === 'edit') {
      await busy(async () => {
        try {
          await api.invoke('update_account', { id: f.dataset.id, name: v.name, color: v.color, notify: v.notify, password: v.password || null });
          s.editing = null;
          clearError();
          await loadAccounts();
        } catch (err) {
          showError(errText(err));
        }
      });
    }
  });

  /** Re-fill the add form after a re-render (failed attempt keeps what was typed). */
  function restore() {
    const f = root.querySelector('[data-form=add]');
    if (!f || !s.keep) return;
    f.email.value = s.keep.email;
    f.password.value = s.keep.password;
    f.name.value = s.keep.name;
    s.keep = null;
  }

  root.addEventListener('click', async (e) => {
    const act = e.target.closest('[data-act]');
    if (!act) return;
    const id = (act.closest('[data-id]') || {}).dataset?.id;
    switch (act.dataset.act) {
      case 'font-open':
        openFonts();
        break;
      case 'font-pick':
        setFont(act.dataset.name);
        break;
      case 'font-reset':
        setFont('');
        break;
      case 'zoom':
        stepZoom(Number(act.dataset.d));
        break;
      case 'theme':
        try {
          s.settings = await saveSettings({ theme: act.dataset.t });
          clearError();
        } catch (err) {
          showError(errText(err));
        }
        render();
        break;
      case 'add':
        s.adding = true;
        s.msg = null;
        render();
        break;
      case 'cancel-add':
        s.adding = false;
        render();
        break;
      case 'prov': {
        const f = root.querySelector('[data-form=add]');
        s.keep = f ? formVals(f) : null;
        s.provider = act.dataset.p;
        s.msg = null;
        render();
        restore();
        break;
      }
      case 'link':
        api.invoke('open_link', { url: act.dataset.url }).catch((err) => showError(errText(err)));
        break;
      case 'test': {
        const f = root.querySelector('[data-form=add]');
        const v = formVals(f);
        s.msg = null;
        await busy(async () => {
          try {
            await api.invoke('test_connection', { provider: s.provider, email: v.email, password: v.password });
            s.msg = { ok: true, text: '연결 성공! 추가를 누르세요.' };
          } catch (err) {
            s.msg = { ok: false, text: errText(err) };
          }
          s.keep = v;
        });
        restore();
        break;
      }
      case 'edit':
        s.editing = id;
        render();
        break;
      case 'cancel-edit':
        s.editing = null;
        render();
        break;
      case 'remove':
        if (s.armed !== id) {
          s.armed = id;
          render();
          setTimeout(() => {
            if (s.armed === id) {
              s.armed = null;
              render();
            }
          }, 3000);
          return;
        }
        s.armed = null;
        try {
          await api.invoke('remove_account', { id });
          await loadAccounts();
        } catch (err) {
          showError(errText(err));
        }
        render();
        break;
    }
  });

  window.addEventListener('settingschange', () => {
    s.settings = state.settings;
    if (state.view === 'settings') render();
  });

  return { render: load };
})();
