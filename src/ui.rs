//! Окно настроек в стиле Claude: рисуется вручную, память занимает только пока открыто.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;

use crate::draw::{mix, Rgb};
use crate::lang::tr;
use crate::settings::{Settings, HATS, K, MONITORS, PAL_COLOR, PAL_COLORS};
use crate::update::{self, State};
use crate::world::hats;
use crate::text::font;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Build,
    Shovel,
    Fort,
    Gift,
    Update,
    Page,
    Clear,
    Blizzard,
    Fireworks,
    Undress,
    Autostart,
    Pause,
    Reset,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Page(usize),
    Toggle(K),
    Slide(K, i32, i32),
    Pick(K, i32),
    App(usize, i32),
    /// Откуда добавить приложение: 1 = открытые, 2 = рабочий стол, 3 = файл.
    Source(usize),
    Add(usize),
    Who(usize),
    Input,
    Say,
    Forget(usize),
    Do(Cmd),
    Close,
    Header,
}

/// Что произошло после действия мышью.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    None,
    Repaint,
    Changed(K),
    Run(Cmd),
    PickFile,
    /// Добавлена новая реплика (последняя в списке).
    Said,
    Close,
}

enum Ctl {
    Toggle(K),
    /// Переключатель и кнопка рядом.
    ToggleBtn(K, Cmd, &'static str),
    Slider(K, &'static str),
    Pick(K, Vec<(String, i32)>),
    Color(K),
    /// Правило для приложения с этим номером в списке.
    App(usize),
    Source,
    /// Кнопка «Добавить» у приложения из списка.
    Add(usize),
    /// Кого из персонажей настраиваем.
    Who,
    Hat(K),
    None,
    /// Поле ввода новой реплики и сами реплики.
    Input,
    Phrase(usize),
    Btn(Cmd, &'static str),
    /// Переключатель состояния, которое хранится не в настройках.
    Flag(Cmd, bool),
}

struct Row(&'static str, &'static str, Ctl);

/// Состояние вне файла настроек.
#[derive(Clone, Default)]
pub struct Env {
    /// Имя программы и название для показа.
    pub apps: Vec<(String, String)>,
    /// Открытые сейчас программы и ярлыки рабочего стола.
    pub open: Vec<(String, String)>,
    pub desk: Vec<(String, String)>,
    pub monitors: usize,
    pub autostart: bool,
    pub paused: bool,
    pub dark: bool,
    pub update: Option<State>,
    /// Подарок на сегодня уже открыт.
    pub gift_done: bool,
}

const PAGES: [&str; 10] = ["Снег", "Персонажи", "Занятия", "Праздник", "Приложения", "Экраны", "Система", "Фразы", "Стройка", "О программе"];
/// Порядок страниц в боковой панели.
const ORDER: [usize; 10] = [0, 1, 7, 2, 8, 3, 4, 5, 6, 9];
const W: i32 = 820;
const H: i32 = 668;
const SIDE: i32 = 196;
const ROW: i32 = 60;
const TOP: i32 = 100;
/// Сколько строк помещается без прокрутки.
const FIT: usize = 9;
const ACCENT: Rgb = (217, 119, 87);

struct Look {
    bg: Rgb,
    side: Rgb,
    text: Rgb,
    dim: Rgb,
    line: Rgb,
    off: Rgb,
    field: Rgb,
}

fn look(dark: bool) -> Look {
    if dark {
        Look { bg: (38, 38, 36), side: (31, 30, 29), text: (245, 244, 238), dim: (166, 163, 152), line: (56, 55, 52), off: (88, 86, 80), field: (52, 51, 48) }
    } else {
        Look { bg: (250, 249, 245), side: (240, 238, 230), text: (40, 38, 32), dim: (115, 112, 101), line: (228, 225, 214), off: (196, 192, 180), field: (236, 233, 223) }
    }
}

pub struct Ui {
    pub hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
    s: f32,
    page: usize,
    scroll: usize,
    count: usize,
    /// Программы в том порядке, в каком они нарисованы.
    exes: Vec<String>,
    source: usize,
    /// Набираемая реплика, стоит ли в поле курсор и половина символа из двух частей.
    input: String,
    focus: bool,
    half: u16,
    phrases: Vec<String>,
    /// Выбранный персонаж и сколько сейчас друзей.
    who: usize,
    pals: usize,
    adds: Vec<(String, String)>,
    hits: Vec<([i32; 4], Hit)>,
    hover: Option<Hit>,
    slide: Option<(K, i32, i32)>,
    /// Точка захвата, пока окно тащат за заголовок.
    pub drag: Option<(i32, i32)>,
    fonts: [HFONT; 4],
}

pub fn size(scale: f32) -> (i32, i32) {
    ((W as f32 * scale) as i32, (H as f32 * scale) as i32)
}

impl Ui {
    pub fn new(hwnd: HWND, s: f32) -> Option<Ui> {
        unsafe {
            let (w, h) = size(s);
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &crate::bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let f = |px: f32, weight, face| font((px * s) as i32, weight, face, CLEARTYPE_QUALITY as u32);
            let fonts = [f(15.0, 600, "Segoe UI"), f(12.5, 400, "Segoe UI"), f(30.0, 400, "Georgia"), f(21.0, 400, "Georgia")];
            let ui = Ui {
                hwnd, dc, bmp, bits: bits as *mut u32, w, h, s, page: 0, scroll: 0, count: 0, exes: Vec::new(), source: 0, adds: Vec::new(), input: String::new(), focus: false, half: 0, phrases: Vec::new(), who: 0, pals: 0,
                hits: Vec::new(), hover: None, slide: None, drag: None, fonts,
            };
            if bmp.is_null() || bits.is_null() {
                return None;
            }
            SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            Some(ui)
        }
    }

    pub fn blit(&self) {
        unsafe {
            let dc = GetDC(self.hwnd);
            BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
            ReleaseDC(self.hwnd, dc);
            GdiFlush();
        }
    }

    // ---------- мышь ----------

    fn at(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).map(|h| h.1)
    }

    pub fn down(&mut self, x: i32, y: i32, set: &mut Settings) -> Out {
        let hit = self.at(x, y);
        if self.focus && !matches!(hit, Some(Hit::Input | Hit::Say)) {
            self.focus = false;
        }
        match hit {
            Some(Hit::Who(n)) => {
                self.who = n;
                Out::Repaint
            }
            Some(Hit::Input) => {
                self.focus = true;
                Out::Repaint
            }
            Some(Hit::Say) => {
                self.focus = true;
                self.commit(set)
            }
            Some(Hit::Forget(i)) => {
                if i < set.phrases.len() {
                    set.phrases.remove(i);
                }
                Out::Repaint
            }
            Some(Hit::Page(p)) => {
                self.page = p;
                self.focus = p == 7;
                self.scroll = 0;
                Out::Repaint
            }
            Some(Hit::Toggle(k)) => {
                // Последний включённый монитор выключить нельзя.
                if MONITORS.contains(&k) && set.on(k) && MONITORS.iter().filter(|m| set.on(**m)).count() < 2 {
                    return Out::None;
                }
                set.set(k, !set.on(k) as i32);
                Out::Changed(k)
            }
            Some(Hit::Slide(k, x0, w)) => {
                self.slide = Some((k, x0, w));
                self.drag_slider(x, set)
            }
            Some(Hit::Pick(k, v)) => {
                set.set(k, v);
                Out::Changed(k)
            }
            Some(Hit::App(i, rule)) => {
                set.set_app(&self.exes[i], rule);
                Out::Repaint
            }
            Some(Hit::Source(3)) => Out::PickFile,
            Some(Hit::Source(n)) => {
                self.source = if self.source == n { 0 } else { n };
                Out::Repaint
            }
            Some(Hit::Add(i)) => {
                set.set_app(&self.adds[i].0, crate::settings::APP_FALL);
                Out::Repaint
            }
            Some(Hit::Do(c)) => Out::Run(c),
            Some(Hit::Close) => Out::Close,
            Some(Hit::Header) => {
                self.drag = Some((x, y));
                Out::None
            }
            None => Out::None,
        }
    }

    fn drag_slider(&mut self, x: i32, set: &mut Settings) -> Out {
        let Some((k, x0, w)) = self.slide else { return Out::None };
        let (lo, hi) = Settings::range(k);
        let v = lo as f32 + ((x - x0) as f32 / w as f32).clamp(0.0, 1.0) * (hi - lo) as f32;
        let v = v.round() as i32;
        if v == set.get(k) {
            return Out::None;
        }
        set.set(k, v);
        Out::Changed(k)
    }

    pub fn moved(&mut self, x: i32, y: i32, set: &mut Settings) -> Out {
        if self.slide.is_some() {
            return self.drag_slider(x, set);
        }
        let h = self.at(x, y).filter(|h| *h != Hit::Header);
        if h != self.hover {
            self.hover = h;
            return Out::Repaint;
        }
        Out::None
    }

    fn commit(&mut self, set: &mut Settings) -> Out {
        let ok = set.add_phrase(&self.input);
        if ok {
            self.input.clear();
            Out::Said
        } else {
            Out::Repaint
        }
    }

    pub fn paste(&mut self, s: &str) {
        if self.focus {
            let room = crate::settings::MAX_PHRASE_LEN.saturating_sub(self.input.chars().count());
            self.input.extend(s.chars().map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).take(room));
        }
    }

    /// Символ с клавиатуры (UTF-16). Вставка из буфера приходит отдельно.
    pub fn key(&mut self, c: u16, set: &mut Settings) -> Out {
        if !self.focus {
            return Out::None;
        }
        match c {
            8 => {
                self.input.pop();
            }
            // Ctrl+Backspace стирает слово.
            127 => {
                let t = self.input.trim_end();
                let n = t.rfind(' ').map_or(0, |i| i + 1);
                self.input.truncate(n);
            }
            13 => return self.commit(set),
            0xD800..=0xDBFF => self.half = c,
            _ => {
                let pair = [self.half, c];
                let s = if self.half != 0 { String::from_utf16(&pair) } else { String::from_utf16(&pair[1..]) };
                self.half = 0;
                self.paste(&s.unwrap_or_default());
            }
        }
        Out::Repaint
    }

    /// Колесо мыши: положительное значение листает вверх.
    pub fn wheel(&mut self, d: i32) {
        let max = self.count.saturating_sub(FIT) as i32;
        self.scroll = (self.scroll as i32 - d.signum() * 2).clamp(0, max) as usize;
    }

    pub fn up(&mut self) {
        self.slide = None;
        self.drag = None;
    }

    // ---------- рисование ----------

    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.s).round() as i32
    }

    /// Скруглённый прямоугольник со сглаживанием. Координаты уже в пикселях.
    fn rrect(&mut self, r: [i32; 4], rad: f32, c: Rgb) {
        let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) };
        let (cx, cy) = ((r[0] + r[2]) as f32 / 2.0, (r[1] + r[3]) as f32 / 2.0);
        let (hw, hh) = ((r[2] - r[0]) as f32 / 2.0, (r[3] - r[1]) as f32 / 2.0);
        let rad = rad.min(hw).min(hh);
        for y in r[1].max(0)..r[3].min(self.h) {
            for x in r[0].max(0)..r[2].min(self.w) {
                let dx = ((x as f32 + 0.5 - cx).abs() - hw + rad).max(0.0);
                let dy = ((y as f32 + 0.5 - cy).abs() - hh + rad).max(0.0);
                let cov = (rad + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                let p = &mut buf[(y * self.w + x) as usize];
                let old = ((*p >> 16) as u8, (*p >> 8) as u8, *p as u8);
                let n = mix(old, c, if rad < 0.5 { 1.0 } else { cov });
                *p = (n.0 as u32) << 16 | (n.1 as u32) << 8 | n.2 as u32;
            }
        }
    }

    fn text(&self, t: &str, f: usize, c: Rgb, r: [i32; 4], flags: u32) {
        self.raw_text(tr(t), f, c, r, flags);
    }

    /// Текст человека: переводить его нельзя.
    fn raw_text(&self, t: &str, f: usize, c: Rgb, r: [i32; 4], flags: u32) {
        // DrawTextW читает строку даже при нулевой длине, а у пустой адреса нет.
        if t.is_empty() {
            return;
        }
        unsafe {
            SelectObject(self.dc, self.fonts[f]);
            SetTextColor(self.dc, c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16);
            let w: Vec<u16> = t.encode_utf16().collect();
            let mut rc = RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] };
            DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut rc, flags | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER);
            GdiFlush();
        }
    }

    fn width(&self, t: &str, f: usize) -> i32 {
        if t.is_empty() {
            return 0;
        }
        unsafe {
            SelectObject(self.dc, self.fonts[f]);
            let w: Vec<u16> = t.encode_utf16().collect();
            let mut s = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut s);
            s.cx
        }
    }

    fn rows(&self, env: &Env) -> Vec<Row> {
        use Ctl::*;
        let mons = |all: bool| {
            let mut v: Vec<(String, i32)> = (1..=env.monitors.clamp(1, 4) as i32).map(|i| (tr(["Экран 1", "Экран 2", "Экран 3", "Экран 4"][i as usize - 1]).to_string(), i)).collect();
            if all && v.len() > 1 {
                v.push(("Все".into(), 0));
            }
            v
        };
        match self.page {
            0 => vec![
                Row("Снегопад", "Без него Клод уберёт остатки и будет просто гулять", Toggle(K::Falling)),
                Row("Сила снега", "Сколько снежинок в воздухе", Slider(K::Density, "%")),
                Row("Скорость падения", "", Slider(K::Speed, "%")),
                Row("Размер снежинок", "", Slider(K::Flake, "%")),
                Row("Сугробы внизу экрана", "Самая большая высота", Slider(K::PileGround, " px")),
                Row("Сугробы на окнах", "0 = снег на окнах не лежит", Slider(K::PileWindow, " px")),
                Row("Метель", "Сама налетает раз в 10-18 минут", ToggleBtn(K::Blizzard, Cmd::Blizzard, "Сейчас")),
                Row("Сосульки под окнами", "Их можно сбивать снежками", Toggle(K::Icicles)),
                Row("Снег на курсоре", "Когда мышь лежит без движения", Toggle(K::CursorSnow)),
            ],
            1 => {
                let mut v = vec![
                Row("Мини-Клод", "", Toggle(K::Claude)),
                Row("Сколько друзей", "Гуляют и играют вместе с ним", Slider(K::Pals, "")),
                Row("Реплики", "Короткие фразы в облачке", Toggle(K::Speech)),
                Row("Реакция на вас", "Машет, когда вы вернулись, ночью чаще спит", Toggle(K::React)),
                Row("Танцевать под музыку", "Слышит только громкость, звук не записывает", Toggle(K::Music)),
                Row("Размер", "", Slider(K::Size, "%")),
                Row("Шапка", "Новые лежат в подарках под ёлкой", Hat(HATS[self.who])),
                ];
                if self.pals > 0 {
                    v.insert(6, Row("Кого наряжаем", "", Who));
                    if self.who > 0 {
                        v.push(Row("Цвет друга", "", Color(PAL_COLOR[self.who - 1])));
                    }
                }
                v
            }
            2 => vec![
                Row("Чистить снег лопатой", "", ToggleBtn(K::Shovel, Cmd::Shovel, "Почистить")),
                Row("Играть в снежки", "Отвечает на ваши броски и кидается с другом", Toggle(K::Fights)),
                Row("Кататься на санках", "", Toggle(K::Sled)),
                Row("Кататься на коньках", "", Toggle(K::Skates)),
                Row("Кататься на сноуборде", "С прыжками", Toggle(K::Board)),
                Row("Кататься на ватрушке", "", Toggle(K::Tube)),
            ],
            3 => vec![
                Row("Гирлянда на окнах", "Висит над окном и не закрывает вкладки", Toggle(K::Garland)),
                Row("Ёлка", "Персонажи её наряжают, подарки копятся", ToggleBtn(K::Tree, Cmd::Undress, "Разобрать")),
                Row("Подарок дня", if env.gift_done { "Сегодняшний уже открыт, завтра будет новый" } else { "Можно и нажать на подарки под ёлкой" }, Btn(Cmd::Gift, "Открыть")),
                Row("Место ёлки", "Слева направо", Slider(K::TreePos, "%")),
                Row("Отсчёт до Нового года", "После праздника выключится сам", Toggle(K::Countdown)),
                Row("Место отсчёта", "Слева направо", Slider(K::CountPos, "%")),
                Row("Салют в полночь", "", ToggleBtn(K::Fireworks, Cmd::Fireworks, "Показать")),
                Row("Не мешать приложениям", "Прятать ёлку и отсчёт, если внизу открыто окно", Toggle(K::HideLow)),
                Row("Где праздник", "Ёлка, отсчёт и салют", Pick(K::Holiday, mons(true))),
            ],
            4 => {
                let mut v = vec![
                    Row("Снег поверх развёрнутых окон", "Если экран целиком закрыт приложениями", Toggle(K::FullSnow)),
                    Row("Сугробы поверх развёрнутых окон", "Снег, снеговики и снежки внизу экрана", Toggle(K::FullPile)),
                ];
                v.extend((0..env.apps.len()).map(|i| Row("", "", App(i))));
                v.push(Row("Добавить приложение", "Для него будет своё правило", Source));
                v.extend((0..self.adds.len()).map(|i| Row("", "", Add(i))));
                v
            }
            5 => {
                let names = ["Экран 1 (основной)", "Экран 2", "Экран 3", "Экран 4"];
                let mut v: Vec<Row> = (0..env.monitors.clamp(1, 4))
                    .map(|i| Row(names[i], if i == 0 { "Снег и персонажи на этом экране" } else { "" }, Toggle(MONITORS[i])))
                    .collect();
                v.push(Row("Кучка снежков", "Три готовых снежка внизу", Toggle(K::Stash)));
                v.push(Row("Место снежков", "Слева направо", Slider(K::StashPos, "%")));
                v.push(Row("Экран для снежков", "", Pick(K::StashMon, mons(false))));
                v
            }
            8 => vec![
                Row("Лепить снеговиков", "", ToggleBtn(K::Build, Cmd::Build, "Слепить")),
                Row("Сколько снеговиков максимум", "Лишние, самые старые, рассыпаются. 0 = без снеговиков", Slider(K::MaxMen, "")),
                Row("Строить крепость", "Прячутся за ней от ваших снежков", ToggleBtn(K::Fort, Cmd::Fort, "Построить")),
                Row("Где строить", "", Pick(K::BuildWhere, vec![("Везде".into(), 0), ("Внизу".into(), 1), ("На окнах".into(), 2)])),
                Row("Экран для стройки", "", Pick(K::BuildMon, mons(true))),
                Row("Участок: начало", "Для стройки внизу экрана, слева направо", Slider(K::BuildFrom, "%")),
                Row("Участок: конец", "", Slider(K::BuildTo, "%")),
            ],
            9 => {
                let name = concat!("MiniClaude ", env!("CARGO_PKG_VERSION"));
                if !update::available() {
                    return vec![Row(name, "Фан-проект, не продукт Anthropic", None)];
                }
                let (desc, btn) = match &env.update {
                    Some(State::New(_)) => ("Вышла новая версия", "Скачать"),
                    Some(State::Latest) => ("У вас последняя версия", "Проверить"),
                    Some(State::Checking) => ("Проверяю...", "Проверить"),
                    Some(State::Failed) => ("Не получилось проверить, попробуйте позже", "Проверить"),
                    _ => ("Ещё не проверялось", "Проверить"),
                };
                vec![
                    Row(name, desc, Btn(Cmd::Update, btn)),
                    Row("Сообщать о новых версиях", "При запуске и раз в день смотрит номер на GitHub", Toggle(K::Updates)),
                    Row("Страница проекта", "Фан-проект, не продукт Anthropic", Btn(Cmd::Page, "Открыть")),
                ]
            }
            7 => {
                let mut v = vec![
                    Row("Говорить", "Общий выключатель реплик", Toggle(K::Speech)),
                    Row("Только мои фразы", "Иначе ваши звучат вперемешку с обычными", Toggle(K::OnlyOwn)),
                    Row("", "", Input),
                ];
                v.extend((0..self.phrases.len()).rev().map(|i| Row("", "", Phrase(i))));
                v
            }
            _ => vec![
                Row("Язык", "", Pick(K::Lang, vec![("Авто".into(), 0), ("Русский".into(), 1), ("English".into(), 2)])),
                Row("Режим стрима", "Снег видите только вы: в записи и трансляции его нет", Toggle(K::Stream)),
                Row("Запускать вместе с Windows", "", Flag(Cmd::Autostart, env.autostart)),
                Row("Экономный режим", "Меньше кадров и снежинок", Pick(K::Eco, vec![("Выкл".into(), 0), ("От батареи".into(), 1), ("Всегда".into(), 2)])),
                Row("Прятаться в играх и видео", "Когда приложение на весь экран", Toggle(K::HideFull)),
                Row("Пауза", "Временно убрать всё с экрана", Flag(Cmd::Pause, env.paused)),
                Row("Убрать весь снег", "Сугробы, снеговики и сосульки", Btn(Cmd::Clear, "Убрать")),
                Row("Настройки по умолчанию", "", Btn(Cmd::Reset, "Сбросить")),
                Row("Закрыть MiniClaude", "", Btn(Cmd::Quit, "Выход")),
            ],
        }
    }

    /// Картинка с прозрачностью (квадрат n на n).
    fn picture(&mut self, ox: i32, oy: i32, n: i32, icon: &[u32]) {
        let (w, h) = (self.w, self.h);
        let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, (w * h) as usize) };
        for y in 0..n {
            for x in 0..n {
                let s = icon[(y * n + x) as usize];
                let d = &mut buf[((y + oy) * w + x + ox) as usize];
                let k = 255 - (s >> 24);
                let ch = |b: u32| (((s >> b) & 255) + ((*d >> b) & 255) * k / 255).min(255) << b;
                *d = ch(0) | ch(8) | ch(16);
            }
        }
    }

    fn toggle(&mut self, right: i32, mid: i32, on: bool, l: &Look, hit: Hit) {
        let (w, h) = (self.px(42), self.px(24));
        let r = [right - w, mid - h / 2, right, mid - h / 2 + h];
        self.rrect(r, h as f32 / 2.0, if on { ACCENT } else { l.off });
        let m = self.px(3);
        let k = h - 2 * m;
        let x = if on { r[2] - m - k } else { r[0] + m };
        self.rrect([x, r[1] + m, x + k, r[1] + m + k], k as f32 / 2.0, (255, 255, 255));
        self.hits.push((r, hit));
    }

    fn button(&mut self, right: i32, mid: i32, label: &str, l: &Look, cmd: Cmd) {
        let (w, h) = (self.px(104), self.px(32));
        let r = [right - w, mid - h / 2, right, mid - h / 2 + h];
        let hot = self.hover == Some(Hit::Do(cmd));
        self.rrect(r, self.s * 8.0, if hot { ACCENT } else { l.field });
        self.text(label, 1, if hot { (255, 255, 255) } else { l.text }, r, DT_CENTER);
        self.hits.push((r, Hit::Do(cmd)));
    }

    pub fn render(&mut self, set: &Settings, env: &Env) {
        let l = look(env.dark);
        let p = |v: i32| (v as f32 * self.s).round() as i32;
        let (side, row, top, pad) = (p(SIDE), p(ROW), p(TOP), p(32));
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        self.rrect([0, 0, w, h], 0.0, l.bg);
        self.rrect([0, 0, side, h], 0.0, l.side);
        self.hits.push(([0, 0, w, self.px(84)], Hit::Header));

        // Портрет и название.
        let n = self.px(46);
        self.picture(self.px(16), self.px(16), n, &crate::world::icon(n));
        self.text("MiniClaude", 3, l.text, [self.px(68), self.px(16), side, self.px(62)], DT_LEFT);

        for (n, i) in ORDER.into_iter().enumerate() {
            let name = PAGES[i];
            let y = self.px(92 + n as i32 * 42);
            let r = [self.px(12), y, side - self.px(12), y + self.px(36)];
            let hot = self.hover == Some(Hit::Page(i));
            if i == self.page {
                self.rrect(r, self.s * 8.0, mix(l.side, ACCENT, 0.22));
            } else if hot {
                self.rrect(r, self.s * 8.0, l.field);
            }
            self.text(name, 0, if i == self.page { mix(l.text, ACCENT, 0.35) } else { l.text }, [r[0] + self.px(14), r[1], r[2], r[3]], DT_LEFT);
            self.hits.push((r, Hit::Page(i)));
        }

        // Крестик.
        let c = [w - self.px(48), self.px(14), w - self.px(16), self.px(46)];
        if self.hover == Some(Hit::Close) {
            self.rrect(c, self.s * 8.0, l.field);
        }
        self.text("✕", 0, l.dim, c, DT_CENTER);
        self.hits.push((c, Hit::Close));

        self.text(PAGES[self.page], 2, l.text, [side + pad, self.px(24), w, self.px(76)], DT_LEFT);
        let right = w - pad;
        self.exes = env.apps.iter().map(|a| a.0.clone()).collect();
        let list: &[(String, String)] = match self.source {
            1 => &env.open,
            2 => &env.desk,
            _ => &[],
        };
        self.adds = list.iter().filter(|a| set.app(&a.0) == 0).cloned().collect();
        self.phrases = set.phrases.clone();
        self.pals = set.get(K::Pals) as usize;
        self.who = self.who.min(self.pals);
        let rows = self.rows(env);
        self.count = rows.len();
        self.scroll = self.scroll.min(self.count.saturating_sub(FIT));
        if self.count > FIT {
            let (y0, len) = (top, row * FIT as i32);
            let a = y0 + len * self.scroll as i32 / self.count as i32;
            let b = a + len * FIT as i32 / self.count as i32;
            self.rrect([w - self.px(14), a, w - self.px(9), b], self.s * 3.0, l.off);
        }
        for (i, Row(title, desc, ctl)) in rows.into_iter().skip(self.scroll).take(FIT).enumerate() {
            let (title, indent) = match &ctl {
                Ctl::App(n) => (env.apps[*n].1.clone(), 0),
                Ctl::Add(n) => (self.adds[*n].1.clone(), self.px(20)),
                _ => (title.to_string(), 0),
            };
            let title = title.as_str();
            let y = top + i as i32 * row;
            let mid = y + row / 2 - self.px(2);
            if i > 0 {
                self.rrect([side + pad, y - self.px(2), right, y - self.px(2) + 1], 0.0, l.line);
            }
            // Реплики: на всю ширину строки.
            let x = side + pad;
            match &ctl {
                Ctl::Input => {
                    let (h, bw) = (self.px(38), self.px(104));
                    let r = [x, mid - h / 2, right - bw - self.px(12), mid + h / 2];
                    self.rrect(r, self.s * 8.0, if self.focus { ACCENT } else { l.line });
                    let t = self.px(1).max(1) * if self.focus { 2 } else { 1 };
                    self.rrect([r[0] + t, r[1] + t, r[2] - t, r[3] - t], self.s * 7.0, l.bg);
                    let tr_ = [r[0] + self.px(14), r[1], r[2] - self.px(10), r[3]];
                    if self.input.is_empty() && !self.focus {
                        self.text("Напишите фразу и нажмите Enter", 1, l.dim, tr_, DT_LEFT);
                    } else {
                        // Длинная фраза прижимается вправо, чтобы был виден конец.
                        let w = self.width(&self.input, 1);
                        let fits = w < tr_[2] - tr_[0] - self.px(4);
                        self.raw_text(&self.input, 1, l.text, tr_, if fits { DT_LEFT } else { DT_RIGHT });
                        if self.focus {
                            let cx = if fits { tr_[0] + w + self.px(1) } else { tr_[2] + self.px(1) };
                            self.rrect([cx, mid - self.px(9), cx + self.px(2).max(1), mid + self.px(9)], 0.0, ACCENT);
                        }
                    }
                    self.hits.push((r, Hit::Input));
                    let b = [right - bw, mid - h / 2, right, mid + h / 2];
                    let hot = self.hover == Some(Hit::Say);
                    self.rrect(b, self.s * 8.0, if hot { ACCENT } else { l.field });
                    self.text("Добавить", 1, if hot { (255, 255, 255) } else { l.text }, b, DT_CENTER);
                    self.hits.push((b, Hit::Say));
                    continue;
                }
                Ctl::Phrase(n) => {
                    let n = *n;
                    self.raw_text(&self.phrases[n], 0, l.text, [x, y, right - self.px(44), y + row - self.px(4)], DT_LEFT | DT_END_ELLIPSIS);
                    let c = [right - self.px(32), mid - self.px(16), right, mid + self.px(16)];
                    let hot = self.hover == Some(Hit::Forget(n));
                    if hot {
                        self.rrect(c, self.s * 8.0, l.field);
                    }
                    self.text("✕", 1, if hot { ACCENT } else { l.dim }, c, DT_CENTER);
                    self.hits.push((c, Hit::Forget(n)));
                    continue;
                }
                _ => {}
            }
            let x = side + pad + indent;
            if desc.is_empty() {
                let end = match &ctl {
                    Ctl::App(_) => right - self.px(290),
                    Ctl::Add(_) => right - self.px(116),
                    _ => right,
                };
                self.text(title, 0, l.text, [x, y, end, y + row - self.px(4)], DT_LEFT | DT_END_ELLIPSIS);
            } else {
                self.text(title, 0, l.text, [x, y + self.px(7), right, y + self.px(29)], DT_LEFT);
                self.text(desc, 1, l.dim, [x, y + self.px(29), right, y + self.px(49)], DT_LEFT);
            }
            match ctl {
                Ctl::Toggle(k) => self.toggle(right, mid, set.on(k), &l, Hit::Toggle(k)),
                Ctl::Flag(c, on) => self.toggle(right, mid, on, &l, Hit::Do(c)),
                Ctl::ToggleBtn(k, c, label) => {
                    self.toggle(right, mid, set.on(k), &l, Hit::Toggle(k));
                    self.button(right - self.px(56), mid, label, &l, c);
                }
                Ctl::Btn(c, label) => self.button(right, mid, label, &l, c),
                Ctl::Input | Ctl::Phrase(_) | Ctl::None => {}
                Ctl::Who => {
                    let cell = self.px(if self.pals > 3 { 52 } else { 70 });
                    let (first, hh) = (self.px(70), self.px(16));
                    let mut x0 = right - first - cell * self.pals as i32;
                    self.rrect([x0, mid - hh, right, mid + hh], self.s * 8.0, l.field);
                    for n in 0..=self.pals {
                        let r = [x0, mid - hh, x0 + if n == 0 { first } else { cell }, mid + hh];
                        x0 = r[2];
                        let on = self.who == n;
                        if on {
                            self.rrect(r, self.s * 8.0, ACCENT);
                        }
                        let c = if on { (255, 255, 255) } else { l.text };
                        if n == 0 {
                            self.text("Клод", 1, c, r, DT_CENTER);
                        } else {
                            self.raw_text(&format!("№{n}"), 1, c, r, DT_CENTER);
                        }
                        self.hits.push((r, Hit::Who(n)));
                    }
                }
                Ctl::Hat(k) => {
                    let now = set.get(k);
                    let color = (self.who > 0).then(|| PAL_COLORS[set.get(PAL_COLOR[self.who - 1]) as usize]);
                    let (bw, hh, nw) = (self.px(32), self.px(16), self.px(160));
                    let pic = self.px(46);
                    self.picture(right - bw * 2 - nw - pic - self.px(12), mid - pic / 2, pic, &crate::world::portrait(pic, now as u8, color));
                    self.text(hats::NAMES[now as usize], 1, l.text, [right - bw - nw, mid - hh, right - bw, mid + hh], DT_CENTER);
                    for (r, sign, step) in [([right - bw * 2 - nw, mid - hh, right - bw - nw, mid + hh], "‹", -1), ([right - bw, mid - hh, right, mid + hh], "›", 1)] {
                        let to = Hit::Pick(k, set.next_hat(now, step));
                        self.rrect(r, self.s * 8.0, l.field);
                        self.raw_text(sign, 0, l.text, r, DT_CENTER);
                        self.hits.push((r, to));
                    }
                }
                Ctl::Slider(k, unit) => {
                    let (lo, hi) = Settings::range(k);
                    let (x0, sw) = (right - self.px(190), self.px(190));
                    let f = (set.get(k) - lo) as f32 / (hi - lo) as f32;
                    let kx = x0 + (f * sw as f32) as i32;
                    let t = self.px(2);
                    self.rrect([x0, mid - t, x0 + sw, mid + t], t as f32, l.off);
                    self.rrect([x0, mid - t, kx.max(x0 + 1), mid + t], t as f32, ACCENT);
                    let r = self.px(if matches!(self.slide, Some(s) if s.0 == k) { 10 } else { 8 });
                    self.rrect([kx - r, mid - r, kx + r, mid + r], r as f32, ACCENT);
                    let r = r - self.px(3);
                    self.rrect([kx - r, mid - r, kx + r, mid + r], r as f32, (255, 255, 255));
                    self.text(&format!("{}{unit}", set.get(k)), 1, l.dim, [x0 - self.px(80), y, x0 - self.px(16), y + row - self.px(4)], DT_RIGHT);
                    self.hits.push(([x0 - self.px(10), mid - self.px(14), right + self.px(10), mid + self.px(14)], Hit::Slide(k, x0, sw)));
                }
                Ctl::Color(k) => {
                    let (step, r) = (self.px(32), self.px(11));
                    for (j, c) in PAL_COLORS.iter().enumerate() {
                        let cx = right - r - step * (PAL_COLORS.len() - 1 - j) as i32;
                        if set.get(k) == j as i32 {
                            let o = r + self.px(4);
                            self.rrect([cx - o, mid - o, cx + o, mid + o], o as f32, ACCENT);
                            let o = r + self.px(2);
                            self.rrect([cx - o, mid - o, cx + o, mid + o], o as f32, l.bg);
                        }
                        self.rrect([cx - r, mid - r, cx + r, mid + r], r as f32, *c);
                        self.hits.push(([cx - step / 2, mid - step / 2, cx + step / 2, mid + step / 2], Hit::Pick(k, j as i32)));
                    }
                }
                Ctl::App(n) => {
                    let (cell, hh, now) = (self.px(80), self.px(16), set.app(&env.apps[n].0));
                    // Крестик убирает исключение: дальше приложение живёт по общим правилам.
                    let x = [right - self.px(28), mid - hh, right, mid + hh];
                    let hot = self.hover == Some(Hit::App(n, 0));
                    if hot {
                        self.rrect(x, self.s * 8.0, l.field);
                    }
                    self.text("✕", 1, if hot { ACCENT } else { l.dim }, x, DT_CENTER);
                    self.hits.push((x, Hit::App(n, 0)));
                    let right = right - self.px(38);
                    self.rrect([right - cell * 3, mid - hh, right, mid + hh], self.s * 8.0, l.field);
                    for (j, label) in ["Идёт", "Копится", "Нет"].iter().enumerate() {
                        let j = j as i32;
                        let r = [right - cell * (3 - j), mid - hh, right - cell * (2 - j), mid + hh];
                        let on = now == j + 1;
                        if on {
                            self.rrect(r, self.s * 8.0, ACCENT);
                        }
                        self.text(label, 1, if on { (255, 255, 255) } else { l.text }, r, DT_CENTER);
                        self.hits.push((r, Hit::App(n, j + 1)));
                    }
                }
                Ctl::Source => {
                    let (cell, hh) = (self.px(108), self.px(16));
                    self.rrect([right - cell * 3, mid - hh, right, mid + hh], self.s * 8.0, l.field);
                    for (j, label) in ["Из открытых", "Рабочий стол", "Файл..."].iter().enumerate() {
                        let k = j as i32;
                        let r = [right - cell * (3 - k), mid - hh, right - cell * (2 - k), mid + hh];
                        let on = self.source == j + 1;
                        if on || self.hover == Some(Hit::Source(j + 1)) {
                            self.rrect(r, self.s * 8.0, if on { ACCENT } else { l.off });
                        }
                        self.text(label, 1, if on { (255, 255, 255) } else { l.text }, r, DT_CENTER);
                        self.hits.push((r, Hit::Source(j + 1)));
                    }
                }
                Ctl::Add(n) => {
                    let (w, h) = (self.px(104), self.px(32));
                    let r = [right - w, mid - h / 2, right, mid - h / 2 + h];
                    let hot = self.hover == Some(Hit::Add(n));
                    self.rrect(r, self.s * 8.0, if hot { ACCENT } else { l.field });
                    self.text("Добавить", 1, if hot { (255, 255, 255) } else { l.text }, r, DT_CENTER);
                    self.hits.push((r, Hit::Add(n)));
                }
                Ctl::Pick(k, opts) => {
                    let cell = self.px(if opts.len() > 3 { 68 } else { 86 });
                    let total = cell * opts.len() as i32;
                    let hh = self.px(16);
                    self.rrect([right - total, mid - hh, right, mid + hh], self.s * 8.0, l.field);
                    for (n, (label, v)) in opts.into_iter().enumerate() {
                        let r = [right - total + n as i32 * cell, mid - hh, right - total + (n as i32 + 1) * cell, mid + hh];
                        let on = set.get(k) == v;
                        if on {
                            self.rrect(r, self.s * 8.0, ACCENT);
                        }
                        self.text(&label, 1, if on { (255, 255, 255) } else { l.text }, r, DT_CENTER);
                        self.hits.push((r, Hit::Pick(k, v)));
                    }
                }
            }
        }
        // Тонкая рамка вокруг окна.
        for r in [[0, 0, w, 1], [0, h - 1, w, h], [0, 0, 1, h], [w - 1, 0, w, h]] {
            self.rrect(r, 0.0, l.line);
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
            }
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
            for f in self.fonts {
                DeleteObject(f);
            }
            let _ = null::<u8>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_render_and_controls_work() {
        for dark in [false, true] {
            // Светлая тема проверяется по-русски, тёмная по-английски.
            crate::lang::set(1 + dark as i32);
            let mut ui = Ui::new(null_mut(), 1.0).unwrap();
            let mut set = Settings::new();
            let named = |v: &[&str]| -> Vec<(String, String)> { v.iter().map(|a| (a.to_lowercase(), a.to_string())).collect() };
            let env = Env {
                apps: named(&["Google Chrome", "Opera"]),
                open: named(&["Google Chrome", "Opera", "Claude", "Discord", "Steam"]),
                desk: named(&["Blender", "Factorio", "GitHub Desktop", "Mindustry", "Subnautica2", "Unity Hub", "Visual Studio Code"]),
                monitors: 2,
                autostart: true,
                paused: false,
                dark,
                update: Some(State::New("9.9.9".into())),
                gift_done: dark,
            };
            set.set(K::Pals, 5);
            set.set(K::Unlocked, 511);
            set.set(K::HatPal2, 3);
            ui.who = 2;
            set.set_app("google chrome", 1);
            set.set_app("opera", 1);
            ui.source = 1;
            for p in ["Пора пить чай!", "Zer1x лучший", "Good luck"] {
                assert!(set.add_phrase(p));
            }
            for page in 0..PAGES.len() {
                ui.page = page;
                ui.render(&set, &env);
                assert!(TOP + ui.rows(&env).len().min(FIT) as i32 * ROW <= H, "страница {page} помещается");
                assert!(page == 4 || page == 7 || ui.rows(&env).len() <= FIT);
                if let Ok(dir) = std::env::var("SNOW_SHOT") {
                    let mut out = vec![b'B', b'M'];
                    out.extend((54 + ui.w * ui.h * 4).to_le_bytes());
                    for v in [0i32, 54, 40, ui.w, -ui.h, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                        out.extend(v.to_le_bytes());
                    }
                    let px = unsafe { std::slice::from_raw_parts(ui.bits, (ui.w * ui.h) as usize) };
                    px.iter().for_each(|p| out.extend(p.to_le_bytes()));
                    std::fs::write(format!("{dir}/ui{page}{}.bmp", if dark { "d" } else { "" }), out).unwrap();
                }
                // Каждый элемент нажимается и делает ровно то, что на нём написано.
                for (r, hit) in ui.hits.clone() {
                    let (x, y) = ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2);
                    let mut s2 = set.clone();
                    match hit {
                        Hit::Toggle(k) => {
                            assert_eq!(ui.down(x, y, &mut s2), Out::Changed(k));
                            assert_ne!(s2.get(k), set.get(k));
                        }
                        Hit::Slide(k, x0, w) => {
                            ui.down(x0, y, &mut s2);
                            assert_eq!(s2.get(k), Settings::range(k).0);
                            ui.moved(x0 + w + 50, y, &mut s2);
                            assert_eq!(s2.get(k), Settings::range(k).1);
                            ui.up();
                        }
                        Hit::Who(n) => {
                            assert_eq!(ui.down(x, y, &mut s2), Out::Repaint);
                            assert_eq!(std::mem::replace(&mut ui.who, 2), n);
                        }
                        Hit::Pick(k, v) => {
                            ui.down(x, y, &mut s2);
                            assert_eq!(s2.get(k), v);
                        }
                        Hit::App(i, v) => {
                            ui.down(x, y, &mut s2);
                            assert_eq!(s2.app(&env.apps[i].0), v);
                        }
                        Hit::Add(i) => {
                            let exe = ui.adds[i].0.clone();
                            ui.down(x, y, &mut s2);
                            assert_eq!((set.app(&exe), s2.app(&exe)), (0, 1));
                        }
                        Hit::Forget(i) => {
                            assert_eq!(ui.down(x, y, &mut s2), Out::Repaint);
                            assert!(s2.phrases.len() == 2 && !s2.phrases.contains(&set.phrases[i]));
                        }
                        Hit::Input => {
                            ui.down(x, y, &mut s2);
                            for c in "Ёлка 🎄!".encode_utf16().chain([8, 13]) {
                                ui.key(c, &mut s2);
                            }
                            assert_eq!(s2.phrases.last().unwrap(), "Ёлка 🎄");
                            assert!(ui.input.is_empty());
                            ui.paste(&"long ".repeat(40));
                            assert_eq!(ui.input.chars().count(), crate::settings::MAX_PHRASE_LEN);
                            ui.input.clear();
                            ui.focus = false;
                            assert_eq!(ui.key(65, &mut s2), Out::None);
                        }
                        Hit::Do(c) => assert_eq!(ui.down(x, y, &mut s2), Out::Run(c)),
                        _ => {}
                    }
                }
            }
            set.set(K::Mon2, 0);
            set.set(K::Mon3, 0);
            set.set(K::Mon4, 0);
            ui.page = 4;
            ui.source = 0;
            ui.render(&set, &env);
            let at = |ui: &Ui, h: Hit| ui.hits.iter().find(|x| x.1 == h).map(|x| (x.0[0] + 3, x.0[1] + 3));
            let (x, y) = at(&ui, Hit::Source(2)).unwrap();
            assert_eq!(ui.down(x, y, &mut set), Out::Repaint);
            ui.render(&set, &env);
            assert_eq!(ui.adds.len(), 7);
            for _ in 0..5 {
                ui.wheel(-1);
            }
            ui.render(&set, &env);
            assert!(at(&ui, Hit::Add(6)).is_some(), "прокрутка доходит до конца");
            for _ in 0..5 {
                ui.wheel(1);
            }
            ui.render(&set, &env);
            let (x, y) = at(&ui, Hit::Source(3)).unwrap();
            assert_eq!(ui.down(x, y, &mut set), Out::PickFile);
            ui.page = 5;
            ui.render(&set, &env);
            let r = ui.hits.iter().find(|h| h.1 == Hit::Toggle(K::Mon1)).unwrap().0;
            assert_eq!(ui.down(r[0] + 2, r[1] + 2, &mut set), Out::None, "последний экран не выключается");
        }
    }

    /// Как у живого человека: каждая страница открывается кликом, поле ввода пустое и с курсором.
    #[test]
    fn opening_every_page_by_click_is_safe() {
        let one = |lang: i32, scale: f32| {
            // Язык у каждого потока свой.
            crate::lang::set(lang);
            {
                let mut ui = Ui::new(null_mut(), scale).unwrap();
                let mut set = Settings::new();
                let mut env = Env { monitors: 1, ..Env::default() };
                for full in [false, true] {
                    if full {
                        set.add_phrase("x");
                        set.set_app("a", 1);
                        set.set(K::Pals, 5);
                        env.apps = vec![("a".into(), String::new())];
                        env.open = vec![("b".into(), String::new())];
                        env.monitors = 4;
                    }
                    ui.render(&set, &env);
                    for page in ORDER {
                        let r = ui.hits.iter().find(|h| h.1 == Hit::Page(page)).unwrap().0;
                        ui.down(r[0] + 2, r[1] + 2, &mut set);
                        ui.render(&set, &env);
                        // Наводим мышь на всё подряд и крутим колесо.
                        for (r, _) in ui.hits.clone() {
                            ui.moved((r[0] + r[2]) / 2, (r[1] + r[3]) / 2, &mut set);
                            ui.render(&set, &env);
                        }
                        ui.wheel(-1);
                        ui.render(&set, &env);
                    }
                    ui.page = 7;
                    ui.focus = true;
                    for c in [65u16, 8, 8, 127, 13, 32, 13, 0xD83C, 13, 0xDF84, 8] {
                        ui.key(c, &mut set);
                        ui.render(&set, &env);
                    }
                }
            }
        };
        std::thread::scope(|s| {
            for (lang, scale) in [(1, 1.0), (2, 1.0), (1, 1.25), (2, 1.25), (1, 1.5), (2, 1.5)] {
                s.spawn(move || one(lang, scale));
            }
        });
    }
}
