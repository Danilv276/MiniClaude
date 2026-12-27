//! Громкость звука на компьютере. Сам звук не записывается: Windows отдаёт одно число, уровень.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::time::Instant;

use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};

const ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IID_ENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const IID_METER: GUID = GUID::from_u128(0xC02216F6_8C67_4B5B_9D00_D008E73E0064);

type Obj = *mut c_void;

/// Метод COM-объекта с номером `n` в его таблице.
unsafe fn method(o: Obj, n: usize) -> *const c_void {
    *(*(o as *const *const *const c_void)).add(n)
}

unsafe fn release(o: Obj) {
    if !o.is_null() {
        let f: unsafe extern "system" fn(Obj) -> u32 = std::mem::transmute(method(o, 2));
        f(o);
    }
}

pub struct Meter {
    meter: Obj,
    opened: Instant,
}

impl Meter {
    pub fn new() -> Self {
        unsafe {
            CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
            Meter { meter: open(), opened: Instant::now() }
        }
    }

    /// Уровень 0..1. Раз в десять секунд заново берёт устройство: вдруг подключили наушники.
    pub fn peak(&mut self) -> f32 {
        unsafe {
            if self.opened.elapsed().as_secs() >= 10 {
                release(self.meter);
                self.meter = open();
                self.opened = Instant::now();
            }
            if self.meter.is_null() {
                return 0.0;
            }
            let mut v = 0.0f32;
            let f: unsafe extern "system" fn(Obj, *mut f32) -> i32 = std::mem::transmute(method(self.meter, 3));
            if f(self.meter, &mut v) != 0 {
                release(self.meter);
                self.meter = null_mut();
                return 0.0;
            }
            if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        unsafe { release(self.meter) }
    }
}

unsafe fn open() -> Obj {
    let (mut en, mut dev, mut meter): (Obj, Obj, Obj) = (null_mut(), null_mut(), null_mut());
    if CoCreateInstance(&ENUMERATOR, null_mut(), CLSCTX_ALL, &IID_ENUMERATOR, &mut en) != 0 || en.is_null() {
        return null_mut();
    }
    // Устройство вывода (0) для мультимедиа (1).
    let get: unsafe extern "system" fn(Obj, i32, i32, *mut Obj) -> i32 = std::mem::transmute(method(en, 4));
    if get(en, 0, 1, &mut dev) == 0 && !dev.is_null() {
        let activate: unsafe extern "system" fn(Obj, *const GUID, u32, *const c_void, *mut Obj) -> i32 = std::mem::transmute(method(dev, 3));
        if activate(dev, &IID_METER, CLSCTX_ALL, null_mut(), &mut meter) != 0 {
            meter = null_mut();
        }
    }
    release(dev);
    release(en);
    meter
}

#[cfg(test)]
mod tests {
    #[test]
    fn meter_opens_and_reads() {
        let mut m = super::Meter::new();
        for _ in 0..5 {
            assert!((0.0..=1.0).contains(&m.peak()));
        }
    }
}
