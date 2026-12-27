//! Вшивает в программу значок и сведения о версии. Файл ресурсов .res собирается прямо здесь,
//! без внешних программ и библиотек.

use std::{env, fs, path::Path};

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect()
}

fn pad(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

/// Запись ресурса: тип и имя заданы числами.
fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    pad(out);
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id] {
        out.extend(v.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    out.extend(0x1030u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend([0; 8]);
    out.extend(data);
    pad(out);
}

/// Блок VERSIONINFO: длина, длина значения, тип, имя, значение, вложенные блоки.
fn block(key: &str, value: &[u8], text: bool, inner: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0; 6];
    v.extend(wide(key));
    pad(&mut v);
    v.extend(value);
    for i in inner {
        pad(&mut v);
        v.extend(i);
    }
    let len = v.len() as u16;
    let val = if text { value.len() / 2 } else { value.len() } as u16;
    v[0..2].copy_from_slice(&len.to_le_bytes());
    v[2..4].copy_from_slice(&val.to_le_bytes());
    v[4..6].copy_from_slice(&(text as u16).to_le_bytes());
    v
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);

    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let e = &ico[6 + i * 16..22 + i * 16];
        let at = |k: usize| u32::from_le_bytes(e[k..k + 4].try_into().unwrap()) as usize;
        resource(&mut res, 3, i as u16 + 1, &ico[at(12)..at(12) + at(8)]);
        group.extend(&e[..12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);

    let ver = env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u16> = ver.split('.').map(|p| p.parse().unwrap_or(0)).chain([0; 4]).take(4).collect();
    let mut fixed = Vec::new();
    let (hi, lo) = ((n[0] as u32) << 16 | n[1] as u32, (n[2] as u32) << 16 | n[3] as u32);
    for v in [0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0u32] {
        fixed.extend(v.to_le_bytes());
    }
    let strings: Vec<Vec<u8>> = [("FileDescription", "MiniClaude"), ("ProductName", "MiniClaude"), ("FileVersion", &ver), ("ProductVersion", &ver), ("OriginalFilename", "MiniClaude.exe"), ("Comments", "Fan project, not an Anthropic product")]
        .iter()
        .map(|(k, v)| block(k, &wide(v), true, &[]))
        .collect();
    let info = block(
        "VS_VERSION_INFO",
        &fixed,
        false,
        &[
            block("StringFileInfo", &[], true, &[block("040904B0", &[], true, &strings)]),
            block("VarFileInfo", &[], true, &[block("Translation", &[0x09, 0x04, 0xB0, 0x04], false, &[])]),
        ],
    );
    resource(&mut res, 16, 1, &info);

    let path = Path::new(&env::var("OUT_DIR").unwrap()).join("app.res");
    fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
