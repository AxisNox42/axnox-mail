// Contacts: search, add/edit/delete, click → that person's mail across all accounts.
views.contacts = (() => {
  const c = { list: [], query: '', editing: null /* null | 'new' | id */, armed: null };
  const root = $('#view-contacts');

  async function load() {
    try {
      c.list = await api.invoke('list_contacts', { query: c.query || null });
    } catch (e) {
      showError(errText(e));
    }
    render();
  }

  function formHtml(x) {
    return `<form class="c-form card" data-id="${x ? x.id : ''}">
      <div class="grid2">
        <label><span class="label">이름</span><input name="name" value="${esc(x ? x.name : '')}" placeholder="김철수"></label>
        <label><span class="label">이메일</span><input name="email" type="email" value="${esc(x ? x.email : '')}" placeholder="name@example.com" required></label>
      </div>
      <label><span class="label">메모</span><input name="memo" value="${esc(x ? x.memo : '')}" placeholder="회사 동료, 거래처 등"></label>
      <div class="f-actions">
        <button type="button" class="btn ghost" data-act="cancel">취소</button>
        <button type="submit" class="btn primary">${ic('check')}저장</button>
      </div>
    </form>`;
  }

  function render() {
    const rows = c.list
      .map((x) =>
        c.editing === x.id
          ? formHtml(x)
          : `<div class="c-row" data-id="${x.id}">
          <div class="avatar">${esc((x.name || x.email).charAt(0).toUpperCase())}</div>
          <button class="c-main" data-act="mail" title="이 사람이 보낸 메일 보기">
            <b>${esc(x.name)}</b><span class="addr">${esc(x.email)}</span>${x.memo ? `<span class="memo">${esc(x.memo)}</span>` : ''}
          </button>
          <button class="btn ghost sm icon" data-act="edit" title="편집">${ic('edit')}</button>
          <button class="btn ghost sm icon danger ${c.armed === x.id ? 'confirm' : ''}" data-act="del" title="${c.armed === x.id ? '한 번 더 눌러 삭제' : '삭제'}">${ic('trash')}</button>
        </div>`,
      )
      .join('');
    root.innerHTML = `
      <div class="page-head">
        <div><h2>연락처</h2><p>메일에서 ☆ 저장을 누르거나 직접 추가하세요. 누르면 그 사람의 메일만 모아 봅니다.</p></div>
        <div class="actions"><button class="btn primary" data-act="new">${ic('plus')}추가</button></div>
      </div>
      <input class="search" id="c-search" type="search" placeholder="이름·이메일·메모 검색" value="${esc(c.query)}" autocomplete="off">
      ${c.editing === 'new' ? formHtml(null) : ''}
      <div class="c-list">${rows || (c.editing === 'new' ? '' : `<div class="empty">${c.query ? '검색 결과가 없습니다.' : '저장한 연락처가 없습니다.'}</div>`)}</div>`;
    const s = $('#c-search', root);
    s.addEventListener('input', () => {
      clearTimeout(c.t);
      c.t = setTimeout(() => {
        c.query = s.value.trim();
        load().then(() => {
          const n = $('#c-search', root);
          n.focus();
          n.setSelectionRange(n.value.length, n.value.length);
        });
      }, 250);
    });
    const f = $('.c-form', root);
    if (f) {
      const first = f.querySelector('input[name=name]');
      first.focus();
    }
  }

  root.addEventListener('submit', async (e) => {
    e.preventDefault();
    const f = e.target;
    const fd = new FormData(f);
    try {
      await api.invoke('save_contact', {
        id: f.dataset.id ? Number(f.dataset.id) : null,
        name: fd.get('name'),
        email: fd.get('email'),
        memo: fd.get('memo'),
      });
      c.editing = null;
      clearError();
      load();
    } catch (err) {
      showError(errText(err));
    }
  });

  root.addEventListener('click', async (e) => {
    const act = e.target.closest('[data-act]');
    if (!act) return;
    const id = Number((act.closest('[data-id]') || {}).dataset?.id);
    const x = c.list.find((y) => y.id === id);
    switch (act.dataset.act) {
      case 'new':
        c.editing = 'new';
        render();
        break;
      case 'cancel':
        c.editing = null;
        render();
        break;
      case 'edit':
        c.editing = id;
        render();
        break;
      case 'mail':
        if (x) showFrom(x.email, x.name);
        break;
      case 'del':
        if (c.armed !== id) {
          c.armed = id;
          render();
          setTimeout(() => {
            if (c.armed === id) {
              c.armed = null;
              render();
            }
          }, 3000);
          return;
        }
        c.armed = null;
        try {
          await api.invoke('delete_contact', { id });
        } catch (err) {
          showError(errText(err));
        }
        load();
        break;
    }
  });

  return { render: load };
})();
