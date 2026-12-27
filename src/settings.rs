//! Все настройки: одно число на ключ, хранятся в ini рядом с программой.

macro_rules! keys {
    ($($id:ident $name:literal $def:literal $min:literal $max:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum K { $($id),* }
        /// Ключ, имя в файле, значение по умолчанию, минимум, максимум.
        const TABLE: &[(K, &str, i32, i32, i32)] = &[$((K::$id, $name, $def, $min, $max)),*];
    };
}

keys! {
    Falling "falling" 1 0 1;
    Density "density" 100 10 300;
    Speed "speed" 100 40 200;
    Flake "flake_size" 100 60 180;
    PileGround "pile_ground" 22 4 50;
    PileWindow "pile_window" 20 0 40;
    Blizzard "blizzard" 1 0 1;
    Icicles "icicles" 1 0 1;
    CursorSnow "cursor_snow" 1 0 1;
    Claude "claude" 1 0 1;
    Pals "friends" 0 0 5;
    Size "claude_size" 100 70 150;
    Music "dance_to_music" 1 0 1;
    HatClaude "hat_claude" 1 0 8;
    HatPal1 "hat_friend1" 1 0 8;
    HatPal2 "hat_friend2" 1 0 8;
    HatPal3 "hat_friend3" 1 0 8;
    HatPal4 "hat_friend4" 1 0 8;
    HatPal5 "hat_friend5" 1 0 8;
    Unlocked "unlocked_hats" 3 3 511;
    LastGift "last_gift_day" 0 0 9999999;
    Speech "speech" 1 0 1;
    OnlyOwn "only_my_phrases" 0 0 1;
    Lang "language" 0 0 2;
    Stream "stream_mode" 0 0 1;
    React "react" 1 0 1;
    Build "build" 1 0 1;
    MaxMen "max_snowmen" 10 0 30;
    Shovel "shovel" 1 0 1;
    Sled "sled" 1 0 1;
    Skates "skates" 1 0 1;
    Board "snowboard" 1 0 1;
    Tube "tube" 1 0 1;
    PalColor1 "friend_color" 0 0 9;
    PalColor2 "friend_color2" 2 0 9;
    PalColor3 "friend_color3" 3 0 9;
    PalColor4 "friend_color4" 6 0 9;
    PalColor5 "friend_color5" 5 0 9;
    Fort "fort" 1 0 1;
    BuildWhere "build_where" 0 0 2;
    BuildMon "build_monitor" 0 0 4;
    BuildFrom "build_from" 0 0 100;
    BuildTo "build_to" 100 0 100;
    Updates "check_updates" 1 0 1;
    Fights "fights" 1 0 1;
    Garland "garland" 1 0 1;
    Tree "tree" 1 0 1;
    TreePos "tree_pos" 12 3 97;
    Countdown "countdown" 1 0 1;
    CountPos "countdown_pos" 30 8 92;
    CountYear "countdown_year" 0 0 9999;
    Fireworks "fireworks" 1 0 1;
    HideLow "hide_over_apps" 1 0 1;
    Holiday "holiday_monitor" 1 0 4;
    Mon1 "monitor1" 1 0 1;
    Mon2 "monitor2" 1 0 1;
    Mon3 "monitor3" 1 0 1;
    Mon4 "monitor4" 1 0 1;
    Stash "snowballs" 1 0 1;
    StashPos "snowballs_pos" 80 3 97;
    StashMon "snowballs_monitor" 1 1 4;
    Eco "eco" 1 0 2;
    HideFull "hide_fullscreen" 1 0 1;
    FullSnow "snow_over_apps" 0 0 1;
    FullPile "pile_over_apps" 0 0 1;
    Decor "tree_ornaments" 0 0 14;
    Gifts "tree_gifts" 0 0 8;
}

pub const PAL_COLOR: [K; 5] = [K::PalColor1, K::PalColor2, K::PalColor3, K::PalColor4, K::PalColor5];
pub const HATS: [K; 6] = [K::HatClaude, K::HatPal1, K::HatPal2, K::HatPal3, K::HatPal4, K::HatPal5];
pub const MONITORS: [K; 4] = [K::Mon1, K::Mon2, K::Mon3, K::Mon4];

/// Цвета друга на выбор.
pub const PAL_COLORS: [(u8, u8, u8); 10] = [
    (106, 155, 204), (72, 104, 190), (150, 120, 210), (222, 128, 176), (212, 84, 84),
    (232, 176, 72), (120, 168, 96), (72, 172, 164), (146, 150, 160), (232, 226, 214),
];

/// Правило для приложения.
pub const APP_DEFAULT: i32 = 0;
pub const APP_FALL: i32 = 1;
pub const APP_ALL: i32 = 2;
pub const APP_NONE: i32 = 3;

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub vals: Vec<i32>,
    /// Исключения: имя программы без .exe и правило.
    pub apps: Vec<(String, i32)>,
    /// Свои реплики персонажей.
    pub phrases: Vec<String>,
}

pub const MAX_PHRASES: usize = 40;
pub const MAX_PHRASE_LEN: usize = 60;

impl Settings {
    pub fn new() -> Self {
        Settings { vals: TABLE.iter().map(|t| t.2).collect(), apps: Vec::new(), phrases: Vec::new() }
    }
    pub fn get(&self, k: K) -> i32 {
        self.vals[k as usize]
    }
    pub fn on(&self, k: K) -> bool {
        self.get(k) != 0
    }
    /// Доля от единицы для значений в процентах.
    pub fn frac(&self, k: K) -> f32 {
        self.get(k) as f32 / 100.0
    }
    pub fn set(&mut self, k: K, v: i32) {
        let (lo, hi) = Self::range(k);
        self.vals[k as usize] = v.clamp(lo, hi);
    }
    pub fn range(k: K) -> (i32, i32) {
        (TABLE[k as usize].3, TABLE[k as usize].4)
    }

    /// Добавляет реплику. false, если она пустая, уже есть или список полон.
    pub fn add_phrase(&mut self, s: &str) -> bool {
        let clean: String = s.chars().filter(|c| !c.is_control()).take(MAX_PHRASE_LEN).collect();
        let clean = clean.trim().to_string();
        if clean.is_empty() || self.phrases.len() >= MAX_PHRASES || self.phrases.contains(&clean) {
            return false;
        }
        self.phrases.push(clean);
        true
    }
    pub fn has_hat(&self, kind: usize) -> bool {
        self.get(K::Unlocked) >> kind & 1 != 0
    }
    /// Следующая открытая шапка в сторону `step`.
    pub fn next_hat(&self, now: i32, step: i32) -> i32 {
        (1..=9).map(|k| (now + step * k).rem_euclid(9)).find(|k| self.has_hat(*k as usize)).unwrap_or(0)
    }
    /// Сброс к исходным: набранные фразы и выигранные шапки остаются.
    pub fn reset(&mut self) {
        let mut s = Self::new();
        s.phrases = std::mem::take(&mut self.phrases);
        for k in [K::Unlocked, K::LastGift] {
            s.set(k, self.get(k));
        }
        *self = s;
    }
    pub fn app(&self, exe: &str) -> i32 {
        self.apps.iter().find(|a| a.0 == exe).map_or(APP_DEFAULT, |a| a.1)
    }
    pub fn set_app(&mut self, exe: &str, rule: i32) {
        self.apps.retain(|a| a.0 != exe);
        if (APP_FALL..=APP_NONE).contains(&rule) {
            self.apps.push((exe.to_string(), rule));
            self.apps.sort();
        }
    }
    /// Падает ли снег поверх развёрнутого приложения и копится ли внизу.
    pub fn over_app(&self, rule: i32) -> (bool, bool) {
        match rule {
            APP_FALL => (true, false),
            APP_ALL => (true, true),
            APP_NONE => (false, false),
            _ => (self.on(K::FullSnow), self.on(K::FullPile)),
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut s = Self::new();
        for (name, v) in text.lines().filter_map(|l| l.split_once('=')) {
            if let (Some(exe), Ok(v)) = (name.trim().strip_prefix("app:"), v.trim().parse()) {
                s.set_app(exe, v);
                continue;
            }
            // Прежние версии: один друг и общий выключатель колпаков.
            match (name.trim(), v.trim()) {
                ("friend", v) => s.set(K::Pals, (v == "1") as i32),
                ("hat", "0") => HATS.iter().for_each(|k| s.set(*k, 0)),
                _ => {}
            }
            if name.trim() == "say" {
                s.add_phrase(v);
                continue;
            }
            if let (Some(t), Ok(v)) = (TABLE.iter().find(|t| t.1 == name.trim()), v.trim().parse()) {
                s.set(t.0, v);
            }
        }
        s
    }
    pub fn text(&self) -> String {
        let mut s: String = TABLE.iter().map(|t| format!("{}={}\n", t.1, self.get(t.0))).collect();
        for (exe, v) in &self.apps {
            s += &format!("app:{exe}={v}\n");
        }
        for p in &self.phrases {
            s += &format!("say={p}\n");
        }
        s
    }

    fn path() -> Option<std::path::PathBuf> {
        Some(std::env::current_exe().ok()?.with_extension("ini"))
    }
    /// Первый запуск: файла настроек ещё нет.
    pub fn first_run() -> bool {
        Self::path().is_some_and(|p| !p.exists())
    }
    pub fn load() -> Self {
        Self::parse(&Self::path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default())
    }
    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = std::fs::write(p, self.text());
        }
    }
}

/// Номер дня от фиксированной эпохи (григорианский календарь).
pub fn day_number(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
}

/// Сколько секунд осталось до 1 января года `target`.
pub fn seconds_to_year(target: i64, (y, mo, d): (i64, i64, i64), (h, mi, s): (i64, i64, i64)) -> i64 {
    (day_number(target, 1, 1) - day_number(y, mo, d)) * 86400 - (h * 3600 + mi * 60 + s)
}

pub fn countdown_text(left: i64) -> String {
    let (d, h, m, s) = (left / 86400, left / 3600 % 24, left / 60 % 60, left % 60);
    if crate::lang::english() {
        let days = if d > 0 { format!("{d}d ") } else { String::new() };
        return format!("New Year in {days}{h:02}:{m:02}:{s:02}");
    }
    let days = if d > 0 { format!("{d} дн. ") } else { String::new() };
    format!("До Нового года {days}{h:02}:{m:02}:{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_order_and_roundtrip() {
        for (i, t) in TABLE.iter().enumerate() {
            assert_eq!(t.0 as usize, i);
            assert!(t.3 <= t.2 && t.2 <= t.4, "{}", t.1);
        }
        let mut s = Settings::new();
        s.set(K::Density, 9999);
        s.set(K::Pals, 4);
        assert_eq!(Settings::new().get(K::Pals), 0, "в первый раз Клод один");
        assert_eq!(Settings::parse("friend=1\nfriend_color=4").get(K::Pals), 1);
        assert_eq!(Settings::parse("hat=0").get(K::HatPal3), 0);
        assert_eq!((s.next_hat(1, 1), s.next_hat(1, -1), s.next_hat(0, -1)), (0, 0, 1));
        s.set(K::Unlocked, 3 | 1 << 6);
        assert_eq!((s.next_hat(1, 1), s.next_hat(0, -1)), (6, 6));
        assert!(s.add_phrase("  а = б, \"кавычки\" и emoji 🎄 ") && s.add_phrase("Second\nline"));
        assert!(!s.add_phrase("   ") && !s.add_phrase("Secondline"));
        assert_eq!(s.phrases, ["а = б, \"кавычки\" и emoji 🎄", "Secondline"]);
        s.set_app("chrome", APP_FALL);
        s.set_app("code", APP_NONE);
        s.set_app("code", APP_DEFAULT);
        assert_eq!((s.app("chrome"), s.app("code")), (APP_FALL, APP_DEFAULT));
        assert_eq!((s.over_app(APP_FALL), s.over_app(APP_DEFAULT)), ((true, false), (false, false)));
        assert_eq!(s.get(K::Density), 300);
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("мусор\ndensity=абв\n"), Settings::new());
    }

    #[test]
    fn countdown_math() {
        assert_eq!(seconds_to_year(2027, (2026, 12, 31), (23, 59, 50)), 10);
        assert_eq!(seconds_to_year(2027, (2027, 1, 1), (0, 0, 0)), 0);
        assert_eq!(seconds_to_year(2027, (2026, 12, 26), (0, 0, 0)), 6 * 86400);
        assert_eq!(seconds_to_year(2029, (2028, 2, 28), (0, 0, 0)), 308 * 86400);
        assert_eq!(countdown_text(4 * 86400 + 3 * 3600 + 65), "До Нового года 4 дн. 03:01:05");
        assert_eq!(countdown_text(59), "До Нового года 00:00:59");
        crate::lang::set(2);
        assert_eq!(countdown_text(4 * 86400 + 5), "New Year in 4d 00:00:05");
    }
}
