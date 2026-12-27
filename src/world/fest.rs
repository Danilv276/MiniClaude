//! Праздник и игры: ёлка, гирлянда, сосульки, метель, салют, отсчёт, санки, коньки, реплики.

use super::*;
use crate::draw::mix;
use crate::lang::tr;

pub const DECOR_MAX: i32 = 14;
const GIFT_MAX: i32 = 8;
const GIFT_EVERY: f32 = 900.0;
const WOOD: Rgb = (139, 94, 60);
const LIGHTS: [Rgb; 5] = [(240, 72, 72), (250, 190, 60), (84, 190, 110), (84, 150, 240), (230, 110, 200)];

pub const HIT: &[&str] = &["Эй, холодно!", "Ай!", "Попал!", "Ну держись!", "Прямо в меня!"];
pub const PET: &[&str] = &["Мне нравится!", "Привет!", "Хи-хи", "Ещё!"];
pub const BUILT: &[&str] = &["Готово!", "Смотри, какой!", "Красавец вышел"];
pub const SWEPT: &[&str] = &["Чисто!", "Фух, убрал", "Порядок!"];
pub const CANT: &[&str] = &["Тут помешаю", "Не здесь"];
pub const NOTHING: &[&str] = &["Тут снега нет", "Здесь не из чего"];
const BACK: &[&str] = &["С возвращением!", "О, ты вернулся!", "Я скучал!"];
const NIGHT: &[&str] = &["Уже поздно...", "Пора спать", "Зеваю..."];
const RIDE: &[&str] = &["Юху!", "Ещё разок!", "Вот это скорость!"];
const DECORATED: &[&str] = &["Красиво!", "Сюда шарик", "Блестит!"];
const CHAT: &[&str] = &["Люблю зиму", "Как дела?", "Скоро Новый год!", "Хочу какао", "Слепим снеговика?", "Снежок?"];

#[derive(Clone)]
pub struct Ice {
    off: f32,
    len: f32,
    max: f32,
    w: f32,
    pub(super) vis: bool,
}

pub struct Shard {
    x: f32,
    y: f32,
    vy: f32,
    len: f32,
    w: f32,
}

pub struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max: f32,
    c: Rgb,
    /// Ракета: взрывается, когда догорит.
    rocket: bool,
}

/// Прыжки на сноуборде: высота в клетках.
pub fn board_lift(t: f32) -> f32 {
    let k = ((t % 1.7) - 1.0) / 0.7;
    if k > 0.0 { 4.0 * k * (1.0 - k) * 7.0 } else { 0.0 }
}

impl World {
    pub(super) fn phrase(&self, list: &[&'static str]) -> &'static str {
        let i = (self.time * 13.7) as usize;
        let own = &self.cfg.own;
        if self.cfg.only_own && !own.is_empty() {
            own[i % own.len()]
        } else {
            tr(list[i % list.len()])
        }
    }

    pub(super) fn talk(&self, c: &mut Claude, list: &[&'static str]) {
        if self.cfg.speech {
            c.say = Some((self.phrase(list), 3.0));
        }
    }

    /// Болтовня без повода: свои реплики звучат чаще встроенных.
    fn chat(&mut self, c: &mut Claude) {
        let own = &self.cfg.own;
        if !own.is_empty() && self.rng.f() < 0.65 {
            c.say = Some((own[(self.rng.f() * own.len() as f32) as usize % own.len()], 4.0));
        } else {
            self.talk(c, CHAT);
        }
    }

    /// Клод (а без него друг) сразу произносит фразу: так видно, что она добавилась.
    pub fn say_now(&mut self, text: &'static str) {
        if self.cfg.speech {
            let c = if self.claude_on { &mut self.claude } else { &mut self.pals[0] };
            c.say = Some((text, 4.0));
        }
    }

    // ---------- реакция на человека ----------

    /// `idle`: сколько секунд человек не трогал мышь и клавиатуру.
    pub fn presence(&mut self, idle: f32, hour: u32) {
        self.night = self.cfg.react && hour < 6;
        if !self.cfg.react {
            self.away = false;
        } else if idle > 300.0 {
            self.away = true;
        } else if self.away && idle < 3.0 {
            self.away = false;
            let say = self.cfg.speech.then(|| (self.phrase(BACK), 3.5));
            for c in std::iter::once(&mut self.claude).chain(&mut self.pals) {
                if !matches!(c.act, Act::Air | Act::Held | Act::Hurt | Act::Dizzy) {
                    c.act = Act::Wave;
                    c.sweep = 0;
                    c.t = 0.0;
                    c.dur = 2.8;
                    c.emote = Some((Emote::Heart, 2.8));
                    if c.who == 0 {
                        c.say = say;
                    }
                }
            }
        }
    }

    // ---------- выбор занятия ----------

    /// Дополнительные занятия. true, если Клод чем-то занялся.
    pub(super) fn play(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32) -> bool {
        let s = self.s;
        let (key, ground) = (self.surfaces[i].key, self.surfaces[i].ground);
        if self.cfg.tree && self.decor < DECOR_MAX && (c.goal_tree || c.next_decor <= 0.0) {
            if let Some(tx) = self.tree_on(key) {
                let side = if c.x < tx { -1.0 } else { 1.0 };
                let at = (tx + side * 46.0 * s).clamp(lo, hi);
                c.next_decor = self.rng.range(20.0, 50.0);
                if (c.x - at).abs() < 12.0 * s {
                    c.goal_tree = false;
                    c.dir = -side;
                    c.act = Act::Decorate;
                } else {
                    c.goal_tree = true;
                    c.tx = at;
                    c.act = Act::Walk;
                }
                return true;
            }
            c.goal_tree = false;
            c.next_decor = 20.0;
            if !ground && self.rng.f() < 0.5 {
                self.hop(c, Some(NO_KEY));
                return true;
            }
        }
        if (self.night || self.away) && c.since_hit > 20.0 && self.rng.f() < 0.4 {
            if self.night && c.who == 0 && self.rng.f() < 0.4 {
                self.talk(c, NIGHT);
            }
            c.act = Act::Sleep;
            c.dur = self.rng.range(30.0, 90.0);
            return true;
        }
        if self.cfg.fights {
            let near: Vec<u8> = self
                .active()
                .filter(|o| o.who != c.who && !matches!(o.act, Act::Held | Act::Dizzy | Act::Build | Act::Shovel | Act::Fort))
                .filter(|o| (70.0 * s..650.0 * s).contains(&(o.x - c.x).abs()) && (o.y - c.y).abs() < 500.0 * s)
                .map(|o| o.who)
                .collect();
            if !near.is_empty() && self.rng.f() < 0.13 {
                c.aim_pal = true;
                c.aim_who = near[(self.rng.f() * near.len() as f32) as usize % near.len()];
                c.act = Act::Throw;
                return true;
            }
        }
        if self.cfg.music && self.music > 0.5 && self.rng.f() < 0.6 {
            c.act = Act::Dance;
            c.dur = self.rng.range(6.0, 14.0);
            return true;
        }
        // Кататься можно там, где снег лежит или хотя бы идёт.
        let snowy = !self.surfaces[i].bare || (self.falling && self.mon_at(c.x, c.y).is_some_and(|m| m.snow));
        if hi - lo > 240.0 * s && snowy {
            for (on, act) in [(self.cfg.sled, Act::Sled), (self.cfg.board, Act::Board), (self.cfg.tube, Act::Tube)] {
                if on && self.rng.f() < 0.08 {
                    c.dir = if c.x - lo > hi - c.x { -1.0 } else { 1.0 };
                    c.sweep_dir = c.dir;
                    c.tx = if c.dir < 0.0 { lo.max(c.x - 1100.0 * s) } else { hi.min(c.x + 1100.0 * s) };
                    c.vx = 0.0;
                    c.act = act;
                    return true;
                }
            }
            if self.cfg.skates && self.rng.f() < 0.1 {
                c.sweep_dir = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                c.dur = self.rng.range(7.0, 13.0);
                c.act = Act::Skate;
                return true;
            }
        }
        if self.cfg.speech && self.rng.f() < if self.cfg.own.is_empty() { 0.12 } else { 0.22 } {
            self.chat(c);
        }
        false
    }

    pub(super) fn step_fun(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32, dt: f32) {
        let s = self.s;
        let done = match c.act {
            Act::Sled | Act::Board | Act::Tube => {
                let m = c.sweep_dir;
                let d = c.tx - c.x;
                let top = (2.0 * 220.0 * s * d.abs()).sqrt().min(320.0 * s);
                c.vx = (c.vx + 200.0 * s * dt).min(top);
                c.x += m * c.vx * dt;
                if c.act == Act::Tube {
                    // Ватрушку крутит на ходу.
                    c.dir = if (c.t * 5.0).sin() >= 0.0 { m } else { -m };
                }
                if self.rng.f() < dt * 22.0 * c.vx / (320.0 * s) {
                    self.puff(c.x - m * 26.0 * s, c.y - 3.0, 1, 90.0);
                }
                let stop = (c.tx - c.x) * m < 5.0 * s || c.t > 12.0;
                if stop {
                    self.talk(c, RIDE);
                }
                stop
            }
            Act::Skate => {
                c.step += dt * 5.0;
                // Последняя часть каждых четырёх секунд: пируэт.
                let spin = c.t % 4.0 > 3.2;
                let v = if spin { 45.0 } else { 120.0 + 50.0 * c.step.sin() } * s;
                c.x += c.sweep_dir * v * dt;
                if (c.x <= lo && c.sweep_dir < 0.0) || (c.x >= hi && c.sweep_dir > 0.0) {
                    c.sweep_dir = -c.sweep_dir;
                }
                c.dir = if spin { (c.t * 22.0).sin().signum() } else { c.sweep_dir };
                if spin && self.rng.f() < dt * 10.0 {
                    self.puff(c.x, c.y - 2.0, 1, 80.0);
                }
                c.t > c.dur
            }
            Act::Decorate => {
                let stop = c.t > 1.7;
                if stop && self.cfg.tree && self.decor < DECOR_MAX {
                    self.decor += 1;
                    if self.decor == DECOR_MAX {
                        self.gifts = self.gifts.max(1);
                    }
                    self.talk(c, DECORATED);
                }
                stop
            }
            Act::Dance => {
                if c.emote.is_none() && c.say.is_none() {
                    c.emote = Some((Emote::Note, 1.0));
                }
                c.t > c.dur || self.music < 0.15
            }
            _ => c.t > c.dur,
        };
        c.x = c.x.clamp(lo.min(c.x), hi.max(c.x));
        let _ = i;
        if done {
            c.act = Act::Happy;
            c.vx = 0.0;
            c.t = 0.0;
            c.dur = 1.3;
            c.emote = Some((Emote::Note, 1.3));
        }
    }

    // ---------- мониторы праздника и ёлка ----------

    fn holiday(&self) -> impl Iterator<Item = &Mon> + '_ {
        let want = self.cfg.holiday;
        let known = self.mons.iter().any(|m| m.id + 1 == want);
        self.mons.iter().enumerate().filter(move |(i, m)| want == 0 || m.id + 1 == want || (!known && *i == 0)).map(|p| p.1)
    }

    /// Где стоит ёлка на этом мониторе.
    fn tree_x(&self, m: &Mon) -> Option<f32> {
        (self.cfg.tree && !(self.cfg.hide_low && m.low)).then(|| m.l + (m.r - m.l) * self.cfg.tree_x)
    }

    fn tree_on(&self, key: isize) -> Option<f32> {
        self.holiday().find(|m| m.key() == key).and_then(|m| self.tree_x(m))
    }

    // ---------- подарки ----------

    /// Есть ли под курсором подарки.
    pub(super) fn gift_at(&self, x: f32, y: f32) -> bool {
        let u = 4.0 * self.s;
        self.gifts > 0
            && self.holiday().any(|m| {
                let Some(tx) = self.tree_x(m) else { return false };
                let Some(g) = self.surfaces.iter().find(|s| s.key == m.key()) else { return false };
                let wide = (6.0 + ((self.gifts - 1) / 2) as f32 * 4.7) * u;
                (x - tx).abs() < wide && y < g.foot(tx) + 2.0 && y > g.foot(tx) - 5.0 * u
            })
    }

    /// Подарок открыт: конфетти и радость. `text` говорит тот, кто получил шапку.
    pub fn gift_opened(&mut self, text: &'static str) {
        self.gifts = (self.gifts - 1).max(0);
        let from = self
            .holiday()
            .find_map(|m| {
                let g = self.surfaces.iter().find(|s| s.key == m.key())?;
                self.tree_x(m).map(|x| (x, g.foot(x) - 20.0 * self.s))
            })
            .unwrap_or((self.claude.x, self.claude.y - 60.0 * self.s));
        for i in 0..90 {
            let a = -self.rng.range(0.15, 0.85) * std::f32::consts::PI;
            let v = self.rng.range(180.0, 520.0) * self.s;
            let life = self.rng.range(0.9, 2.0);
            self.sparks.push(Spark { x: from.0, y: from.1, vx: a.cos() * v, vy: a.sin() * v, life, max: life, c: LIGHTS[i % LIGHTS.len()], rocket: false });
        }
        let c = if self.claude_on { &mut self.claude } else { &mut self.pals[0] };
        c.say = Some((text, 6.0));
        if !matches!(c.act, Act::Air | Act::Held) {
            c.act = Act::Happy;
            c.t = 0.0;
            c.dur = 3.0;
            c.sweep = 0;
        }
    }

    // ---------- шаг ----------

    pub fn start_blizzard(&mut self) {
        self.bliz_t = 45.0;
        self.bliz_dir = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
    }

    pub fn start_fireworks(&mut self, secs: f32) {
        self.fire_t = self.fire_t.max(secs);
    }

    pub(super) fn step_fest(&mut self, dt: f32) {
        // Метель.
        if self.cfg.blizzard && self.falling {
            self.bliz_next -= dt;
            if self.bliz_next <= 0.0 {
                self.bliz_next = self.rng.range(600.0, 1100.0);
                self.start_blizzard();
            }
        }
        self.bliz_t = (self.bliz_t - dt).max(0.0);
        let to = if self.bliz_t > 0.0 && self.falling { 1.0 } else { 0.0 };
        self.bliz += (to - self.bliz) * (dt * 0.6).min(1.0);

        // Подарки под ёлкой.
        if self.cfg.tree && self.gifts < GIFT_MAX {
            self.gift_t += dt;
            if self.gift_t > GIFT_EVERY {
                self.gift_t = 0.0;
                self.gifts += 1;
            }
        }

        // Сосульки растут, пока идёт снег, и тают без него.
        if self.cfg.icicles {
            let v = if self.falling { 0.16 } else { -0.08 } * self.s * dt;
            for ice in self.surfaces.iter_mut().flat_map(|s| &mut s.ice) {
                ice.len = (ice.len + v * ice.max / 20.0).clamp(0.0, ice.max);
            }
        }
        let g = GRAVITY * self.s;
        let mut shards = std::mem::take(&mut self.shards);
        shards.retain_mut(|p| {
            let y0 = p.y;
            p.vy += g * dt;
            p.y += p.vy * dt;
            let end = self.landing(p.x, y0, p.y).is_some() || p.y > self.mons.iter().fold(f32::MIN, |a, m| a.max(m.b));
            if end {
                self.puff(p.x, p.y - 3.0, 5, 120.0);
            }
            !end
        });
        self.shards = shards;

        // Салют.
        if self.fire_t > 0.0 {
            self.fire_t -= dt;
            self.fire_next -= dt;
            if self.fire_next <= 0.0 {
                self.fire_next = self.rng.range(0.25, 0.8);
                let spots: Vec<(f32, f32, f32, f32)> = self.holiday().map(|m| (m.l, m.r, m.t, m.ground)).collect();
                for (l, r, t, b) in spots {
                    let (h, life) = ((b - t) * self.rng.range(0.55, 0.85), self.rng.range(0.9, 1.2));
                    let c = LIGHTS[(self.rng.f() * 4.99) as usize];
                    let (x, vx) = (self.rng.range(l + 0.12 * (r - l), r - 0.12 * (r - l)), self.rng.range(-40.0, 40.0));
                    self.sparks.push(Spark { x, y: b, vx, vy: -h / life, life, max: life, c, rocket: true });
                }
            }
        }
        let mut sparks = std::mem::take(&mut self.sparks);
        let mut born = Vec::new();
        let total = sparks.len();
        sparks.retain_mut(|p| {
            p.life -= dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            if !p.rocket {
                p.vx *= 1.0 - 1.4 * dt;
                p.vy = p.vy * (1.0 - 1.4 * dt) + 90.0 * self.s * dt;
            } else if p.life <= 0.0 && total + born.len() < 700 {
                let n = 56;
                let power = self.rng.range(170.0, 290.0) * self.s;
                let second = LIGHTS[(self.rng.f() * 4.99) as usize];
                for i in 0..n {
                    let a = i as f32 / n as f32 * 6.283 * 2.0;
                    let v = power * if i < n / 2 { 1.0 } else { 0.55 } * self.rng.range(0.9, 1.1);
                    let life = self.rng.range(1.0, 1.8);
                    let c = if i < n / 2 { p.c } else { second };
                    born.push(Spark { x: p.x, y: p.y, vx: a.cos() * v, vy: a.sin() * v, life, max: life, c, rocket: false });
                }
            }
            p.life > 0.0
        });
        sparks.append(&mut born);
        self.sparks = sparks;
    }

    // ---------- сосульки ----------

    /// Раскладывает сосульки по нижней кромке окна.
    pub(super) fn grow_ice(rng: &mut Rng, s: &mut Surface, scale: f32) {
        if s.ground {
            return;
        }
        let w = s.w;
        s.ice.retain(|i| i.off < w - 14.0);
        let mut x = s.ice.last().map_or(14.0, |i| i.off + 20.0);
        while x < w - 14.0 {
            let k = rng.f();
            s.ice.push(Ice { off: x, len: 0.0, max: (8.0 + k * k * 26.0) * scale, w: (4.0 + k * 4.0) * scale, vis: false });
            x += if rng.f() < 0.7 { rng.range(9.0, 20.0) } else { rng.range(40.0, 110.0) } * scale;
        }
    }

    pub(super) fn ice_visibility(s: &mut Surface, above: &[Win], mons: &[Mon]) {
        for i in &mut s.ice {
            let (x, y) = (s.x + i.off, s.bot + 4.0);
            i.vis = !s.bare && mons.iter().any(|m| x > m.l && x < m.r && y > m.t && y < m.ground - 30.0)
                && !above.iter().any(|w| x > w.l && x < w.r && y > w.t && y < w.b);
        }
    }

    /// Снежок сбивает сосульки на своём пути.
    pub(super) fn knock_ice(&mut self, x: f32, y: f32, r: f32) {
        if !self.cfg.icicles {
            return;
        }
        for s in &mut self.surfaces {
            for i in &mut s.ice {
                let ix = s.x + i.off;
                if i.vis && i.len > 3.0 && (ix - x).abs() < r + i.w && y + r > s.bot && y - r < s.bot + i.len {
                    self.shards.push(Shard { x: ix, y: s.bot, vy: 0.0, len: i.len, w: i.w });
                    i.len = 0.0;
                }
            }
        }
    }

    pub(super) fn shake_ice(&mut self, i: usize, jolt: f32) {
        for n in 0..self.surfaces[i].ice.len() {
            let drop = self.rng.f() < jolt;
            let s = &mut self.surfaces[i];
            let ice = &mut s.ice[n];
            if drop && ice.vis && ice.len > 3.0 && self.cfg.icicles {
                self.shards.push(Shard { x: s.x + ice.off, y: s.bot, vy: 0.0, len: ice.len, w: ice.w });
                ice.len = 0.0;
            }
        }
    }

    // ---------- отрисовка ----------

    pub(super) fn draw_window_fest(&self, cv: &mut Canvas) {
        for s in self.surfaces.iter().filter(|s| !s.ground) {
            if self.cfg.icicles {
                for i in s.ice.iter().filter(|i| i.vis && i.len > 1.0) {
                    draw_ice(cv, s.x + i.off, s.bot, i.len, i.w);
                }
            }
            if self.cfg.garland {
                self.draw_garland(cv, s);
            }
        }
        for p in &self.shards {
            draw_ice(cv, p.x, p.y, p.len, p.w);
        }
        for m in self.holiday() {
            if let (Some(x), Some(s)) = (self.tree_x(m), self.surfaces.iter().find(|s| s.key == m.key())) {
                self.draw_tree(cv, x, s.foot(x));
            }
        }
    }

    /// Гирлянда лежит на кромке целиком снаружи окна и не заходит на вкладки и заголовок.
    fn draw_garland(&self, cv: &mut Canvas, s: &Surface) {
        const STEP: usize = 7;
        let k = self.s;
        for c in 1..s.h.len().saturating_sub(1) {
            if !s.vis[c] {
                continue;
            }
            let x = s.x + c as f32 * CW;
            let sag = ((c % STEP) as f32 / STEP as f32 * std::f32::consts::PI).sin();
            let y = s.y - s.d(c) - (4.0 - 2.0 * sag) * k;
            cv.rect(x, y, CW, 1.0, (52, 96, 66), 0.9);
            if c % STEP == 3 {
                let n = c / STEP;
                let glow = 0.5 + 0.5 * (self.time * 2.2 + n as f32 * 1.9).sin();
                let col = LIGHTS[n % LIGHTS.len()];
                cv.glow(x + 2.0, y - 1.0, 6.0 * k, col, 0.55 * glow);
                cv.line((x + 2.0, y - 0.5), (x + 2.0, y), 3.6 * k, mix(mix(col, (40, 40, 40), 0.35), mix(col, SNOW, 0.35), glow));
            }
        }
    }

    fn draw_tree(&self, cv: &mut Canvas, x: f32, y: f32) {
        let u = 4.0 * self.s;
        const ROWS: i32 = 24;
        cv.rect(x - 1.5 * u, y - 3.0 * u, 3.0 * u, 3.0 * u, (104, 70, 48), 1.0);
        let y0 = y - (ROWS as f32 + 2.0) * u;
        for j in 0..ROWS {
            let (tier, r) = (j / 6, j % 6);
            let half = (1.0 + r as f32 * 1.15 + tier as f32 * 1.7).round();
            let g = mix((58, 134, 86), (30, 88, 58), r as f32 / 6.0);
            cv.rect(x - half * u, y0 + j as f32 * u, half * 2.0 * u, u, g, 1.0);
            cv.rect(x + half * 0.35 * u, y0 + j as f32 * u, half * 0.65 * u, u, (22, 66, 44), 0.35);
            if r == 5 {
                for (dx, w) in [(-half, 2.0), (half - 2.0, 2.0), (-half * 0.35, 1.5)] {
                    cv.rect(x + dx * u, y0 + j as f32 * u, w * u, u * 0.6, SNOW, 1.0);
                }
            }
        }
        const SPOTS: [(f32, f32); DECOR_MAX as usize] = [
            (-2.0, 21.0), (4.0, 22.0), (-7.0, 22.5), (8.0, 21.0), (0.5, 17.0), (-5.0, 16.0), (5.5, 16.5),
            (-3.0, 11.0), (3.0, 10.5), (0.0, 13.5), (-1.5, 5.5), (2.0, 5.0), (-5.5, 19.5), (0.5, 3.0),
        ];
        for (n, (dx, dy)) in SPOTS.iter().enumerate().take(self.decor.max(0) as usize) {
            let c = LIGHTS[n % LIGHTS.len()];
            let (px, py) = (x + dx * u, y0 + dy * u);
            let glow = 0.5 + 0.5 * (self.time * 1.7 + n as f32 * 2.3).sin();
            cv.glow(px, py, 2.4 * u, c, 0.5 * glow);
            cv.line((px, py), (px, py + 0.1), 1.7 * u, c);
            cv.line((px - 0.3 * u, py - 0.3 * u), (px - 0.3 * u, py - 0.2 * u), 0.5 * u, SNOW);
        }
        if self.decor >= DECOR_MAX {
            let glow = 0.6 + 0.4 * (self.time * 2.0).sin();
            cv.glow(x, y0 - u, 6.0 * u, (255, 214, 92), 0.6 * glow);
            cv.glyph(&["  #  ", " ### ", "#####", " ### ", " # # "], x - 2.5 * u, y0 - 3.5 * u, u, (250, 200, 64));
        }
        for n in 0..self.gifts.clamp(0, GIFT_MAX) {
            let side = if n % 2 == 0 { -1.0 } else { 1.0 };
            let w = [3.6, 4.4, 3.0, 4.0][(n % 4) as usize] * u;
            let h = [3.2, 2.6, 3.8, 3.0][(n * 3 % 4) as usize] * u;
            let gx = x + side * (4.0 + (n / 2) as f32 * 4.7) * u - w / 2.0;
            let c = LIGHTS[(n as usize * 2 + 1) % LIGHTS.len()];
            let ribbon = if n % 3 == 0 { SNOW } else { (255, 226, 140) };
            cv.rect(gx, y - h, w, h, mix(c, (30, 30, 40), 0.15), 1.0);
            cv.rect(gx + w / 2.0 - 0.35 * u, y - h, 0.7 * u, h, ribbon, 1.0);
            cv.rect(gx, y - h * 0.62, w, 0.6 * u, ribbon, 1.0);
            cv.line((gx + w / 2.0, y - h), (gx + w / 2.0 - 0.8 * u, y - h - 0.7 * u), 0.7 * u, ribbon);
            cv.line((gx + w / 2.0, y - h), (gx + w / 2.0 + 0.8 * u, y - h - 0.7 * u), 0.7 * u, ribbon);
        }
    }

    pub(super) fn draw_ride(&self, cv: &mut Canvas, act: Act, x: f32, y: f32, u: f32, dir: f32) {
        const STEEL: Rgb = (120, 138, 160);
        if act == Act::Sled {
            cv.line((x - 7.5 * u, y - 0.4 * u), (x + 7.5 * u, y - 0.4 * u), 0.7 * u, STEEL);
            cv.line((x + dir * 7.5 * u, y - 0.4 * u), (x + dir * 9.0 * u, y - 2.4 * u), 0.7 * u, STEEL);
            for d in [-4.5, 4.5] {
                cv.line((x + d * u, y - 0.6 * u), (x + d * u, y - 2.2 * u), 0.7 * u, WOOD);
            }
            cv.rect(x - 8.0 * u, y - 2.8 * u, 16.0 * u, u, WOOD, 1.0);
        } else if act == Act::Board {
            let (a, b) = ((x - 7.0 * u, y - 0.6 * u), (x + 7.0 * u, y - 0.6 * u));
            cv.line(a, b, 0.9 * u, (92, 80, 180));
            cv.line((x - 2.0 * u, y - 0.6 * u), (x + 2.0 * u, y - 0.6 * u), 0.9 * u, (250, 190, 60));
            cv.line(a, (a.0 - 1.4 * u, a.1 - 1.0 * u), 0.9 * u, (92, 80, 180));
            cv.line(b, (b.0 + 1.4 * u, b.1 - 1.0 * u), 0.9 * u, (92, 80, 180));
        } else if act == Act::Tube {
            cv.line((x - 6.0 * u, y - 1.5 * u), (x + 6.0 * u, y - 1.5 * u), 3.0 * u, (214, 62, 92));
            for k in 0..4 {
                let sx = x + ((self.time * 5.0 + k as f32 * 1.57).sin() * 6.0) * u;
                cv.line((sx, y - 2.4 * u), (sx, y - 0.7 * u), 1.1 * u, (255, 226, 140));
            }
        } else if act == Act::Skate {
            for d in [-4.0, 3.0] {
                cv.line((x + (d - 1.3) * u, y - 0.3 * u), (x + (d + 2.3) * u, y - 0.3 * u), 0.6 * u, STEEL);
            }
        }
    }

    // ---------- надписи ----------

    /// Какие строки нужны в этом кадре: их растеризует главный модуль.
    pub fn wanted_text(&self) -> Vec<(String, u32)> {
        let mut v = Vec::new();
        for c in self.active() {
            if let Some((t, _)) = c.say {
                v.push((t.to_string(), self.small_px()));
            }
        }
        if !self.count.is_empty() {
            v.push((self.count.clone(), self.small_px()));
        }
        if !self.big.is_empty() {
            v.push((self.big.clone(), self.big_px()));
        }
        v
    }

    fn small_px(&self) -> u32 {
        (15.0 * self.s) as u32
    }

    fn big_px(&self) -> u32 {
        (if self.big.chars().count() < 4 { 200.0 } else { 72.0 } * self.s) as u32
    }

    /// Облачко с репликой. false, если рисовать нечего.
    pub(super) fn draw_say(&self, cv: &mut Canvas, c: &Claude, x: f32, bottom: f32) -> bool {
        let Some((t, left)) = c.say else { return false };
        let Some(m) = self.text.get(&(t.to_string(), self.small_px())) else { return false };
        let p = 2.0 * self.s;
        let (w, h) = (m.w as f32 + 8.0 * p, m.h as f32 + 4.0 * p);
        let (l, r) = self.mons.iter().find(|m| x >= m.l && x < m.r).map_or((x - 999.0, x + 999.0), |m| (m.l, m.r));
        let bx = (x - w / 2.0).clamp(l + 4.0, (r - w - 4.0).max(l + 4.0)).round();
        let by = (bottom - h - 2.0 * p).round();
        let a = (left * 4.0).min(1.0);
        let edge = (214, 205, 190);
        let paper = (250, 249, 245);
        cv.rect(bx - 1.0, by + p - 1.0, w + 2.0, h - 2.0 * p + 2.0, edge, a);
        cv.rect(bx + p - 1.0, by - 1.0, w - 2.0 * p + 2.0, h + 2.0, edge, a);
        cv.rect(bx, by + p, w, h - 2.0 * p, paper, a);
        cv.rect(bx + p, by, w - 2.0 * p, h, paper, a);
        cv.rect(x - p, by + h, 2.0 * p, p, paper, a);
        cv.rect(x - p * 0.5, by + h + p, p, p, paper, a);
        cv.mask(m, bx + 4.0 * p, by + 2.0 * p, (61, 57, 41), a);
        true
    }

    pub(super) fn draw_sky(&self, cv: &mut Canvas) {
        for p in &self.sparks {
            let a = (p.life / p.max * 1.6).min(1.0);
            let r = if p.rocket { 2.2 } else { 1.9 } * self.s;
            cv.glow(p.x, p.y, r * 3.0, p.c, a * 0.55);
            cv.line((p.x, p.y), (p.x - p.vx * 0.03, p.y - p.vy * 0.03), r * (0.5 + a * 0.5), mix(p.c, SNOW, 0.45));
        }
        for m in self.holiday() {
            if let Some(t) = self.text.get(&(self.count.clone(), self.small_px())).filter(|_| !(self.cfg.hide_low && m.low)) {
                let p = 2.0 * self.s;
                let (w, h) = (t.w as f32 + 12.0 * p, t.h as f32 + 6.0 * p);
                let x = (m.l + (m.r - m.l) * self.cfg.count_x - w / 2.0).clamp(m.l + 8.0, (m.r - w - 8.0).max(m.l + 8.0)).round();
                let y = (m.ground - h - 88.0 * self.s).round();
                cv.rect(x, y + p, w, h - 2.0 * p, (217, 119, 87), 1.0);
                cv.rect(x + p, y, w - 2.0 * p, h, (217, 119, 87), 1.0);
                cv.rect(x + p, y + p, w - 2.0 * p, h - 2.0 * p, (250, 249, 245), 1.0);
                cv.mask(t, x + 6.0 * p, y + 3.0 * p, (61, 57, 41), 1.0);
            }
            if let Some(t) = self.text.get(&(self.big.clone(), self.big_px())) {
                let x = ((m.l + m.r - t.w as f32) / 2.0).round();
                let y = (m.t + (m.b - m.t) * 0.36 - t.h as f32 / 2.0).round();
                let d = 3.0 * self.s;
                cv.mask(t, x + d, y + d, (61, 30, 20), 0.75);
                cv.mask(t, x - d * 0.4, y - d * 0.4, (61, 30, 20), 0.5);
                cv.mask(t, x, y, (255, 226, 150), 1.0);
            }
        }
    }
}

fn draw_ice(cv: &mut Canvas, x: f32, y: f32, len: f32, w: f32) {
    let n = w.round().max(2.0) as i32;
    for i in 0..n {
        let k = ((i as f32 + 0.5) / n as f32 - 0.5) * 2.0;
        let c = if k < 0.0 { (226, 242, 255) } else { (150, 190, 226) };
        cv.rect(x + i as f32 - n as f32 / 2.0, y, 1.0, len * (1.0 - k.abs()).powf(0.7), c, 0.88);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{run, shot, world, H, W};
    use super::*;

    fn all_on(w: &mut World) {
        w.cfg = Cfg {
            blizzard: true, icicles: true, pals: 1, speech: true, react: true, sled: true, skates: true, board: true, tube: true,
            garland: true, tree: true, tree_x: 0.12, ..Cfg::default()
        };
    }

    #[test]
    fn everything_together_is_stable() {
        for seed in 1..12u64 {
            let (mut w, wins) = world();
            all_on(&mut w);
            w.rng = Rng(seed * 7919);
            w.pals[0].x = 400.0;
            let mut seen = Vec::new();
            for i in 0..900 * 30 {
                w.step(1.0 / 30.0, ((i % 1280) as f32, 300.0));
                if i % 6 == 0 {
                    w.sync(&wins, &[false]);
                }
                for c in [&w.claude, &w.pals[0]] {
                    if !seen.contains(&c.act) {
                        seen.push(c.act);
                    }
                    assert!(c.x > 0.0 && c.x < W as f32 && c.y < H as f32 + 250.0);
                }
            }
            for a in [Act::Sled, Act::Skate, Act::Board, Act::Tube, Act::Decorate, Act::Build, Act::Throw, Act::Hurt] {
                assert!(seen.contains(&a), "seed {seed}: ни разу {a:?}");
            }
            assert!(w.decor >= 5 && w.sparks.is_empty() && w.shards.len() < 50, "{}", w.decor);
        }
    }

    #[test]
    fn features_off_stay_off() {
        let (mut w, _) = world();
        w.cfg.build = false;
        w.cfg.shovel = false;
        w.cfg.fights = false;
        for _ in 0..900 * 30 {
            w.step(1.0 / 30.0, (900.0, 100.0));
            assert!(!matches!(w.claude.act, Act::Sled | Act::Skate | Act::Build | Act::Shovel | Act::Throw | Act::Decorate));
            assert!(w.claude.say.is_none() && w.bliz < 0.01);
        }
    }

    #[test]
    fn icicles_grow_and_get_knocked_down() {
        let (mut w, wins) = world();
        w.cfg.icicles = true;
        w.claude_on = false;
        run(&mut w, 200.0, (0.0, 0.0));
        w.sync(&wins, &[false]);
        let s = w.surfaces.iter().find(|s| s.key == 11).unwrap();
        let i = s.ice.iter().filter(|i| i.vis).max_by(|a, b| a.len.total_cmp(&b.len)).unwrap();
        assert!(i.len > 8.0);
        let (x, y) = (s.x + i.off, s.bot + 4.0);
        w.balls.push(Ball { x: x - 60.0, y, vx: 1200.0, vy: -20.0, r: 8.0, gentle: false, fuse: None, by: USER });
        run(&mut w, 0.1, (0.0, 0.0));
        assert!(!w.shards.is_empty());
        run(&mut w, 3.0, (0.0, 0.0));
        assert!(w.shards.is_empty());
    }

    #[test]
    fn greets_after_absence() {
        let (mut w, _) = world();
        all_on(&mut w);
        run(&mut w, 3.0, (0.0, 0.0));
        w.claude.act = Act::Idle;
        w.presence(400.0, 12);
        assert!(w.away);
        w.presence(0.5, 12);
        assert!(w.claude.act == Act::Wave && w.claude.say.is_some());
    }

    #[test]
    fn eyes_follow_mouse_only_when_idle() {
        let (mut w, _) = world();
        run(&mut w, 2.0, (0.0, 0.0));
        w.claude.dir = 1.0;
        w.claude.act = Act::Idle;
        w.mouse_t = 0.0;
        w.cursor = (0.0, 300.0);
        assert!(w.look(&w.claude) < 0.0);
        w.claude.act = Act::Shovel;
        assert!(w.look(&w.claude) > 0.0, "занят: смотрит вперёд");
        w.claude.act = Act::Idle;
        w.mouse_t = 9.0;
        assert_eq!(w.look(&w.claude), 0.0);
    }

    #[test]
    fn party_picture() {
        let (mut w, wins) = world();
        all_on(&mut w);
        w.decor = DECOR_MAX;
        w.gifts = 6;
        run(&mut w, 220.0, (0.0, 0.0));
        w.sync(&wins, &[false]);
        w.start_fireworks(6.0);
        run(&mut w, 4.0, (0.0, 0.0));
        assert!(w.sparks.len() > 50 && w.sparks.len() < 900);
        for (c, act, x) in [(0, Act::Sled, 520.0), (1, Act::Skate, 760.0)] {
            let p = if c == 0 { &mut w.claude } else { &mut w.pals[0] };
            p.act = act;
            p.key = -1;
            p.x = x;
            p.y = H as f32 - 14.0;
            p.t = 0.5;
            p.say = Some(if c == 0 { ("Юху!", 2.0) } else { ("Скоро Новый год!", 2.0) });
        }
        w.count = "До Нового года 4 дн. 03:12:45".into();
        w.big = "С Новым 2027 годом!".into();
        for (t, px) in w.wanted_text() {
            let m = crate::text::raster(&t, px);
            assert!(m.a.iter().any(|a| *a > 200), "текст нарисовался");
            w.text.insert((t, px), m);
        }
        shot(&w, &wins, "party");
    }

    #[test]
    fn rides_picture() {
        let (mut w, wins) = world();
        all_on(&mut w);
        w.cfg.tree = false;
        w.cfg.pal_colors[0] = (150, 120, 210);
        run(&mut w, 60.0, (0.0, 0.0));
        for (c, act, x, t) in [(0, Act::Board, 520.0, 1.35), (1, Act::Tube, 700.0, 0.3)] {
            let p = if c == 0 { &mut w.claude } else { &mut w.pals[0] };
            p.act = act;
            p.x = x;
            p.y = H as f32 - 10.0;
            p.t = t;
        }
        shot(&w, &wins, "rides");
    }

    #[test]
    fn own_phrases_and_english() {
        let (mut w, _) = world();
        w.cfg.speech = true;
        w.cfg.own = vec!["Моя фраза", "Вторая"];
        let said = |w: &mut World| {
            let mut v: Vec<&'static str> = Vec::new();
            for _ in 0..900 * 30 {
                w.step(1.0 / 30.0, (0.0, 0.0));
                if let Some((t, _)) = w.claude.say {
                    if !v.contains(&t) {
                        v.push(t);
                    }
                }
            }
            v
        };
        let v = said(&mut w);
        assert!(v.contains(&"Моя фраза") && v.contains(&"Вторая") && v.len() > 2, "{v:?}");
        w.claude.say = None;
        w.cfg.only_own = true;
        let v = said(&mut w);
        assert!(!v.is_empty() && v.iter().all(|t| w.cfg.own.contains(t)), "{v:?}");
        w.claude.say = None;
        w.cfg.own.clear();
        crate::lang::set(2);
        let v = said(&mut w);
        assert!(!v.is_empty() && v.iter().all(|t| t.is_ascii()), "{v:?}");
        w.say_now("Hello");
        assert_eq!(w.claude.say.unwrap().0, "Hello");
    }

    #[test]
    fn gifts_can_be_clicked_and_opened() {
        let (mut w, _) = world();
        w.cfg.tree = true;
        w.cfg.tree_x = 0.5;
        w.gifts = 3;
        w.sync(&[], &[false]);
        run(&mut w, 2.0, (0.0, 0.0));
        let y = H as f32 - 10.0;
        assert!(!w.press(660.0, y, false) && !w.gift_click, "поверх приложений клики не перехватываем");
        assert!(w.hover(660.0, y, true));
        w.press(660.0, y, true);
        assert!(std::mem::take(&mut w.gift_click) && !w.holding());
        w.gift_opened("Ура");
        assert!(w.gifts == 2 && w.sparks.len() == 90 && w.claude.say.unwrap().0 == "Ура");
        run(&mut w, 4.0, (0.0, 0.0));
        assert!(w.sparks.is_empty());
        w.gifts = 0;
        assert!(!w.hover(660.0, H as f32 - 60.0, true));
    }
}
