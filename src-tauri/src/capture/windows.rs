use crate::capture::{
    CaptureBackend, CaptureEvent, CaptureMode, FieldVerification, FocusContext, PermissionEntry,
    PermissionState, PlatformStatus, SpecialKey,
};
use crossbeam_channel::{bounded, Sender};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationValuePattern,
    SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, ToUnicodeEx, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, HHOOK, KBDLLHOOKSTRUCT, MSG,
    WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

const MAX_CAPTURED_CHARS: usize = 256 * 1024;
const RAW_CHANNEL_CAP: usize = 1024;
const UIA_SETTLE_DELAY: Duration = Duration::from_millis(18);

static RAW_EVENT_TX: OnceLock<Sender<RawEvent>> = OnceLock::new();

#[derive(Debug, Clone)]
enum RawEvent {
    KeyDown {
        vk: u32,
        scan: u32,
        shift: bool,
        ctrl: bool,
        alt: bool,
        caps: bool,
        ts_ms: i64,
    },
    ForegroundChanged {
        hwnd: isize,
        ts_ms: i64,
    },
}

pub struct WindowsCaptureBackend {
    running: Arc<AtomicBool>,
    hook_tid: Arc<AtomicU32>,
    hook_thread: Option<JoinHandle<()>>,
    worker_thread: Option<JoinHandle<()>>,
    status: PlatformStatus,
}

impl WindowsCaptureBackend {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            hook_tid: Arc::new(AtomicU32::new(0)),
            hook_thread: None,
            worker_thread: None,
            status: default_windows_status(CaptureMode::Inactive),
        }
    }
}

impl Default for WindowsCaptureBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureBackend for WindowsCaptureBackend {
    fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
        if self.running.load(Ordering::SeqCst) {
            return Ok(self.status.clone());
        }

        let (raw_tx, raw_rx) = bounded::<RawEvent>(RAW_CHANNEL_CAP);
        // OnceLock holds the active channel sender for the process-global LL hook callback.
        let _ = RAW_EVENT_TX.set(raw_tx);

        self.running.store(true, Ordering::SeqCst);
        let running_worker = Arc::clone(&self.running);
        let worker_thread = thread::Builder::new()
            .name("typing-mirror-win-uia".to_string())
            .spawn(move || run_uia_worker(raw_rx, tx, running_worker))
            .map_err(|e| format!("Failed to spawn Windows UIA worker: {}", e))?;

        let running_hook = Arc::clone(&self.running);
        let hook_tid = Arc::clone(&self.hook_tid);
        let hook_thread = thread::Builder::new()
            .name("typing-mirror-win-hook".to_string())
            .spawn(move || run_hook_loop(running_hook, hook_tid))
            .map_err(|e| format!("Failed to spawn Windows keyboard hook thread: {}", e))?;

        self.worker_thread = Some(worker_thread);
        self.hook_thread = Some(hook_thread);
        self.status = default_windows_status(CaptureMode::HybridFull);
        Ok(self.status.clone())
    }

    fn stop(&mut self) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        let tid = self.hook_tid.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(h) = self.hook_thread.take() {
            let _ = h.join();
        }
        if let Some(w) = self.worker_thread.take() {
            let _ = w.join();
        }
        self.status = default_windows_status(CaptureMode::Inactive);
    }

    fn status(&self) -> PlatformStatus {
        self.status.clone()
    }
}

fn default_windows_status(mode: CaptureMode) -> PlatformStatus {
    PlatformStatus {
        platform: "windows".to_string(),
        session: "win32".to_string(),
        mode,
        permissions: vec![PermissionEntry {
            name: "Keyboard & UI Automation".to_string(),
            state: PermissionState::NotRequired,
            guidance: "Windows allows user-session UI Automation and low-level hooks without elevation. Unsigned binaries may trigger heuristic AV warnings.".to_string(),
        }],
        notices: Vec::new(),
    }
}

/// Strictly non-blocking hook loop so Windows never evicts the hook under LowLevelHooksTimeout.
fn run_hook_loop(running: Arc<AtomicBool>, hook_tid: Arc<AtomicU32>) {
    unsafe {
        let tid = GetCurrentThreadId();
        hook_tid.store(tid, Ordering::SeqCst);

        let kb_hook: HHOOK =
            match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0) {
                Ok(h) => h,
                Err(_) => {
                    running.store(false, Ordering::SeqCst);
                    return;
                }
            };

        let win_hook: HWINEVENTHOOK = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        let mut msg = MSG::default();
        while running.load(Ordering::Relaxed) && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !win_hook.is_invalid() {
            let _ = UnhookWinEvent(win_hook);
        }
        let _ = UnhookWindowsHookEx(kb_hook);
        hook_tid.store(0, Ordering::SeqCst);
    }
}

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN) {
        if let Some(tx) = RAW_EVENT_TX.get() {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let alt = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            let caps = (GetAsyncKeyState(VK_CAPITAL.0 as i32) as u16 & 0x0001) != 0;
            // Non-blocking try_send ensures the hook returns immediately.
            let _ = tx.try_send(RawEvent::KeyDown {
                vk: info.vkCode,
                scan: info.scanCode,
                shift,
                ctrl,
                alt,
                caps,
                ts_ms: now_ms(),
            });
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        if let Some(tx) = RAW_EVENT_TX.get() {
            let _ = tx.try_send(RawEvent::ForegroundChanged {
                hwnd: hwnd.0 as isize,
                ts_ms: now_ms(),
            });
        }
    }
}

fn run_uia_worker(
    raw_rx: crossbeam_channel::Receiver<RawEvent>,
    out_tx: Sender<CaptureEvent>,
    running: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let automation: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };

    let mut last_ctx: Option<FocusContext> = None;

    while running.load(Ordering::Relaxed) {
        let Ok(raw) = raw_rx.recv_timeout(Duration::from_millis(250)) else {
            continue;
        };

        match raw {
            RawEvent::ForegroundChanged { hwnd, ts_ms } => {
                let next_ctx = build_focus_context(HWND(hwnd as *mut _), automation.as_ref());
                let prev = last_ctx.replace(next_ctx.clone());
                let _ = out_tx.try_send(CaptureEvent::FocusChanged {
                    from: prev,
                    to: next_ctx,
                    timestamp_ms: ts_ms,
                });
            }
            RawEvent::KeyDown {
                vk,
                scan,
                shift,
                ctrl,
                alt,
                caps,
                ts_ms,
            } => {
                let hwnd = unsafe { GetForegroundWindow() };
                if hwnd.0.is_null() {
                    continue;
                }

                let (ctx, verification, pre_text) =
                    inspect_focused_element(hwnd, automation.as_ref());
                let is_sensitive = verification.is_sensitive();
                let special = classify_key(vk, shift, ctrl, alt);

                // Emit submit/tab/nav boundary keys immediately BEFORE target app clears field.
                if matches!(
                    special,
                    SpecialKey::Enter | SpecialKey::SubmitShortcut | SpecialKey::Tab
                ) {
                    let _ = out_tx.try_send(CaptureEvent::KeyStroke {
                        context: ctx.clone(),
                        ch: None,
                        key: special,
                        verification,
                        is_sensitive,
                        timestamp_ms: ts_ms,
                    });
                    last_ctx = Some(ctx);
                    continue;
                }

                // Never inspect or translate characters from OS-verified password fields.
                if is_sensitive {
                    let _ = out_tx.try_send(CaptureEvent::TextState {
                        context: ctx.clone(),
                        text: String::new(),
                        verification,
                        is_sensitive: true,
                        timestamp_ms: ts_ms,
                    });
                    last_ctx = Some(ctx);
                    continue;
                }

                if verification == FieldVerification::VerifiedNonPassword {
                    // Allow the target app a brief settle window so UIA reflects the newly typed char.
                    thread::sleep(UIA_SETTLE_DELAY);
                    let (post_ctx, post_ver, post_text) =
                        inspect_focused_element(hwnd, automation.as_ref());
                    if let Some(text) = post_text.or(pre_text) {
                        let _ = out_tx.try_send(CaptureEvent::TextState {
                            context: post_ctx.clone(),
                            text,
                            verification: post_ver,
                            is_sensitive: post_ver.is_sensitive(),
                            timestamp_ms: now_ms(),
                        });
                        last_ctx = Some(post_ctx);
                        continue;
                    }
                }

                // Hook fallback path for non-accessible controls (e.g. custom canvas editors).
                let ch = if special == SpecialKey::None && !(ctrl && !alt) {
                    translate_vk_to_char(hwnd, vk, scan, shift, ctrl, alt, caps)
                } else {
                    None
                };

                let _ = out_tx.try_send(CaptureEvent::KeyStroke {
                    context: ctx.clone(),
                    ch,
                    key: special,
                    verification: FieldVerification::Unverified,
                    is_sensitive: false,
                    timestamp_ms: ts_ms,
                });
                last_ctx = Some(ctx);
            }
        }
    }

    unsafe {
        CoUninitialize();
    }
}

fn classify_key(vk: u32, shift: bool, ctrl: bool, alt: bool) -> SpecialKey {
    if vk == VK_RETURN.0 as u32 {
        return if ctrl {
            SpecialKey::SubmitShortcut
        } else if shift {
            SpecialKey::None
        } else {
            SpecialKey::Enter
        };
    }
    if ctrl && !alt && vk == b'A' as u32 {
        return SpecialKey::SelectAll;
    }
    match vk {
        x if x == VK_BACK.0 as u32 => SpecialKey::Backspace,
        x if x == VK_DELETE.0 as u32 => SpecialKey::Delete,
        x if x == VK_ESCAPE.0 as u32 => SpecialKey::Escape,
        x if x == VK_TAB.0 as u32 => SpecialKey::Tab,
        x if x == VK_LEFT.0 as u32
            || x == VK_RIGHT.0 as u32
            || x == VK_UP.0 as u32
            || x == VK_DOWN.0 as u32
            || x == VK_HOME.0 as u32
            || x == VK_END.0 as u32
            || x == VK_PRIOR.0 as u32
            || x == VK_NEXT.0 as u32 =>
        {
            SpecialKey::Navigation
        }
        x if x == VK_SHIFT.0 as u32
            || x == VK_CONTROL.0 as u32
            || x == VK_MENU.0 as u32
            || x == VK_CAPITAL.0 as u32 =>
        {
            SpecialKey::ModifierOrOther
        }
        _ => SpecialKey::None,
    }
}

/// Uses the foreground thread's active keyboard layout (`GetKeyboardLayout`) so multi-layout
/// and non-Latin typing resolves to exact Unicode characters without AttachThreadInput.
fn translate_vk_to_char(
    hwnd: HWND,
    vk: u32,
    scan: u32,
    shift: bool,
    ctrl: bool,
    alt: bool,
    caps: bool,
) -> Option<char> {
    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT.0 as usize] = 0x80;
    }
    if ctrl {
        state[VK_CONTROL.0 as usize] = 0x80;
    }
    if alt {
        state[VK_MENU.0 as usize] = 0x80;
    }
    if caps {
        state[VK_CAPITAL.0 as usize] = 0x01;
    }

    let mut buf = [0u16; 8];
    let written = unsafe {
        let tid = GetWindowThreadProcessId(hwnd, None);
        let hkl = GetKeyboardLayout(tid);
        // Flag 0x4 prevents mutating the target thread's dead-key state.
        ToUnicodeEx(vk, scan, &state, &mut buf, 0x4, Some(hkl))
    };

    if written > 0 {
        let s = String::from_utf16_lossy(&buf[..written as usize]);
        s.chars().next().filter(|c| !c.is_control())
    } else {
        None
    }
}

fn build_focus_context(hwnd: HWND, automation: Option<&IUIAutomation>) -> FocusContext {
    let (ctx, _, _) = inspect_focused_element(hwnd, automation);
    ctx
}

fn inspect_focused_element(
    hwnd: HWND,
    automation: Option<&IUIAutomation>,
) -> (FocusContext, FieldVerification, Option<String>) {
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }

    let process_name = query_process_name(pid).unwrap_or_else(|| "unknown".to_string());
    let app_id = process_name.to_lowercase();
    let window_title = query_window_title(hwnd);
    let mut element_id: Option<String> = None;
    let mut verification = FieldVerification::Unverified;
    let mut extracted_text: Option<String> = None;

    if let Some(uia) = automation {
        if let Ok(elem) = unsafe { uia.GetFocusedElement() } {
            if let Ok(is_pw) = unsafe { elem.CurrentIsPassword() } {
                if is_pw.as_bool() {
                    verification = FieldVerification::VerifiedPassword;
                }
            }
            if let Ok(auto_id) = unsafe { elem.CurrentAutomationId() } {
                let s = auto_id.to_string();
                if !s.is_empty() {
                    element_id = Some(s);
                }
            }

            if verification != FieldVerification::VerifiedPassword {
                if let Some(text) = read_element_text(&elem) {
                    verification = FieldVerification::VerifiedNonPassword;
                    extracted_text = Some(text);
                }
            }
        }
    }

    let ctx = FocusContext {
        app_id,
        process_name,
        window_title,
        window_handle_id: hwnd.0 as usize as u64,
        element_id,
        process_id: if pid == 0 { None } else { Some(pid) },
    };

    (ctx, verification, extracted_text)
}

fn read_element_text(
    elem: &windows::Win32::UI::Accessibility::IUIAutomationElement,
) -> Option<String> {
    // Prefer ValuePattern (fast, exact for single-line inputs and many multi-line edits).
    if let Ok(unk) = unsafe { elem.GetCurrentPattern(UIA_ValuePatternId) } {
        if let Ok(val_pat) = unk.cast::<IUIAutomationValuePattern>() {
            if let Ok(val) = unsafe { val_pat.CurrentValue() } {
                return Some(cap_chars(&val.to_string()));
            }
        }
    }

    // Fallback to TextPattern (rich editors, browsers, Electron/Chromium contenteditables).
    if let Ok(unk) = unsafe { elem.GetCurrentPattern(UIA_TextPatternId) } {
        if let Ok(text_pat) = unk.cast::<IUIAutomationTextPattern>() {
            if let Ok(range) = unsafe { text_pat.DocumentRange() } {
                if let Ok(txt) = unsafe { range.GetText(MAX_CAPTURED_CHARS as i32) } {
                    return Some(cap_chars(&txt.to_string()));
                }
            }
        }
    }

    None
}

fn cap_chars(s: &str) -> String {
    if s.chars().count() <= MAX_CAPTURED_CHARS {
        s.to_string()
    } else {
        s.chars().take(MAX_CAPTURED_CHARS).collect()
    }
}

fn query_window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

fn query_process_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() || size == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
