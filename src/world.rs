//! Симуляция: снег, сугробы, снежки, снеговики и мини-Клод. Без обращений к Windows.

mod fest;
mod fort;
pub mod hats;

use std::collections::HashMap;

use crate::draw::{Canvas, Rgb, SNOW};
use crate::text::Mask;

/// Ширина столбика сугроба в пикселях.
const CW: f32 = 4.0;
const GRAVITY: f32 = 1500.0;
const MAN_LIFE: f32 = 900.0;
const STASH_MAX: u32 = 3;
const NO_KEY: isize = 0;
/// Снежок бросил человек, а не персонаж.
const USER: u8 = 255;

/// Сколько друзей может быть у Клода.
pub const MAX_PALS: usize = 5;

pub struct Rng(pub u64);
impl Rng {
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

#[derive(Clone, Copy)]
pub struct Mon {
    /// Постоянный номер монитора, даже если часть мониторов отключена.
    pub id: usize,
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
    /// Нижняя граница рабочей области: тут лежит снег.
    pub ground: f32,
    /// Внизу экрана открыто приложение, сугроб держим низким.
    pub low: bool,
    /// Падает ли здесь снег и лежит ли он внизу.
    pub snow: bool,
    pub pile: bool,
    /// Экран целиком закрыт развёрнутыми приложениями.
    pub full: bool,
}

impl Mon {
    fn key(&self) -> isize {
        -(self.id as isize + 1)
    }
}

/// Окно приложения, в порядке от верхнего к нижнему.
#[derive(Clone, Copy)]
pub struct Win {
    pub key: isize,
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
    /// На верхней кромке можно стоять.
    pub solid: bool,
    /// На ней копится снег.
    pub pile: bool,
    /// Поверх этого окна снежинки не рисуются.
    pub mute: bool,
}

#[derive(Default)]
pub struct Surface {
    pub key: isize,
    x: f32,
    y: f32,
    w: f32,
    h: Vec<f32>,
    vis: Vec<bool>,
    ground: bool,
    cap: f32,
    /// Нижняя кромка окна и сосульки на ней.
    bot: f32,
    ice: Vec<fest::Ice>,
    /// Снег здесь не копится, а накопленный спрятан (veil плавно уходит в 0).
    bare: bool,
    veil: f32,
}

impl Surface {
    fn col(&self, x: f32) -> Option<usize> {
        let c = ((x - self.x) / CW).floor();
        (c >= 0.0 && (c as usize) < self.h.len()).then_some(c as usize)
    }
    fn open(&self, x: f32) -> bool {
        self.col(x).is_some_and(|c| self.vis[c])
    }
    fn depth(&self, x: f32) -> f32 {
        self.col(x).map_or(0.0, |c| self.d(c))
    }
    /// Видимая высота снега в столбике.
    fn d(&self, c: usize) -> f32 {
        self.h[c] * self.veil
    }
    fn top(&self, x: f32) -> f32 {
        self.y - self.depth(x)
    }
    /// Где стоят ноги: чуть утопают в снегу.
    fn foot(&self, x: f32) -> f32 {
        let d = self.depth(x);
        self.y - d + (d * 0.5).min(5.0)
    }
    fn limit(&self, c: usize) -> f32 {
        let (f, k) = (c as f32, (self.key % 97) as f32);
        let wave = 0.72 + 0.17 * (f * 0.043 + k).sin() + 0.11 * (f * 0.117 + k * 2.0).sin();
        let m = self.cap * wave;
        if self.ground {
            m
        } else {
            m.min(c.min(self.h.len() - 1 - c) as f32 * CW * 0.7 + 1.0)
        }
    }
    fn add(&mut self, x: f32, amount: f32) {
        if self.bare {
            return;
        }
        let Some(c) = self.col(x) else { return };
        for (d, k) in [(-2i32, 0.4), (-1, 0.8), (0, 1.0), (1, 0.8), (2, 0.4)] {
            let i = c as i32 + d;
            if i >= 0 && (i as usize) < self.h.len() {
                let i = i as usize;
                let lim = self.limit(i);
                if self.h[i] < lim {
                    self.h[i] = (self.h[i] + amount * k).min(lim);
                }
            }
        }
    }
    fn dig(&mut self, x: f32, half: f32, amount: f32) {
        let n = (half / CW).ceil() as i32;
        let Some(c) = self.col(x) else { return };
        for i in (c as i32 - n).max(0)..=(c as i32 + n).min(self.h.len() as i32 - 1) {
            let k = 1.0 - (i - c as i32).abs() as f32 / (n + 1) as f32;
            self.h[i as usize] = (self.h[i as usize] - amount * k).max(0.0);
        }
    }
    /// Срезает снег лопатой почти до земли, возвращает сколько убрано.
    fn scrape(&mut self, x: f32, half: f32, leave: f32) -> f32 {
        let mut got = 0.0;
        for (i, h) in self.h.iter_mut().enumerate() {
            let cx = self.x + (i as f32 + 0.5) * CW;
            if (cx - x).abs() <= half && *h > leave {
                got += *h - leave;
                *h = leave;
            }
        }
        got
    }
    /// Площадь снега вокруг точки.
    fn snow_near(&self, x: f32, half: f32) -> f32 {
        if self.bare {
            return 0.0;
        }
        let near = |i: usize| (self.x + (i as f32 + 0.5) * CW - x).abs() <= half;
        (0..self.h.len()).filter(|&i| self.vis[i] && near(i)).map(|i| self.h[i] * CW).sum()
    }
    /// Насколько заполнен сугроб относительно предела, 0..1.
    fn fullness(&self) -> f32 {
        if self.bare || self.cap < 1.0 {
            return 0.0;
        }
        let n = self.vis.iter().filter(|v| **v).count().max(1);
        let sum: f32 = self.h.iter().zip(&self.vis).filter(|p| *p.1).map(|p| p.0).sum();
        sum / n as f32 / (self.cap * 0.72)
    }
    /// Осыпание крутых склонов и таяние лишнего.
    fn relax(&mut self) {
        for i in 1..self.h.len() {
            let d = self.h[i] - self.h[i - 1];
            if d.abs() > 1.2 {
                let m = (d - 1.2 * d.signum()) * 0.25;
                self.h[i] -= m;
                self.h[i - 1] += m;
            }
        }
        for i in 0..self.h.len() {
            let lim = self.limit(i);
            if self.h[i] > lim {
                self.h[i] += (lim - self.h[i]) * 0.04;
            }
        }
    }
    /// Клод почти не проваливается, чтобы были видны ножки.
    fn stand(&self, x: f32) -> f32 {
        let d = self.depth(x);
        self.y - d + (d * 0.5).min(1.5)
    }
    /// Непрерывный видимый участок вокруг x.
    fn span(&self, x: f32) -> (f32, f32) {
        let Some(c) = self.col(x).filter(|&c| self.vis[c]) else {
            return (x, x);
        };
        let (mut a, mut b) = (c, c);
        while a > 0 && self.vis[a - 1] {
            a -= 1;
        }
        while b + 1 < self.vis.len() && self.vis[b + 1] {
            b += 1;
        }
        (self.x + a as f32 * CW, self.x + (b + 1) as f32 * CW)
    }
}

struct Flake {
    x: f32,
    y: f32,
    r: f32,
    v: f32,
    ph: f32,
    mon: usize,
    /// Летит перед окнами и не садится на них.
    front: bool,
}

struct Puff {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    r: f32,
    life: f32,
}

struct Ball {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    r: f32,
    /// Аккуратно отпущен: не разбивается, а становится комом снеговика.
    gentle: bool,
    /// Снежок Клода: сколько ему осталось лететь до курсора.
    fuse: Option<f32>,
    by: u8,
}

struct Man {
    id: u32,
    key: isize,
    off: f32,
    parts: Vec<f32>,
    age: f32,
    look: u32,
    done: bool,
    by_claude: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Idle,
    Walk,
    Air,
    Held,
    Build,
    Hurt,
    Dizzy,
    Throw,
    Shake,
    Sleep,
    Happy,
    Shovel,
    Sled,
    Skate,
    Wave,
    Decorate,
    Board,
    Tube,
    /// Строит крепость и обороняется за ней.
    Fort,
    Guard,
    Dance,
}

#[derive(Clone, Copy, PartialEq)]
enum Emote {
    Bang,
    Heart,
    Anger,
    Star,
    Zzz,
    Note,
}

#[derive(Clone)]
struct Claude {
    /// 0 = Клод, 1..=5 = друзья.
    who: u8,
    say: Option<(&'static str, f32)>,
    /// Следующий бросок в друга, а не в курсор.
    aim_pal: bool,
    aim_who: u8,
    goal_tree: bool,
    next_fort: f32,
    asked_fort: bool,
    /// Сколько раз подряд не удалось дойти до места стройки.
    tries: u8,
    next_decor: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    key: isize,
    act: Act,
    t: f32,
    dur: f32,
    dir: f32,
    tx: f32,
    /// Прыжок к выбранной точке: до этого момента ни на что не приземляемся.
    hop: f32,
    head: [f32; 12],
    hits: u32,
    since_hit: f32,
    emote: Option<(Emote, f32)>,
    next_build: f32,
    man: u32,
    phase: usize,
    blink: f32,
    revenge: bool,
    step: f32,
    next_shovel: f32,
    asked_shovel: bool,
    asked_build: bool,
    /// Уборка: 2 = идёт к краю, 1 = чистит до другого края, 0 = не занят.
    sweep: u8,
    /// В какую сторону чистить.
    sweep_dir: f32,
    sweep_key: isize,
    load: f32,
}

impl Claude {
    fn new(who: u8) -> Self {
        Claude {
            who,
            say: None,
            aim_pal: false,
            aim_who: USER,
            goal_tree: false,
            next_fort: 90.0 + 60.0 * who as f32,
            asked_fort: false,
            tries: 0,
            next_decor: 12.0 + 15.0 * who as f32,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            key: NO_KEY,
            act: Act::Air,
            t: 0.0,
            dur: 1.0,
            dir: 1.0,
            tx: 0.0,
            hop: 0.0,
            head: [0.0; 12],
            hits: 0,
            since_hit: 999.0,
            emote: None,
            next_build: 20.0 + 45.0 * who as f32,
            man: 0,
            phase: 0,
            blink: 2.0,
            revenge: false,
            step: 0.0,
            next_shovel: 0.0,
            asked_shovel: false,
            asked_build: false,
            sweep: 0,
            sweep_dir: 1.0,
            sweep_key: NO_KEY,
            load: 0.0,
        }
    }
}

/// Вид системного курсора: от него зависит, где на нём лежит снег.
#[derive(Clone, Copy, PartialEq)]
pub enum Pointer {
    Hidden,
    Arrow,
    Beam,
    Other,
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Nothing,
    Ball(f32),
    Claude(u8),
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Nothing,
    Claude(u8),
    Stash,
    Gift,
    Man(usize),
    Drift(usize),
}

/// Что включено и как настроено.
#[derive(Clone)]
pub struct Cfg {
    pub speed: f32,
    pub flake: f32,
    pub pile_ground: f32,
    pub pile_window: f32,
    pub blizzard: bool,
    pub icicles: bool,
    pub cursor_snow: bool,
    /// Сколько друзей рядом.
    pub pals: usize,
    pub size: f32,
    /// Шапки: Клод и друзья.
    pub hats: [u8; 1 + MAX_PALS],
    pub speech: bool,
    /// Свои реплики и говорить ли только их.
    pub own: Vec<&'static str>,
    pub only_own: bool,
    pub react: bool,
    pub build: bool,
    /// Сколько снеговиков может стоять одновременно.
    pub max_men: usize,
    pub shovel: bool,
    pub sled: bool,
    pub skates: bool,
    pub board: bool,
    pub tube: bool,
    pub pal_colors: [Rgb; MAX_PALS],
    pub music: bool,
    pub fort: bool,
    /// Где строить: 0 = везде, 1 = внизу экрана, 2 = на окнах.
    pub build_where: u8,
    /// Экран для стройки: 0 = любой.
    pub build_mon: usize,
    /// Участок внизу экрана, доли ширины.
    pub build_from: f32,
    pub build_to: f32,
    pub fights: bool,
    pub garland: bool,
    pub tree: bool,
    pub tree_x: f32,
    pub count_x: f32,
    /// Прятать ёлку и отсчёт, когда внизу экрана открыто приложение.
    pub hide_low: bool,
    /// Монитор праздника: 0 = все, иначе номер с единицы.
    pub holiday: usize,
    pub stash: bool,
    pub stash_x: f32,
    pub stash_mon: usize,
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg {
            speed: 1.0,
            flake: 1.0,
            pile_ground: 22.0,
            pile_window: 20.0,
            blizzard: false,
            icicles: false,
            cursor_snow: true,
            pals: 0,
            size: 1.0,
            hats: [1; 1 + MAX_PALS],
            speech: false,
            own: Vec::new(),
            only_own: false,
            react: false,
            build: true,
            max_men: 10,
            shovel: true,
            sled: false,
            skates: false,
            board: false,
            tube: false,
            pal_colors: [(106, 155, 204); MAX_PALS],
            music: false,
            fort: false,
            build_where: 0,
            build_mon: 0,
            build_from: 0.0,
            build_to: 1.0,
            fights: true,
            garland: false,
            tree: false,
            tree_x: 0.12,
            count_x: 0.3,
            hide_low: true,
            holiday: 1,
            stash: true,
            stash_x: 0.8,
            stash_mon: 1,
        }
    }
}

pub struct World {
    pub cfg: Cfg,
    pub decor: i32,
    pub gifts: i32,
    /// Отсчёт до праздника и крупная надпись посреди экрана.
    pub count: String,
    pub big: String,
    pub text: HashMap<(String, u32), Mask>,
    mute: Vec<Win>,
    pals: Vec<Claude>,
    forts: Vec<fort::Fort>,
    /// Нажали на подарок под ёлкой.
    pub gift_click: bool,
    /// Музыка: средняя громкость, удар ритма, уверенность, что это музыка.
    loud: f32,
    beat: f32,
    beat_n: u32,
    since_beat: f32,
    music: f32,
    away: bool,
    night: bool,
    /// Сколько секунд назад двигали мышь.
    mouse_t: f32,
    bliz: f32,
    bliz_t: f32,
    bliz_next: f32,
    bliz_dir: f32,
    fire_t: f32,
    fire_next: f32,
    gift_t: f32,
    shards: Vec<fest::Shard>,
    sparks: Vec<fest::Spark>,
    pub claude_on: bool,
    pub pointer: Pointer,
    /// Идёт ли снегопад. Без него остаётся только то, что уже лежит.
    falling: bool,
    /// Сколько секунд курсор неподвижен и сколько на нём снега (0..1).
    still: f32,
    cap_snow: f32,
    density: f32,
    s: f32,
    rng: Rng,
    mons: Vec<Mon>,
    surfaces: Vec<Surface>,
    flakes: Vec<Flake>,
    puffs: Vec<Puff>,
    balls: Vec<Ball>,
    men: Vec<Man>,
    claude: Claude,
    held: Held,
    cursor: (f32, f32),
    cvel: (f32, f32),
    moved: f32,
    grab_t: f32,
    stash: u32,
    stash_t: f32,
    time: f32,
    relax_t: f32,
    next_id: u32,
}

impl World {
    pub fn new(seed: u64, scale: f32, density: f32) -> Self {
        World {
            claude_on: true,
            pointer: Pointer::Hidden,
            falling: true,
            still: 0.0,
            cap_snow: 0.0,
            density,
            s: scale,
            rng: Rng(seed | 1),
            mons: Vec::new(),
            surfaces: Vec::new(),
            flakes: Vec::new(),
            puffs: Vec::new(),
            balls: Vec::new(),
            men: Vec::new(),
            claude: Claude::new(0),
            pals: (1..=MAX_PALS as u8).map(Claude::new).collect(),
            forts: Vec::new(),
            gift_click: false,
            loud: 0.0,
            beat: 0.0,
            beat_n: 0,
            since_beat: 9.0,
            music: 0.0,
            mute: Vec::new(),
            cfg: Cfg::default(),
            decor: 0,
            gifts: 0,
            count: String::new(),
            big: String::new(),
            text: HashMap::new(),
            away: false,
            night: false,
            mouse_t: 99.0,
            bliz: 0.0,
            bliz_t: 0.0,
            bliz_next: 400.0,
            bliz_dir: 1.0,
            fire_t: 0.0,
            fire_next: 0.0,
            gift_t: 0.0,
            shards: Vec::new(),
            sparks: Vec::new(),
            held: Held::Nothing,
            cursor: (0.0, 0.0),
            cvel: (0.0, 0.0),
            moved: 0.0,
            grab_t: 0.0,
            stash: STASH_MAX,
            stash_t: 0.0,
            time: 0.0,
            relax_t: 0.0,
            next_id: 1,
        }
    }

    pub fn set_density(&mut self, d: f32) {
        self.density = d;
    }

    pub fn set_falling(&mut self, on: bool) {
        self.falling = on;
        if on {
            self.bliz_t = 0.0;
        } else {
            self.claude.next_build = self.claude.next_build.min(6.0);
            self.claude.next_shovel = 45.0;
        }
    }

    /// Первый монитор в списке считается основным.
    pub fn set_monitors(&mut self, mons: Vec<Mon>) {
        self.mons = mons;
        self.flakes.clear();
        self.populate();
        let m = self.mons[0];
        for c in std::iter::once(&mut self.claude).chain(&mut self.pals) {
            if !self.mons.iter().any(|m| c.x > m.l && c.x < m.r && c.y > m.t && c.y <= m.b) {
                c.x = m.l + (m.r - m.l) * [0.7, 0.45, 0.3, 0.58, 0.85, 0.2][c.who as usize % 6];
                c.y = m.t + (m.b - m.t) * 0.4;
                c.vx = 0.0;
                c.vy = 0.0;
                c.hop = 0.0;
                c.act = Act::Air;
            }
        }
    }

    /// Сколько снежинок сейчас положено монитору.
    fn want(&self, m: &Mon) -> usize {
        if !self.falling || !m.snow {
            return 0;
        }
        ((m.r - m.l) * (m.b - m.t) / 1.0e6 * 120.0 * self.density * (1.0 + 1.2 * self.bliz)) as usize
    }

    /// Плавно добавляет недостающие снежинки сверху.
    fn top_up(&mut self, dt: f32) {
        for i in 0..self.mons.len() {
            let have = self.flakes.iter().filter(|f| f.mon == i).count();
            let lack = self.want(&self.mons[i]).saturating_sub(have) as f32 * dt * 0.5;
            let n = lack as usize + (self.rng.f() < lack.fract()) as usize;
            for _ in 0..n {
                let f = self.new_flake(i);
                self.flakes.push(f);
            }
        }
    }

    fn populate(&mut self) {
        if !self.falling {
            return;
        }
        self.flakes.retain(|f| f.mon < self.mons.len());
        for i in 0..self.mons.len() {
            let m = self.mons[i];
            let want = self.want(&m);
            let mut have = 0;
            self.flakes.retain(|f| f.mon != i || {
                have += 1;
                have <= want
            });
            for _ in have..want {
                let mut f = self.new_flake(i);
                f.y = self.rng.range(m.t, m.b);
                self.flakes.push(f);
            }
        }
    }

    fn new_flake(&mut self, mon: usize) -> Flake {
        let m = self.mons[mon];
        let k = self.rng.f();
        Flake {
            x: self.rng.range(m.l, m.r),
            y: m.t - 6.0,
            r: (1.2 + k * k * 2.6) * self.s * self.cfg.flake,
            v: (38.0 + k * 55.0) * self.s,
            ph: self.rng.f() * 6.28,
            mon,
            front: self.rng.f() < 0.45,
        }
    }

    /// Обновляет поверхности по списку окон.
    pub fn sync(&mut self, wins: &[Win], low: &[bool]) {
        self.mute.clear();
        if wins.iter().any(|w| w.mute) {
            self.mute.extend_from_slice(wins);
        }
        let mut keep: Vec<isize> = Vec::new();
        for i in 0..self.mons.len() {
            self.mons[i].low = low.get(i).copied().unwrap_or(false);
            let m = self.mons[i];
            let key = m.key();
            keep.push(key);
            let cap = if m.low { self.cfg.pile_ground.min(13.0) } else { self.cfg.pile_ground } * self.s;
            self.upsert(key, m.l, m.ground, m.r - m.l, true, cap, m.ground);
            self.set_bare(key, !m.pile);
        }
        for w in wins.iter().filter(|w| w.solid) {
            keep.push(w.key);
            self.upsert(w.key, w.l, w.t, w.r - w.l, false, self.cfg.pile_window * self.s, w.b);
            self.set_bare(w.key, !w.pile);
        }
        let mut i = 0;
        while i < self.surfaces.len() {
            if keep.contains(&self.surfaces[i].key) {
                i += 1;
            } else {
                let s = self.surfaces.remove(i);
                self.crumble(&s, 1.0);
            }
        }
        let mons = &self.mons;
        for s in self.surfaces.iter_mut().filter(|s| !s.ground) {
            let above = wins.iter().position(|w| w.key == s.key).unwrap_or(0);
            Self::ice_visibility(s, &wins[..above], mons);
            let y = s.y - 3.0;
            for (c, v) in s.vis.iter_mut().enumerate() {
                let x = s.x + (c as f32 + 0.5) * CW;
                *v = mons.iter().any(|m| x > m.l && x < m.r && y > m.t && y < m.ground - 20.0)
                    && !wins[..above].iter().any(|w| x > w.l && x < w.r && y > w.t && y < w.b);
            }
        }
        // Снеговики исчезнувших окон рассыпаются.
        let mut i = 0;
        while i < self.men.len() {
            if keep.contains(&self.men[i].key) {
                i += 1;
            } else {
                self.men.remove(i);
            }
        }
    }

    /// Идёт ли снег на мониторе и лежит ли внизу. Вызывается перед `sync`.
    pub fn set_floor(&mut self, i: usize, snow: bool, pile: bool, full: bool) {
        if let Some(m) = self.mons.get_mut(i) {
            m.snow = snow;
            m.pile = pile;
            m.full = full;
        }
    }

    fn mon_at(&self, x: f32, y: f32) -> Option<&Mon> {
        self.mons.iter().find(|m| x >= m.l && x < m.r && y >= m.t && y <= m.b + 5.0)
    }

    fn set_bare(&mut self, key: isize, bare: bool) {
        if let Some(s) = self.surfaces.iter_mut().find(|s| s.key == key) {
            s.bare = bare;
        }
    }

    /// Окно, поверх которого снежинки не показываем.
    fn muted(&self, x: f32, y: f32) -> bool {
        !self.mute.is_empty() && self.mute.iter().find(|w| x > w.l && x < w.r && y > w.t && y < w.b).is_some_and(|w| w.mute)
    }

    fn upsert(&mut self, key: isize, x: f32, y: f32, w: f32, ground: bool, cap: f32, bot: f32) {
        let n = ((w / CW) as usize).max(4);
        if let Some(s) = self.surfaces.iter_mut().find(|s| s.key == key) {
            s.cap = cap;
            if s.w != w {
                s.w = w;
                s.h.resize(n, 0.0);
                s.vis.resize(n, ground);
                Self::grow_ice(&mut self.rng, s, self.s);
            }
            s.bot = bot;
            if s.x != x || s.y != y {
                self.move_surface(key, x, y);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.key == key) {
                    s.bot = bot;
                }
            }
        } else {
            let mut s = Surface { key, x, y, w, h: vec![0.0; n], vis: vec![ground; n], ground, cap, bot, ice: Vec::new(), bare: false, veil: 1.0 };
            Self::grow_ice(&mut self.rng, &mut s, self.s);
            self.surfaces.push(s);
        }
    }

    /// Окно сдвинули: снег едет с ним, от рывка часть осыпается.
    pub fn move_surface(&mut self, key: isize, x: f32, y: f32) {
        let Some(i) = self.surfaces.iter().position(|s| s.key == key) else { return };
        let (dx, dy) = (x - self.surfaces[i].x, y - self.surfaces[i].y);
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let jolt = (dx.abs() + dy.abs()) / 260.0;
        if jolt > 0.04 {
            let s = std::mem::take(&mut self.surfaces[i]);

            self.crumble(&s, jolt.min(0.5));
            self.surfaces[i] = s;
            for h in &mut self.surfaces[i].h {
                *h *= 1.0 - jolt.min(0.5);
            }
            self.shake_ice(i, jolt * 0.5);
        }
        self.surfaces[i].x = x;
        self.surfaces[i].y = y;
        self.surfaces[i].bot += dy;
        for c in std::iter::once(&mut self.claude).chain(&mut self.pals) {
            if c.key == key && !matches!(c.act, Act::Air | Act::Held) {
                c.x += dx;
                c.tx += dx;
                c.y += dy;
            }
        }
    }

    /// Окна со снегом: ключ и ширина.
    pub fn surface_keys(&self) -> impl Iterator<Item = (isize, f32)> + '_ {
        self.surfaces.iter().filter(|s| !s.ground).map(|s| (s.key, s.w))
    }

    fn crumble(&mut self, s: &Surface, share: f32) {
        for c in 0..s.h.len() {
            if s.vis[c] && s.d(c) > 1.0 && self.rng.f() < 0.35 * share {
                let (x, y) = (s.x + c as f32 * CW, s.y - s.h[c] * self.rng.f());
                let n = self.puffs.len();
                self.puff(x, y, 1, 26.0);
                // Осыпается мягко и успевает долететь, а не гаснет на полпути.
                if let Some(p) = self.puffs.get_mut(n) {
                    p.life += 1.1;
                }
            }
        }
    }

    fn puff(&mut self, x: f32, y: f32, n: usize, power: f32) {
        for _ in 0..n {
            if self.puffs.len() >= 350 {
                return;
            }
            let a = self.rng.f() * 6.28;
            let v = self.rng.range(0.2, 1.0) * power * self.s;
            self.puffs.push(Puff {
                x,
                y,
                vx: a.cos() * v,
                vy: a.sin() * v - power * 0.5 * self.s,
                r: self.rng.range(1.2, 3.4) * self.s,
                life: self.rng.range(0.5, 1.1),
            });
        }
    }

    pub fn clear_snow(&mut self) {
        for s in &mut self.surfaces {
            s.h.fill(0.0);
        }
        self.men.clear();
        self.balls.clear();
        self.claude.head = [0.0; 12];
        for c in &mut self.pals {
            c.head = [0.0; 12];
        }
        self.forts.clear();
    }

    /// Персонаж под курсором: 0 = Клод, 1 = друг.
    pub fn who_at(&self, x: f32, y: f32) -> Option<u8> {
        match self.pick(x, y, false) {
            Pick::Claude(w) => Some(w),
            _ => None,
        }
    }

    fn actor(&mut self, who: u8) -> &mut Claude {
        if (1..=MAX_PALS as u8).contains(&who) { &mut self.pals[who as usize - 1] } else { &mut self.claude }
    }

    fn is_on(&self, who: u8) -> bool {
        if who == 0 { self.claude_on } else { who as usize <= self.cfg.pals }
    }

    /// Все, кто сейчас на экране. Во время шага друга он временно стоит на месте Клода,
    /// поэтому различаем их по номеру, а не по полю.
    fn active(&self) -> impl Iterator<Item = &Claude> + '_ {
        std::iter::once(&self.claude).chain(&self.pals).filter(|c| self.is_on(c.who))
    }

    fn hat_of(&self, c: &Claude) -> u8 {
        self.cfg.hats[c.who as usize % (1 + MAX_PALS)]
    }

    /// Уровень звука компьютера: ищем ровные удары, по ним отличаем музыку от речи.
    pub fn hear(&mut self, peak: f32, dt: f32) {
        self.loud += (peak - self.loud) * (dt * 1.2).min(1.0);
        self.beat = (self.beat - dt * 3.2).max(0.0);
        self.since_beat += dt;
        if peak > 0.04 && peak > self.loud * 1.22 && self.since_beat > 0.26 {
            if self.since_beat < 1.3 {
                self.music += 0.07;
            }
            self.since_beat = 0.0;
            self.beat = 1.0;
            self.beat_n = self.beat_n.wrapping_add(1);
        }
        if self.loud < 0.015 {
            self.music -= dt * 0.5;
        } else if self.since_beat > 1.5 {
            self.music -= dt * 0.12;
        }
        self.music = self.music.clamp(0.0, 1.0);
    }

    pub fn ask_build(&mut self, who: u8) {
        let c = self.actor(who);
        c.asked_build = true;
        c.next_build = 0.0;
        if matches!(c.act, Act::Sleep | Act::Idle | Act::Walk | Act::Dance | Act::Guard) {
            c.act = Act::Idle;
            c.dur = 0.0;
        }
    }

    pub fn ask_shovel(&mut self, who: u8) {
        let c = self.actor(who);
        c.asked_shovel = true;
        c.next_shovel = 0.0;
        c.sweep = 0;
        if matches!(c.act, Act::Sleep | Act::Idle | Act::Walk | Act::Shovel | Act::Dance | Act::Guard) {
            c.act = Act::Idle;
            c.dur = 0.0;
        }
    }

    /// Есть быстрое движение, стоит рисовать чаще.
    pub fn lively(&self) -> bool {
        self.held != Held::Nothing
            || !self.balls.is_empty()
            || !self.puffs.is_empty()
            || !self.flakes.is_empty()
            || !self.sparks.is_empty()
            || !self.shards.is_empty()
            || self.pals.iter().take(self.cfg.pals).any(|c| !matches!(c.act, Act::Idle | Act::Sleep))
            || (self.claude_on && !matches!(self.claude.act, Act::Idle | Act::Sleep))
    }

    pub fn holding(&self) -> bool {
        self.held != Held::Nothing
    }

    // ---------- мышь ----------

    /// Размер клетки, из которых нарисован Клод.
    fn unit(&self) -> f32 {
        4.0 * self.s * self.cfg.size
    }

    fn body(&self, c: &Claude) -> (f32, f32, f32, f32) {
        let u = self.unit();
        (c.x - 8.0 * u, c.y - 10.0 * u, c.x + 8.0 * u, c.y)
    }

    fn stash_pos(&self) -> Option<(f32, f32)> {
        if !self.cfg.stash {
            return None;
        }
        let m = self.mons.iter().find(|m| m.id + 1 == self.cfg.stash_mon).or(self.mons.first())?;
        let x = m.l + (m.r - m.l) * self.cfg.stash_x;
        let g = self.surfaces.iter().find(|s| s.key == m.key())?;
        (!g.bare).then(|| (x, g.foot(x)))
    }

    fn man_centers(&self, m: &Man) -> Option<([(f32, f32, f32); 3], usize)> {
        let s = self.surfaces.iter().find(|s| s.key == m.key)?;
        let x = s.x + m.off;
        if !s.open(x) || s.bare {
            return None;
        }
        let melt = 1.0 - ((m.age - MAN_LIFE) / 60.0).clamp(0.0, 0.9);
        let mut out = [(0.0, 0.0, 0.0); 3];
        let mut y = s.foot(x);
        let mut prev = 0.0;
        for (i, r) in m.parts.iter().enumerate().take(3) {
            let r = r * melt;
            y -= if i == 0 { r * 0.92 } else { (prev + r) * 0.8 };
            out[i] = (x, y, r);
            prev = r;
        }
        Some((out, m.parts.len().min(3)))
    }

    /// `free`: можно ли трогать сугробы и снеговиков (иначе только Клода и запас снежков).
    fn pick(&self, x: f32, y: f32, free: bool) -> Pick {
        for c in self.active() {
            let b = self.body(c);
            if x > b.0 && x < b.2 && y > b.1 && y < b.3 {
                return Pick::Claude(c.who);
            }
        }
        if self.stash > 0 {
            if let Some((sx, sy)) = self.stash_pos() {
                if (x - sx).abs() < 22.0 * self.s && y < sy + 2.0 && y > sy - 24.0 * self.s {
                    return Pick::Stash;
                }
            }
        }
        if free {
            if self.gift_at(x, y) {
                return Pick::Gift;
            }
            for (i, m) in self.men.iter().enumerate() {
                if let Some((c, n)) = self.man_centers(m) {
                    if c[..n].iter().any(|p| (p.0 - x).powi(2) + (p.1 - y).powi(2) < p.2 * p.2) {
                        return Pick::Man(i);
                    }
                }
            }
            for (i, s) in self.surfaces.iter().enumerate() {
                if s.open(x) && s.depth(x) > 3.0 && y > s.top(x) && y < s.y {
                    return Pick::Drift(i);
                }
            }
        }
        Pick::Nothing
    }

    pub fn hover(&self, x: f32, y: f32, free: bool) -> bool {
        self.pick(x, y, free) != Pick::Nothing
    }

    pub fn press(&mut self, x: f32, y: f32, free: bool) -> bool {
        self.moved = 0.0;
        self.grab_t = self.time;
        self.cursor = (x, y);
        self.cvel = (0.0, 0.0);
        match self.pick(x, y, free) {
            Pick::Nothing => return false,
            Pick::Gift => {
                self.gift_click = true;
                return false;
            }
            Pick::Claude(w) => self.held = Held::Claude(w),
            Pick::Stash => {
                self.stash -= 1;
                self.held = Held::Ball(8.0 * self.s);
            }
            Pick::Man(i) => {
                let r = self.men[i].parts.pop().unwrap_or(8.0);
                self.men[i].done = false;
                if self.men[i].parts.is_empty() {
                    self.men.remove(i);
                }
                self.held = Held::Ball(r);
            }
            Pick::Drift(i) => {
                self.surfaces[i].dig(x, 16.0 * self.s, 9.0 * self.s);
                self.puff(x, y, 5, 70.0);
                self.held = Held::Ball(8.0 * self.s);
            }
        }
        true
    }

    pub fn release(&mut self) {
        let (x, y) = self.cursor;
        let (mut vx, mut vy) = self.cvel;
        let speed = (vx * vx + vy * vy).sqrt();
        let max = 2600.0 * self.s;
        if speed > max {
            vx *= max / speed;
            vy *= max / speed;
        }
        let nice = self.cfg.speech.then(|| (self.phrase(fest::PET), 2.2));
        match std::mem::replace(&mut self.held, Held::Nothing) {
            Held::Nothing => {}
            Held::Ball(r) => {
                let gentle = speed < 300.0 * self.s;
                if gentle {
                    vx = 0.0;
                    vy = 0.0;
                } else if self.claude_on && self.claude.key != NO_KEY && self.rng.f() < 0.15 {
                    // Иногда Клод успевает подпрыгнуть.
                    let c = &mut self.claude;
                    if matches!(c.act, Act::Idle | Act::Walk | Act::Happy) && (c.x - x) * vx > 0.0 {
                        c.act = Act::Air;
                        c.vx = 0.0;
                        c.vy = -520.0 * self.s;
                        c.hop = 0.0;
                    }
                }
                self.balls.push(Ball { x, y, vx, vy, r, gentle, fuse: None, by: USER });
            }
            Held::Claude(w) => {
                let c = if (1..=MAX_PALS as u8).contains(&w) { &mut self.pals[w as usize - 1] } else { &mut self.claude };
                c.t = 0.0;
                if self.moved < 8.0 && self.time - self.grab_t < 0.4 {
                    // Просто погладили.
                    c.act = Act::Air;
                    c.vx = 0.0;
                    c.vy = -260.0 * self.s;
                    c.emote = Some((Emote::Heart, 1.8));
                    c.say = nice.or(c.say);
                } else {
                    c.act = Act::Air;
                    c.vx = vx * 0.6;
                    c.vy = vy * 0.6;
                }
                c.hop = 0.0;
            }
        }
    }

    // ---------- шаг симуляции ----------

    pub fn step(&mut self, dt: f32, cursor: (f32, f32)) {
        self.time += dt;
        let d = (cursor.0 - self.cursor.0, cursor.1 - self.cursor.1);
        let k = (dt * 18.0).min(1.0);
        self.cvel.0 += (d.0 / dt - self.cvel.0) * k;
        self.cvel.1 += (d.1 / dt - self.cvel.1) * k;
        self.moved += d.0.abs() + d.1.abs();
        self.cursor = cursor;
        self.mouse_t = if d.0.abs() + d.1.abs() > 1.0 { 0.0 } else { self.mouse_t + dt };

        if d.0.abs() + d.1.abs() > 1.0 || self.pointer == Pointer::Hidden || self.holding() {
            if self.cap_snow > 0.15 {
                self.puff(cursor.0 + 4.0 * self.s, cursor.1, 2 + (self.cap_snow * 8.0) as usize, 80.0);
            }
            self.still = 0.0;
            self.cap_snow = 0.0;
        } else {
            self.still += dt;
            let here = self.mons.iter().any(|m| m.snow && cursor.0 >= m.l && cursor.0 < m.r && cursor.1 >= m.t && cursor.1 <= m.b);
            if self.still > 3.0 && self.falling && self.cfg.cursor_snow && here {
                self.cap_snow = (self.cap_snow + dt / 30.0 * self.density).min(1.0);
            }
        }

        if let Held::Ball(r) = self.held {
            self.roll(r, d.0.abs());
        }
        self.top_up(dt);
        self.step_fest(dt);
        self.step_forts(dt);
        self.step_flakes(dt);
        // Быстрый снежок не должен проскакивать цель между кадрами.
        let n = (dt / 0.006).ceil().max(1.0);
        for _ in 0..n as usize {
            self.step_balls(dt / n);
        }
        for p in &mut self.puffs {
            p.vy += GRAVITY * 0.35 * self.s * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt;
        }
        self.puffs.retain(|p| p.life > 0.0);
        while self.men.len() > self.cfg.max_men {
            self.drop_oldest();
        }
        for m in &mut self.men {
            m.age += dt;
        }
        self.men.retain(|m| m.age < MAN_LIFE + 60.0);
        let ground_snow = self.surfaces.iter().any(|s| s.ground && s.fullness() > 0.12);
        if self.stash < STASH_MAX && (self.falling || ground_snow) {
            self.stash_t += dt;
            if self.stash_t > 2.5 {
                self.stash_t = 0.0;
                self.stash += 1;
            }
        }
        for s in &mut self.surfaces {
            let to = if s.bare { 0.0 } else { 1.0 };
            s.veil += (to - s.veil) * (dt * 4.0).min(1.0);
        }
        self.relax_t += dt;
        if self.relax_t > 0.15 {
            self.relax_t = 0.0;
            for s in &mut self.surfaces {
                s.relax();
            }
        }
        if self.claude_on {
            self.step_claude(dt);
        }
        for k in 0..self.cfg.pals.min(MAX_PALS) {
            // На время шага друг встаёт на место Клода: код у них общий.
            std::mem::swap(&mut self.claude, &mut self.pals[k]);
            self.step_claude(dt);
            std::mem::swap(&mut self.claude, &mut self.pals[k]);
        }
    }

    /// Ком, который ведут по снегу, растёт.
    fn roll(&mut self, r: f32, dist: f32) {
        let (x, y) = self.cursor;
        let near = 16.0 * self.s;
        if dist < 0.5 {
            return;
        }
        if let Some(s) = self
            .surfaces
            .iter_mut()
            .find(|s| s.open(x) && s.depth(x) > 1.5 && y + r > s.top(x) - near && y < s.y + near)
        {
            s.dig(x, r * 0.7, (dist * 0.05).min(3.0));
            self.held = Held::Ball((r + dist * 0.018).min(26.0 * self.s));
        }
    }

    fn step_flakes(&mut self, dt: f32) {
        let gust = 1.0 + 0.35 * (self.time * 0.9).sin();
        let wind = ((self.time * 0.13).sin() * 14.0 + (self.time * 0.041 + 1.0).sin() * 22.0 + self.bliz * self.bliz_dir * 330.0 * gust) * self.s;
        let speed = self.cfg.speed * (1.0 + self.bliz * 0.7);
        let u = self.unit();
        let all = || std::iter::once(&self.claude).chain(&self.pals);
        let bodies: Vec<_> = all().map(|c| self.body(c)).collect();
        let on: Vec<bool> = all().map(|c| self.is_on(c.who) && self.held != Held::Claude(c.who)).collect();
        let wants: Vec<usize> = self.mons.iter().map(|m| self.want(m)).collect();
        let mut have = vec![0usize; self.mons.len()];
        for f in &self.flakes {
            have[f.mon] += 1;
        }
        let mut i = 0;
        while i < self.flakes.len() {
            let f = &mut self.flakes[i];
            f.ph += dt * 1.6;
            f.x += (wind + f.ph.sin() * 16.0 * self.s) * dt;
            let y0 = f.y;
            f.y += f.v * speed * dt;
            let (x, y, r, mon, front) = (f.x, f.y, f.r, f.mon, f.front);
            let m = self.mons[mon];
            if x < m.l {
                f.x += m.r - m.l;
            } else if x >= m.r {
                f.x -= m.r - m.l;
            }
            let mut gone = y > m.b + 8.0;
            if !m.snow {
                // Экран закрыли приложением: снежинки быстро тают в воздухе.
                f.r -= 3.0 * dt;
                gone |= f.r < 0.5;
            }
            for (w, a) in std::iter::once(&mut self.claude).chain(&mut self.pals).enumerate() {
                let b = bodies[w];
                if on[w] && x > b.0 + 2.0 * u && x < b.2 - 2.0 * u {
                    let c = (((x - b.0 - 2.0 * u) / u) as usize).min(11);
                    let top = b.1 - a.head[c] - hats::top(self.cfg.hats[w], c, a.dir) * u;
                    if y0 <= top && y >= top {
                        a.head[c] = (a.head[c] + r * 0.55).min(7.0 * self.s);
                        gone = true;
                    }
                }
            }
            if !gone {
                for s in self.surfaces.iter_mut().filter(|s| s.ground || !(front || s.bare)) {
                    if s.open(x) {
                        let top = s.top(x);
                        if y0 <= top + 1.0 && y >= top {
                            s.add(x, r * 0.5);
                            gone = true;
                            break;
                        }
                    }
                }
            }
            if gone && have[mon] > wants[mon] {
                have[mon] -= 1;
                self.flakes.swap_remove(i);
                continue;
            }
            if gone {
                self.flakes[i] = self.new_flake(mon);
            }
            i += 1;
        }
    }

    fn step_balls(&mut self, dt: f32) {
        let g = GRAVITY * self.s;
        let mut balls = std::mem::take(&mut self.balls);
        balls.retain_mut(|b| {
            let y0 = b.y;
            b.vy += g * dt;
            b.x += b.vx * dt;
            b.y += b.vy * dt;
            if let Some(f) = &mut b.fuse {
                *f -= dt;
                if *f <= 0.0 {
                    self.puff(b.x, b.y, 16, 190.0);
                    return false;
                }
                return true;
            }
            if b.gentle {
                return !self.settle(b, y0);
            }
            if self.fort_stops(b.x, b.y, b.r) {
                return false;
            }
            for w in 0..=MAX_PALS as u8 {
                let c = if w == 0 { &self.claude } else { &self.pals[w as usize - 1] };
                if !self.is_on(w) || self.held == Held::Claude(w) || b.by == w {
                    continue;
                }
                let q = self.body(c);
                let nx = b.x.clamp(q.0 + 8.0, q.2 - 8.0);
                let ny = b.y.clamp(q.1, q.3);
                if (b.x - nx).powi(2) + (b.y - ny).powi(2) < b.r * b.r {
                    self.puff(b.x, b.y, 10 + b.r as usize, 200.0);
                    if w > 0 {
                        std::mem::swap(&mut self.claude, &mut self.pals[w as usize - 1]);
                    }
                    self.hit_claude(b.vx, b.r, b.by);
                    if w > 0 {
                        std::mem::swap(&mut self.claude, &mut self.pals[w as usize - 1]);
                    }
                    return false;
                }
            }
            self.knock_ice(b.x, b.y, b.r);
            for i in 0..self.men.len() {
                let Some((c, n)) = self.man_centers(&self.men[i]) else { continue };
                if let Some(p) = c[..n].iter().find(|p| (p.0 - b.x).powi(2) + (p.1 - b.y).powi(2) < (p.2 + b.r).powi(2)) {
                    let p = *p;
                    self.puff(b.x, b.y, 12, 180.0);
                    self.puff(p.0, c[n - 1].1, 14, 160.0);
                    let m = &mut self.men[i];
                    m.parts.pop();
                    m.done = false;
                    let mine = m.by_claude;
                    if m.parts.is_empty() {
                        self.men.remove(i);
                    }
                    let c = &mut self.claude;
                    if self.claude_on && mine && self.cfg.fights && matches!(c.act, Act::Idle | Act::Walk | Act::Sleep | Act::Happy | Act::Build) {
                        c.emote = Some((Emote::Anger, 1.6));
                        c.act = Act::Throw;
                        c.aim_pal = false;
                        c.sweep = 0;
                        c.t = -0.5;
                    }
                    return false;
                }
            }
            if let Some(i) = self.landing(b.x, y0 + b.r, b.y + b.r) {
                let top = self.surfaces[i].top(b.x);
                self.surfaces[i].add(b.x, b.r * 0.5);
                self.puff(b.x, top - 2.0, 10 + b.r as usize, 150.0);
                return false;
            }
            let m = &self.mons;
            b.y < m.iter().fold(f32::MIN, |a, m| a.max(m.b)) + 60.0
                && b.x > m.iter().fold(f32::MAX, |a, m| a.min(m.l)) - 200.0
                && b.x < m.iter().fold(f32::MIN, |a, m| a.max(m.r)) + 200.0
        });
        balls.append(&mut self.balls);
        self.balls = balls;
    }

    fn landing(&self, x: f32, y0: f32, y1: f32) -> Option<usize> {
        let hit = |s: &Surface| {
            let top = s.top(x);
            s.open(x) && y1 >= top && (y0 <= top + 2.0 || (s.ground && y0 < s.y + 60.0))
        };
        (0..self.surfaces.len())
            .filter(|&i| hit(&self.surfaces[i]))
            .min_by(|&a, &b| self.surfaces[a].top(x).total_cmp(&self.surfaces[b].top(x)))
    }

    /// Аккуратно опущенный ком: ложится на снег или на другой ком.
    fn settle(&mut self, b: &Ball, y0: f32) -> bool {
        for i in 0..self.men.len() {
            let id = self.men[i].id;
            let building = self.active().any(|c| c.act == Act::Build && c.man == id);
            if self.men[i].parts.len() >= 3 || building {
                continue;
            }
            let Some((c, n)) = self.man_centers(&self.men[i]) else { continue };
            let p = c[n - 1];
            if (b.x - p.0).abs() < p.2 + b.r * 0.4 && b.y + b.r > p.1 - p.2 && y0 - b.r < p.1 + p.2 {
                let m = &mut self.men[i];
                m.parts.push(b.r.min(p.2 * 0.95));
                m.age = 0.0;
                m.by_claude = false;
                m.done = m.parts.len() == 3;
                let done = m.done;
                self.puff(b.x, p.1 - p.2, 6, 80.0);
                if done && self.claude_on && matches!(self.claude.act, Act::Idle | Act::Walk | Act::Sleep) {
                    self.cheer();
                }
                return true;
            }
        }
        if let Some(i) = self.landing(b.x, y0 + b.r, b.y + b.r) {
            if self.surfaces[i].bare || self.cfg.max_men == 0 {
                self.puff(b.x, b.y, 10, 90.0);
                return true;
            }
            let (key, off) = (self.surfaces[i].key, b.x - self.surfaces[i].x);
            self.add_man(key, off, vec![b.r], false);
            return true;
        }
        b.y > self.mons.iter().fold(f32::MIN, |a, m| a.max(m.b)) + 60.0
    }

    /// Самый старый снеговик рассыпается.
    fn drop_oldest(&mut self) {
        if let Some((c, n)) = self.man_centers(&self.men[0]) {
            for p in &c[..n] {
                self.puff(p.0, p.1, 6, 110.0);
            }
        }
        self.men.remove(0);
    }

    fn add_man(&mut self, key: isize, off: f32, parts: Vec<f32>, by_claude: bool) -> u32 {
        while self.men.len() >= self.cfg.max_men.max(1) {
            self.drop_oldest();
        }
        let id = self.next_id;
        self.next_id += 1;
        let look = (self.rng.f() * 1000.0) as u32;
        self.men.push(Man { id, key, off, parts, age: 0.0, look, done: false, by_claude });
        id
    }

    // ---------- Клод ----------

    fn cheer(&mut self) {
        let c = &mut self.claude;
        c.act = Act::Happy;
        c.t = 0.0;
        c.dur = 1.8;
        c.emote = Some((Emote::Heart, 1.8));
    }

    fn hit_claude(&mut self, vx: f32, r: f32, by: u8) {
        let fights = self.cfg.fights;
        let ouch = self.cfg.speech.then(|| (self.phrase(fest::HIT), 1.8));
        let roll = self.rng.f();
        let s = self.s;
        let c = &mut self.claude;
        c.hits = if c.since_hit < 6.0 { c.hits + 1 } else { 1 };
        c.since_hit = 0.0;
        c.dir = if vx > 0.0 { -1.0 } else { 1.0 };
        for h in &mut c.head {
            *h = (*h + r * 0.25).min(7.0 * s);
        }
        c.vx = vx.clamp(-500.0 * s, 500.0 * s) * 0.4;
        c.t = 0.0;
        if c.hits >= 5 {
            c.act = Act::Dizzy;
            c.dur = 3.2;
            c.hits = 0;
            c.revenge = false;
            c.emote = Some((Emote::Star, 3.2));
        } else {
            c.act = Act::Hurt;
            c.dur = 0.7;
            c.revenge = fights && if by == USER { c.hits >= 2 || roll < 0.6 } else { roll < 0.55 };
            c.aim_pal = by != USER;
            c.aim_who = by;
            c.say = ouch.or(c.say);
            c.emote = Some((if c.hits >= 3 { Emote::Anger } else { Emote::Bang }, 1.0));
        }
    }

    fn step_claude(&mut self, dt: f32) {
        let s = self.s;
        let mut c = self.claude.clone();
        c.t += dt;
        c.since_hit += dt;
        c.next_build -= dt;
        c.next_decor -= dt;
        c.next_fort -= dt;
        if let Some((_, t)) = &mut c.say {
            *t -= dt;
            if *t <= 0.0 {
                c.say = None;
            }
        }
        c.next_shovel -= dt;
        if !self.falling {
            // Остатки снега надо пустить в дело, поэтому не ждём подолгу.
            c.next_build = c.next_build.min(35.0);
            c.next_shovel = c.next_shovel.min(45.0);
        }
        c.blink -= dt;
        if c.blink < -0.12 {
            c.blink = self.rng.range(1.5, 5.0);
        }
        if let Some((_, t)) = &mut c.emote {
            *t -= dt;
            if *t <= 0.0 {
                c.emote = None;
            }
        }

        if self.held == Held::Claude(c.who) {
            c.act = Act::Held;
            c.key = NO_KEY;
            c.x = self.cursor.0;
            c.y = self.cursor.1 + 20.0 * s;
            self.claude = c;
            return;
        }

        if c.act == Act::Air {
            let y0 = c.y;
            c.vy += GRAVITY * s * dt;
            c.x += c.vx * dt;
            c.y += c.vy * dt;
            c.hop -= dt;
            // Не вылетаем за края экранов.
            let l = self.mons.iter().fold(f32::MAX, |a, m| a.min(m.l)) + 30.0 * s;
            let r = self.mons.iter().fold(f32::MIN, |a, m| a.max(m.r)) - 30.0 * s;
            if c.x < l || c.x > r {
                c.x = c.x.clamp(l, r);
                c.vx *= -0.4;
            }
            if c.vy > 0.0 && c.hop <= 0.0 {
                if let Some(i) = self.landing(c.x, y0, c.y) {
                    let hard = c.vy > 1150.0 * s;
                    c.key = self.surfaces[i].key;
                    c.y = self.surfaces[i].stand(c.x);
                    c.vx = 0.0;
                    c.t = 0.0;
                    c.dur = if hard { 1.6 } else { 0.8 };
                    c.act = if hard { Act::Dizzy } else { Act::Idle };
                    if hard {
                        c.emote = Some((Emote::Star, 1.6));
                    }
                    self.surfaces[i].dig(c.x, 26.0 * s, 3.0);
                    self.puff(c.x, c.y, if hard { 18 } else { 7 }, 110.0);
                } else if c.y > self.mons.iter().fold(f32::MIN, |a, m| a.max(m.b)) + 200.0 {
                    // Провалился мимо всего: возвращаем сверху основного экрана.
                    let m = self.mons[0];
                    c.x = m.l + (m.r - m.l) * 0.5;
                    c.y = m.t;
                    c.vx = 0.0;
                    c.vy = 0.0;
                }
            }
            self.claude = c;
            return;
        }

        let Some(i) = self.surfaces.iter().position(|f| f.key == c.key && f.open(c.x)) else {
            c.act = Act::Air;
            c.key = NO_KEY;
            c.vx = 0.0;
            c.vy = 0.0;
            c.hop = 0.0;
            self.claude = c;
            return;
        };
        let (lo, hi) = self.surfaces[i].span(c.x);
        let (lo, hi) = (lo + 28.0 * s, hi - 28.0 * s);
        c.y = self.surfaces[i].stand(c.x);

        match c.act {
            Act::Idle => {
                if c.t > c.dur {
                    self.decide(&mut c, i, lo, hi);
                }
            }
            Act::Walk => {
                let d = c.tx - c.x;
                c.dir = d.signum();
                let v = if c.sweep > 0 { 110.0 } else { 46.0 } * s * dt;
                c.step += dt * 9.0;
                self.surfaces[i].dig(c.x, 12.0, 2.0 * dt);
                if d.abs() <= v || c.x + c.dir * v < lo.min(c.x) || c.x + c.dir * v > hi.max(c.x) {
                    c.act = Act::Idle;
                    c.t = 0.0;
                    c.dur = if c.sweep > 0 { 0.2 } else { self.rng.range(0.8, 4.0) };
                } else {
                    c.x += c.dir * v;
                }
            }
            Act::Build => {
                if !self.falling {
                    self.surfaces[i].dig(c.x + c.dir * 26.0 * s, 80.0 * s, 1.1 * s * dt);
                }
                if self.surfaces[i].bare || self.mon_at(c.x, c.y).is_some_and(|m| m.full) {
                    c.act = Act::Idle;
                    c.t = 0.0;
                } else {
                    self.build(&mut c, dt);
                }
            }
            Act::Shovel => {
                let leave = if self.falling { 1.5 } else { 0.0 };
                let v = 85.0 * s * dt;
                c.step += dt * 11.0;
                if c.t < 0.7 {
                    // Достал лопату: сперва убирает у самого края, за спиной.
                    c.dir = -c.sweep_dir;
                    c.load += self.surfaces[i].scrape(c.x + c.dir * 16.0 * s, 52.0 * s, leave);
                } else {
                    c.dir = c.sweep_dir;
                    c.x += c.dir * v;
                }
                let blade = c.x + c.dir * 36.0 * s;
                c.load += self.surfaces[i].scrape(blade, 16.0 * s, leave);
                if c.load > 45.0 * s {
                    // Полная лопата: отбрасываем снег вперёд.
                    c.load = 0.0;
                    for _ in 0..4 {
                        self.puff(blade, c.y - 12.0 * s, 1, 60.0);
                        if let Some(p) = self.puffs.last_mut() {
                            p.vx += c.dir * 130.0 * s;
                            p.vy -= 130.0 * s;
                        }
                    }
                }
                if c.t >= 0.7 && (c.x + c.dir * v <= lo || c.x + c.dir * v >= hi) {
                    c.sweep = 0;
                    c.next_shovel = 60.0;
                    self.talk(&mut c, fest::SWEPT);
                    c.act = Act::Happy;
                    c.t = 0.0;
                    c.dur = 1.6;
                    c.emote = Some((Emote::Note, 1.6));
                }
            }
            Act::Hurt | Act::Dizzy => {
                c.vx *= 1.0 - (dt * 6.0).min(1.0);
                let nx = c.x + c.vx * dt;
                if nx > lo && nx < hi {
                    c.x = nx;
                }
                if c.t > c.dur {
                    c.t = 0.0;
                    if c.act == Act::Hurt && c.revenge {
                        c.act = Act::Throw;
                    } else if c.act == Act::Hurt {
                        c.act = Act::Happy;
                        c.dur = 1.3;
                        c.emote = Some((Emote::Note, 1.3));
                    } else {
                        c.act = Act::Shake;
                    }
                }
            }
            Act::Throw => {
                let pal = self.active().find(|o| c.aim_pal && o.who == c.aim_who && o.who != c.who).map(|o| (o.x, o.y - 5.0 * self.unit()));
                let aim = pal.unwrap_or(self.cursor);
                c.dir = if aim.0 > c.x { 1.0 } else { -1.0 };
                if c.t > 0.45 {
                    let (x, y) = (c.x + c.dir * 26.0 * s, c.y - 34.0 * s);
                    self.throw_at(x, y, aim, if pal.is_some() { 700.0 } else { 1100.0 }, c.who, pal.is_none());
                    c.aim_pal = false;
                    c.act = Act::Happy;
                    c.t = 0.0;
                    c.dur = 1.0;
                }
            }
            Act::Shake => {
                if c.t < 0.7 && c.head.iter().sum::<f32>() > 1.0 {
                    let k = (self.rng.f() * 11.9) as usize;
                    c.head[k] = 0.0;
                    self.puff(c.x + (k as f32 - 6.0) * 4.0 * s, c.y - 40.0 * s, 1, 150.0);
                }
                if c.t > 0.7 {
                    c.head = [0.0; 12];
                    c.act = Act::Idle;
                    c.t = 0.0;
                    c.dur = 1.0;
                }
            }
            Act::Sleep => {
                if c.emote.is_none() {
                    c.emote = Some((Emote::Zzz, 2.5));
                }
                if c.t > c.dur {
                    c.act = Act::Shake;
                    c.t = 0.0;
                    c.emote = None;
                }
            }
            Act::Happy => {
                if c.t > c.dur {
                    c.act = Act::Idle;
                    c.t = 0.0;
                    c.dur = self.rng.range(1.0, 3.0);
                }
            }
            Act::Fort | Act::Guard => self.step_fort_act(&mut c, i, lo, hi, dt),
            Act::Sled | Act::Skate | Act::Board | Act::Tube | Act::Wave | Act::Decorate | Act::Dance => self.step_fun(&mut c, i, lo, hi, dt),
            Act::Air | Act::Held => {
                c.act = Act::Air;
            }
        }
        self.claude = c;
    }

    fn decide(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32) {
        let s = self.s;
        c.t = 0.0;
        if c.head.iter().sum::<f32>() > 45.0 * s {
            c.act = Act::Shake;
            return;
        }
        if c.next_build <= 0.0 && !self.falling && !c.asked_build && self.surfaces[i].snow_near(c.x, 90.0 * s) < 300.0 * s {
            // Лепить не из чего.
            c.next_build = 12.0;
        }
        if self.surfaces[i].bare {
            // Здесь снега нет: ни лепить, ни чистить нечего.
            if c.asked_build || c.asked_shovel {
                self.talk(c, fest::NOTHING);
            }
            c.asked_build = false;
            c.asked_shovel = false;
            c.sweep = 0;
            c.next_build = c.next_build.max(5.0);
        } else if self.cfg.max_men == 0 || self.mon_at(c.x, c.y).is_some_and(|m| m.full) {
            // Поверх развёрнутых приложений снеговиков не лепим, даже если снег лежит.
            if c.asked_build {
                self.talk(c, fest::CANT);
            }
            c.asked_build = false;
            c.next_build = c.next_build.max(5.0);
        }
        // Начатую уборку доводим до конца, снеговик подождёт.
        let sweeping = c.sweep > 0 && c.sweep_key == self.surfaces[i].key;
        if c.next_build <= 0.0 && !c.asked_shovel && !sweeping && (self.cfg.build || c.asked_build) {
            let Some((lo, hi)) = self.reach_zone(c, i, lo, hi) else { return };
            let gap = (22.0 * self.cfg.size + 30.0) * s;
            let side = if c.x + gap < hi { 1.0 } else { -1.0 };
            let mx = c.x + side * gap;
            let key = self.surfaces[i].key;
            let x0 = self.surfaces[i].x;
            let busy = self.men.iter().any(|m| m.key == key && (x0 + m.off - mx).abs() < 46.0 * s);
            if mx > lo && mx < hi && !busy {
                c.dir = side;
                c.man = self.add_man(key, mx - x0, vec![3.0 * s], true);
                c.phase = 0;
                c.asked_build = false;
                c.act = Act::Build;
                return;
            }
            if hi - lo < 260.0 * s && !self.surfaces[i].ground && self.cfg.build_where == 0 {
                self.hop(c, Some(NO_KEY));
                return;
            }
            // Места рядом нет: отходим и пробуем снова.
            c.tx = self.rng.range(lo, hi);
            c.act = Act::Walk;
            return;
        }
        if self.shovel_work(c, i, lo, hi) || self.fort_work(c, i, lo, hi) || self.play(c, i, lo, hi) {
            return;
        }
        let r = self.rng.f();
        if r < 0.5 && hi - lo > 20.0 {
            c.tx = (c.x + self.rng.range(-320.0, 320.0) * s).clamp(lo, hi);
            c.act = Act::Walk;
        } else if r < 0.62 {
            c.act = Act::Happy;
            c.dur = 1.2;
            c.emote = Some((Emote::Note, 1.2));
        } else if r < 0.74 {
            self.hop(c, None);
        } else if r < 0.8 && c.since_hit > 60.0 {
            c.act = Act::Sleep;
            c.dur = self.rng.range(10.0, 25.0);
        } else {
            c.act = Act::Idle;
            c.dur = self.rng.range(1.5, 5.0);
        }
    }

    /// Если внизу намело, берёмся за лопату (или идём туда, где намело).
    fn shovel_work(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32) -> bool {
        let s = self.s;
        let here = self.surfaces[i].key;
        if c.sweep == 0 || c.sweep_key != here {
            c.sweep = 0;
            if c.next_shovel > 0.0 || !(self.cfg.shovel || c.asked_shovel) {
                return false;
            }
            // По просьбе чистим именно там, где стоим.
            let asked = std::mem::take(&mut c.asked_shovel);
            let need = if !self.falling { 0.1 } else { 0.75 };
            let falling = self.falling;
            let Some(g) = self
                .surfaces
                .iter()
                .filter(|g| if asked { g.key == here } else { (g.ground || (!falling && g.key == here)) && g.fullness() > need })
                .max_by(|a, b| a.fullness().total_cmp(&b.fullness()))
            else {
                return false;
            };
            if g.key != here {
                let (key, l, r) = (g.key, g.x, g.x + g.w);
                let away = (l - c.x).max(c.x - r).max(0.0);
                if self.surfaces[i].ground && away > 300.0 * s && hi - lo > 20.0 {
                    let edge = if l > c.x { hi } else { lo };
                    if (edge - c.x).abs() > 10.0 {
                        c.tx = edge;
                        c.act = Act::Walk;
                        return true;
                    }
                }
                // С окна сначала спускаемся на любую землю поблизости.
                self.hop(c, Some(if self.surfaces[i].ground { key } else { NO_KEY }));
                if c.act != Act::Air {
                    c.next_shovel = 60.0;
                }
                return true;
            }
            c.sweep = 2;
            c.sweep_key = here;
        }
        if c.sweep == 2 {
            // Сначала к ближнему краю, лопату достаёт уже там.
            let left = c.x - lo < hi - c.x;
            c.tx = if left { lo } else { hi };
            c.sweep_dir = if left { 1.0 } else { -1.0 };
            if (c.tx - c.x).abs() > 4.0 * s {
                c.act = Act::Walk;
                return true;
            }
            c.sweep = 1;
        }
        c.load = 0.0;
        c.act = Act::Shovel;
        true
    }
    /// Прыжок: `None` на любую поверхность, `Some(NO_KEY)` на любую землю, `Some(key)` на указанную.
    fn hop(&mut self, c: &mut Claude, to: Option<isize>) {
        let s = self.s;
        let mut best: Vec<(f32, f32)> = Vec::new();
        for f in &self.surfaces {
            if f.key == c.key || to.is_some_and(|k| !f.ground || (k != NO_KEY && k != f.key)) {
                continue;
            }
            let x = (c.x + (self.rng.f() - 0.5) * 700.0 * s).clamp(f.x + 40.0, f.x + (f.w - 40.0).max(41.0));
            let (a, b) = f.span(x);
            let y = f.top(x);
            if b - a > 90.0 * s && (x - c.x).abs() < 800.0 * s && c.y - y < 900.0 * s {
                best.push((x.clamp(a + 35.0 * s, b - 35.0 * s), y));
            }
        }
        if best.is_empty() {
            c.act = Act::Idle;
            c.dur = 1.5;
            return;
        }
        let (tx, ty) = best[(self.rng.f() * best.len() as f32) as usize % best.len()];
        let g = GRAVITY * s;
        let rise = (c.y - ty).max(0.0) + 70.0 * s;
        let fall = rise - (c.y - ty);
        let t = (2.0 * rise / g).sqrt() + (2.0 * fall / g).sqrt();
        c.vy = -(2.0 * g * rise).sqrt();
        c.vx = (tx - c.x) / t;
        c.hop = t * 0.85;
        c.dir = if c.vx >= 0.0 { 1.0 } else { -1.0 };
        c.act = Act::Air;
        c.key = NO_KEY;
    }

    fn build(&mut self, c: &mut Claude, dt: f32) {
        const STAGE: f32 = 2.6;
        let sizes = [17.0, 12.5, 9.5].map(|r| r * self.s);
        let Some(m) = self.men.iter_mut().find(|m| m.id == c.man && m.parts.len() == c.phase + 1) else {
            c.act = Act::Idle;
            c.t = 0.0;
            c.dur = 1.0;
            c.emote = Some((Emote::Anger, 1.4));
            c.next_build = self.rng.range(20.0, 60.0);
            return;
        };
        let p = (c.t / STAGE).min(1.0);
        let r0 = 3.0 * self.s;
        m.parts[c.phase] = r0 + (sizes[c.phase] - r0) * p;
        c.step += dt * 7.5;
        if c.t >= STAGE {
            c.t = 0.0;
            c.phase += 1;
            if c.phase < 3 {
                m.parts.push(r0);
            } else {
                m.done = true;
                c.act = Act::Happy;
                c.dur = 2.2;
                c.emote = Some((Emote::Heart, 2.2));
                c.next_build = self.rng.range(120.0, 300.0);
                self.talk(c, fest::BUILT);
            }
        }
    }

    // ---------- отрисовка ----------

    pub fn draw(&self, cv: &mut Canvas) {
        for s in self.surfaces.iter().filter(|s| !s.ground) {
            draw_drift(cv, s);
        }
        self.draw_window_fest(cv);
        for m in &self.men {
            if let Some((c, n)) = self.man_centers(m) {
                self.draw_man(cv, m, &c[..n]);
            }
        }
        if let Some((x, y)) = self.stash_pos() {
            let r = 7.0 * self.s;
            for (i, (dx, dy)) in [(-r, -r), (r, -r), (0.0, -r * 2.6)].iter().enumerate() {
                if (i as u32) < self.stash {
                    cv.ball(x + dx, y + dy + 3.0, r, 1.0);
                }
            }
        }
        for c in self.pals.iter().take(self.cfg.pals).rev() {
            self.draw_claude(cv, c);
        }
        if self.claude_on {
            self.draw_claude(cv, &self.claude);
        }
        self.draw_forts(cv);
        for s in self.surfaces.iter().filter(|s| s.ground) {
            draw_drift(cv, s);
        }
        for b in &self.balls {
            cv.ball(b.x, b.y, b.r, 1.0);
        }
        if let Held::Ball(r) = self.held {
            cv.ball(self.cursor.0, self.cursor.1, r, 1.0);
        }
        for p in &self.puffs {
            cv.flake(p.x, p.y, p.r, (p.life * 2.5).min(1.0));
        }
        for f in self.flakes.iter().filter(|f| !self.muted(f.x, f.y)) {
            cv.flake(f.x, f.y, f.r, 0.92);
        }
        self.draw_sky(cv);
        self.draw_pointer_snow(cv);
    }

    /// Шапочка снега на верхней кромке курсора (сам курсор Windows рисует поверх нас).
    fn draw_pointer_snow(&self, cv: &mut Canvas) {
        if self.cap_snow < 0.05 {
            return;
        }
        let s = self.s;
        let (x, y) = self.cursor;
        // Начало кромки, её длина и наклон.
        let (x0, y0, n, slope) = match self.pointer {
            Pointer::Hidden => return,
            Pointer::Arrow => (x - 1.0, y - 1.0, 13, 1.0),
            Pointer::Beam => (x - 5.0 * s, y - 8.0 * s, 10, 0.0),
            Pointer::Other => (x - 5.0 * s, y, 10, 0.0),
        };
        for i in 0..n {
            let k = (i as f32 + 0.5) / n as f32;
            let h = (k * std::f32::consts::PI).sin().sqrt() * 5.5 * s * self.cap_snow;
            let (px, py) = (x0 + i as f32 * s, y0 + i as f32 * s * slope);
            cv.rect(px, py - h - 1.0, s, 1.0, crate::draw::SNOW_EDGE, 0.5);
            cv.rect(px, py - h, s, h + 1.0, SNOW, 1.0);
        }
    }

    fn draw_man(&self, cv: &mut Canvas, m: &Man, c: &[(f32, f32, f32)]) {
        const WOOD: Rgb = (101, 67, 46);
        const COAL: Rgb = (38, 38, 46);
        if m.done && c.len() == 3 {
            let (x, y, r) = c[1];
            let w = (r * 0.18).max(1.5);
            for d in [-1.0f32, 1.0] {
                let e = (x + d * r * 2.1, y - r * 0.8);
                cv.line((x + d * r * 0.8, y - r * 0.1), e, w, WOOD);
                cv.line((x + d * r * 1.7, y - r * 0.52), (x + d * r * 1.75, y - r * 1.05), w * 0.8, WOOD);
            }
        }
        for &(x, y, r) in c {
            cv.ball(x, y, r, 1.0);
        }
        if !(m.done && c.len() == 3) {
            return;
        }
        let (bx, by, br) = c[1];
        for d in [-0.25, 0.3] {
            cv.line((bx, by + br * d), (bx, by + br * d + 0.1), br * 0.24, COAL);
        }
        let (x, y, r) = c[2];
        let scarf: Rgb = [(204, 62, 62), (52, 120, 190), (62, 150, 96), (217, 119, 87)][(m.look % 4) as usize];
        let sy = y + r * 0.88;
        cv.line((x - r * 0.75, sy), (x + r * 0.75, sy), r * 0.42, scarf);
        cv.line((x + r * 0.5, sy), (x + r * 0.62, sy + r * 0.95), r * 0.38, scarf);
        for d in [-0.36, 0.36] {
            cv.line((x + r * d, y - r * 0.2), (x + r * d, y - r * 0.12), r * 0.24, COAL);
        }
        let n = if m.look % 2 == 0 { 1.0 } else { -1.0 };
        cv.line((x, y + r * 0.16), (x + n * r * 0.55, y + r * 0.24), r * 0.3, (240, 138, 48));
        cv.line((x + n * r * 0.55, y + r * 0.24), (x + n * r * 0.95, y + r * 0.3), r * 0.14, (240, 138, 48));
        if m.look % 3 == 0 {
            // Ведро.
            cv.line((x - r * 0.55, y - r * 0.8), (x + r * 0.55, y - r * 0.8), r * 0.3, (96, 124, 158));
            cv.line((x - r * 0.4, y - r * 1.2), (x + r * 0.4, y - r * 1.2), r * 0.7, (120, 150, 186));
        } else {
            // Цилиндр.
            cv.rect(x - r * 0.62, y - r * 1.75, r * 1.24, r * 1.0, COAL, 1.0);
            cv.rect(x - r * 0.62, y - r * 1.05, r * 1.24, r * 0.26, scarf, 1.0);
            cv.rect(x - r * 1.05, y - r * 0.84, r * 2.1, r * 0.22, COAL, 1.0);
        }
    }

    /// Куда смотрят глаза: -1..1. За мышкой следит, только когда свободен и мышь двигают.
    fn look(&self, c: &Claude) -> f32 {
        match c.act {
            Act::Idle if self.mouse_t < 1.5 => ((self.cursor.0 - c.x) / (120.0 * self.s)).clamp(-1.0, 1.0).round(),
            Act::Guard => (self.cursor.0 - c.x).signum(),
            Act::Idle | Act::Air | Act::Held | Act::Wave | Act::Dance => 0.0,
            _ => c.dir,
        }
    }

    fn draw_claude(&self, cv: &mut Canvas, c: &Claude) {
        let pal = c.who > 0;
        let color = self.cfg.pal_colors[(c.who as usize).saturating_sub(1) % MAX_PALS];
        let kind = self.hat_of(c);
        #[allow(non_snake_case)]
        let (BODY, DARK): (Rgb, Rgb) = if pal { (color, crate::draw::mix(color, (20, 20, 40), 0.25)) } else { ((217, 119, 87), (184, 92, 64)) };
        const EYE: Rgb = (38, 24, 20);
        let u = self.unit();
        let p = u / 2.0;
        let t = c.t.max(0.0);
        let (mut x, mut y) = (c.x, c.y);
        // Высота тела в клетках и подъём ног.
        let mut tall = 8.0;
        let mut arms = [0.0f32, 0.0];
        let mut legs = [0.0f32; 4];
        // Взмах ножек вперёд-назад в клетках.
        let mut swing = [0.0f32; 4];
        let stride = |k: f32, legs: &mut [f32; 4], swing: &mut [f32; 4]| {
            for i in 0..4 {
                let ph = k + i as f32 * 1.57;
                legs[i] = if ph.sin() > 0.1 { 1.0 } else { 0.0 };
                swing[i] = ph.cos() * 0.8 * c.dir;
            }
        };
        match c.act {
            Act::Idle => {
                tall += if (self.time * 2.2).sin() > 0.6 { -0.5 } else { 0.0 };
                // Время от времени притоптывает.
                let k = (self.time * 0.23 + c.who as f32 * 0.5).fract();
                if k < 0.3 {
                    let n = if k < 0.15 { 0 } else { 3 };
                    legs[n] = if (self.time * 11.0).sin() > 0.0 { 1.0 } else { 0.0 };
                }
            }
            Act::Sled => {
                y -= 2.8 * u;
                arms = [3.0, 3.0];
            }
            Act::Board => {
                y -= (0.9 + fest::board_lift(t)) * u;
                arms = if fest::board_lift(t) > 0.5 { [4.5, 4.5] } else { [2.0 + (t * 5.0).sin(), 2.0 - (t * 5.0).sin()] };
            }
            Act::Tube => {
                y -= 2.2 * u;
                arms = [3.5 + (t * 9.0).sin(), 3.5 - (t * 9.0).sin()];
            }
            Act::Skate => {
                y -= 0.6 * u;
                for (i, l) in swing.iter_mut().enumerate() {
                    *l = (c.step * 1.6 + i as f32 * 3.14).sin() * 1.1;
                }
                arms = if c.t % 4.0 > 3.2 { [4.0, 4.0] } else { [1.5 + c.step.sin(), 1.5 - c.step.sin()] };
            }
            Act::Fort => {
                let k = (c.step * 1.3).sin();
                x += k * u * 0.5;
                let near = if c.dir > 0.0 { 1 } else { 0 };
                arms[near] = 2.0 + k * 1.6;
                stride(c.step, &mut legs, &mut swing);
            }
            Act::Guard => {
                // Прячется за стеной, потом выглядывает.
                let up = c.t % 3.4 > 2.4;
                tall = if up { 8.0 } else { 5.0 };
                arms = if up { [3.0, 3.0] } else { [0.5, 0.5] };
                if c.t == 0.0 {
                    tall = 8.0;
                    stride(c.step, &mut legs, &mut swing);
                }
            }
            Act::Dance => {
                let side = if self.beat_n % 2 == 0 { 1.0 } else { -1.0 };
                x += side * u * 0.9;
                y -= (self.beat * u * 1.7).round();
                tall += -0.6 * (1.0 - self.beat);
                arms = if side > 0.0 { [1.0, 4.4] } else { [4.4, 1.0] };
                swing = [0.5 * side, -0.5 * side, 0.5 * side, -0.5 * side];
                legs[if side > 0.0 { 0 } else { 3 }] = if self.beat > 0.3 { 1.0 } else { 0.0 };
            }
            Act::Wave => {
                arms = [0.0, 4.5 + (t * 14.0).sin()];
                legs[0] = if (t * 9.0).sin() > 0.0 { 1.0 } else { 0.0 };
            }
            Act::Decorate => {
                let near = if c.dir > 0.0 { 1 } else { 0 };
                arms[near] = 3.5 + (t * 8.0).sin();
                y -= ((t * 5.0).sin().max(0.0) * u).round();
                legs[near * 3] = 1.0;
            }
            Act::Walk => {
                stride(c.step, &mut legs, &mut swing);
                y -= (c.step.sin().abs() * p).round();
            }
            Act::Build => {
                x += (t * 7.0).sin() * u * 0.8;
                let k = (t * 9.0).sin();
                let near = if c.dir > 0.0 { 1 } else { 0 };
                arms[near] = 1.5 + k;
                arms[1 - near] = -0.5;
                stride(t * 9.0, &mut legs, &mut swing);
            }
            Act::Shovel => {
                stride(c.step, &mut legs, &mut swing);
                arms[if c.dir > 0.0 { 1 } else { 0 }] = 0.5;
            }
            Act::Hurt => {
                x += (t * 60.0).sin() * u * 0.6 * (1.0 - t).max(0.0);
                tall = 7.0;
                arms = [2.0, 2.0];
            }
            Act::Dizzy => x += (t * 7.0).sin() * u,
            Act::Throw => {
                let near = if c.dir > 0.0 { 1 } else { 0 };
                arms[near] = if t < 0.36 { 4.0 } else { -1.0 };
            }
            Act::Shake => x += (t * 45.0).sin() * u * 0.7,
            Act::Sleep => tall = if (t * 1.6).sin() > 0.0 { 6.0 } else { 6.5 },
            Act::Happy => {
                y -= ((t * 9.0).sin().abs() * u * 1.6).round();
                swing = [-0.6, 0.6, -0.6, 0.6].map(|k: f32| k * (t * 18.0).sin());
                arms = [3.0, 3.0];
            }
            Act::Air | Act::Held => {
                arms = [3.0, 3.0];
                let k = if c.act == Act::Held { (self.time * 12.0).sin() } else { 0.0 };
                legs = [k * 0.5, -k * 0.5, k * 0.5, -k * 0.5];
            }
        }
        // Вся фигура стоит на целых пикселях, чтобы клетки не меняли размер на ходу.
        let (x, y) = (x.round(), y.round());
        let lift = if c.act == Act::Board { fest::board_lift(t) } else { 0.0 };
        self.draw_ride(cv, c.act, c.x.round(), (c.y - lift * u).round(), u, c.dir);
        let leg_h = if matches!(c.act, Act::Sleep | Act::Sled | Act::Tube) { 0.5 } else { 2.0 };
        let top = y - (leg_h + tall) * u;
        let left = x - 6.0 * u;
        for (i, lx) in [1.0, 3.0, 8.0, 10.0].iter().enumerate() {
            cv.rect(left + (lx + swing[i]) * u, y - leg_h * u, u, (leg_h - legs[i]).max(0.4) * u, DARK, 1.0);
        }
        for (i, a) in arms.iter().enumerate() {
            let ax = if i == 0 { left - 2.0 * u } else { left + 12.0 * u };
            cv.rect(ax, top + (4.0 - a) * u, 2.0 * u, 2.0 * u, BODY, 1.0);
        }
        cv.rect(left, top, 12.0 * u, tall * u, BODY, 1.0);
        cv.rect(left, top + (tall - 1.0) * u, 12.0 * u, u, DARK, 0.45);

        if c.act == Act::Shovel {
            let lift = (c.step * 0.45).sin().max(0.0) * 2.0 * u;
            let hand = (x + c.dir * 7.5 * u, top + 4.0 * u);
            let tip = (x + c.dir * 10.5 * u, y - u - lift);
            cv.line((hand.0 - c.dir * u, hand.1 - 2.0 * u), tip, u * 0.7, (139, 94, 60));
            // Ковш и снег на нём.
            cv.line((tip.0 - c.dir * 0.5 * u, tip.1 - 1.5 * u), (tip.0, tip.1 + 0.5 * u), u, (86, 104, 128));
            cv.line((tip.0, tip.1 + 0.5 * u), (tip.0 + c.dir * 3.0 * u, tip.1 + 0.5 * u), u, (112, 132, 158));
            cv.ball(tip.0 + c.dir * 1.4 * u, tip.1 - 0.8 * u, 1.5 * u, 1.0);
        }

        // Глаза следят за курсором.
        let look = self.look(c) * p;
        let ey = top + 2.5 * u;
        for ex in [left + 3.0 * u, left + 8.0 * u] {
            match c.act {
                Act::Sleep => cv.rect(ex - p, ey + u, 2.0 * u, p, EYE, 1.0),
                Act::Happy => cv.glyph(&[" # ", "# #"], ex - p * 0.5, ey, p, EYE),
                Act::Hurt => {
                    let g: &[&str] = if ex < x { &["#  ", " ##", "#  "] } else { &["  #", "## ", "  #"] };
                    cv.glyph(g, ex - p * 0.5, ey, p, EYE);
                }
                Act::Dizzy => cv.glyph(&["# #", " # ", "# #"], ex - p * 0.5, ey, p, EYE),
                _ if c.blink < 0.0 => cv.rect(ex + look, ey + u, u, p, EYE, 1.0),
                _ => cv.rect(ex + look, ey, u, 2.0 * u, EYE, 1.0),
            }
        }
        if matches!(c.act, Act::Held | Act::Hurt) {
            cv.rect(x - p, ey + 2.8 * u, u, u, EYE, 1.0);
        }
        let sway = if matches!(c.act, Act::Idle | Act::Sleep) { 0.0 } else { (self.time * 8.0).sin() * p * 0.6 };
        hats::draw(cv, kind, c.dir, left, top, u, sway, BODY, pal);
        // Снег на голове и на колпаке.
        for i in 0..12usize {
            // Сглаживаем соседние столбики, чтобы снег лежал ровной шапкой.
            let (a, b) = (c.head[i.saturating_sub(1)], c.head[(i + 1).min(11)]);
            let h = (a + 2.0 * c.head[i] + b) / 4.0;
            if h > 0.6 {
                let y = top - hats::top(kind, i, c.dir) * u;
                cv.rect(left + i as f32 * u, y - h, u, h + 0.5 * p, SNOW, 1.0);
            }
        }
        if self.draw_say(cv, c, x, top - hats::room(kind) * u) {
            return;
        }
        if let Some((e, left_t)) = c.emote {
            let (rows, col): (&[&str], Rgb) = match e {
                Emote::Bang => (&["##", "##", "##", "  ", "##"], (217, 80, 60)),
                Emote::Heart => (&[" # # ", "#####", "#####", " ### ", "  #  "], (226, 72, 96)),
                Emote::Anger => (&["# # #", " # # ", "#   #", " # # ", "# # #"], (208, 52, 44)),
                Emote::Star => (&["  #  ", " ### ", "#####", " ### ", " # # "], (236, 176, 40)),
                Emote::Zzz => (&["#### ", "  #  ", " #   ", "#### "], (92, 122, 176)),
                Emote::Note => (&["  ## ", "  # #", "  #  ", "###  ", "###  "], (86, 120, 190)),
            };
            let w = rows[0].len() as f32 * p;
            let h = rows.len() as f32 * p;
            let bx = x - w / 2.0 + if e == Emote::Star { (self.time * 5.0).sin() * 5.0 * u } else { 0.0 };
            let by = top - h - (3.0 + hats::room(kind)) * u - (left_t * 4.0).sin().abs() * p;
            cv.rect(bx - 2.0 * p, by - p, w + 4.0 * p, h + 2.0 * p, SNOW, 0.95);
            cv.rect(bx - p, by - 2.0 * p, w + 2.0 * p, h + 4.0 * p, SNOW, 0.95);
            cv.glyph(rows, bx, by, p, col);
        }
    }
}

fn draw_drift(cv: &mut Canvas, s: &Surface) {
    let mut run: Option<(f32, f32)> = None;
    for c in 0..s.h.len() {
        if !s.vis[c] || s.d(c) < 0.4 {
            if let Some((a, hm)) = run.take() {
                cv.mark(a, s.y - hm - 3.0, s.x + c as f32 * CW, s.y);
            }
            continue;
        }
        let at = |i: usize| if s.vis[i] { s.d(i) } else { s.d(c) };
        let x0 = s.x + c as f32 * CW;
        let (l, r) = (at(c.saturating_sub(1)), at((c + 1).min(s.h.len() - 1)));
        let mut hm = s.d(c);
        for k in 0..CW as i32 {
            let f = (k as f32 + 0.5) / CW - 0.5;
            let h = if f < 0.0 { s.d(c) + (l - s.d(c)) * -f } else { s.d(c) + (r - s.d(c)) * f };
            hm = hm.max(h);
            cv.drift_column(x0 as i32 + k, s.y - h, s.y);
        }
        let e = run.get_or_insert((x0, hm));
        e.1 = e.1.max(hm);
    }
    if let Some((a, hm)) = run {
        cv.mark(a, s.y - hm - 3.0, s.x + s.h.len() as f32 * CW, s.y);
    }
}

/// Портрет для значка в трее и настроек. `color`: цвет друга, без него рисуется Клод.
pub fn portrait(size: i32, hat: u8, color: Option<Rgb>) -> Vec<u32> {
    let mut px = vec![0u32; (size * size) as usize];
    let mut dirty = Vec::new();
    let mut cv = Canvas { px: &mut px, w: size, h: size, ox: 0, oy: 0, dirty: &mut dirty };
    let mut w = World::new(7, size as f32 / 66.0, 0.0);
    w.cfg.hats = [hat; 1 + MAX_PALS];
    let mut c = Claude::new(color.is_some() as u8);
    if let Some(k) = color {
        w.cfg.pal_colors[0] = k;
    }
    c.x = size as f32 / 2.0;
    c.y = size as f32 * 0.98;
    c.act = Act::Walk;
    w.cursor.0 = c.x;
    w.draw_claude(&mut cv, &c);
    px
}

pub fn icon(size: i32) -> Vec<u32> {
    portrait(size, 1, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const W: i32 = 1280;
    pub(super) const H: i32 = 720;

    pub(super) fn world() -> (World, Vec<Win>) {
        let mut w = World::new(12345, 1.0, 1.0);
        w.set_monitors(vec![Mon { id: 0, l: 0.0, t: 0.0, r: W as f32, b: H as f32, ground: H as f32, low: false, snow: true, pile: true, full: false }]);
        let wins = vec![
            Win { key: 11, l: 120.0, t: 260.0, r: 560.0, b: 560.0, solid: true, pile: true, mute: false },
            Win { key: 12, l: 420.0, t: 180.0, r: 900.0, b: 480.0, solid: true, pile: true, mute: false },
        ];
        w.sync(&wins, &[false]);
        (w, wins)
    }

    pub(super) fn run(w: &mut World, secs: f32, cur: (f32, f32)) {
        for _ in 0..(secs * 30.0) as usize {
            w.step(1.0 / 30.0, cur);
        }
    }

    /// При заданном SNOW_SHOT сохраняет кадр в BMP (левая половина фона тёмная, правая белая).
    pub(super) fn shot(w: &World, wins: &[Win], name: &str) {
        let Ok(dir) = std::env::var("SNOW_SHOT") else { return };
        let mut px = vec![0u32; (W * H) as usize];
        let mut dirty = Vec::new();
        w.draw(&mut Canvas { px: &mut px, w: W, h: H, ox: 0, oy: 0, dirty: &mut dirty });
        let mut out = vec![b'B', b'M'];
        out.extend((54 + W * H * 4).to_le_bytes());
        for v in [0i32, 54, 40, W, -H, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        for (i, p) in px.iter().enumerate() {
            let (x, y) = (i as i32 % W, i as i32 / W);
            let mut bg: u32 = if x < W / 2 { 0x24405c } else { 0xffffff };
            for q in wins.iter().rev() {
                if x as f32 >= q.l && (x as f32) < q.r && y as f32 >= q.t && (y as f32) < q.b {
                    bg = if y as f32 - q.t < 28.0 { 0x50586a } else { 0xe8e8ec };
                }
            }
            let k = 255 - (p >> 24);
            let ch = |s: u32| ((p >> s) & 255) + ((bg >> s) & 255) * k / 255;
            out.extend((ch(0).min(255) | ch(8).min(255) << 8 | ch(16).min(255) << 16).to_le_bytes());
        }
        std::fs::write(format!("{dir}/{name}.bmp"), out).unwrap();
    }

    #[test]
    fn snow_piles_and_hidden_edges_stay_clean() {
        let (mut w, wins) = world();
        run(&mut w, 150.0, (0.0, 0.0));
        let s = |k| w.surfaces.iter().find(|s| s.key == k).unwrap();
        assert!(s(-1).h.iter().sum::<f32>() / 320.0 > 5.0, "на земле есть сугроб");
        assert!(s(12).depth(700.0) > 3.0, "на окне есть сугроб");
        assert!(!s(11).open(500.0) || wins[0].key == 11);
        shot(&w, &wins, "piles");
    }

    #[test]
    fn covered_edge_is_not_a_surface() {
        let (mut w, mut wins) = world();
        wins.swap(0, 1);
        w.sync(&wins, &[false]);
        let s = w.surfaces.iter().find(|s| s.key == 11).unwrap();
        assert!(s.open(200.0) && !s.open(500.0));
    }

    #[test]
    fn claude_builds_snowman() {
        let (mut w, wins) = world();
        run(&mut w, 5.0, (0.0, 0.0));
        w.ask_build(0);
        let mut mid = false;
        for _ in 0..90 * 30 {
            w.step(1.0 / 30.0, (900.0, 300.0));
            if !mid && w.claude.act == Act::Build && w.claude.phase == 1 && w.claude.t > 1.5 {
                mid = true;
                shot(&w, &wins, "build");
            }
            if w.men.iter().any(|m| m.done) {
                break;
            }
        }
        assert!(mid && w.men.iter().any(|m| m.done && m.by_claude));
        run(&mut w, 0.3, (900.0, 300.0));
        shot(&w, &wins, "built");
    }

    #[test]
    fn snowball_hits_and_claude_answers() {
        let (mut w, wins) = world();
        run(&mut w, 40.0, (0.0, 0.0));
        let mut thrown_back = false;
        for i in 0..6 {
            let (x, y) = (w.claude.x - 200.0, w.claude.y - 40.0);
            w.balls.push(Ball { x, y, vx: 1400.0, vy: -60.0, r: 8.0, gentle: false, fuse: None, by: USER });
            for _ in 0..30 {
                w.step(1.0 / 60.0, (300.0, 300.0));
                thrown_back |= w.balls.iter().any(|b| b.fuse.is_some());
                if i == 0 && w.claude.act == Act::Hurt && w.claude.t > 0.1 && w.claude.t < 0.13 {
                    shot(&w, &wins, "hit");
                }
            }
        }
        assert!(w.claude.since_hit < 6.0);
        for _ in 0..240 {
            w.step(1.0 / 60.0, (300.0, 300.0));
            thrown_back |= w.balls.iter().any(|b| b.fuse.is_some());
        }
        assert!(thrown_back || w.claude.hits == 0);
    }

    #[test]
    fn player_stacks_snowman_with_mouse() {
        let (mut w, wins) = world();
        w.claude_on = false;
        run(&mut w, 120.0, (0.0, 0.0));
        let ground = H as f32;
        for part in 0..3 {
            let y = ground - 4.0;
            let from = 900.0 - part as f32 * 60.0;
            assert!(w.press(from, y, true));
            for k in 0..(60 - part * 18) {
                w.step(1.0 / 60.0, (from + k as f32 * 6.0, y));
            }
            run(&mut w, 0.5, (300.0, 560.0));
            w.release();
            run(&mut w, 1.5, (300.0, 560.0));
        }
        assert!(w.men.iter().any(|m| m.done && !m.by_claude), "три кома стали снеговиком");
        shot(&w, &wins, "player");
        // Без права на сугробы чужие клики не перехватываем.
        assert!(!w.hover(300.0, ground - 3.0, false));
    }

    #[test]
    fn closing_window_drops_claude_and_snow() {
        for seed in 1..200u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 7919);
            w.claude.x = 700.0;
            w.claude.y = 100.0;
            // Приземлился, но ещё не успел решить, куда идти дальше.
            run(&mut w, 0.8, (0.0, 0.0));
            assert_eq!(w.claude.key, 12, "seed {seed}");
            w.sync(&wins[..1], &[false]);
            run(&mut w, 0.1, (0.0, 0.0));
            assert_eq!(w.claude.act, Act::Air, "seed {seed}");
            run(&mut w, 1.5, (0.0, 0.0));
            assert_ne!(w.claude.key, 12);
        }
    }

    /// Долгая жизнь со случайными событиями: Клод не застревает и не теряется.
    #[test]
    fn claude_survives_long_random_play() {
        for seed in 1..40u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 104729);
            let mut r = Rng(seed * 31 + 5);
            let mut built = false;
            for i in 0..600 {
                let cur = (r.range(0.0, W as f32), r.range(0.0, H as f32));
                if r.f() < 0.1 && w.press(cur.0, cur.1, true) {
                    run(&mut w, 0.2, (r.range(0.0, W as f32), r.range(0.0, H as f32)));
                    w.release();
                }
                w.sync(if i % 90 < 60 { &wins } else { &wins[..1] }, &[i % 200 > 100]);
                run(&mut w, 0.5, cur);
                built |= w.men.iter().any(|m| m.done && m.by_claude);
                let c = &w.claude;
                assert!(c.x > 0.0 && c.x < W as f32 && c.y < H as f32 + 250.0, "seed {seed}");
                assert!(w.men.len() <= w.cfg.max_men && w.puffs.len() <= 350);
            }
            assert!(built, "за 5 минут Клод слепил снеговика, seed {seed}");
        }
    }

    #[test]
    fn claude_shovels_the_ground() {
        for seed in 1..30u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 7919);
            w.claude.next_build = 9999.0;
            for s in &mut w.surfaces {
                s.h.fill(14.0);
            }
            w.claude.x = 1000.0;
            w.claude.y = 600.0;
            run(&mut w, 0.7, (900.0, 100.0));
            w.ask_shovel(0);
            let mut shot_done = false;
            let mut min = 1.0f32;
            for _ in 0..90 * 30 {
                w.step(1.0 / 30.0, (900.0, 100.0));
                min = min.min(w.surfaces.iter().find(|s| s.ground).unwrap().fullness());
                if seed == 1 && !shot_done && w.claude.act == Act::Shovel && w.claude.sweep == 1 && w.claude.x > 300.0 && w.claude.x < 900.0 {
                    shot_done = true;
                    shot(&w, &wins, "shovel");
                }
            }
            assert!(min < 0.3, "земля расчищена, seed {seed}: {min}");
        }
    }

    #[test]
    fn claude_shovels_second_monitor_too() {
        let mut w = World::new(5, 1.0, 1.0);
        let m = |l: f32| Mon { id: (l > 0.0) as usize, l, t: 0.0, r: l + 1920.0, b: 1080.0, ground: 1080.0, low: false, snow: true, pile: true, full: false };
        w.set_monitors(vec![m(0.0), m(1920.0)]);
        w.sync(&[], &[false, false]);
        w.claude.next_build = 9999.0;
        w.surfaces[1].h.fill(20.0);
        let mut min = 1.0f32;
        for _ in 0..240 * 30 {
            w.step(1.0 / 30.0, (900.0, 100.0));
            min = min.min(w.surfaces[1].fullness());
        }
        assert!(min < 0.3, "{min}");
    }

    #[test]
    fn idle_pointer_gets_snow_and_sheds_it() {
        let (mut w, wins) = world();
        w.pointer = Pointer::Arrow;
        run(&mut w, 2.0, (300.0, 100.0));
        assert_eq!(w.cap_snow, 0.0);
        run(&mut w, 60.0, (300.0, 100.0));
        assert_eq!(w.cap_snow, 1.0);
        shot(&w, &wins, "pointer");
        run(&mut w, 0.05, (320.0, 100.0));
        assert!(w.cap_snow < 0.1 && w.puffs.len() >= 8);
    }

    #[test]
    fn without_snowfall_claude_uses_up_snow_then_wanders() {
        for seed in 1..25u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 7919);
            run(&mut w, 100.0, (0.0, 0.0));
            w.men.clear();
            w.set_falling(false);
            run(&mut w, 60.0, (0.0, 0.0));
            assert!(w.flakes.is_empty(), "снежинки долетели и кончились");
            run(&mut w, 540.0, (0.0, 0.0));
            let g = w.surfaces.iter().find(|s| s.ground).unwrap().fullness();
            assert!(g < 0.12, "земля убрана, seed {seed}: {g}");
            assert!(w.men.iter().any(|m| m.done), "слепил из остатков, seed {seed}");
            let id = w.next_id;
            let (mut a, mut b) = (f32::MAX, f32::MIN);
            for s in &mut w.surfaces {
                s.h.fill(0.0);
            }
            for _ in 0..180 * 30 {
                w.step(1.0 / 30.0, (0.0, 0.0));
                assert!(!matches!(w.claude.act, Act::Build | Act::Shovel));
                a = a.min(w.claude.x);
                b = b.max(w.claude.x);
            }
            assert!(b - a > 60.0 && w.next_id == id, "без снега просто бродит, seed {seed}");
            if seed == 1 {
                shot(&w, &wins, "nosnow");
                w.set_falling(true);
                run(&mut w, 20.0, (0.0, 0.0));
                assert!(w.flakes.len() > 50);
            }
        }
    }

    #[test]
    fn hat_portrait() {
        let (mut w, wins) = world();
        w.claude.next_build = 9999.0;
        run(&mut w, 40.0, (900.0, 300.0));
        w.claude.act = Act::Idle;
        w.claude.key = -1;
        w.claude.x = 300.0;
        w.claude.y = H as f32;
        w.claude.blink = 1.0;
        shot(&w, &wins, "hat");
    }

    #[test]
    fn asked_claude_shovels_the_window_he_stands_on() {
        for seed in 1..60u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 7919);
            // Просьба важнее снеговика, а внизу снега больше, чем на окне.
            w.claude.next_build = 0.0;
            for s in &mut w.surfaces {
                s.h.fill(if s.ground { 15.0 } else { 8.0 });
            }
            w.claude.x = 600.0;
            w.claude.y = 120.0;
            run(&mut w, 0.7, (900.0, 100.0));
            assert_eq!(w.claude.key, 12);
            w.ask_shovel(0);
            let mut walked_first = false;
            let mut min = 9.0f32;
            for _ in 0..12 * 30 {
                w.step(1.0 / 30.0, (900.0, 100.0));
                let c = &w.claude;
                assert_eq!(c.key, 12, "остаётся на своём окне, seed {seed}");
                walked_first |= c.act == Act::Walk && c.sweep == 2;
                min = min.min(w.surfaces.iter().find(|s| s.key == 12).unwrap().fullness());
                if seed == 1 && c.act == Act::Shovel && (c.x - 620.0).abs() < 2.0 {
                    shot(&w, &wins, "window");
                }
                if c.act == Act::Happy {
                    break;
                }
            }
            assert!(walked_first && w.claude.act == Act::Happy, "seed {seed}: {:?}", w.claude.act);
            assert!(min < 0.2, "окно расчищено, seed {seed}: {min}");
        }
    }

    #[test]
    fn maximized_app_hides_snow_but_claude_wanders() {
        let (mut w, _) = world();
        run(&mut w, 120.0, (0.0, 0.0));
        w.add_man(-1, 300.0, vec![17.0, 12.0, 9.0], false);
        w.set_floor(0, false, false, true);
        w.sync(&[], &[true]);
        run(&mut w, 4.0, (0.0, 0.0));
        assert!(w.flakes.is_empty() && w.surfaces[0].depth(300.0) < 0.1);
        assert!(w.man_centers(&w.men[0]).is_none() && w.stash_pos().is_none());
        let id = w.next_id;
        w.ask_build(0);
        let (mut a, mut b) = (f32::MAX, f32::MIN);
        for _ in 0..200 * 30 {
            w.step(1.0 / 30.0, (0.0, 0.0));
            assert!(!matches!(w.claude.act, Act::Build | Act::Shovel | Act::Sled));
            a = a.min(w.claude.x);
            b = b.max(w.claude.x);
        }
        assert!(b - a > 60.0 && w.next_id == id);
        // Окно свернули: снег и снеговик на месте.
        w.set_floor(0, true, true, false);
        w.sync(&[], &[false]);
        run(&mut w, 3.0, (0.0, 0.0));
        assert!(!w.flakes.is_empty() && w.surfaces[0].depth(300.0) > 2.0 && w.man_centers(&w.men[0]).is_some());
    }

    #[test]
    fn exception_app_gets_snowfall_without_piles() {
        let (mut w, mut wins) = world();
        w.set_floor(0, true, false, true);
        for q in &mut wins {
            q.pile = false;
        }
        w.sync(&wins, &[true]);
        run(&mut w, 150.0, (0.0, 0.0));
        assert!(w.flakes.len() > 80);
        assert!(w.surfaces.iter().all(|s| s.h.iter().all(|h| *h == 0.0)));
        assert!(w.men.is_empty());
        // Окно с запретом закрывает снежинки, но только там, где оно сверху.
        wins[1].mute = true;
        w.sync(&wins, &[true]);
        assert!(w.muted(700.0, 300.0) && !w.muted(500.0, 300.0) && !w.muted(1000.0, 300.0));
    }

    #[test]
    fn over_maximized_app_rides_but_no_snowmen() {
        for (snow, pile) in [(true, false), (true, true), (false, false)] {
            let (mut w, _) = world();
            w.cfg.sled = true;
            w.cfg.skates = true;
            w.cfg.board = true;
            w.cfg.tube = true;
            w.set_floor(0, snow, pile, true);
            w.sync(&[], &[true]);
            w.ask_build(0);
            let mut rides = [false; 4];
            for _ in 0..600 * 30 {
                w.step(1.0 / 30.0, (0.0, 0.0));
                assert_ne!(w.claude.act, Act::Build);
                for (r, a) in rides.iter_mut().zip([Act::Sled, Act::Skate, Act::Board, Act::Tube]) {
                    *r |= w.claude.act == a;
                }
            }
            assert!(w.men.is_empty());
            assert_eq!(rides, [snow; 4], "катается, только когда есть снег");
        }
    }

    /// Колпак без щелей и полос при любых дробных координатах и размерах.
    #[test]
    fn hat_has_no_seams_while_moving() {
        let (mut w, wins) = world();
        w.flakes.clear();
        let mut bad = 0;
        for size in [0.7, 0.85, 1.0, 1.1, 1.25, 1.5] {
            w.cfg.size = size;
            for step in 0..40 {
                for snow in [0.0, 3.3] {
                    w.claude.act = Act::Walk;
                    w.claude.step = step as f32 * 0.37;
                    w.claude.x = 300.0 + step as f32 * 0.31;
                    w.claude.y = 500.0 + step as f32 * 0.17;
                    w.claude.head = [snow; 12];
                    let mut px = vec![0u32; (W * H) as usize];
                    let mut dirty = Vec::new();
                    w.draw_claude(&mut Canvas { px: &mut px, w: W, h: H, ox: 0, oy: 0, dirty: &mut dirty }, &w.claude);
                    // В столбцах над телом от верхушки до глаз не должно быть просветов.
                    let u = w.unit();
                    for x in (w.claude.x - 5.0 * u) as i32..(w.claude.x + 5.0 * u) as i32 {
                        let col: Vec<u32> = (0..(w.claude.y - 8.0 * u) as i32).map(|y| px[(y * W + x) as usize] >> 24).collect();
                        let first = col.iter().position(|a| *a > 0).unwrap_or(col.len());
                        // Помпон висит отдельно, его столбцы пропускаем.
                        if (x as f32 - w.claude.x).abs() < 2.5 * u {
                            bad += col[first..].iter().filter(|a| **a < 250).count();
                        }
                    }
                }
            }
        }
        w.cfg.size = 1.1;
        w.claude.act = Act::Walk;
        w.pals[0] = w.claude.clone();
        w.pals[0].who = 1;
        w.cfg.pals = 1;
        w.claude.x = 300.4;
        w.claude.y = 500.3;
        w.claude.head = [0.0; 12];
        w.pals[0].x = 400.7;
        w.pals[0].y = 500.6;
        w.pals[0].head = [2.0, 3.4, 1.0, 4.2, 0.3, 3.0, 5.1, 2.2, 0.4, 3.7, 1.2, 2.6];
        shot(&w, &wins, "seams");
        assert_eq!(bad, 0, "просветы в колпаке");
    }

    #[test]
    fn friend_obeys_his_own_orders() {
        for seed in 1..30u64 {
            let (mut w, _) = world();
            w.rng = Rng(seed * 7919);
            w.cfg.pals = 1;
            w.cfg.build = false;
            w.cfg.shovel = false;
            w.cfg.fights = false;
            w.sync(&[], &[false]);
            w.claude.x = 300.0;
            w.pals[0].x = 900.0;
            for c in [&mut w.claude, &mut w.pals[0]] {
                c.y = 650.0;
            }
            for s in &mut w.surfaces {
                s.h.fill(14.0);
            }
            run(&mut w, 0.6, (0.0, 0.0));
            assert_eq!((w.who_at(w.claude.x, w.claude.y - 20.0), w.who_at(w.pals[0].x, w.pals[0].y - 20.0)), (Some(0), Some(1)));
            w.ask_shovel(1);
            let mut swept = false;
            for _ in 0..40 * 30 {
                w.step(1.0 / 30.0, (0.0, 0.0));
                swept |= w.pals[0].act == Act::Shovel;
                assert_ne!(w.claude.act, Act::Shovel, "чистит только тот, кого попросили");
            }
            assert!(swept, "seed {seed}");
        }
    }

    #[test]
    fn snowman_limit() {
        let (mut w, _) = world();
        w.claude_on = false;
        for i in 0..6 {
            w.add_man(-1, 100.0 + i as f32 * 90.0, vec![12.0], false);
        }
        assert_eq!(w.men.len(), 6);
        w.cfg.max_men = 2;
        run(&mut w, 0.1, (0.0, 0.0));
        assert_eq!(w.men.len(), 2);
        assert!(w.men[1].off > 500.0, "остаются новые");
        w.cfg.max_men = 0;
        w.claude_on = true;
        w.ask_build(0);
        run(&mut w, 60.0, (0.0, 0.0));
        assert!(w.men.is_empty());
    }

    #[test]
    fn five_friends_live_together() {
        for seed in 1..8u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 7919);
            w.cfg = Cfg { pals: MAX_PALS, sled: true, skates: true, board: true, tube: true, tree: true, fort: true, speech: true, ..Cfg::default() };
            for (i, c) in w.pals.iter_mut().enumerate() {
                c.x = 200.0 + i as f32 * 180.0;
            }
            let mut hurt = [false; 1 + MAX_PALS];
            for i in 0..600 * 30 {
                w.step(1.0 / 30.0, ((i % 1280) as f32, 300.0));
                if i % 9 == 0 {
                    w.sync(&wins, &[false]);
                }
                for (k, c) in w.active().enumerate() {
                    assert_eq!(c.who as usize, k, "никто не перепутался местами");
                    assert!(c.x > 0.0 && c.x < W as f32 && c.y < H as f32 + 250.0);
                    hurt[k] |= c.act == Act::Hurt;
                }
            }
            assert!(hurt.iter().filter(|h| **h).count() >= 4, "seed {seed}: кидаются друг в друга {hurt:?}");
            w.cfg.pals = 2;
            assert_eq!(w.active().count(), 3);
            w.press(w.pals[3].x, w.pals[3].y - 20.0, false);
            assert!(w.held != Held::Claude(4), "спрятанного друга не взять");
        }
    }

    #[test]
    fn dances_to_music_but_not_to_speech() {
        let (mut w, _) = world();
        w.cfg.music = true;
        run(&mut w, 2.0, (0.0, 0.0));
        let mut danced = false;
        // Ровный ритм 120 ударов в минуту.
        for i in 0..90 * 30 {
            let t = i as f32 / 30.0;
            w.hear(0.12 + 0.5 * (-(t % 0.5) * 9.0).exp(), 1.0 / 30.0);
            w.step(1.0 / 30.0, (0.0, 0.0));
            danced |= w.claude.act == Act::Dance;
        }
        assert!(danced && w.music > 0.9);
        for _ in 0..4 * 30 {
            w.hear(0.0, 1.0 / 30.0);
            w.step(1.0 / 30.0, (0.0, 0.0));
        }
        assert!(w.music < 0.1 && w.claude.act != Act::Dance, "музыка кончилась");
        for _ in 0..60 * 30 {
            w.hear(0.3, 1.0 / 30.0);
        }
        assert!(w.music < 0.5, "ровный гул не музыка");
    }

    #[test]
    fn hats_picture() {
        let (mut w, wins) = world();
        w.cfg.size = 1.5;
        w.cfg.pals = 5;
        w.cfg.pal_colors = [(106, 155, 204), (150, 120, 210), (222, 128, 176), (120, 168, 96), (232, 176, 72)];
        for row in 0..2 {
            w.cfg.hats = if row == 0 { [1, 2, 3, 4, 5, 6] } else { [7, 8, 0, 1, 2, 3] };
            for k in 0..6u8 {
                let c = w.actor(k);
                c.x = 120.0 + k as f32 * 200.0;
                c.y = 640.0;
                c.act = if k == 5 { Act::Dance } else { Act::Idle };
                c.dir = if k % 2 == 0 { 1.0 } else { -1.0 };
                c.blink = 1.0;
                c.head = [if row == 1 { 3.0 } else { 0.0 }; 12];
            }
            w.beat = 1.0;
            w.flakes.clear();
            shot(&w, &wins[..0], if row == 0 { "hats1" } else { "hats2" });
        }
    }
}
