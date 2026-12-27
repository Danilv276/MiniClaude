//! Выбор приложения для списка исключений: ярлыки рабочего стола и окно выбора файла.

use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop, SHGetKnownFolderPath};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::text::wide;

/// Имя программы из пути: без папки и .exe, строчными буквами.
pub fn exe_stem(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?.trim().to_lowercase();
    let stem = name.strip_suffix(".exe")?;
    (!stem.is_empty()).then(|| stem.to_string())
}

/// Программа, на которую указывает ярлык .lnk (формат MS-SHLLINK).
fn lnk_target(b: &[u8]) -> Option<String> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    if u32_at(0)? != 0x4C {
        return None;
    }
    let flags = u32_at(20)?;
    let mut p = 76;
    if flags & 1 != 0 {
        p += 2 + u16_at(p)?;
    }
    let mut target = String::new();
    if flags & 2 != 0 {
        let size = u32_at(p)?;
        if u32_at(p + 8)? & 1 != 0 {
            if u32_at(p + 4)? >= 0x24 {
                let from = p + u32_at(p + 28)?;
                let chars: Vec<u16> = (0..).map_while(|i| u16_at(from + i * 2)).map(|c| c as u16).take_while(|c| *c != 0).collect();
                target = String::from_utf16_lossy(&chars);
            } else {
                // Старый вид пути в кодировке системы: нужно только имя файла, оно почти всегда латиницей.
                let from = p + u32_at(p + 16)?;
                target = b.get(from..)?.iter().take_while(|c| **c != 0).map(|c| *c as char).collect();
            }
        }
        p += size;
    }
    // Строки: описание, относительный путь, рабочая папка, аргументы.
    let mut strings = [const { String::new() }; 4];
    for (i, s) in strings.iter_mut().enumerate() {
        if flags & (4 << i) != 0 {
            let n = u16_at(p)?;
            p += 2;
            if flags & 0x80 != 0 {
                let c: Vec<u16> = (0..n).filter_map(|k| u16_at(p + k * 2)).map(|c| c as u16).collect();
                *s = String::from_utf16_lossy(&c);
                p += n * 2;
            } else {
                *s = b.get(p..p + n)?.iter().map(|c| *c as char).collect();
                p += n;
            }
        }
    }
    // Discord и похожие программы запускаются через Update.exe.
    if let Some(i) = strings[3].find("--processStart") {
        let name = strings[3][i + 14..].trim_start_matches([' ', '=', '"']);
        return name.split(['"', ' ']).next().map(str::to_string);
    }
    if exe_stem(&target).is_none() {
        target = strings[1].clone();
    }
    Some(target)
}

unsafe fn folder(id: *const windows_sys::core::GUID) -> Option<PathBuf> {
    let mut p = null_mut();
    if SHGetKnownFolderPath(id, 0, null_mut(), &mut p) != 0 || p.is_null() {
        return None;
    }
    let n = (0..).take_while(|i| *p.add(*i) != 0).count();
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    CoTaskMemFree(p as _);
    Some(s.into())
}

fn scan(dir: &Path, out: &mut Vec<(String, String)>) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = f.path();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let exe = match ext.as_str() {
            "exe" => exe_stem(&path.to_string_lossy()),
            "lnk" => std::fs::read(&path).ok().and_then(|b| lnk_target(&b)).and_then(|t| exe_stem(&t)),
            _ => None,
        };
        if let (Some(exe), Some(title)) = (exe, path.file_stem()) {
            if !out.iter().any(|o| o.0 == exe) {
                out.push((exe, title.to_string_lossy().into_owned()));
            }
        }
    }
}

/// Программы с рабочего стола: имя программы и подпись ярлыка.
pub fn desktop_apps() -> Vec<(String, String)> {
    let mut v = Vec::new();
    for id in [&FOLDERID_Desktop, &FOLDERID_PublicDesktop] {
        if let Some(d) = unsafe { folder(id) } {
            scan(&d, &mut v);
        }
    }
    v.sort_by_key(|a| a.1.to_lowercase());
    v
}

static PICKED: Mutex<Option<String>> = Mutex::new(None);
static OPEN: Mutex<bool> = Mutex::new(false);

pub fn take_picked() -> Option<String> {
    PICKED.lock().ok()?.take()
}

/// Открывает выбор файла в отдельном потоке, чтобы снег не замирал. Ответ придёт сообщением `msg`.
pub fn ask_file(ctl: HWND, msg: u32) {
    let Ok(mut open) = OPEN.lock() else { return };
    if std::mem::replace(&mut *open, true) {
        return;
    }
    let ctl = ctl as isize;
    // Язык у каждого потока свой, поэтому переводим здесь.
    let (kind, title) = (crate::lang::tr("Программы и ярлыки"), wide(crate::lang::tr("MiniClaude: выберите программу")));
    std::thread::spawn(move || unsafe {
        let mut buf = [0u16; 1024];
        let filter: Vec<u16> = format!("{kind}\0*.exe;*.lnk\0").encode_utf16().chain(Some(0)).collect();
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        o.lpstrTitle = title.as_ptr();
        o.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
        if GetOpenFileNameW(&mut o) != 0 {
            let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            if let Ok(mut p) = PICKED.lock() {
                *p = exe_stem(&String::from_utf16_lossy(&buf[..n]));
            }
            PostMessageW(ctl as HWND, msg, 0, 0);
        }
        if let Ok(mut open) = OPEN.lock() {
            *open = false;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lnk(path: &str, args: &str) -> Vec<u8> {
        let mut b = vec![0u8; 76];
        b[0] = 0x4C;
        let flags: u32 = 2 | 0x80 | if args.is_empty() { 0 } else { 0x20 };
        b[20..24].copy_from_slice(&flags.to_le_bytes());
        let p: Vec<u8> = path.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect();
        for v in [0x24 + p.len() as u32, 0x24, 1, 0, 0, 0, 0, 0x24, 0] {
            b.extend(v.to_le_bytes());
        }
        b.extend(p);
        if !args.is_empty() {
            b.extend((args.encode_utf16().count() as u16).to_le_bytes());
            b.extend(args.encode_utf16().flat_map(|c| c.to_le_bytes()));
        }
        b
    }

    #[test]
    fn reads_shortcuts() {
        let t = |p: &str, a: &str| lnk_target(&lnk(p, a)).and_then(|t| exe_stem(&t));
        assert_eq!(t(r"C:\Игры\Мой Браузер\Chrome.exe", ""), Some("chrome".into()));
        assert_eq!(t(r"C:\D\Update.exe", "--processStart Discord.exe"), Some("discord".into()));
        assert_eq!(t(r"C:\Docs\file.txt", ""), None);
        assert_eq!(lnk_target(b"not a shortcut at all"), None);
        // Обрезанный файл не должен ронять программу.
        let full = lnk(r"C:\a\b.exe", "--x");
        for n in 0..full.len() {
            let _ = lnk_target(&full[..n]);
        }
    }

    #[test]
    fn scans_real_desktop() {
        let v = desktop_apps();
        if std::env::var("SNOW_SHOT").is_ok() {
            println!("DESKTOP {v:?}");
        }
        assert!(v.iter().all(|a| !a.0.is_empty() && !a.0.contains('\\')));
    }
}
