// Multi-Scrobbler Windows launcher: starts the Multi-Scrobbler Node.js server
// using the system Node.js 24+ installation, optionally starts
// data\windows-scrobbler.py hidden if present, keeps a tray icon running to
// stop the server directly, and optionally opens the dashboard.
//
//   ms-launcher.exe                 start server if needed, ensure tray, open browser
//   ms-launcher.exe --background    start server if needed, ensure tray, no browser
//                                   (used at Windows sign-in and by the installer)
//   ms-launcher.exe --tray          internal: host the Windows notification-area icon
//   --quiet                         never show message boxes; report failure by exit code
//
// Layout (per-user install, everything under %LOCALAPPDATA%\Programs\multi-scrobbler):
//   <install dir>\app\src\backend\index.ts              backend entry point
//   <install dir>\ms.ico                                tray & shortcut icon
//   <install dir>\data\.env                             PORT and user env settings
//   <install dir>\data\windows-scrobbler.py             optional hidden helper script
//   <install dir>\data\logs\multi-scrobbler.log         server output
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::env;
use std::fs::{self, OpenOptions};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_PORT: u16 = 9078;
const STARTUP_WAIT_SECS: u64 = 60;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

fn data_dir(install: &Path) -> PathBuf {
    install.join("data")
}

/// Reads `PORT=...` out of a `.env` file, ignoring comments and quotes.
fn parse_env_port(contents: &str) -> Option<u16> {
    contents
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| {
            let (k, v) = l.split_once('=')?;
            if k.trim() == "PORT" {
                v.trim().trim_matches('"').trim_matches('\'').parse().ok()
            } else {
                None
            }
        })
}

fn read_port(data: &Path) -> u16 {
    fs::read_to_string(data.join(".env"))
        .ok()
        .and_then(|t| parse_env_port(&t))
        .unwrap_or(DEFAULT_PORT)
}

fn find_exe_in_path(name: &str) -> Option<PathBuf> {
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_node() -> Option<PathBuf> {
    if let Some(p) = find_exe_in_path("node.exe") {
        return Some(p);
    }
    let default = PathBuf::from(r"C:\Program Files\nodejs\node.exe");
    if default.is_file() {
        return Some(default);
    }
    None
}

fn find_python() -> Option<PathBuf> {
    find_exe_in_path("pythonw.exe").or_else(|| find_exe_in_path("python.exe"))
}

fn is_up(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
}

fn wait_until_up(port: u16, secs: u64, mut child: Option<&mut Child>) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        if is_up(port) {
            return true;
        }
        if let Some(ref mut proc) = child {
            if let Ok(Some(_)) = proc.try_wait() {
                // Server process already exited (crashed); fail immediately.
                return false;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn start_server(install: &Path, data: &Path, port: u16) -> std::io::Result<Child> {
    let node_exe = find_node().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Node.js 24+ was not found. Please install Node.js 24 LTS from https://nodejs.org/ and try again.",
        )
    })?;

    let logs = data.join("logs");
    fs::create_dir_all(&logs)?;
    let log_path = logs.join("multi-scrobbler.log");
    if fs::metadata(&log_path).map(|m| m.len() > 5_000_000).unwrap_or(false) {
        let _ = fs::rename(&log_path, logs.join("multi-scrobbler.old.log"));
    }
    let log = OpenOptions::new().create(true).append(true).open(&log_path)?;
    let log_err = log.try_clone()?;

    let app_dir = install.join("app");
    let entry_point = app_dir.join("src").join("backend").join("index.ts");

    let mut cmd = Command::new(node_exe);
    cmd.arg(&entry_point)
        .current_dir(&app_dir)
        .env("NODE_ENV", "production")
        .env("DOTENV_CONFIG_PATH", data.join(".env"))
        .env("PORT", port.to_string())
        .env("CONFIG_DIR", data)
        .env("DATA_DIR", data)
        .env("LOGS_DIR", &logs)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
}

fn start_windows_scrobbler_if_present(data: &Path, port: u16) {
    let script = data.join("windows-scrobbler.py");
    if !script.is_file() {
        return;
    }

    // Avoid duplicate instances if this exact script is already running.
    let needle = script.to_string_lossy().replace('\'', "''");
    let check_ps = format!(
        "if (Get-CimInstance Win32_Process -Filter \"Name = 'python.exe' OR Name = 'pythonw.exe'\" \
         -ErrorAction SilentlyContinue | Where-Object {{ $_.CommandLine -and $_.CommandLine.Contains('{needle}') }}) \
         {{ exit 0 }} else {{ exit 1 }}"
    );
    let already_running = hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &check_ps],
    )
    .status()
    .map(|s| s.success())
    .unwrap_or(false);
    if already_running {
        return;
    }

    let Some(python_exe) = find_python() else {
        return;
    };

    let logs = data.join("logs");
    let _ = fs::create_dir_all(&logs);
    let log_path = logs.join("windows-scrobbler.log");
    let (stdout, stderr) = match OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(f) => match f.try_clone() {
            Ok(f_err) => (Stdio::from(f), Stdio::from(f_err)),
            Err(_) => (Stdio::null(), Stdio::null()),
        },
        Err(_) => (Stdio::null(), Stdio::null()),
    };

    let mut cmd = Command::new(python_exe);
    cmd.arg(&script)
        .current_dir(data)
        .env("MS_PORT", port.to_string())
        .env("MS_URL", format!("http://127.0.0.1:{port}/api/listenbrainz"))
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let _ = cmd.spawn();
}

fn stop_server(install: &Path) {
    let script = install.join("scripts").join("stop-ms.ps1");
    if script.is_file() {
        let _ = hidden(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script.to_string_lossy(),
                "-InstallDir",
                &install.to_string_lossy(),
                "-ServerOnly",
            ],
        )
        .status();
    } else {
        let entry = install
            .join("app")
            .join("src")
            .join("backend")
            .join("index.ts")
            .to_string_lossy()
            .replace('\'', "''");
        let py_helper = install
            .join("data")
            .join("windows-scrobbler.py")
            .to_string_lossy()
            .replace('\'', "''");
        let ps = format!(
            "Get-CimInstance Win32_Process -Filter \"Name = 'node.exe'\" -ErrorAction SilentlyContinue | \
             Where-Object {{ $_.CommandLine -and $_.CommandLine.Contains('{entry}') }} | \
             ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}; \
             Get-CimInstance Win32_Process -Filter \"Name = 'python.exe' OR Name = 'pythonw.exe'\" -ErrorAction SilentlyContinue | \
             Where-Object {{ $_.CommandLine -and $_.CommandLine.Contains('{py_helper}') }} | \
             ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}"
        );
        let _ = hidden(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", &ps],
        )
        .status();
    }
}

fn spawn_tray() {
    let Ok(exe) = env::current_exe() else {
        return;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("--tray")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let _ = cmd.spawn();
}

fn open_portal(port: u16) {
    let url = format!("http://127.0.0.1:{port}/");
    let _ = hidden("cmd.exe", &["/c", "start", "", &url]).spawn();
}

fn hidden(program: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn show_error(message: &str) {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         [void][System.Windows.Forms.MessageBox]::Show('{}', 'Multi-Scrobbler', 'OK', 'Warning')",
        message.replace('\'', "''")
    );
    let _ = hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
    .status();
}

fn fail(quiet: bool, message: &str) -> ! {
    if !quiet {
        show_error(message);
    }
    process::exit(1);
}

#[cfg(any(windows, test))]
fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(any(windows, test))]
fn tooltip_buf(text: &str) -> [u16; 128] {
    let mut buf = [0u16; 128];
    for (dst, src) in buf.iter_mut().take(127).zip(text.encode_utf16()) {
        *dst = src;
    }
    buf
}

#[cfg(windows)]
mod tray {
    use super::{tooltip_buf, wide_null};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::{Path, PathBuf};
    use std::ptr;
    use std::sync::OnceLock;

    type HWND = *mut c_void;
    type HINSTANCE = *mut c_void;
    type HICON = *mut c_void;
    type HCURSOR = *mut c_void;
    type HBRUSH = *mut c_void;
    type HMENU = *mut c_void;
    type HANDLE = *mut c_void;
    type WPARAM = usize;
    type LPARAM = isize;
    type LRESULT = isize;
    type BOOL = i32;
    type ATOM = u16;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const WS_OVERLAPPED: u32 = 0x0000_0000;
    const WM_NULL: u32 = 0x0000;
    const WM_DESTROY: u32 = 0x0002;
    const WM_APP: u32 = 0x8000;
    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;

    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;

    const IMAGE_ICON: u32 = 1;
    const LR_LOADFROMFILE: u32 = 0x0010;
    const LR_DEFAULTSIZE: u32 = 0x0040;
    const IDI_APPLICATION: *const u16 = 32512 as *const u16;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;
    const TPM_RETURNCMD: u32 = 0x0100;

    const TRAY_ICON_ID: u32 = 1;
    const ID_OPEN_PORTAL: usize = 1001;
    const ID_STOP_AND_EXIT: usize = 1002;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct NOTIFYICONDATAW {
        cb_size: u32,
        hwnd: HWND,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: HICON,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: GUID,
        h_balloon_icon: HICON,
    }

    #[repr(C)]
    struct WNDCLASSEXW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: HICON,
        h_cursor: HCURSOR,
        hbr_background: HBRUSH,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: HICON,
    }

    #[repr(C)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: WPARAM,
        l_param: LPARAM,
        time: u32,
        pt: POINT,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: BOOL,
            lp_name: *const u16,
        ) -> HANDLE;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: HANDLE) -> BOOL;
        fn GetModuleHandleW(lp_module_name: *const u16) -> HINSTANCE;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> ATOM;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: HWND,
            h_menu: HMENU,
            h_instance: HINSTANCE,
            lp_param: *const c_void,
        ) -> HWND;
        fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
        fn GetMessageW(
            lp_msg: *mut MSG,
            hwnd: HWND,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> BOOL;
        fn TranslateMessage(lp_msg: *const MSG) -> BOOL;
        fn DispatchMessageW(lp_msg: *const MSG) -> LRESULT;
        fn PostQuitMessage(n_exit_code: i32);
        fn PostMessageW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> BOOL;
        fn RegisterWindowMessageW(lp_string: *const u16) -> u32;
        fn LoadImageW(
            h_inst: HINSTANCE,
            name: *const u16,
            r#type: u32,
            cx: i32,
            cy: i32,
            fu_load: u32,
        ) -> HICON;
        fn LoadIconW(h_instance: HINSTANCE, lp_icon_name: *const u16) -> HICON;
        fn DestroyIcon(h_icon: HICON) -> BOOL;
        fn CreatePopupMenu() -> HMENU;
        fn AppendMenuW(
            h_menu: HMENU,
            u_flags: u32,
            u_id_new_item: usize,
            lp_new_item: *const u16,
        ) -> BOOL;
        fn SetMenuDefaultItem(h_menu: HMENU, u_item: u32, f_by_pos: u32) -> BOOL;
        fn TrackPopupMenu(
            h_menu: HMENU,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            hwnd: HWND,
            prc_rect: *const c_void,
        ) -> BOOL;
        fn DestroyMenu(h_menu: HMENU) -> BOOL;
        fn SetForegroundWindow(hwnd: HWND) -> BOOL;
        fn GetCursorPos(lp_point: *mut POINT) -> BOOL;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NOTIFYICONDATAW) -> BOOL;
    }

    struct TrayState {
        port: u16,
        install: PathBuf,
        taskbar_created: u32,
        h_icon: usize,
        owns_icon: bool,
    }

    static STATE: OnceLock<TrayState> = OnceLock::new();

    unsafe fn empty_nid(hwnd: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cb_size: size_of::<NOTIFYICONDATAW>() as u32,
            hwnd,
            u_id: TRAY_ICON_ID,
            u_flags: 0,
            u_callback_message: 0,
            h_icon: ptr::null_mut(),
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: ptr::null_mut(),
        }
    }

    unsafe fn add_tray_icon(hwnd: HWND, port: u16, h_icon: HICON) {
        let mut nid = empty_nid(hwnd);
        nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.u_callback_message = WM_TRAYICON;
        nid.h_icon = h_icon;
        nid.sz_tip = tooltip_buf(&format!("Multi-Scrobbler (127.0.0.1:{port})"));
        Shell_NotifyIconW(NIM_ADD, &nid);
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let nid = empty_nid(hwnd);
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }

    unsafe fn load_tray_icon(install: &Path) -> (HICON, bool) {
        let ico_path = install.join("ms.ico");
        if ico_path.is_file() {
            let wide = wide_null(&ico_path.to_string_lossy());
            let h = LoadImageW(
                ptr::null_mut(),
                wide.as_ptr(),
                IMAGE_ICON,
                0,
                0,
                LR_LOADFROMFILE | LR_DEFAULTSIZE,
            );
            if !h.is_null() {
                return (h, true);
            }
        }
        (LoadIconW(ptr::null_mut(), IDI_APPLICATION), false)
    }

    unsafe fn show_tray_menu(hwnd: HWND, state: &TrayState) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open_label = wide_null("Open Multi-Scrobbler");
        let stop_label = wide_null("Stop Multi-Scrobbler and exit");
        AppendMenuW(menu, MF_STRING, ID_OPEN_PORTAL, open_label.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, ID_STOP_AND_EXIT, stop_label.as_ptr());
        SetMenuDefaultItem(menu, ID_OPEN_PORTAL as u32, 0);

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        if cmd as usize == ID_OPEN_PORTAL {
            super::open_portal(state.port);
        } else if cmd as usize == ID_STOP_AND_EXIT {
            super::stop_server(&state.install);
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if let Some(state) = STATE.get() {
            if state.taskbar_created != 0 && msg == state.taskbar_created {
                add_tray_icon(hwnd, state.port, state.h_icon as HICON);
                return 0;
            }
            if msg == WM_TRAYICON {
                let event = (l_param as usize & 0xFFFF) as u32;
                match event {
                    WM_LBUTTONDBLCLK => {
                        super::open_portal(state.port);
                        return 0;
                    }
                    WM_RBUTTONUP | WM_CONTEXTMENU => {
                        show_tray_menu(hwnd, state);
                        return 0;
                    }
                    _ => {}
                }
            }
        }

        if msg == WM_DESTROY {
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            return 0;
        }

        DefWindowProcW(hwnd, msg, w_param, l_param)
    }

    pub fn run(install: &Path, port: u16) {
        unsafe {
            let mutex_name = wide_null("Local\\MultiScrobbler-Tray-Instance");
            let mutex = CreateMutexW(ptr::null(), 0, mutex_name.as_ptr());
            if mutex.is_null() {
                return;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(mutex);
                return;
            }

            let h_instance = GetModuleHandleW(ptr::null());
            let class_name = wide_null("MultiScrobbler_Tray_Window");
            let taskbar_msg_name = wide_null("TaskbarCreated");
            let taskbar_created = RegisterWindowMessageW(taskbar_msg_name.as_ptr());
            let (h_icon, owns_icon) = load_tray_icon(install);

            let _ = STATE.set(TrayState {
                port,
                install: install.to_path_buf(),
                taskbar_created,
                h_icon: h_icon as usize,
                owns_icon,
            });

            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance,
                h_icon: ptr::null_mut(),
                h_cursor: ptr::null_mut(),
                hbr_background: ptr::null_mut(),
                lpsz_menu_name: ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: ptr::null_mut(),
            };
            if RegisterClassExW(&wc) == 0 {
                if owns_icon {
                    DestroyIcon(h_icon);
                }
                CloseHandle(mutex);
                return;
            }

            let title = wide_null("Multi-Scrobbler");
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                h_instance,
                ptr::null(),
            );
            if hwnd.is_null() {
                if owns_icon {
                    DestroyIcon(h_icon);
                }
                CloseHandle(mutex);
                return;
            }

            add_tray_icon(hwnd, port, h_icon);

            let mut msg = MSG {
                hwnd: ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt: POINT { x: 0, y: 0 },
            };
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            remove_tray_icon(hwnd);
            if let Some(state) = STATE.get() {
                if state.owns_icon {
                    DestroyIcon(state.h_icon as HICON);
                }
            }
            CloseHandle(mutex);
        }
    }
}

#[cfg(not(windows))]
mod tray {
    use std::path::Path;
    pub fn run(_install: &Path, _port: u16) {}
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let background = args.iter().any(|a| a == "--background");
    let quiet = args.iter().any(|a| a == "--quiet");
    let tray_mode = args.iter().any(|a| a == "--tray");

    let install = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let data = data_dir(&install);
    let port = read_port(&data);

    if tray_mode {
        tray::run(&install, port);
        return;
    }

    let mut child = if !is_up(port) {
        match start_server(&install, &data, port) {
            Ok(c) => Some(c),
            Err(e) => fail(quiet, &format!("Multi-Scrobbler could not be started: {e}")),
        }
    } else {
        None
    };

    if !wait_until_up(port, STARTUP_WAIT_SECS, child.as_mut()) {
        fail(
            quiet,
            &format!(
                "Multi-Scrobbler did not start listening on port {port}.\n\n\
                 Check the log at {}\\logs\\multi-scrobbler.log. If another program uses \
                 that port, change PORT in {}\\.env.",
                data.display(),
                data.display()
            ),
        );
    }

    start_windows_scrobbler_if_present(&data, port);
    spawn_tray();

    if !background {
        open_portal(port);
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_env_port, tooltip_buf, wide_null};

    #[test]
    fn reads_port_from_dotenv() {
        assert_eq!(parse_env_port("# comment\nPORT=9080\n"), Some(9080));
        assert_eq!(parse_env_port("  PORT = \"9090\" "), Some(9090));
    }

    #[test]
    fn ignores_comments_and_missing_port() {
        assert_eq!(parse_env_port("#PORT=9080\nLOG_LEVEL=info\n"), None);
    }

    #[test]
    fn encodes_wide_null_and_truncates_tooltip() {
        assert_eq!(wide_null("MS"), vec![77, 83, 0]);
        let long = "x".repeat(200);
        let tip = tooltip_buf(&long);
        assert_eq!(tip[126], b'x' as u16);
        assert_eq!(tip[127], 0);
    }
}
