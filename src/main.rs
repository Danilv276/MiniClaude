//! Снег поверх рабочего стола Windows. Окна, трей, автозапуск и главный цикл.
#![windows_subsystem = "windows"]

mod audio;
mod draw;
mod lang;
mod pick;
mod settings;
mod text;
mod ui;
mod update;
mod world;

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::Instant;

use draw::Canvas;
use lang::tr;
use settings::{Settings, K, MONITORS};
use text::wide;
use ui::{Cmd, Env, Out, Ui};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use world::{Cfg, Mon, Pointer, Win, World};

const WM_TRAY: u32 = WM_APP + 1;
/// Повторный запуск программы просит открыть настройки.
const WM_OPEN: u32 = WM_APP + 2;
/// Программа выбрана в окне выбора файла.
const WM_PICKED: u32 = WM_APP + 3;
/// Пришёл ответ о новой версии.
const WM_UPDATE: u32 = WM_APP + 4;
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "MiniClaude";
/// Прежнее имя программы в автозапуске.
const OLD_RUN_NAME: &str = "DesktopSnow";
const CTL_CLASS: &str = "MiniClaudeControl";
const VIEW_CLASS: &str = "MiniClaudeView";
const UI_CLASS: &str = "MiniClaudeSettings";

#[derive(Clone, Copy)]
enum Ev {
    Down(i32, i32),
    /// Правый клик; координаты есть, если нажали на экране, а не в трее.
    Menu(Option<(i32, i32)>),
    Picked,
    Updated,
    Display,
    Taskbar,
    Quit,
    Open,
    UiDown(i32, i32),
    UiMove(i32, i32),
    UiUp,
    UiWheel(i32),
    UiChar(u16),
    UiPaint,
    UiClose,
}

thread_local! {
    // Оконная процедура только складывает события, обрабатывает их главный цикл.
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
    static EXES: RefCell<std::collections::HashMap<(isize, u32), String>> = RefCell::new(std::collections::HashMap::new());
    static TASKBAR_MSG: RefCell<u32> = const { RefCell::new(0) };
}

fn push(e: Ev) {
    EVENTS.with(|v| v.borrow_mut().push(e));
}

unsafe extern "system" fn view_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN => {
            let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            ClientToScreen(h, &mut p);
            // Отпускание ловит главный цикл по состоянию кнопки.
            push(Ev::Down(p.x, p.y));
            0
        }
        WM_ERASEBKGND => 1,
        // Закрывается только через меню или настройки.
        WM_CLOSE => 0,
        WM_RBUTTONUP => {
            let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            ClientToScreen(h, &mut p);
            push(Ev::Menu(Some((p.x, p.y))));
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

unsafe extern "system" fn ctl_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_TRAY if l as u32 == WM_RBUTTONUP => push(Ev::Menu(None)),
        WM_PICKED => push(Ev::Picked),
        WM_UPDATE => push(Ev::Updated),
        WM_TRAY if l as u32 == WM_LBUTTONUP => push(Ev::Open),
        WM_TRAY => {}
        WM_OPEN => push(Ev::Open),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => push(Ev::Display),
        WM_CLOSE | WM_ENDSESSION => push(Ev::Quit),
        _ if m != 0 && TASKBAR_MSG.with(|t| *t.borrow() == m) => push(Ev::Taskbar),
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

unsafe extern "system" fn ui_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    match m {
        WM_LBUTTONDOWN => {
            SetCapture(h);
            push(Ev::UiDown(x, y));
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            push(Ev::UiUp);
        }
        WM_MOUSEMOVE => push(Ev::UiMove(x, y)),
        WM_MOUSEWHEEL => push(Ev::UiWheel((w >> 16) as i16 as i32)),
        WM_CHAR => push(Ev::UiChar(w as u16)),
        WM_KEYDOWN if w == VK_ESCAPE as usize => push(Ev::UiClose),
        WM_CLOSE => push(Ev::UiClose),
        WM_PAINT => {
            ValidateRect(h, null());
            push(Ev::UiPaint);
        }
        WM_ERASEBKGND => return 1,
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

/// Прозрачное окно на весь монитор.
struct View {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    dirty: Vec<[i32; 4]>,
    clickable: bool,
    shown: bool,
    /// Сколько кадров осталось до полной перерисовки окна.
    refresh: u32,
}

impl View {
    unsafe fn new(r: RECT) -> Option<View> {
        // Две нижние строки не занимаем: там ждёт мышь скрытая панель задач.
        let (w, h) = (r.right - r.left, r.bottom - r.top - 2);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(VIEW_CLASS).as_ptr(),
            wide("Снег").as_ptr(),
            WS_POPUP,
            r.left,
            r.top,
            w,
            h,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        // Иначе Windows считает нас полноэкранной программой и держит панель задач под окнами.
        SetPropW(hwnd, wide("NonRudeHWND").as_ptr(), 1 as _);
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let v = View {
            hwnd,
            dc,
            bmp,
            bits: bits as *mut u32,
            x: r.left,
            y: r.top,
            w,
            h,
            dirty: Vec::new(),
            clickable: false,
            shown: false,
            refresh: 0,
        };
        if hwnd.is_null() || dc.is_null() || bmp.is_null() || bits.is_null() {
            return None;
        }
        SelectObject(dc, bmp);
        // Пустая область размытия включает попиксельную прозрачность обычного окна:
        // в отличие от UpdateLayeredWindow можно обновлять только изменившиеся места.
        let rgn = CreateRectRgn(0, 0, -1, -1);
        let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: 1, hRgnBlur: rgn, fTransitionOnMaximized: 0 };
        DwmEnableBlurBehindWindow(hwnd, &bb);
        DeleteObject(rgn);
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        Some(v)
    }

    unsafe fn paint(&mut self, world: &World) {
        let px = std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize);
        let mut cv = Canvas { px, w: self.w, h: self.h, ox: self.x, oy: self.y, dirty: &mut self.dirty };
        let old = cv.dirty.clone();
        cv.clear();
        world.draw(&mut cv);
        let dc = GetDC(self.hwnd);
        if self.refresh == 0 {
            self.refresh = 300;
            BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        } else {
            self.refresh -= 1;
            // Один вызов с областью отсечения в разы дешевле сотен мелких копирований.
            let rgn = dirty_region(self.w, self.h, self.dirty.iter().chain(&old));
            SelectClipRgn(dc, rgn);
            BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
            SelectClipRgn(dc, null_mut());
            DeleteObject(rgn);
        }
        ReleaseDC(self.hwnd, dc);
        GdiFlush();
    }
    unsafe fn show(&mut self, on: bool) {
        if self.shown != on {
            self.shown = on;
            self.refresh = 0;
            ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if on {
                SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Мышь проходит насквозь, пока под курсором нет чего-то, что можно взять.
    unsafe fn set_clickable(&mut self, on: bool) {
        if self.clickable != on {
            self.clickable = on;
            let s = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let t = WS_EX_TRANSPARENT as isize;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { s & !t } else { s | t });
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

/// Собирает прямоугольники в область из клеток 16x16, строками слева направо.
unsafe fn dirty_region<'a>(w: i32, h: i32, rects: impl Iterator<Item = &'a [i32; 4]>) -> HRGN {
    const T: i32 = 16;
    let (cols, rows) = ((w + T - 1) / T, (h + T - 1) / T);
    let mut grid = vec![false; (cols * rows) as usize];
    for [x0, y0, x1, y1] in rects {
        for y in y0 / T..=(y1 - 1) / T {
            grid[(y * cols + x0 / T) as usize..=(y * cols + (x1 - 1) / T) as usize].fill(true);
        }
    }
    // Заголовок RGNDATAHEADER: размер, тип, число прямоугольников, размер буфера, границы.
    let mut data = vec![32i32, RDH_RECTANGLES as i32, 0, 0, 0, 0, w, h];
    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let from = x;
            while x < cols && grid[(y * cols + x) as usize] {
                x += 1;
            }
            if x > from {
                data.extend([from * T, y * T, (x * T).min(w), ((y + 1) * T).min(h)]);
                data[2] += 1;
            }
            x += 1;
        }
    }
    ExtCreateRegion(null(), data.len() as u32 * 4, data.as_ptr() as *const RGNDATA)
}

fn bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi
}

// ---------- мониторы и окна ----------

unsafe extern "system" fn on_monitor(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    let mut i: MONITORINFO = std::mem::zeroed();
    i.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(m, &mut i) != 0 {
        let v = &mut *(out as *mut Vec<(RECT, RECT)>);
        if i.dwFlags & MONITORINFOF_PRIMARY != 0 {
            v.insert(0, (i.rcMonitor, i.rcWork));
        } else {
            v.push((i.rcMonitor, i.rcWork));
        }
    }
    1
}

unsafe fn monitors() -> Vec<(RECT, RECT)> {
    let mut v: Vec<(RECT, RECT)> = Vec::new();
    EnumDisplayMonitors(null_mut(), null(), Some(on_monitor), &mut v as *mut _ as LPARAM);
    v
}

struct AppWin {
    hwnd: HWND,
    r: RECT,
    /// Развёрнуто или с заголовком, то есть обычное окно, а не полноэкранная игра.
    framed: bool,
    zoomed: bool,
    taskbar: bool,
    /// Имя программы без .exe, строчными буквами.
    exe: String,
}

unsafe fn frame(h: HWND) -> Option<RECT> {
    let mut r: RECT = std::mem::zeroed();
    let ok = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as _, size_of::<RECT>() as u32) == 0
        || GetWindowRect(h, &mut r) != 0;
    ok.then_some(r)
}

unsafe extern "system" fn on_window(h: HWND, out: LPARAM) -> BOOL {
    if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
        return 1;
    }
    let mut buf = [0u16; 64];
    let n = GetClassNameW(h, buf.as_mut_ptr(), 64).max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n]);
    let taskbar = class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd";
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    if !taskbar {
        if ex & (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 || class == "Progman" || class == "WorkerW" {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as _, 4);
        if cloaked != 0 {
            return 1;
        }
    }
    let Some(r) = frame(h) else { return 1 };
    if !taskbar && (r.right - r.left < 120 || r.bottom - r.top < 60) {
        return 1;
    }
    let zoomed = IsZoomed(h) != 0;
    let framed = zoomed || GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
    let exe = if taskbar { String::new() } else { exe_name(h) };
    (*(out as *mut Vec<AppWin>)).push(AppWin { hwnd: h, r, framed, zoomed, taskbar, exe });
    1
}

/// Имя программы, которой принадлежит окно. Запоминается, чтобы не спрашивать систему каждый раз.
unsafe fn exe_name(h: HWND) -> String {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let key = (h as isize, pid);
    if let Some(n) = EXES.with(|m| m.borrow().get(&key).cloned()) {
        return n;
    }
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    let mut name = String::new();
    if !p.is_null() {
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        if QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n) != 0 {
            let path = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
            name = path.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").to_string();
        }
        CloseHandle(p);
    }
    EXES.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 200 {
            m.clear();
        }
        m.insert(key, name.clone());
    });
    name
}

fn app_title(exe: &str) -> String {
    let known = [
        ("chrome", "Google Chrome"), ("opera", "Opera"), ("msedge", "Microsoft Edge"), ("firefox", "Firefox"),
        ("browser", "Яндекс Браузер"), ("explorer", "Проводник"), ("code", "Visual Studio Code"),
        ("applicationframehost", "Приложения Windows"), ("windowsterminal", "Терминал"),
    ];
    if let Some(k) = known.iter().find(|k| k.0 == exe) {
        return tr(k.1).into();
    }
    let mut c = exe.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Исключения из настроек с названиями: берём подпись ярлыка, если он есть.
fn rule_list(set: &Settings, desk: &[(String, String)]) -> Vec<(String, String)> {
    set.apps.iter().map(|a| (a.0.clone(), desk.iter().find(|d| d.0 == a.0).map_or_else(|| app_title(&a.0), |d| d.1.clone()))).collect()
}

/// Программы, открытые сейчас.
fn open_list(apps: &[AppWin], own: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for a in apps {
        if !a.exe.is_empty() && a.exe != own && !v.iter().any(|x| x.0 == a.exe) {
            v.push((a.exe.clone(), app_title(&a.exe)));
        }
    }
    v.sort();
    v
}

fn own_exe() -> String {
    std::env::current_exe().ok().and_then(|p| Some(p.file_stem()?.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// Окно развёрнуто или прижато к краям экрана, а не просто лежит поверх остальных.
fn tiled(a: &AppWin, r: &RECT) -> bool {
    const NEAR: i32 = 12;
    let edges = [a.r.left <= r.left + NEAR, a.r.top <= r.top + NEAR, a.r.right >= r.right - NEAR, a.r.bottom >= r.bottom - NEAR];
    a.zoomed || edges.iter().filter(|e| **e).count() >= 2
}

/// Идёт ли снег на мониторе, копится ли внизу и закрыт ли экран целиком. Закрытым он считается,
/// когда почти весь занят развёрнутыми или прижатыми окнами; тогда решают их правила.
/// Обычные окна поверх них ни на что не влияют.
fn floor(set: &Settings, apps: &[AppWin], own: &str, r: &RECT) -> (bool, bool, bool) {
    const N: (i32, i32) = (16, 9);
    let (mut hit, mut snow, mut low, mut pile) = (0, 0, 0, 0);
    for j in 0..N.1 {
        for i in 0..N.0 {
            let x = r.left + (r.right - r.left) * (2 * i + 1) / (2 * N.0);
            let y = r.top + (r.bottom - r.top) * (2 * j + 1) / (2 * N.1);
            if let Some(a) = apps.iter().find(|a| !a.taskbar && a.exe != own && inside(&a.r, x, y) && tiled(a, r)) {
                let (s, p) = set.over_app(set.app(&a.exe));
                hit += 1;
                snow += s as i32;
                if j == N.1 - 1 {
                    low += 1;
                    pile += p as i32;
                }
            }
        }
    }
    if hit * 100 < N.0 * N.1 * 92 {
        return (true, true, false);
    }
    (snow * 2 > hit, pile * 2 > low, true)
}

fn inside(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

// ---------- автозапуск и настройки ----------

unsafe fn autostart_get() -> bool {
    let mut n = 0u32;
    RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), &mut n) == 0
}

unsafe fn autostart_set(on: bool) -> bool {
    RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(OLD_RUN_NAME).as_ptr());
    if on {
        let Ok(exe) = std::env::current_exe() else { return false };
        let v = wide(&format!("\"{}\"", exe.display()));
        RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), REG_SZ, v.as_ptr() as _, v.len() as u32 * 2) == 0
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr()) == 0
    }
}

unsafe fn dark_theme() -> bool {
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let (mut v, mut n) = (1u32, 4u32);
    RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), wide("AppsUseLightTheme").as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut _ as _, &mut n);
    v == 0
}

/// Включён ли сейчас экономный режим.
unsafe fn eco(set: &Settings) -> bool {
    match set.get(K::Eco) {
        0 => false,
        1 => {
            let mut p: SYSTEM_POWER_STATUS = std::mem::zeroed();
            GetSystemPowerStatus(&mut p) != 0 && p.ACLineStatus == 0
        }
        _ => true,
    }
}

/// Реплики живут до конца программы: их немного, а персонажам нужен простой доступ.
fn intern(s: &str) -> &'static str {
    thread_local!(static SEEN: RefCell<std::collections::HashSet<&'static str>> = RefCell::new(Default::default()));
    SEEN.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(x) = m.get(s) {
            return *x;
        }
        let x: &'static str = Box::leak(s.to_string().into_boxed_str());
        m.insert(x);
        x
    })
}

/// Режим стрима: окно видно на экране, но не попадает в запись, трансляцию и снимки.
unsafe fn hide_from_capture(h: HWND, on: bool) {
    SetWindowDisplayAffinity(h, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
}

/// Текст из буфера обмена, когда человек сам нажал Ctrl+V.
unsafe fn clipboard(h: HWND) -> String {
    const UNICODE_TEXT: u32 = 13;
    let mut s = String::new();
    if OpenClipboard(h) != 0 {
        let m = GetClipboardData(UNICODE_TEXT);
        if !m.is_null() {
            let p = GlobalLock(m) as *const u16;
            if !p.is_null() {
                let n = (0..GlobalSize(m) / 2).take(500).take_while(|i| *p.add(*i) != 0).count();
                s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                GlobalUnlock(m);
            }
        }
        CloseClipboard();
    }
    s
}

/// Переносит настройки в симуляцию.
fn apply(set: &Settings, eco: bool, w: &mut World) {
    w.cfg = Cfg {
        speed: set.frac(K::Speed),
        flake: set.frac(K::Flake),
        pile_ground: set.get(K::PileGround) as f32,
        pile_window: set.get(K::PileWindow) as f32,
        blizzard: set.on(K::Blizzard),
        icicles: set.on(K::Icicles),
        cursor_snow: set.on(K::CursorSnow),
        pals: set.get(K::Pals) as usize,
        size: set.frac(K::Size),
        hats: settings::HATS.map(|k| set.get(k) as u8),
        music: set.on(K::Music),
        fort: set.on(K::Fort),
        build_where: set.get(K::BuildWhere) as u8,
        build_mon: set.get(K::BuildMon) as usize,
        build_from: set.frac(K::BuildFrom),
        build_to: set.frac(K::BuildTo),
        speech: set.on(K::Speech),
        own: set.phrases.iter().map(|p| intern(p)).collect(),
        only_own: set.on(K::OnlyOwn),
        react: set.on(K::React),
        build: set.on(K::Build),
        max_men: set.get(K::MaxMen) as usize,
        shovel: set.on(K::Shovel),
        sled: set.on(K::Sled),
        skates: set.on(K::Skates),
        board: set.on(K::Board),
        tube: set.on(K::Tube),
        pal_colors: settings::PAL_COLOR.map(|k| settings::PAL_COLORS[set.get(k) as usize]),
        fights: set.on(K::Fights),
        garland: set.on(K::Garland),
        tree: set.on(K::Tree),
        tree_x: set.frac(K::TreePos),
        count_x: set.frac(K::CountPos),
        hide_low: set.on(K::HideLow),
        holiday: set.get(K::Holiday) as usize,
        stash: set.on(K::Stash),
        stash_x: set.frac(K::StashPos),
        stash_mon: set.get(K::StashMon) as usize,
    };
    w.claude_on = set.on(K::Claude);
    w.decor = set.get(K::Decor);
    w.gifts = set.get(K::Gifts);
    w.set_density(set.frac(K::Density) * if eco { 0.6 } else { 1.0 });
}

/// Отсчёт и праздник. Возвращает true, если настройки изменились.
unsafe fn new_year(set: &mut Settings, w: &mut World) -> bool {
    let mut t: SYSTEMTIME = std::mem::zeroed();
    GetLocalTime(&mut t);
    let (y, date, time) = (t.wYear as i64, (t.wYear as i64, t.wMonth as i64, t.wDay as i64), (t.wHour as i64, t.wMinute as i64, t.wSecond as i64));
    let mut changed = false;
    w.count.clear();
    w.big.clear();
    if set.on(K::Countdown) {
        if set.get(K::CountYear) == 0 {
            set.set(K::CountYear, y as i32 + 1);
            changed = true;
        }
        let left = settings::seconds_to_year(set.get(K::CountYear) as i64, date, time);
        if left <= 0 {
            // Праздник наступил: новый отсчёт сам не начинается.
            set.set(K::Countdown, 0);
            set.set(K::CountYear, 0);
            changed = true;
        } else if left <= 10 {
            w.big = left.to_string();
        } else {
            w.count = settings::countdown_text(left);
        }
    }
    if set.on(K::Fireworks) && (t.wMonth, t.wDay, t.wHour) == (1, 1, 0) && t.wMinute < 3 {
        w.start_fireworks(1.5);
        if t.wMinute < 1 {
            w.big = if lang::english() { format!("Happy New Year {y}!") } else { format!("С Новым {y} годом!") };
        }
    }
    changed
}

// ---------- трей ----------

unsafe fn make_icon() -> HICON {
    let n = GetSystemMetrics(SM_CXSMICON).max(16);
    let px = world::icon(n);
    let mut bits = null_mut();
    let color = CreateDIBSection(null_mut(), &bitmap_info(n, n), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if color.is_null() || bits.is_null() {
        return LoadIconW(null_mut(), IDI_APPLICATION);
    }
    std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
    let mask = CreateBitmap(n, n, 1, 1, null());
    let icon = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
    DeleteObject(color);
    DeleteObject(mask);
    icon
}

unsafe fn tray(ctl: HWND, icon: HICON, action: NOTIFY_ICON_MESSAGE) {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = ctl;
    d.uID = 1;
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = icon;
    let tip = wide(tr("Снег на рабочем столе"));
    d.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(action, &d);
}

/// Номер сегодняшнего дня.
unsafe fn today() -> i32 {
    let mut t: SYSTEMTIME = std::mem::zeroed();
    GetLocalTime(&mut t);
    settings::day_number(t.wYear as i64, t.wMonth as i64, t.wDay as i64) as i32
}

/// Подарок дня: новая шапка, а когда все собраны, салют.
unsafe fn open_gift(set: &mut Settings, w: &mut World) {
    let day = today();
    if set.get(K::LastGift) == day {
        w.say_now(tr("Завтра будет ещё!"));
        return;
    }
    set.set(K::LastGift, day);
    let locked: Vec<usize> = world::hats::PRIZES.filter(|h| !set.has_hat(*h)).collect();
    if locked.is_empty() {
        w.start_fireworks(8.0);
        w.gift_opened(tr("Все шапки собраны, держи салют!"));
    } else {
        let h = locked[GetTickCount() as usize / 7 % locked.len()];
        set.set(K::Unlocked, set.get(K::Unlocked) | 1 << h);
        set.set(if set.on(K::Claude) { K::HatClaude } else { K::HatPal1 }, h as i32);
        w.gift_opened(intern(&format!("{} {}!", tr("Новая шапка:"), tr(world::hats::NAMES[h]).to_lowercase())));
    }
    set.set(K::Gifts, w.gifts);
}

/// Кто получает просьбы, если не нажали ни на кого: Клод, а без него друг.
fn main_actor(set: &Settings) -> u8 {
    (!set.on(K::Claude) && set.on(K::Pals)) as u8
}

unsafe fn menu(ctl: HWND, set: &Settings, paused: bool, who: u8, fresh: bool) -> usize {
    let m = CreatePopupMenu();
    let item = |id: usize, text: &str, on: bool| {
        AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { 0 }, id, wide(tr(text)).as_ptr());
    };
    let line = || {
        AppendMenuW(m, MF_SEPARATOR, 0, null());
    };
    if fresh {
        item(12, "Скачать новую версию", false);
        line();
    }
    item(1, "Настройки...", false);
    line();
    item(9, "Снегопад", set.on(K::Falling));
    if set.on(K::Claude) || set.on(K::Pals) {
        let pal = who > 0;
        item(3, if pal { "Попросить друга слепить снеговика" } else { "Попросить Клода слепить снеговика" }, false);
        item(11, if pal { "Попросить друга построить крепость" } else { "Попросить Клода построить крепость" }, false);
        item(8, if pal { "Попросить друга почистить снег" } else { "Попросить Клода почистить снег" }, false);
    }
    item(4, "Убрать весь снег", false);
    line();
    item(5, "Пауза", paused);
    item(7, "Выход", false);
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    SetForegroundWindow(ctl);
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, ctl, null());
    PostMessageW(ctl, WM_NULL, 0, 0);
    DestroyMenu(m);
    id as usize
}

// ---------- главный цикл ----------

unsafe fn open_settings(icon: HICON) -> Option<Ui> {
    let s = GetDpiForSystem() as f32 / 96.0;
    let (w, h) = ui::size(s);
    let mut work: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as _, 0);
    let (x, y) = ((work.left + work.right - w) / 2, ((work.top + work.bottom - h) / 2).max(work.top + 30));
    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        wide(UI_CLASS).as_ptr(),
        wide(tr("MiniClaude: настройки")).as_ptr(),
        WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
        x,
        y,
        w,
        h,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hwnd.is_null() {
        return None;
    }
    let round = DWMWCP_ROUND;
    DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &round as *const _ as _, 4);
    SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
    SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
    let ui = Ui::new(hwnd, s);
    bring_front(hwnd);
    ui
}

/// Поднимает окно над остальными, даже если Windows не отдаёт фокус.
unsafe fn bring_front(h: HWND) {
    ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
    for z in [HWND_TOPMOST, HWND_NOTOPMOST] {
        SetWindowPos(h, z, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    }
    SetForegroundWindow(h);
}

/// Основной монитор первый; отключённые в настройках пропускаются.
unsafe fn build_views(world: &mut World, set: &Settings) -> (Vec<View>, Vec<(RECT, RECT)>, usize) {
    let all = monitors();
    let total = all.len();
    let mut mons: Vec<(usize, (RECT, RECT))> = all.iter().copied().enumerate().filter(|(i, _)| MONITORS.get(*i).is_none_or(|k| set.on(*k))).collect();
    if mons.is_empty() {
        mons = all.into_iter().enumerate().take(1).collect();
    }
    let list: Vec<Mon> = mons
        .iter()
        .map(|(id, (m, w))| Mon {
            id: *id,
            l: m.left as f32,
            t: m.top as f32,
            r: m.right as f32,
            b: m.bottom as f32,
            ground: w.bottom as f32,
            low: false,
            snow: true,
            pile: true,
            full: false,
        })
        .collect();
    if !list.is_empty() {
        world.set_monitors(list);
    }
    let mons: Vec<(RECT, RECT)> = mons.into_iter().map(|m| m.1).collect();
    let views: Vec<View> = mons.iter().filter_map(|(m, _)| View::new(*m)).collect();
    for v in &views {
        hide_from_capture(v.hwnd, set.on(K::Stream));
    }
    (views, mons, total)
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    unsafe {
        match arg.as_str() {
            "--autostart-on" => std::process::exit(!autostart_set(true) as i32),
            "--autostart-off" => std::process::exit(!autostart_set(false) as i32),
            "--quit" => {
                let h = FindWindowW(wide(CTL_CLASS).as_ptr(), null());
                if !h.is_null() {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                return;
            }
            _ => run(),
        }
    }
}

unsafe fn run() {
    CreateMutexW(null(), 0, wide("Local\\MiniClaudeSingle").as_ptr());
    if GetLastError() == ERROR_ALREADY_EXISTS {
        let h = FindWindowW(wide(CTL_CLASS).as_ptr(), null());
        if !h.is_null() {
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(h, WM_OPEN, 0, 0);
        }
        return;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    let inst = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.hInstance = inst;
    let (view_class, ctl_class) = (wide(VIEW_CLASS), wide(CTL_CLASS));
    wc.lpfnWndProc = Some(view_proc);
    wc.lpszClassName = view_class.as_ptr();
    RegisterClassW(&wc);
    wc.lpfnWndProc = Some(ctl_proc);
    wc.lpszClassName = ctl_class.as_ptr();
    RegisterClassW(&wc);
    let ui_class = wide(UI_CLASS);
    wc.lpfnWndProc = Some(ui_proc);
    wc.lpszClassName = ui_class.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.style = CS_DROPSHADOW;
    RegisterClassW(&wc);
    // Обычное скрытое окно (не message-only), чтобы получать широковещательные сообщения.
    let ctl = CreateWindowExW(WS_EX_TOOLWINDOW, ctl_class.as_ptr(), ctl_class.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
    TASKBAR_MSG.with(|t| *t.borrow_mut() = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

    let first = Settings::first_run();
    let mut set = Settings::load();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    lang::set(set.get(K::Lang));
    let mut saving = eco(&set);
    let mut world = World::new(seed, GetDpiForSystem() as f32 / 96.0, set.frac(K::Density));
    apply(&set, saving, &mut world);
    if !set.on(K::Falling) {
        world.set_falling(false);
    }
    let (mut views, mut mons, mut total) = build_views(&mut world, &set);
    let mut ui: Option<Ui> = None;
    let mut env = Env::default();
    let mut last_apply = set.clone();
    let own = own_exe();
    if first {
        set.save();
        push(Ev::Open);
    }
    let icon = make_icon();
    tray(ctl, icon, NIM_ADD);

    let timer = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
    let mut apps: Vec<AppWin> = Vec::new();
    let mut scan = 0.0f32;
    let mut desk = 0.0f32;
    let mut unlocked = true;
    let mut last = Instant::now();
    let mut avg = 1.0 / 60.0f32;
    let (mut repaint, mut unsaved, mut said) = (false, false, false);
    let started = Instant::now();
    let mut asked_day = 0;
    let mut meter: Option<audio::Meter> = None;
    let mut heard = 0.0f32;
    let (mut frame_s, mut frame_n) = pacing();

    loop {
        // Сообщения Windows.
        pump();

        let mut cur = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cur);
        let mut ci: CURSORINFO = std::mem::zeroed();
        ci.cbSize = size_of::<CURSORINFO>() as u32;
        world.pointer = if GetCursorInfo(&mut ci) == 0 || ci.flags != CURSOR_SHOWING {
            Pointer::Hidden
        } else if ci.hCursor == LoadCursorW(null_mut(), IDC_ARROW) {
            Pointer::Arrow
        } else if ci.hCursor == LoadCursorW(null_mut(), IDC_IBEAM) {
            Pointer::Beam
        } else {
            Pointer::Other
        };
        let ctrl = GetAsyncKeyState(VK_CONTROL as i32) < 0;
        // Поверх приложений сугробы трогаем только с Ctrl, чтобы не мешать кликам.
        let free = |apps: &[AppWin], x: i32, y: i32| ctrl || !apps.iter().any(|a| inside(&a.r, x, y));

        for e in EVENTS.with(|v| std::mem::take(&mut *v.borrow_mut())) {
            match e {
                Ev::Down(x, y) => {
                    world.press(x as f32, y as f32, free(&apps, x, y));
                }
                Ev::Display => {
                    let now = monitors();
                    let same = |a: &RECT, b: &RECT| (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom);
                    if now.len() != total || mons.iter().any(|a| !now.iter().any(|b| same(&a.0, &b.0) && same(&a.1, &b.1))) {
                        views.clear();
                        (views, mons, total) = build_views(&mut world, &set);
                        scan = 0.0;
                        (frame_s, frame_n) = pacing();
                    }
                }
                Ev::Taskbar => tray(ctl, icon, NIM_ADD),
                Ev::Quit => {
                    tray(ctl, icon, NIM_DELETE);
                    return;
                }
                Ev::Picked => {
                    if let Some(exe) = pick::take_picked() {
                        set.set_app(&exe, settings::APP_FALL);
                        repaint = true;
                    }
                }
                Ev::Updated => {
                    env.update = update::take();
                    if matches!(env.update, Some(update::State::New(_))) {
                        world.say_now(tr("Вышла новая версия! Она в меню"));
                    }
                    repaint = true;
                }
                Ev::Menu(at) => {
                    let who = at.and_then(|(x, y)| world.who_at(x as f32, y as f32)).unwrap_or(main_actor(&set));
                    match menu(ctl, &set, env.paused, who, matches!(env.update, Some(update::State::New(_)))) {
                        11 => world.ask_fort(who),
                        12 => update::open_page(true),
                        1 => push(Ev::Open),
                        9 => set.set(K::Falling, !set.on(K::Falling) as i32),
                        3 => world.ask_build(who),
                        8 => world.ask_shovel(who),
                        4 => world.clear_snow(),
                        5 => env.paused = !env.paused,
                        7 => push(Ev::Quit),
                        _ => {}
                    }
                    last = Instant::now();
                    repaint = true;
                }
                Ev::Open => {
                    if let Some(u) = &ui {
                        bring_front(u.hwnd);
                    } else {
                        env.dark = dark_theme();
                        env.autostart = autostart_get();
                        env.desk = pick::desktop_apps();
                        ui = open_settings(icon);
                        if let Some(u) = &ui {
                            hide_from_capture(u.hwnd, set.on(K::Stream));
                        }
                        repaint = true;
                    }
                }
                Ev::UiClose => ui = None,
                Ev::UiPaint => {
                    if let Some(u) = &ui {
                        u.blit();
                    }
                }
                Ev::UiChar(c) => {
                    let Some(u) = &mut ui else { continue };
                    let out = if c == 22 {
                        u.paste(&clipboard(u.hwnd));
                        Out::Repaint
                    } else {
                        u.key(c, &mut set)
                    };
                    repaint |= out != Out::None;
                    if out == Out::Said {
                        said = true;
                    }
                }
                Ev::UiWheel(d) => {
                    if let Some(u) = &mut ui {
                        u.wheel(d);
                        repaint = true;
                    }
                }
                Ev::UiUp => {
                    if let Some(u) = &mut ui {
                        u.up();
                        repaint = true;
                    }
                }
                Ev::UiDown(x, y) | Ev::UiMove(x, y) => {
                    let Some(u) = &mut ui else { continue };
                    if let Some((gx, gy)) = u.drag {
                        SetWindowPos(u.hwnd, null_mut(), cur.x - gx, cur.y - gy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                        continue;
                    }
                    let out = if matches!(e, Ev::UiDown(..)) { u.down(x, y, &mut set) } else { u.moved(x, y, &mut set) };
                    repaint |= out != Out::None;
                    match out {
                        Out::Close => ui = None,
                        Out::Said => said = true,
                        Out::PickFile => pick::ask_file(ctl, WM_PICKED),
                        Out::Changed(K::Countdown) => set.set(K::CountYear, 0),
                        Out::Run(c) => match c {
                            Cmd::Build => world.ask_build(main_actor(&set)),
                            Cmd::Shovel => world.ask_shovel(main_actor(&set)),
                            Cmd::Fort => world.ask_fort(main_actor(&set)),
                            Cmd::Gift => world.gift_click = true,
                            Cmd::Page => update::open_page(false),
                            Cmd::Update => {
                                if matches!(env.update, Some(update::State::New(_))) {
                                    update::open_page(true);
                                } else if env.update != Some(update::State::Checking) && update::check(ctl, WM_UPDATE) {
                                    env.update = Some(update::State::Checking);
                                }
                            }
                            Cmd::Clear => world.clear_snow(),
                            Cmd::Blizzard => world.start_blizzard(),
                            Cmd::Fireworks => world.start_fireworks(12.0),
                            Cmd::Undress => {
                                set.set(K::Decor, 0);
                                set.set(K::Gifts, 0);
                            }
                            Cmd::Autostart => {
                                autostart_set(!env.autostart);
                                env.autostart = autostart_get();
                            }
                            Cmd::Pause => env.paused = !env.paused,
                            Cmd::Reset => set.reset(),
                            Cmd::Quit => push(Ev::Quit),
                        },
                        _ => {}
                    }
                }
            }
        }
        if std::mem::take(&mut world.gift_click) {
            open_gift(&mut set, &mut world);
            repaint = true;
        }
        // Настройки поменялись: применяем сразу, сохраняем, когда мышь отпущена.
        if set != last_apply {
            let moved = MONITORS.iter().any(|k| set.on(*k) != last_apply.on(*k));
            if set.on(K::Falling) != last_apply.on(K::Falling) {
                world.set_falling(set.on(K::Falling));
            }
            apply(&set, saving, &mut world);
            if set.on(K::Stream) != last_apply.on(K::Stream) {
                for h in views.iter().map(|v| v.hwnd).chain(ui.iter().map(|u| u.hwnd)) {
                    hide_from_capture(h, set.on(K::Stream));
                }
            }
            if set.get(K::Lang) != last_apply.get(K::Lang) {
                lang::set(set.get(K::Lang));
                tray(ctl, icon, NIM_MODIFY);
                new_year(&mut set, &mut world);
            }
            if moved {
                views.clear();
                (views, mons, total) = build_views(&mut world, &set);
            }
            scan = 0.0;
            last_apply = set.clone();
            unsaved = true;
        }
        if std::mem::take(&mut said) {
            if let Some(p) = set.phrases.last() {
                world.say_now(intern(p));
            }
        }
        if unsaved && GetAsyncKeyState(VK_LBUTTON as i32) >= 0 {
            unsaved = false;
            set.save();
        }
        if repaint {
            repaint = false;
            env.monitors = total;
            if ui.is_some() {
                env.apps = rule_list(&set, &env.desk);
                env.open = open_list(&apps, &own);
            }
            if let Some(u) = &mut ui {
                u.render(&set, &env);
                u.blit();
            }
        }

        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        if world.holding() && GetAsyncKeyState(button as i32) >= 0 {
            world.release();
        }

        let real = last.elapsed().as_secs_f32();
        last = Instant::now();
        // Ровный шаг: мелкий разброс таймера не должен превращаться в дрожание.
        if (real - avg).abs() < avg * 0.5 {
            avg += (real - avg) * 0.1;
        } else {
            avg = real.clamp(0.001, 0.05);
        }
        let dt = avg;

        // Экран блокировки: рисовать не для кого.
        desk -= real;
        if desk <= 0.0 {
            desk = 0.5;
            let d = OpenInputDesktop(0, 0, 1);
            unlocked = !d.is_null();
            if unlocked {
                CloseDesktop(d);
            }
            if ui.is_some() && open_list(&apps, &own) != env.open {
                repaint = true;
            }
            // Раз в секунду: праздник, батарея, присутствие человека, украшения ёлки.
            if new_year(&mut set, &mut world) {
                repaint = true;
            }
            // Каждый день под ёлкой ждёт хотя бы один подарок.
            let day = today();
            env.gift_done = set.get(K::LastGift) == day;
            if !env.gift_done && set.on(K::Tree) {
                world.gifts = world.gifts.max(1);
            }
            if set.on(K::Updates) && asked_day != day && started.elapsed().as_secs() > 20 {
                asked_day = day;
                update::check(ctl, WM_UPDATE);
            }
            set.set(K::Decor, world.decor);
            set.set(K::Gifts, world.gifts);
            if eco(&set) != saving {
                saving = !saving;
                apply(&set, saving, &mut world);
            }
            let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            if GetLastInputInfo(&mut li) != 0 {
                let mut t: SYSTEMTIME = std::mem::zeroed();
                GetLocalTime(&mut t);
                world.presence(GetTickCount().wrapping_sub(li.dwTime) as f32 / 1000.0, t.wHour as u32);
            }
        }

        let mut wait = 0.5;
        let mut vsync = false;
        if env.paused || !unlocked || mons.is_empty() {
            for v in &mut views {
                v.show(false);
            }
        } else {
            scan -= real;
            // Окно развернули, свернули или растянули: реагируем в этом же кадре.
            let changed = world.surface_keys().any(|(k, w)| {
                let h = k as HWND;
                IsIconic(h) != 0 || IsZoomed(h) != 0 || IsWindowVisible(h) == 0 || frame(h).is_some_and(|r| (r.right - r.left) as f32 != w)
            });
            if scan <= 0.0 || changed {
                scan = 0.2;
                apps.clear();
                EnumWindows(Some(on_window), &mut apps as *mut _ as LPARAM);
                let list: Vec<Win> = apps
                    .iter()
                    .map(|a| Win {
                        key: a.hwnd as isize,
                        l: a.r.left as f32,
                        t: a.r.top as f32,
                        r: a.r.right as f32,
                        b: a.r.bottom as f32,
                        solid: !a.zoomed && !a.taskbar,
                        pile: !matches!(set.app(&a.exe), settings::APP_FALL | settings::APP_NONE),
                        mute: set.app(&a.exe) == settings::APP_NONE,
                    })
                    .collect();
                let low: Vec<bool> = mons
                    .iter()
                    .map(|(m, w)| {
                        let y = w.bottom - 8;
                        (1..8).filter(|k| apps.iter().any(|a| !a.taskbar && inside(&a.r, m.left + (m.right - m.left) * k / 8, y))).count() >= 3
                    })
                    .collect();
                for (i, (_, work)) in mons.iter().enumerate() {
                    let (snow, pile, full) = floor(&set, &apps, &own, work);
                    world.set_floor(i, snow, pile, full);
                }
                world.sync(&list, &low);
                // Полноэкранная игра или видео: на этом мониторе снег прячем.
                for v in &mut views {
                    let top = apps.iter().find(|a| !a.taskbar && inside(&a.r, v.x + v.w / 2, v.y + v.h / 2));
                    let full = set.on(K::HideFull) && top.is_some_and(|a| {
                        !a.framed && a.r.left <= v.x && a.r.top <= v.y && a.r.right >= v.x + v.w && a.r.bottom >= v.y + v.h
                    });
                    v.show(!full);
                }
            } else {
                // Между полными обходами только двигаем снег за окнами.
                let keys: Vec<isize> = world.surface_keys().map(|k| k.0).collect();
                for k in keys {
                    if let Some(r) = frame(k as HWND) {
                        world.move_surface(k, r.left as f32, r.top as f32);
                    }
                }
            }
            if views.iter().any(|v| v.shown) {
                let c = (cur.x as f32, cur.y as f32);
                if set.on(K::Music) {
                    heard += dt;
                    if heard > 0.03 {
                        world.hear(meter.get_or_insert_with(audio::Meter::new).peak(), heard);
                        heard = 0.0;
                    }
                } else if meter.take().is_some() {
                    world.hear(0.0, 60.0);
                }
                world.step(dt, c);
                for key in world.wanted_text() {
                    if !world.text.contains_key(&key) {
                        if world.text.len() > 12 {
                            world.text.clear();
                        }
                        let m = text::raster(&key.0, key.1);
                        world.text.insert(key, m);
                    }
                }
                let hot = world.holding() || world.hover(c.0, c.1, free(&apps, cur.x, cur.y));
                for v in views.iter_mut().filter(|v| v.shown) {
                    v.set_clickable(hot);
                    v.paint(&world);
                }
                vsync = world.lively() && !saving;
                wait = if vsync { frame_s * (frame_n as f32 - 0.5) } else { 0.033 };
            }
        }

        // Ждём срока кадра; сообщения разбираем, но лишних кадров из-за них не рисуем.
        loop {
            let left = wait - last.elapsed().as_secs_f32();
            if left <= 0.0 || EVENTS.with(|v| v.borrow().iter().any(|e| !matches!(e, Ev::UiMove(..)))) {
                break;
            }
            let due = -((left * 1.0e7) as i64).max(1000);
            SetWaitableTimer(timer, &due, 0, None, null(), 0);
            MsgWaitForMultipleObjectsEx(1, &timer, 1000, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            pump();
        }
        // Последние полкадра ждём сам экран, тогда движение попадает точно в его обновление.
        if vsync && DwmFlush() != 0 {
            Sleep(5);
        }
    }
}

unsafe fn pump() {
    let mut msg: MSG = std::mem::zeroed();
    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

/// Период обновления экрана и через сколько обновлений рисовать (не чаще ~75 кадров/с).
unsafe fn pacing() -> (f32, u32) {
    let mut t: DWM_TIMING_INFO = std::mem::zeroed();
    t.cbSize = size_of::<DWM_TIMING_INFO>() as u32;
    let r = if DwmGetCompositionTimingInfo(null_mut(), &mut t) == 0 { t.rateRefresh } else { return (1.0 / 60.0, 1) };
    let hz = (r.uiNumerator as f32 / r.uiDenominator.max(1) as f32).clamp(30.0, 500.0);
    (1.0 / hz, (hz / 75.0).ceil() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(exe: &str, l: i32, t: i32, r: i32, b: i32) -> AppWin {
        AppWin { hwnd: null_mut(), r: RECT { left: l, top: t, right: r, bottom: b }, framed: true, zoomed: false, taskbar: false, exe: exe.into() }
    }

    #[test]
    fn covered_screen_follows_app_rules() {
        let scr = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut set = Settings::new();
        set.set_app("chrome", settings::APP_FALL);
        let f = |set: &Settings, a: &[AppWin]| floor(set, a, "miniclaude", &scr);
        assert_eq!(f(&set, &[]), (true, true, false));
        assert_eq!(f(&set, &[win("code", 200, 200, 1400, 900)]), (true, true, false), "обычное окно не мешает");
        assert_eq!(f(&set, &[win("code", 0, 0, 1920, 1080)]), (false, false, true));
        assert_eq!(f(&set, &[win("chrome", -8, -8, 1928, 1088)]), (true, false, true));
        // Два окна рядом тоже закрывают экран.
        assert_eq!(f(&set, &[win("code", 0, 0, 960, 1080), win("steam", 960, 0, 1920, 1080)]), (false, false, true));
        assert_eq!(f(&set, &[win("chrome", 0, 0, 960, 1080), win("chrome", 960, 0, 1920, 1080)]), (true, false, true));
        // Ровно тот случай, что был на экране: большое окно лежит поверх двух браузеров.
        set.set_app("opera", settings::APP_FALL);
        let two = |top: AppWin| [top, win("chrome", 674, 0, 1920, 1080), win("opera", 0, 0, 674, 1080)];
        assert_eq!(f(&set, &two(win("claude", 62, 222, 1600, 998))), (true, false, true));
        // Большие окна вразброс экран не закрывают.
        assert_eq!(f(&set, &[win("claude", 20, 20, 1900, 1060)]), (true, true, false));
        // Маленькое окно и наши настройки поверх браузера ничего не меняют.
        assert_eq!(f(&set, &[win("miniclaude", 400, 200, 1220, 868), win("code", 0, 0, 500, 400), win("chrome", 0, 0, 1920, 1080)]), (true, false, true));
        set.set(K::FullSnow, 1);
        set.set(K::FullPile, 1);
        assert_eq!(f(&set, &[win("code", 0, 0, 1920, 1080)]), (true, true, true));
        let open = open_list(&[win("code", 0, 0, 9, 9), win("code", 5, 5, 9, 9), win("miniclaude", 0, 0, 9, 9)], "miniclaude");
        assert_eq!(open, [("code".to_string(), "Visual Studio Code".to_string())]);
        let rules = rule_list(&set, &[("opera".into(), "Браузер Opera GX".into())]);
        assert_eq!(rules.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["Google Chrome", "Браузер Opera GX"]);
    }
}
