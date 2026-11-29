# Auto Writer Rust Rewrite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Python/PySide6 Auto Writer with a behavior-identical Rust/egui exe, released as v2.0.0 on the same GitHub repo.

**Architecture:** One binary crate. Win32 wrappers (`src/win/`) under a testable typing engine that writes to a `KeyOutput` trait; a UI-free `Flow` state machine (idle/countdown/typing) driven by the eframe `App`; background threads (typing, focus poll, F10 hotkey, updater) talk to the UI via `mpsc` + atomics. Countdown overlay is a raw Win32 no-activate window.

**Tech Stack:** Rust 1.99 (stable, MSVC), eframe/egui, `windows` crate, unicode-normalization, winreg, ureq (rustls) + serde_json, sha2, winres (build).

**Spec:** [docs/superpowers/specs/2026-11-29-rust-rewrite-design.md](../specs/2026-11-29-rust-rewrite-design.md). The Python sources under `app/` are the behavioral reference. Read the matching Python file before each task; they are deleted in Task 1 but stay readable via `git show main:app/...`.

## Global Constraints

- Branch `rust-rewrite`; one commit per task; commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- `Cargo.toml` `version = "2.0.0"`; `APP_VERSION = env!("CARGO_PKG_VERSION")`.
- `GITHUB_REPO = "coraspirin/AutoWriter"`. The release asset is a `.exe`, the tag is `v2.0.0`, and the asset name stays `AutoWriter.exe`.
- APP_NAME `"Coraspirin Auto Writer"`, WINDOW_TITLE `"Coraspirin | Auto Writer"`, min window 640×580.
- SAFE_PROFILE: cps 5..=40, default 25, key_hold 12 ms, line_break_extra 150 ms, burst every 50 chars, burst_pause 100 ms.
- TARGET_LAYOUTS: `auto`→("Otomatik", None), `tr_q`→("TR-Q", "0000041F"), `us`→("US-US", "00000409"); default `auto`.
- TAB_WIDTH 4, COUNTDOWN 4 s, focus poll 250 ms, progress emit ≥50 ms apart, F10 (VK 0x79) stop hotkey id 2, update check 3 s after start, modifier-release wait 2 s, SendInput 3 retries / 10 ms.
- Registry `HKCU\Software\Coraspirin\AutoWriter`, values `cps`, `clear_auto_indent`, `target_layout`. Delete `mode`, `expand_tabs`, `tab_width`.
- Single-instance mutex name `CoraspirinAutoWriter_singleton`; update restart arg `--updated-from-pid <pid>`; update temp dir `%TEMP%\AutoWriterUpdate`.
- All user-facing strings: copy the Turkish text verbatim from the Python source.
- `cargo clippy --all-targets -- -D warnings` clean at every commit. Release profile: `opt-level=3, lto=true, codegen-units=1, strip=true`, panic stays `unwind`.

## Review Focus

1. **Typing aborted mid-key (cancel, focus change, SendInput error)** → no Shift/AltGr is left held on the target. Owned by Task 4 (test `cancel_mid_text_releases_and_stops`).
2. **Text with `\r\n`, a lone `\r`, tabs mid-line, and decomposed `c`+U+0327** → typed text matches the editor exactly (CRLF→LF, tab to the next 4-column stop, NFC `ç`). Owned by Task 2.
3. **Registry values written by Qt as REG_SZ ("true", "25") or missing/garbage** → load without panic, clamp cps to 5..=40, unknown layout → `auto`. Owned by Task 6.
4. **F10 or Close pressed during countdown vs during typing** → countdown cancels at once. Typing sets cancel and the UI shows "Durduruluyor..."/"Kapatılıyor..."; quit happens on finish. Owned by Task 8 Flow tests.
5. **GitHub JSON with no `.exe` asset, missing `digest`, or tag like `v2.0.0-beta`** → no update offered / no hash check / version parses as 2.0.0. Owned by Task 7.

---

### Task 1: Scaffold the crate and remove Python

**Files:**
- Delete: `app/`, `main.py`, `*.spec`, `requirements.txt`, tracked `RDPPaste.exe`, `dist/` (untrack with `git rm -r --cached dist` if needed)
- Create: `Cargo.toml`, `.gitignore` (add `/target`, `__pycache__/`, `dist/`), `src/main.rs`, `src/config.rs`

**Interfaces:**
- Produces: `config::{APP_VERSION, APP_NAME, WINDOW_TITLE, GITHUB_REPO, TypingProfile, SAFE_PROFILE, TYPE_CPS_MIN, TARGET_LAYOUTS: &[(&str /*key*/, &str /*label*/, Option<&str> /*klid*/)], TARGET_LAYOUT_DEFAULT, TAB_WIDTH, COUNTDOWN_SECONDS, FOCUS_POLL, PROGRESS_EMIT_INTERVAL, UPDATE_CHECK_DELAY, VK_F10, HOTKEY_ID_STOP, HOTKEY_STOP_LABEL = "F10", CLEAR_AUTO_INDENT_DEFAULT = true}`. Durations are `std::time::Duration`.
- `TypingProfile { cps_max: u32, cps_default: u32, key_hold: Duration, line_break_extra: Duration, burst_size: usize, burst_pause: Duration }`

- [ ] **Step 1:** `git rm` the Python files. Add dependencies with `cargo add eframe windows unicode-normalization winreg ureq serde --features serde/derive serde_json sha2` and `cargo add --build winres`. Enable the needed `windows` features: `Win32_Foundation, Win32_UI_Input_KeyboardAndMouse, Win32_UI_WindowsAndMessaging, Win32_Media, Win32_System_Threading, Win32_Graphics_Gdi, Win32_System_LibraryLoader, Win32_UI_TextServices`.
- [ ] **Step 2:** Write `config.rs` with the Global Constraints values. Make `main.rs` (`#![windows_subsystem = "windows"]`) open an empty eframe window titled WINDOW_TITLE at min size 640×580.
- [ ] **Step 3:** Run `cargo build` and `cargo clippy --all-targets -- -D warnings`. Expected: both succeed and the window opens with `cargo run`.
- [ ] **Step 4:** Commit `chore: Rust iskeleti, Python kaynakları kaldırıldı`.

### Task 2: Text preparation (pure)

**Files:** Create `src/text.rs` (tests in-module)

**Interfaces:**
- Produces: `pub fn prepare_text(raw: &str) -> String`. It turns `\r\n`/`\r` into `\n`, expands tabs to `TAB_WIDTH` columns with Python `expandtabs` semantics (the column resets at `\n` and counts `char`s), then applies NFC. Returns `""` for empty input.

- [ ] **Step 1: Failing tests**
```rust
assert_eq!(prepare_text("a\r\nb\rc"), "a\nb\nc");
assert_eq!(prepare_text("\tx"), "    x");
assert_eq!(prepare_text("ab\tx"), "ab  x");
assert_eq!(prepare_text("abcd\tx"), "abcd    x");
assert_eq!(prepare_text("ab\n\tx"), "ab\n    x");
assert_eq!(prepare_text("c\u{0327}"), "ç");
assert_eq!(prepare_text("c\u{0327}\tx"), "ç   x"); // decomposed char counts as one column
assert_eq!(prepare_text(""), "");
```
- [ ] **Step 2:** `cargo test text` → FAIL (not defined).
- [ ] **Step 3:** Implement. Apply NFC **first**, then CRLF handling and expandtabs, so decomposed chars count as one column.
- [ ] **Step 4:** `cargo test text` → PASS.
- [ ] **Step 5:** Commit `feat: metin hazırlama (CRLF, expandtabs, NFC)`.

### Task 3: Win32 layer: timing, layout, input

**Files:** Create `src/win/mod.rs`, `src/win/timing.rs`, `src/win/layout.rs`, `src/win/input.rs`, `src/win/window.rs`. Tests are in-module and run against real Windows APIs (no SendInput in tests).

**Interfaces:**
- `timing`: `pub struct TimerResolution;` (`new()` calls `timeBeginPeriod(1)`, `Drop` calls `timeEndPeriod(1)`); `pub fn precise_sleep(d: Duration)` (sleep until ≤1.5 ms left, then spin on `Instant`).
- `layout`: `pub struct ActiveLayout { pub hkl: HKL, unload_on_drop: bool }` with `pub fn acquire(klid: Option<&str>) -> ActiveLayout`. It ports `TargetLayout`: `LoadKeyboardLayoutW(klid, KLF_NOTELLSHELL)` without activating, unloads on Drop only if it was not in `GetKeyboardLayoutList` before, and falls back to `GetKeyboardLayout(0)`. Also `pub fn detect_dead_keys(chars: impl IntoIterator<Item=char>, hkl: HKL) -> HashSet<char>` (port it including the space flush).
- `input`: `pub struct KeyStroke { pub scan: u16, pub extended: bool, pub shift: bool, pub altgr: bool }`; `pub fn resolve_char(ch: char, hkl: HKL) -> Option<KeyStroke>` (`VkKeyScanExW` + `MapVirtualKeyExW(MAPVK_VK_TO_VSC_EX)`; `None` on -1, on 0 scan, or on chars outside the BMP); `pub fn send_keystroke(k: KeyStroke, hold: Duration) -> Result<(), InputError>`; `pub fn send_scancode(scan: u16, extended: bool, shift: bool, hold: Duration) -> Result<(), InputError>`; `pub fn send_unicode(ch: char, hold: Duration) -> Result<(), InputError>` (surrogate pairs in one call); `pub fn held_modifiers() -> Vec<u16>`; `pub fn release_modifier_keys()`; `pub fn release_injected_modifiers()`. Constants: `SC_TAB 0x0F, SC_RETURN 0x1C, SC_LSHIFT 0x2A, SC_HOME 0x47, SC_DELETE 0x53, SC_RMENU 0x38, SC_SPACE 0x39`. Press/release order and "release always sent even if press/hold failed" exactly as `_press_and_release`/`send_character_as_scancode`. `send_input` retries only the unsent remainder (3 tries, 10 ms). `InputError(String)` implements Display with the Python message text.
- `window`: `foreground() -> isize`, `is_window(isize) -> bool`, `restore(isize) -> bool`, `find_by_title(&str) -> isize`.

- [ ] **Step 1: Failing tests** (layouts loaded via `ActiveLayout::acquire(Some(..))`)
```rust
// US
let us = ActiveLayout::acquire(Some("00000409"));
assert_eq!(resolve_char('a', us.hkl), Some(KeyStroke{scan:0x1E, extended:false, shift:false, altgr:false}));
assert_eq!(resolve_char('A', us.hkl).unwrap().shift, true);
assert_eq!(resolve_char('😀', us.hkl), None);
// TR-Q
let tr = ActiveLayout::acquire(Some("0000041F"));
let at = resolve_char('@', tr.hkl).unwrap(); assert!(at.altgr && !at.shift);
assert!(resolve_char('ş', tr.hkl).is_some());
assert!(detect_dead_keys(['^','a'], tr.hkl).contains(&'^'));
assert!(!detect_dead_keys(['^','a'], tr.hkl).contains(&'a'));
assert!(detect_dead_keys(['^'], us.hkl).is_empty());
// timing
let t = Instant::now(); precise_sleep(Duration::from_millis(5)); let e = t.elapsed();
assert!(e >= Duration::from_millis(5) && e < Duration::from_millis(8)); // under TimerResolution
```
- [ ] **Step 2:** `cargo test win::` → FAIL.
- [ ] **Step 3:** Implement the modules as specified.
- [ ] **Step 4:** `cargo test win::` → PASS. Afterwards the user's active layout and layout list are unchanged (Drop unloads).
- [ ] **Step 5:** Commit `feat: Win32 giriş, klavye düzeni ve zamanlama katmanı`.

### Task 4: Typing engine

**Files:** Create `src/typing.rs`

**Interfaces:**
- Consumes: Task 1 `TypingProfile`, Task 3 `win::*`.
- Produces:
```rust
pub enum Special { Enter, Tab, Space, ShiftHome, Delete }
pub trait KeyOutput {
    fn special(&mut self, k: Special, hold: Duration) -> Result<(), InputError>;
    fn scancode_char(&mut self, ch: char, hold: Duration) -> Result<bool, InputError>; // false = not in layout
    fn unicode_char(&mut self, ch: char, hold: Duration) -> Result<(), InputError>;
    fn release_injected(&mut self);
}
pub struct Win32Output { layout: ActiveLayout }   // real impl; ShiftHome/Delete are extended
pub struct TypingOptions { pub cps: u32, pub clear_auto_indent: bool, pub profile: TypingProfile }
pub enum TypingError { Cancelled(String), Failed(String) }  // Cancelled text: "İşlem durduruldu." / "Odak değişti, yazma durduruldu."
pub fn type_text(out: &mut dyn KeyOutput, text: &str, dead_keys: &HashSet<char>, opts: &TypingOptions,
                 cancel: &AtomicBool, focus_ok: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, usize)) -> Result<(), TypingError>
pub fn next_deadline(prev: Instant, interval: Duration, now: Instant, extra: Duration) -> Instant // max(prev+interval, now)+extra
pub fn run_typing(text: String, layout_klid: Option<&'static str>, opts: TypingOptions, cancel: Arc<AtomicBool>,
                  focus_ok: Arc<dyn Fn() -> bool + Send + Sync>, tx: Sender<TypingEvent>) // thread entry
pub enum TypingEvent { Progress(usize, usize), Finished { ok: bool, message: String, cancelled: bool } }
```
`run_typing` order: TimerResolution → ActiveLayout → detect_dead_keys → wait for the user to release modifiers (≤2 s, checks cancel) → `release_modifier_keys` → `type_text`. A guard whose Drop calls `release_injected_modifiers` must wrap the whole run. Set thread priority ABOVE_NORMAL. Success message: "Yazma işlemi tamamlandı". `type_text` per char: check cancel+focus → wait until deadline (check cancel ≤20 ms) → send → extra (`\n`: Enter + (ShiftHome, Delete if clear_auto_indent) + line_break_extra; dead key: + Space; every `burst_size` chars: + burst_pause). Progress fires at most every 50 ms and always on the last char. Fall back to unicode when `scancode_char` returns false.

- [ ] **Step 1: Failing tests** with a `Recorder: KeyOutput` that logs calls (opts.cps = 1000 so tests are fast)
```rust
// "a\nb" with clear_auto_indent → [Char('a'), Enter, ShiftHome, Delete, Char('b')]
// same with clear_auto_indent=false → [Char('a'), Enter, Char('b')]
// "\t" → [Tab]; recorder returning false for '😀' → [Unicode('😀')]
// dead_keys={'^'}, "^ " → [Char('^'), Space, Char(' ')]
// cancel_mid_text_releases_and_stops: cancel set by the recorder after 2nd char →
//    Err(Cancelled("İşlem durduruldu.")), exactly 2 chars sent, release_injected called once
// focus_ok returning false → Err(Cancelled("Odak değişti, yazma durduruldu.")), 0 chars sent
// progress last call == (len, len)
// next_deadline: behind schedule → now+extra; ahead → prev+interval+extra
```
- [ ] **Step 2:** `cargo test typing` → FAIL.
- [ ] **Step 3:** Implement. `release_injected` is called from a Drop guard inside `type_text` so it also runs on error paths.
- [ ] **Step 4:** `cargo test typing` → PASS.
- [ ] **Step 5:** Commit `feat: yazma motoru (zaman çizelgesi, girinti temizleme, ölü tuş)`.

### Task 5: Focus tracker and F10 hotkey

**Files:** Create `src/focus.rs`, `src/hotkey.rs`

**Interfaces:**
- `focus`: `pub struct FocusTracker` (Clone, Arc internals) with `new() -> Self` (starts a 250 ms poll thread recording the last foreground window not in the own set), `register_own(hwnd: isize)`, `lock_target()`, `release_target()`, `is_target_focused() -> bool` (true when nothing is locked), `pub fn decide_target(foreground: isize, own: &HashSet<isize>, last_external: Option<isize>) -> Option<isize>` (pure).
- `hotkey`: `pub fn spawn_stop_hotkey(on_press: impl Fn() + Send + 'static) -> Result<HotkeyHandle, ()>`. It creates a message-only window (`HWND_MESSAGE`) on its own thread, calls `RegisterHotKey(id 2, no modifiers, VK_F10)`, and runs a `GetMessageW` loop. The `Err` result means the registration failed. `HotkeyHandle::drop` posts WM_QUIT and unregisters.

- [ ] **Step 1: Failing tests** for `decide_target`: foreground external → Some(fg); foreground own → last_external; foreground 0 → last_external.
- [ ] **Step 2:** `cargo test focus` → FAIL. **Step 3:** Implement both modules. **Step 4:** `cargo test focus` → PASS. For the hotkey, temporarily run `spawn_stop_hotkey(|| eprintln!("F10"))` from main, press F10, see the output, then remove it.
- [ ] **Step 5:** Commit `feat: odak takibi ve F10 global kısayolu`.

### Task 6: Settings in the registry (Qt-compatible)

**Files:** Create `src/settings.rs`

**Interfaces:**
- `pub struct Settings { pub cps: u32, pub clear_auto_indent: bool, pub target_layout: String }`
- `pub fn load_from(path: &str) -> Settings`, `pub fn save_to(path: &str, s: &Settings)`, `pub const SETTINGS_PATH: &str = r"Software\Coraspirin\AutoWriter"`. `load_from` deletes `mode`/`expand_tabs`/`tab_width`, accepts REG_SZ or REG_DWORD, clamps cps to 5..=40 (default 25), and falls back to `auto` for unknown layouts. `save_to` writes REG_SZ strings (`"25"`, `"true"`) the way Qt does, so a downgrade to Python still reads them.

- [ ] **Step 1: Failing tests** on a throwaway path `Software\Coraspirin\AutoWriterTest` (delete it in setup and teardown): missing key → defaults (25, true, "auto"); REG_SZ "99"/"false"/"xx" → (40, false, "auto"); REG_DWORD 3 → 5; round-trip save→load; `mode` deleted after load.
- [ ] **Step 2–4:** `cargo test settings` FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat: registry ayarları (Qt QSettings uyumlu)`.

### Task 7: Updater

**Files:** Create `src/updater.rs`

**Interfaces:**
- `pub struct ReleaseInfo { version, tag, page_url, notes: String, asset_name, asset_url: String, asset_size: u64, asset_sha256: Option<String> }`
- Pure: `parse_version(&str) -> Vec<u32>`, `is_newer(remote: &str, local: &str) -> bool`, `parse_release(json: &str) -> Option<ReleaseInfo>`.
- IO: `check_for_update() -> Result<Option<ReleaseInfo>, String>`, `download(rel: &ReleaseInfo, progress: impl FnMut(u64,u64)) -> Result<PathBuf, String>`, `install_and_restart(new_exe: &Path) -> Result<(), String>`, `finish_pending_update(args: &[String])`, `pub fn can_self_install() -> bool { !cfg!(debug_assertions) }`. Error strings come verbatim from `updater.py`. Restart uses `CreateProcess` with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`.

- [ ] **Step 1: Failing tests**
```rust
assert_eq!(parse_version("v1.2.3"), vec![1,2,3]);
assert_eq!(parse_version("v2.0.0-beta"), vec![2,0,0]);
assert!(is_newer("2.0.0", "1.2.2")); assert!(!is_newer("2.0", "2.0.0")); assert!(is_newer("1.10.0", "1.9.9"));
// parse_release: sample JSON with assets [{name:"notes.txt"},{name:"AutoWriter.EXE", browser_download_url, size, digest:"sha256:ABC"}]
//   → asset_name "AutoWriter.EXE", asset_sha256 Some("abc"), version "2.0.0" from tag "v2.0.0"
// no .exe asset → None; missing digest → asset_sha256 None
```
- [ ] **Step 2–4:** `cargo test updater` FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat: GitHub Releases güncelleyicisi`.

### Task 8: Flow state machine, overlay and UI

**Files:** Create `src/flow.rs`, `src/ui/mod.rs`, `src/ui/overlay.rs`, `src/ui/editor.rs`, `src/ui/theme.rs`, `src/app.rs`

**Interfaces:**
- `flow`: UI-free state machine.
```rust
pub enum Phase { Idle, Countdown { remaining: u32 }, Typing }
pub enum Effect { StartCountdown, ShowCountdown(u32), HideOverlay, StartTyping(String), Cancel, Quit }
pub struct Flow { pub phase: Phase, pub status: String, pending_exit: bool, pending_text: String }
impl Flow {
  pub fn run(&mut self, raw: &str) -> Vec<Effect>;      // empty → status "Önce yazılacak metni girin.", busy → "Bir yazma işlemi zaten devam ediyor."
  pub fn tick(&mut self) -> Vec<Effect>;                // 1 s timer; at 0 → HideOverlay, StartTyping(prepared), status "Yazılıyor... (F10 durdur)"
  pub fn stop(&mut self) -> Vec<Effect>;                // countdown → Idle + "İşlem durduruldu."; typing → Cancel + "Durduruluyor..."; idle → "Hazır"
  pub fn close(&mut self) -> Vec<Effect>;               // typing → pending_exit, Cancel, "Kapatılıyor..."; else Quit
  pub fn finished(&mut self, ok: bool, msg: String, cancelled: bool) -> Vec<Effect>; // pending_exit → Quit; error → status "Yazma hatası: {msg}"
  pub fn is_busy(&self) -> bool;
}
```
- `overlay`: `pub struct Overlay` with `new() -> Self` (Win32 window `WS_POPUP`, ex `TOOLWINDOW|TOPMOST|NOACTIVATE|LAYERED`, centered on the primary monitor, card look from `countdown_overlay.py`: title "Yazma başlayacak" + big number), `show(n: u32)` (`SW_SHOWNOACTIVATE` + invalidate), `hide()`, `hwnd() -> isize`. It lives on the UI thread; `WM_PAINT` draws via GDI.
- `theme`: `pub fn apply(ctx: &egui::Context)`, primary `#0f766e`, bg `#eef4f3`, card `#ffffff`, border `#c4d7d5`, muted text `#6c8481`, dark text `#486463`. Update-available button uses amber (`#fef3c7` / `#fcd34d`).
- `editor`: layout per `editor_window.py`: brand "coraspirin" + "Auto Writer  v{APP_VERSION}"; a right-side update area (status label "Denetleniyor…"/"✓ Güncel"/"Denetlenemedi", "⬇  Güncelle  v{x}" button, refresh button); a multiline text area; a speed card ("Yazma Hızı", "~{n} karakter/sn", slider 5–40, "Yavaş"/"Hızlı"); "Kod girintisini temizle" checkbox; "Hedef klavye" combo; status label; "Durdur (F10)" and "Çalıştır" buttons; progress while typing. Copy the tooltips verbatim.
- `app`: `AutoWriterApp: eframe::App` owns the Flow, Settings, FocusTracker, HotkeyHandle, Overlay, typing/updater channel receivers and the cancel `Arc<AtomicBool>`. The F10 callback sets cancel directly, then sends a `Stop` message and calls `request_repaint`. Intercept close via `ViewportCommand::CancelClose` → `flow.close()`. Register the own HWND (from `raw-window-handle` in `eframe::CreationContext`) and the overlay HWND with the FocusTracker. If the hotkey fails, status reads "Uyarı: F10 kısayolu başka bir uygulama tarafından kullanılıyor.". Typing errors (not cancel) show a native `MessageBoxW` with APP_NAME. Port the update flow from `update_controller.py`: confirmation `MessageBoxW` Yes/No with the same text (notes truncated to 800 chars + "…"), refusal while busy ("Güncellemek için önce yazma işleminin bitmesini bekleyin."), "İndiriliyor… %{p}", "Kuruluyor…", warning dialog on failure, and opening the release page in debug builds (`ShellExecuteW`).

- [ ] **Step 1: Failing Flow tests:** `run("")` → no effects, status "Önce yazılacak metni girin."; `run("a\tb")` → [StartCountdown, ShowCountdown(4)]; 4×`tick` → last yields [HideOverlay, StartTyping("a   b")]; `stop` during countdown → [HideOverlay], Idle, "İşlem durduruldu."; `stop` while typing → [Cancel], "Durduruluyor..."; `close` while typing then `finished(false,"İşlem durduruldu.",true)` → [Quit]; `run` while Countdown → status "Bir yazma işlemi zaten devam ediyor.", no effects; `finished(false,"x",false)` → status "Yazma hatası: x".
- [ ] **Step 2:** `cargo test flow` → FAIL. **Step 3:** Implement flow, then overlay, theme, editor, app. **Step 4:** `cargo test` → all PASS. `cargo run`: type into Notepad, check that the countdown overlay does not take focus, F10 stops typing, and the settings persist across restarts.
- [ ] **Step 5:** Commit `feat: akış durum makinesi, geri sayım ekranı ve egui arayüzü`.

### Task 9: Packaging: single instance, icon, version resource, README

**Files:** Modify `src/main.rs`; create `build.rs`, `assets/app.ico`, `assets/app.png`; modify `README.md`

- [ ] **Step 1:** Generate the icon once from the existing Python drawing (`git show main:app/resources.py` → render `build_app_icon()` at 16/32/48/64/256 with PySide6 in a scratch venv) into `assets/app.ico` + `assets/app.png`. Commit only the image files.
- [ ] **Step 2:** `build.rs` with winres: icon, `FileDescription`=APP_NAME, `ProductVersion` from the Cargo version. The manifest declares per-monitor DPI awareness and `asInvoker`. `main.rs`: call `finish_pending_update(args)` first, then `CreateMutexW("CoraspirinAutoWriter_singleton")`. On `ERROR_ALREADY_EXISTS`, find the window by WINDOW_TITLE, restore it, and exit 0. Set the eframe window icon from `app.png`.
- [ ] **Step 3:** Rewrite the README in Turkish with the actual current behavior (no tray: closing the window quits), `cargo build --release`, and release steps: bump `Cargo.toml` version, `Copy-Item target\release\autowriter.exe dist\AutoWriter.exe`, `gh release create vX.Y.Z dist\AutoWriter.exe`.
- [ ] **Step 4:** Run `cargo build --release`, launch the exe twice and check that the second launch focuses the first. Report the exe size (target < 10 MB).
- [ ] **Step 5:** Commit `build: ikon, sürüm kaynağı, tek örnek, README`.

### Task 10: End-to-end verification and release (with the user)

- [ ] **Step 1:** Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. Expected: everything passes.
- [ ] **Step 2:** Run the manual checklist from the spec's Doğrulama section side by side with Python v1.2.2 (Notepad, VS Code, TR chars, AltGr, dead keys, emoji, TR-Q/US, 5 and 40 cps, a 2–3k-character block over **browser RDP**, F10, focus change, overlay focus, stuck modifiers, settings migration). The user runs the RDP test. **Do not release if Rust is worse than Python anywhere.**
- [ ] **Step 3:** Test the update chain with a temporary pre-release or a fork: Python exe → Rust exe, and Rust 2.0.0 → 2.0.1.
- [ ] **Step 4:** Only with explicit user approval: merge `rust-rewrite` into `main`, push, and `gh release create v2.0.0 dist\AutoWriter.exe`.
