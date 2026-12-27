//! Проверка новой версии на GitHub. Ничего не скачивает и не запускает: только узнаёт номер
//! последнего выпуска, а страницу загрузки открывает сам человек.

use std::ptr::{null, null_mut};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

use crate::text::wide;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Адрес проекта из Cargo.toml. Пустой, пока проект не выложен.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Checking,
    Latest,
    /// Вышла новая версия с этим номером.
    New(String),
    Failed,
}

static RESULT: Mutex<Option<State>> = Mutex::new(None);

/// «владелец/проект» из адреса на GitHub.
fn slug(url: &str) -> Option<&str> {
    let s = url.strip_prefix("https://github.com/")?.trim_end_matches('/');
    (s.split('/').count() == 2 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))).then_some(s)
}

pub fn available() -> bool {
    slug(REPOSITORY).is_some()
}

/// Числа из номера версии: «v1.12.0» → [1, 12, 0].
fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut n = 0;
    for (i, p) in v.split('.').enumerate() {
        *out.get_mut(i)? = p.parse().ok()?;
        n = i + 1;
    }
    (n >= 2).then_some(out)
}

fn newer(latest: &str, mine: &str) -> bool {
    matches!((numbers(latest), numbers(mine)), (Some(a), Some(b)) if a > b)
}

/// Значение поля tag_name из ответа GitHub.
fn tag(json: &str) -> Option<String> {
    let rest = &json[json.find("\"tag_name\"")? + 10..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let t = &rest[..rest.find('"')?];
    numbers(t).map(|n| format!("{}.{}.{}", n[0], n[1], n[2]))
}

/// GET-запрос к api.github.com. Отправляется только название программы, без данных о человеке.
unsafe fn fetch(path: &str) -> Option<String> {
    let close = |h: *mut core::ffi::c_void| {
        if !h.is_null() {
            WinHttpCloseHandle(h);
        }
    };
    let session = WinHttpOpen(wide("MiniClaude").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
    if session.is_null() {
        return None;
    }
    WinHttpSetTimeouts(session, 5000, 5000, 5000, 8000);
    let host = WinHttpConnect(session, wide("api.github.com").as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0);
    let mut out = None;
    if !host.is_null() {
        let req = WinHttpOpenRequest(host, wide("GET").as_ptr(), wide(path).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE);
        if !req.is_null() {
            let head = wide("Accept: application/vnd.github+json");
            if WinHttpSendRequest(req, head.as_ptr(), u32::MAX, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(req, null_mut()) != 0 {
                let (mut code, mut n) = (0u32, 4u32);
                WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut code as *mut _ as _, &mut n, null_mut());
                let mut body = Vec::new();
                let mut buf = [0u8; 8192];
                let mut got = 0u32;
                while body.len() < 1 << 20 && WinHttpReadData(req, buf.as_mut_ptr() as _, buf.len() as u32, &mut got) != 0 && got > 0 {
                    body.extend_from_slice(&buf[..got as usize]);
                }
                if code == 200 {
                    out = Some(String::from_utf8_lossy(&body).into_owned());
                }
            }
            close(req);
        }
        close(host);
    }
    close(session);
    out
}

fn latest(slug: &str) -> Option<String> {
    tag(&unsafe { fetch(&format!("/repos/{slug}/releases/latest")) }?)
}

/// Проверяет в отдельном потоке, ответ придёт сообщением `msg`.
pub fn check(ctl: HWND, msg: u32) -> bool {
    let Some(slug) = slug(REPOSITORY) else { return false };
    let ctl = ctl as isize;
    std::thread::spawn(move || {
        let state = match latest(slug) {
            Some(v) if newer(&v, VERSION) => State::New(v),
            Some(_) => State::Latest,
            None => State::Failed,
        };
        if let Ok(mut r) = RESULT.lock() {
            *r = Some(state);
        }
        unsafe { PostMessageW(ctl as HWND, msg, 0, 0) };
    });
    true
}

pub fn take() -> Option<State> {
    RESULT.lock().ok()?.take()
}

/// Открывает в браузере страницу проекта или последнего выпуска.
pub fn open_page(release: bool) {
    if let Some(s) = slug(REPOSITORY) {
        let url = wide(&format!("https://github.com/{s}{}", if release { "/releases/latest" } else { "" }));
        unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), url.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_answers() {
        assert!(newer("1.10.0", "1.9.3") && newer("v2.0", "1.99.99"));
        assert!(!newer("1.0.0", "1.0.0") && !newer("0.9.9", "1.0.0") && !newer("мусор", "1.0.0"));
        assert_eq!(tag(r#"{"id":1,"tag_name": "v1.2.3","name":"x"}"#), Some("1.2.3".into()));
        assert_eq!(tag(r#"{"tag_name":"\"><script>"}"#), None);
        assert_eq!(tag("{}"), None);
        assert_eq!(slug("https://github.com/a/b-c/"), Some("a/b-c"));
        assert_eq!(slug("https://github.com.evil.com/a/b"), None);
        assert_eq!(slug(""), None);
    }

    /// Настоящий запрос к чужому открытому проекту; включается переменной SNOW_NET.
    #[test]
    fn asks_github() {
        if std::env::var("SNOW_NET").is_ok() {
            let v = latest("BurntSushi/ripgrep");
            println!("GITHUB {v:?}");
            assert!(numbers(&v.unwrap()).unwrap()[0] >= 14);
            assert_eq!(latest("BurntSushi/no-such-project-here"), None);
        }
    }
}
