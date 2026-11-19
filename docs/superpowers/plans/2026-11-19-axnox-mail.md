# AxNox Mail Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Gmail·네이버 여러 계정의 받은편지함을 한 창(통합/계정별)에서 보고, 읽음·삭제를 서버에 반영하고, 새 메일을 알리고, 보낸 사람을 연락처로 저장하는 트레이 상주 데스크톱 앱.

**Architecture:** `src/` 코어 라이브러리(Tauri 비의존)가 IMAP 접속(`MailServer` 트레이트 뒤), MIME 파싱, SQLite 캐시, 동기화 로직을 소유한다. `src-tauri/` 셸은 command·트레이·알림·주기 스케줄러 스레드만 담당한다. `ui/`는 순수 HTML/JS로 command를 호출하고 이벤트로 갱신한다.

**Tech Stack:** Rust 2024(코어)/2021(셸), Tauri 2.12, `imap` 2.4 + `native-tls`, `mail-parser` 0.11, `rusqlite` (bundled), `keyring` 3 (`windows-native`), `chrono`, `serde`; 플러그인 `single-instance`, `window-state`, `autostart`, `opener`; 알림은 `tauri-winrt-notification`(클릭 콜백 필요).

**Spec:** `docs/superpowers/specs/2026-11-19-axnox-mail-design.md`

## Global Constraints

- README 규칙: 창 `decorations:false`, `withGlobalTauri:true`, 프론트에서 `window.__TAURI__`는 `ui/api.js`만 만진다, 색은 `:root` 토큰만.
- `ui/base.css`는 `Axnox_Memo/ui/base.css` 그대로 복사.
- 비밀번호는 keyring(서비스 `axnox-mail`, 사용자 = 계정 id)에만. `accounts.json`에 비밀번호 필드 없음.
- 서버: Gmail `imap.gmail.com:993`, 네이버 `imap.naver.com:993`, TLS.
- 동기화 대상 `INBOX`만. 첫 동기화 최근 30일·최대 300통. 30일 밖은 캐시에서 삭제.
- 확인 주기 선택지 1/3/5/10/30분, 기본 3분.
- 첫 동기화로 들어온 메일은 알림하지 않음. 창이 포커스 상태면 알림 대신 목록 갱신만.
- 휴지통 후보 이름(특수 속성 `\Trash` 없을 때): `[Gmail]/휴지통`, `[Gmail]/Trash`, `Deleted Messages`, `휴지통`.
- 외부 이미지는 기본 차단, 메일별 "이미지 표시"로 허용. 본문 iframe은 `sandbox`(스크립트 금지).
- 데이터 위치 `app_data_dir`: `accounts.json`, `settings.json`, `mail.db`.

## Review Focus

1. 한글 제목·보낸 사람이 `=?EUC-KR?B?…?=` / `=?UTF-8?Q?…?=` 로 인코딩된 네이버 메일 → 깨지지 않고 한글로 표시. (Task 3 `decodes_euc_kr_subject`)
2. 한 계정 비밀번호가 틀리거나 네트워크가 끊김 → 그 계정만 오류 상태, 다른 계정 동기화·캐시 표시는 계속. (Task 5 `check_all_marks_auth_failure_per_account`)
3. 같은 사람이 대소문자 다른 주소(`Kim@Naver.com`)로 보냄 → 연락처 중복 없이 같은 사람으로 인식, ★ 표시. (Task 2 `contact_email_is_case_insensitive`)
4. HTML 본문에 `<script>`·`onload`·외부 `<img>` → 실행 안 되고 이미지는 버튼 전까지 안 불러옴. (Task 3 `html_body_blocks_remote_images`, UI iframe `sandbox`)
5. 웹메일에서 이미 읽거나 지운 메일 → 다음 확인 때 앱에서도 읽음/사라짐. (Task 4 `flags_and_expunges_follow_server`)

---

### Task 1: 프로젝트 골격

**Files:**
- Create: `Cargo.toml`(코어, workspace members `src-tauri`), `src/lib.rs`, `package.json`, `.gitignore`, `src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,src/main.rs,src/lib.rs}`, `src-tauri/icons/*`(Memo 아이콘 복사), `ui/base.css`(복사), `ui/index.html`(빈 셸)

- [ ] **Step 1:** `git init`, Memo의 `package.json`/`tauri.conf.json`/`capabilities` 를 본떠 작성. identifier `com.axnox.mail`, productName `AxNox Mail`, bin 이름 `axnox-mail`, 패키지 `axnox_mail`(코어) / `axnox-mail-app`(셸).
- [ ] **Step 2:** `cargo build -p axnox-mail-app` → 성공. 
- [ ] **Step 3:** Commit `chore: scaffold AxNox Mail`.

### Task 2: 모델·저장소 (`src/model.rs`, `src/store.rs`, `src/config.rs`)

**Interfaces — Produces:**
```rust
pub enum Provider { Gmail, Naver }            // serde "gmail"/"naver"; host() -> &'static str
pub struct Account { id: String, provider: Provider, email: String, name: String, color: String, notify: bool }
pub struct Settings { interval_min: u32 /*3*/, notify: bool /*true*/, notify_contacts_only: bool /*false*/, autostart: bool /*false*/ }
pub struct MsgHeader { uid: u32, from_name: String, from_addr: String, subject: String, date: i64 /*unix*/, seen: bool, snippet: String, has_attach: bool }
pub struct MsgRow { account_id: String, header: MsgHeader, starred_contact: bool }   // list 결과
pub struct Contact { id: i64, name: String, email: String, memo: String, created_at: i64 }
pub enum Filter { All, Unread, Contacts }
pub struct ListQuery { account_id: Option<String>, filter: Filter, query: Option<String>, from_addr: Option<String>, offset: u32, limit: u32 }

// config.rs
pub fn load_accounts(dir:&Path) -> Vec<Account>; pub fn save_accounts(dir:&Path, a:&[Account]) -> io::Result<()>
pub fn load_settings(dir:&Path) -> Settings;     pub fn save_settings(dir:&Path, s:&Settings) -> io::Result<()>
// 쓰기는 tmp 파일 + rename. 손상 파일은 기본값.

// store.rs  (Store 는 Mutex<rusqlite::Connection> 을 감싼다, Send+Sync)
impl Store {
  pub fn open(path:&Path) -> Result<Store>;  pub fn open_memory() -> Result<Store>;
  pub fn sync_state(&self, acct:&str) -> Option<(u32 /*uidvalidity*/, u32 /*max uid*/)>;
  pub fn reset_account(&self, acct:&str, uidvalidity:u32) -> Result<()>;   // 메시지 전부 삭제 + 상태 갱신
  pub fn upsert_headers(&self, acct:&str, h:&[MsgHeader]) -> Result<()>;
  pub fn uids(&self, acct:&str) -> Vec<u32>;
  pub fn apply_flags(&self, acct:&str, seen:&[(u32,bool)]) -> Result<()>;
  pub fn remove(&self, acct:&str, uids:&[u32]) -> Result<()>;
  pub fn prune_before(&self, acct:&str, cutoff:i64) -> Result<()>;
  pub fn list(&self, q:&ListQuery) -> Vec<MsgRow>;                 // date DESC
  pub fn unread_counts(&self) -> HashMap<String,u32>;
  pub fn body(&self, acct:&str, uid:u32) -> Option<String>;  pub fn set_body(&self, acct:&str, uid:u32, json:&str) -> Result<()>;
  pub fn set_seen(&self, acct:&str, uids:&[u32], seen:bool) -> Result<()>;
  pub fn header(&self, acct:&str, uid:u32) -> Option<MsgHeader>;
  pub fn delete_account(&self, acct:&str) -> Result<()>;
  pub fn contacts(&self, q:Option<&str>) -> Vec<Contact>;
  pub fn save_contact(&self, id:Option<i64>, name:&str, email:&str, memo:&str) -> Result<Contact>; // email 소문자 정규화, 중복 시 갱신
  pub fn delete_contact(&self, id:i64) -> Result<()>;
}
```
`Result` = `Result<T, String>` (한국어 오류 문구, UI에 그대로 표시).

- [ ] **Step 1: 실패 테스트 `tests/store.rs`:** `upsert_and_list_newest_first`, `unread_filter`, `contacts_filter_and_star`, `contact_email_is_case_insensitive`(`Kim@Naver.com` 저장 후 `kim@naver.com` 저장 → 1건, 그 주소 메일 `starred_contact==true`), `search_matches_subject_and_sender`, `reset_account_clears_messages`, `prune_before_removes_old`, `config_roundtrip_and_corrupt_file_defaults`.
- [ ] **Step 2:** `cargo test --test store` → 컴파일 실패 확인.
- [ ] **Step 3:** 구현. 스키마: `messages(account_id, uid, from_name, from_addr, subject, date, seen, snippet, has_attach, body, PRIMARY KEY(account_id,uid))`, `sync_state(account_id PK, uidvalidity, max_uid)`, `contacts(id PK, name, email UNIQUE COLLATE NOCASE, memo, created_at)`. `from_addr`는 저장 시 소문자.
- [ ] **Step 4:** `cargo test --test store` → PASS. Commit `feat: message cache, contacts, config`.

### Task 3: MIME 파싱 (`src/parse.rs`)

**Interfaces — Produces:**
```rust
pub fn header_from_raw(uid:u32, seen:bool, raw:&[u8]) -> MsgHeader;   // raw = BODY.PEEK[HEADER] + BODY.PEEK[TEXT]<0.4096> 이어붙임. 잘린 본문이라 snippet 은 최선 노력(실패 시 빈 문자열)
#[derive(Serialize)] pub struct Body { html: Option<String>, text: Option<String>, attachments: Vec<Attach>, has_remote_images: bool }
pub struct Attach { name: String, size: usize }
pub fn body_from_raw(raw:&[u8]) -> Body;
pub fn snippet(text:&str) -> String;     // 공백 정리, 120자
```
- `body_from_raw` 의 html 은 `<script>…</script>` 제거, `on\w+=` 속성 제거, `cid:` 인라인 이미지는 첨부를 `data:` URI로 치환. 외부 이미지 차단은 UI가 iframe CSP로 처리하고, 여기서는 `has_remote_images`(http(s) `src`/`background` 존재 여부)만 계산.

- [ ] **Step 1: 실패 테스트 `tests/parse.rs`** (fixtures `tests/fixtures/*.eml`): `decodes_utf8_b_subject`, `decodes_euc_kr_subject`(제목 `=?EUC-KR?B?x9GxuQ==?=` → `"한국"`), `from_name_falls_back_to_address`, `multipart_prefers_html_keeps_text`, `lists_attachment_names_and_sizes`, `html_body_blocks_remote_images`(script·onload 제거, `has_remote_images==true`), `snippet_collapses_whitespace_and_truncates`.
- [ ] **Step 2:** 실패 확인 → **Step 3:** `mail-parser` 로 구현 → **Step 4:** PASS. Commit `feat: MIME parsing`.

### Task 4: IMAP 계층과 동기화 (`src/imap_client.rs`, `src/sync.rs`)

**Interfaces — Produces:**
```rust
pub trait MailServer {
  fn select_inbox(&mut self) -> Result<(u32 /*uidvalidity*/, u32 /*exists*/)>;
  fn search_since(&mut self, since_unix:i64) -> Result<Vec<u32>>;           // UID SEARCH SINCE
  fn fetch_headers(&mut self, uids:&[u32]) -> Result<Vec<(u32,bool,Vec<u8>)>>; // uid, seen, raw
  fn fetch_flags(&mut self, uids:&[u32]) -> Result<Vec<(u32,bool)>>;        // 서버에 남아 있는 것만 반환
  fn fetch_body(&mut self, uid:u32) -> Result<Vec<u8>>;                     // BODY.PEEK[]
  fn set_seen(&mut self, uids:&[u32], seen:bool) -> Result<()>;
  fn move_to_trash(&mut self, uids:&[u32]) -> Result<()>;
  fn logout(&mut self);
}
pub fn connect(provider:Provider, email:&str, password:&str) -> Result<Box<dyn MailServer>>; // imap_client.rs
pub fn find_trash(folders:&[(String, Vec<String> /*attrs*/)]) -> Option<String>;              // imap_client.rs, 순수 함수

pub struct SyncOutcome { new: Vec<MsgHeader>, first_sync: bool }
pub fn sync_account(srv:&mut dyn MailServer, store:&Store, acct:&str, now:i64) -> Result<SyncOutcome>;
```
`sync_account` 알고리즘: `select_inbox` → 저장된 uidvalidity와 다르거나 없으면 `reset_account` + `first_sync=true` → `search_since(now-30d)` 결과 중 최신 300개 → 캐시에 없는 UID만 `fetch_headers` → `upsert_headers` → 캐시에 있던 UID 전체로 `fetch_flags`, 응답에 없는 UID는 `remove`, 나머지 `apply_flags` → `prune_before(now-30d)`. `new` 는 `first_sync` 가 아닐 때 새로 들어온 헤더.
연결 오류 문구: 인증 실패 → `"로그인 실패: 앱 비밀번호를 확인하세요"`, 그 외 → `"연결 실패: {e}"`.
`move_to_trash`: `capabilities`에 `MOVE`면 `uid_mv`, 아니면 `uid_copy` + `+FLAGS (\Deleted)` + `uid_expunge`(UIDPLUS 없으면 `expunge`). 휴지통 못 찾으면 `"휴지통 폴더를 찾지 못했습니다"`.

- [ ] **Step 1: 실패 테스트 `tests/sync.rs`** — `FakeServer`(테스트 내부, 메모리 메일함) 사용: `first_sync_limits_to_300_recent_and_reports_no_new`, `incremental_reports_only_new`, `uidvalidity_change_resets_cache`, `flags_and_expunges_follow_server`, `prunes_older_than_30_days`, `find_trash_prefers_special_use_then_names`.
- [ ] **Step 2:** 실패 확인 → **Step 3:** 구현(`imap` 2.4 `ClientBuilder` 없이 `imap::connect((host,993), host, &tls)`) → **Step 4:** PASS. Commit `feat: IMAP sync`.

### Task 5: 서비스 계층 (`src/secret.rs`, `src/service.rs`)

**Interfaces — Produces:**
```rust
pub trait Secrets: Send+Sync { fn get(&self,id:&str)->Option<String>; fn set(&self,id:&str,pw:&str)->Result<()>; fn delete(&self,id:&str); }
pub struct KeyringSecrets;  // keyring::Entry::new("axnox-mail", id)
pub type Connector = Box<dyn Fn(Provider,&str,&str)->Result<Box<dyn MailServer>> + Send + Sync>;

#[derive(Serialize)] pub struct AccountView { #[serde(flatten)] account: Account, unread: u32, status: String /*"ok"|"auth"|"offline"|"syncing"*/, error: Option<String>, last_check: Option<i64> }
#[derive(Serialize)] pub struct CheckReport { new: Vec<(String /*acct*/, MsgHeader)>, }

impl Service {
  pub fn new(dir:PathBuf, store:Store, secrets:Box<dyn Secrets>, connect:Connector) -> Service;
  pub fn accounts(&self) -> Vec<AccountView>;
  pub fn test_connection(&self, p:Provider, email:&str, pw:&str) -> Result<()>;
  pub fn add_account(&self, p:Provider, email:&str, pw:&str, name:&str, color:&str) -> Result<Account>; // 테스트 통과 시만, 같은 이메일 중복 거부 "이미 추가된 계정입니다"
  pub fn update_account(&self, id:&str, name:&str, color:&str, notify:bool, pw:Option<&str>) -> Result<Account>;
  pub fn remove_account(&self, id:&str) -> Result<()>;  // 캐시 + 비밀번호 삭제, 연락처 유지
  pub fn check_all(&self) -> CheckReport;                // 계정별 독립, 실패 계정 status 갱신
  pub fn message(&self, acct:&str, uid:u32) -> Result<Body>; // 캐시 없으면 fetch, 읽음 처리(서버+캐시)
  pub fn set_seen(&self, ids:&[(String,u32)], seen:bool) -> Result<()>;
  pub fn delete(&self, ids:&[(String,u32)]) -> Result<()>;
  pub fn store(&self) -> &Store; pub fn settings(&self)->Settings; pub fn save_settings(&self,s:Settings)->Result<()>;
}
pub fn notify_filter(report:&CheckReport, accounts:&[Account], s:&Settings, store:&Store) -> Vec<(String,MsgHeader)>; // 전체 off, 계정 off, 연락처만 옵션 적용
```
- [ ] **Step 1: 실패 테스트 `tests/service.rs`** (가짜 Secrets/Connector): `add_requires_successful_login`, `duplicate_email_rejected`, `remove_deletes_cache_and_secret_keeps_contacts`, `check_all_marks_auth_failure_per_account`, `message_marks_seen_on_server_and_cache`, `notify_filter_respects_account_global_and_contacts_only`, `missing_password_reports_auth_status`.
- [ ] **Step 2:** 실패 → **Step 3:** 구현 → **Step 4:** `cargo test` 전체 PASS. Commit `feat: service layer`.

### Task 6: Tauri 셸

**Files:** `src-tauri/src/{lib.rs,commands.rs,ui.rs,scheduler.rs,toast.rs}`, `src-tauri/capabilities/default.json`

- Commands(이름 = 스펙 §11): `list_accounts`, `add_account{provider,email,password,name,color}`, `update_account{id,name,color,notify,password?}`, `remove_account{id}`, `test_connection{provider,email,password}`, `list_messages{accountId?,filter,query?,fromAddr?,offset}`(limit 100), `get_message{accountId,uid}`, `set_seen{ids:[[acct,uid]],seen}`, `delete_messages{ids}`, `check_now`, `list_contacts{query?}`, `save_contact{id?,name,email,memo}`, `delete_contact{id}`, `get_settings`, `save_settings{settings}`(autostart 플러그인 enable/disable 동기화), `open_webmail{accountId}`(Gmail `https://mail.google.com/mail/u/?authuser={email}`, 네이버 `https://mail.naver.com/`). 네트워크 쓰는 command는 `async` + `spawn_blocking`.
- `scheduler.rs`: 시작 직후 1회, 이후 `interval_min` 마다 `check_all`(설정 변경·`check_now` 시 `Condvar`로 깨움). 각 계정 전후 `sync-status` emit, 끝나면 `mail-updated` emit, 트레이 툴팁 `"AxNox Mail · 안 읽은 메일 N통"`.
- `toast.rs`: `notify_filter` 결과 → 메인 창이 포커스면 생략. 1통: 제목 `보낸 사람`, 본문 `제목`; 여러 통: `새 메일 N통`, 본문 `회사 Gmail 2 · 네이버 1`. `tauri-winrt-notification`, AUMID는 release `com.axnox.mail`, debug `Toast::POWERSHELL_APP_ID`. 클릭 → `show_main` 후 `open-message {accountId,uid}`(1통) 또는 `{}` emit.
- 트레이 메뉴: 열기 / 지금 확인 / 종료. 창 1100×720, 최소 420×520.

- [ ] **Step 1:** 구현 → `cargo build -p axnox-mail-app` 성공. **Step 2:** Commit `feat: tauri shell, scheduler, notifications`.

### Task 7: UI

**Files:** `ui/{index.html,app.css,api.js,icons.js,main.js,mock-tauri.js}`, `ui/views/{mail.js,contacts.js,settings.js}`

- `index.html`: Memo와 같은 `.win/.titlebar/.body`. 사이드바(196px): `모든 계정`(안 읽은 수) + 계정 행(색 점, 이름, 안 읽은 수, 오류 시 `--danger` 점) + 구분선 + `연락처` + `설정` + 하단 status(`마지막 확인 HH:MM` / `확인 중…` / `연결 안 됨`) + `⟳` 버튼.
- `views/mail.js`: 목록(필터 탭 전체/안 읽음/연락처만, 검색 입력 250ms 디바운스, 다중 선택 체크 → 일괄 읽음/삭제, 하단 "더 보기" offset) + 읽기 창. 본문은 `<iframe sandbox="allow-popups allow-popups-to-escape-sandbox">` + `srcdoc`, 앞에 `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: {허용 시 https: http:}; style-src 'unsafe-inline'">` 와 `<base target="_blank">`. 텍스트 메일은 `<pre>` 이스케이프. 버튼: ☆/★ 저장, 이미지 표시(`has_remote_images`일 때만), 웹에서 열기, 읽음 토글, 삭제. 낙관적 갱신 후 실패 시 되돌리고 `showError`. 900px 미만에서 목록/읽기 한 칸 전환(뒤로 버튼).
- `views/contacts.js`: 검색, 목록, 추가/편집 폼(이름·이메일·메모), 삭제 확인(두 번 클릭), 행 클릭 → mail 뷰 `fromAddr` 필터.
- `views/settings.js`: 계정 카드 목록(편집·비밀번호 재입력·삭제) + "계정 추가" 폼(서비스 선택 → 안내 3줄 + 앱 비밀번호 발급 링크: Gmail `https://myaccount.google.com/apppasswords`, 네이버 `https://nid.naver.com/user2/help/myInfoV2?m=viewSecurity` / IMAP 설정 `https://mail.naver.com/` 환경설정 > POP3/IMAP), 연결 테스트 버튼; 확인 주기 select; 알림 토글(전체, 연락처만); 자동 시작 토글.
- `mock-tauri.js`: 위 command 전부를 메모리로 흉내(`?seed=1` 계정 3개·메일 20통·연락처 2명, `?fail=1` 조작 실패, `?empty=1` 계정 없음 상태).
- 계정 없을 때 메일 뷰는 빈 상태 + "설정에서 계정 추가" 버튼.

- [ ] **Step 1:** 구현. **Step 2:** Commit `feat: UI`.

### Task 8: 검증

- [ ] `cargo test` 전체 PASS, `cargo build -p axnox-mail-app` 성공.
- [ ] `ui/`를 정적 서버로 띄워 `?seed=1`, `?empty=1`, `?fail=1` 각각 브라우저 미리보기: 통합/계정별 전환, 읽기, 저장 ★, 일괄 삭제, 설정 폼, 900px·600px 폭, 콘솔 오류 없음.
- [ ] `docs/Smoke/2026-11-19-real-accounts.md`: 실제 계정 스모크 체크리스트(스펙 §12)를 남기고 사용자에게 실행 요청.
- [ ] Commit `test: verification`.
