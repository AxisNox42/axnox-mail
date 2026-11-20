// Browser-preview stand-in for the Tauri bridge. Does nothing inside the real app (window.__TAURI__
// exists there). Flags: ?seed=1 three accounts + sample mail + contacts, ?fail=1 server actions fail,
// ?empty=1 no accounts. Calls are recorded in window.__mockCalls.
(function () {
  if (window.__TAURI__) return;
  const q = new URLSearchParams(location.search);
  const FAIL = q.get('fail') === '1';
  const SEED = q.get('seed') === '1' || (!q.has('empty') && !q.has('seed'));
  const calls = [];
  window.__mockCalls = calls;
  const listeners = {};
  const emit = (evt, payload = null) => (listeners[evt] || []).forEach((f) => f({ payload }));
  const now = Math.floor(Date.now() / 1000);
  const delay = (ms) => new Promise((r) => setTimeout(r, ms));

  let accounts = [];
  let messages = []; // { account_id, uid, from_name, from_addr, subject, date, seen, snippet, has_attach, body }
  let contacts = [];
  let settings = { interval_min: 3, notify: true, notify_contacts_only: false, autostart: false, show_images: false, theme: q.get('theme') || 'dark' };
  let cid = 1;

  if (SEED) {
    accounts = [
      { id: 'g1', provider: 'gmail', email: 'me.work@gmail.com', name: '회사 Gmail', color: '#a0b4ff', notify: true, status: 'ok', error: null, last_check: now - 120 },
      { id: 'g2', provider: 'gmail', email: 'me.home@gmail.com', name: '개인 Gmail', color: '#8fd9b0', notify: true, status: 'ok', error: null, last_check: now - 120 },
      { id: 'n1', provider: 'naver', email: 'me@naver.com', name: '네이버', color: '#ffd68a', notify: true, status: q.get('authfail') === '1' ? 'auth' : 'ok', error: q.get('authfail') === '1' ? '로그인 실패: 앱 비밀번호를 확인하세요' : null, last_check: now - 120 },
    ];
    const sample = [
      ['g1', '김철수', 'kim@company.co.kr', '내일 오전 회의 일정 공유드립니다', '안녕하세요, 내일 10시 3층 회의실에서 분기 리뷰 회의가 있습니다. 자료는 첨부 확인 부탁드립니다.', 0.1, false, true],
      ['n1', '쿠팡', 'no-reply@coupang.com', '[쿠팡] 주문하신 상품이 배송 출발했습니다', '고객님의 주문 상품이 오늘 배송 출발했습니다. 도착 예정일은 내일입니다.', 1.2, false, false],
      ['g2', 'GitHub', 'noreply@github.com', '[GitHub] A new SSH key was added to your account', 'The following SSH key was added to your account. If you believe this key was added in error...', 2.5, true, false],
      ['g1', '이영희', 'lee@company.co.kr', 'Re: 디자인 시안 피드백', '시안 잘 봤습니다. 색상은 좋은데 버튼 간격만 조금 넓혀 주시면 좋겠어요.', 5, true, false],
      ['n1', '네이버페이', 'pay@naver.com', '결제가 완료되었습니다 (12,900원)', '네이버페이 결제 내역을 안내해 드립니다. 상품명: 무선 마우스', 9, true, false],
      ['g2', '엄마', 'mom@daum.net', '주말에 올 거니?', '이번 주말에 시간 되면 집에 들러라. 반찬 해 놨다.', 20, false, false],
      ['g1', 'Notion', 'team@makenotion.com', 'Your weekly digest', 'Here is what happened in your workspace this week: 12 pages edited, 3 comments...', 30, true, false],
      ['n1', '김철수', 'kim@company.co.kr', '개인 메일로도 보내요', '회사 메일이 안 될 때를 대비해서 개인 메일로도 보냅니다.', 50, true, false],
      ['g2', 'Steam', 'noreply@steampowered.com', '위시리스트에 있는 게임이 할인 중입니다', '위시리스트에 있는 게임 2개가 지금 최대 75% 할인 중입니다.', 80, true, false],
      ['g1', '인사팀', 'hr@company.co.kr', '[공지] 연말 휴가 신청 안내', '연말 휴가 신청은 12월 5일까지 인사 시스템에서 해 주세요.', 120, true, true],
    ];
    messages = sample.map(([a, n, addr, subj, snip, hoursAgo, seen, att], i) => ({
      account_id: a,
      uid: 100 + i,
      from_name: n,
      from_addr: addr,
      subject: subj,
      date: now - Math.round(hoursAgo * 3600),
      seen,
      snippet: snip,
      has_attach: att,
      body:
        i === 0
          ? {
              html: `<div style="font-family:sans-serif"><p>안녕하세요,</p><p>내일 <b>10시</b> 3층 회의실에서 분기 리뷰 회의가 있습니다.</p><p><img src="https://example.com/banner.png" alt="배너" width="400" height="80"></p><p><a href="https://example.com/agenda">안건 보기</a></p><p>김철수 드림</p></div>`,
              text: null,
              attachments: [{ name: '분기리뷰_자료.pdf', size: 482113 }],
              has_remote_images: true,
            }
          : i === 2
          ? {
              html: `<table width="100%" bgcolor="#ffffff" cellpadding="0" cellspacing="0"><tr><td align="center"><table width="560" style="background:#000;color:#fff;font-family:sans-serif" cellpadding="24"><tr><td><p style="text-align:center;font-size:22px;color:#4285f4"><b>G</b></p><p>Nox님, 안녕하세요.</p><p>개인 정보 보호 설정이 업데이트됩니다. <a href="https://example.com/settings" style="color:#8ab4f8">첫 번째 설정</a>을 확인하세요.</p><p>감사합니다.<br>Gemini팀</p></td></tr></table></td></tr></table>`,
              text: null,
              attachments: [],
              has_remote_images: false,
            }
          : { html: null, text: snip + '\n\n감사합니다.', attachments: att ? [{ name: '휴가신청서.hwp', size: 23552 }] : [], has_remote_images: false },
    }));
    contacts = [
      { id: cid++, name: '김철수', email: 'kim@company.co.kr', memo: '팀장님', created_at: now },
      { id: cid++, name: '엄마', email: 'mom@daum.net', memo: '', created_at: now },
    ];
  }

  const isContact = (addr) => contacts.some((c) => c.email.toLowerCase() === addr.toLowerCase());
  const unread = (id) => messages.filter((m) => m.account_id === id && !m.seen).length;
  const view = (a) => ({ ...a, unread: unread(a.id) });
  const find = (a, u) => messages.find((m) => m.account_id === a && m.uid === u);
  const serverFail = async () => {
    await delay(150);
    if (FAIL) throw '연결 실패: 서버에 연결할 수 없습니다 (mock)';
  };

  const handlers = {
    list_accounts: () => accounts.map(view),
    async add_account({ provider, email, password, name, color }) {
      await delay(400);
      if (!email.includes('@')) throw '이메일 주소를 입력하세요';
      if (password !== 'ok') throw '로그인 실패: 앱 비밀번호를 확인하세요 (mock: 비밀번호 ok)';
      if (accounts.some((a) => a.email === email.toLowerCase())) throw '이미 추가된 계정입니다';
      const a = { id: 'a' + Date.now(), provider, email: email.toLowerCase(), name: name || (provider === 'gmail' ? 'Gmail' : '네이버'), color: color || '#a0b4ff', notify: true, status: 'ok', error: null, last_check: Math.floor(Date.now() / 1000) };
      accounts.push(a);
      emit('mail-updated');
      return a;
    },
    async update_account({ id, name, color, notify, password }) {
      await delay(200);
      const a = accounts.find((x) => x.id === id);
      if (password && password !== 'ok') throw '로그인 실패: 앱 비밀번호를 확인하세요';
      if (password) Object.assign(a, { status: 'ok', error: null });
      Object.assign(a, { name: name || a.name, color: color || a.color, notify });
      emit('mail-updated');
      return a;
    },
    remove_account({ id }) {
      accounts = accounts.filter((a) => a.id !== id);
      messages = messages.filter((m) => m.account_id !== id);
      emit('mail-updated');
    },
    async test_connection({ password }) {
      await delay(400);
      if (password !== 'ok') throw '로그인 실패: 앱 비밀번호를 확인하세요 (mock: 비밀번호 ok)';
    },
    list_messages({ accountId, filter, query, fromAddr, offset }) {
      let r = messages.filter((m) => !accountId || m.account_id === accountId);
      if (filter === 'unread') r = r.filter((m) => !m.seen);
      if (filter === 'contacts') r = r.filter((m) => isContact(m.from_addr));
      if (fromAddr) r = r.filter((m) => m.from_addr.toLowerCase() === fromAddr.toLowerCase());
      if (query) {
        const ql = query.toLowerCase();
        r = r.filter((m) => (m.subject + m.from_name + m.from_addr).toLowerCase().includes(ql));
      }
      r.sort((a, b) => b.date - a.date);
      return r.slice(offset || 0, (offset || 0) + 100).map(({ body, ...m }) => ({ ...m, starred_contact: isContact(m.from_addr) }));
    },
    async get_message({ accountId, uid }) {
      await serverFail();
      const m = find(accountId, uid);
      if (!m) throw '메일이 서버에 없습니다';
      m.seen = true;
      emit('mail-updated');
      return m.body;
    },
    async set_seen({ ids, seen }) {
      await serverFail();
      ids.forEach(([a, u]) => {
        const m = find(a, u);
        if (m) m.seen = seen;
      });
      emit('mail-updated');
    },
    async delete_messages({ ids }) {
      await serverFail();
      const gone = new Set(ids.map(([a, u]) => a + '\n' + u));
      messages = messages.filter((m) => !gone.has(m.account_id + '\n' + m.uid));
      emit('mail-updated');
    },
    check_now() {
      emit('check-started');
      accounts.forEach((a) => emit('sync-status', view({ ...a, status: 'syncing' })));
      setTimeout(() => {
        const t = Math.floor(Date.now() / 1000);
        accounts.forEach((a) => {
          a.last_check = t;
          emit('sync-status', view(a));
        });
        emit('mail-updated');
      }, 700);
    },
    list_contacts({ query }) {
      const ql = (query || '').toLowerCase();
      return contacts.filter((c) => (c.name + c.email + c.memo).toLowerCase().includes(ql)).sort((a, b) => a.name.localeCompare(b.name));
    },
    save_contact({ id, name, email, memo }) {
      email = (email || '').trim().toLowerCase();
      if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) throw '이메일 주소 형식이 올바르지 않습니다';
      let c = id ? contacts.find((x) => x.id === id) : contacts.find((x) => x.email === email);
      if (!c) {
        c = { id: cid++, created_at: Date.now() / 1000 };
        contacts.push(c);
      }
      Object.assign(c, { name: (name || '').trim() || email.split('@')[0], email, memo: memo || '' });
      emit('mail-updated');
      return c;
    },
    delete_contact({ id }) {
      contacts = contacts.filter((c) => c.id !== id);
      emit('mail-updated');
    },
    get_settings: () => ({ ...settings }),
    async list_fonts() {
      await delay(200);
      return [
        ['Arial', 'Arial'], ['Consolas', 'Consolas'], ['Georgia', 'Georgia'], ['굴림', 'Gulim'], ['궁서', 'Gungsuh'],
        ['나눔고딕', 'NanumGothic'], ['맑은 고딕', 'Malgun Gothic'], ['바탕', 'Batang'], ['Segoe UI', 'Segoe UI'], ['Times New Roman', 'Times New Roman'],
      ].map(([label, name]) => ({ label, name }));
    },
    save_settings({ settings: s }) {
      settings = { ...s };
      document.documentElement.style.zoom = (settings.zoom || 100) / 100; // the app zooms the webview in Rust
      return { ...settings };
    },
    open_webmail() {},
    open_link() {},
    take_warnings: () => [],
  };

  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args = {}) => {
        calls.push([cmd, args]);
        const h = handlers[cmd];
        if (!h) throw `mock: unknown command ${cmd}`;
        return h(args);
      },
    },
    event: {
      listen: async (evt, fn) => {
        (listeners[evt] = listeners[evt] || []).push(fn);
        return () => {};
      },
    },
    window: { getCurrentWindow: () => ({ minimize() {}, toggleMaximize() {}, close() {} }) },
  };
})();
