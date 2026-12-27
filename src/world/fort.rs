//! Снежная крепость и правила, где персонажам можно строить.

use super::*;
use crate::draw::{SNOW_EDGE, SNOW_SHADE};

pub const COLS: usize = 7;
/// Готовая стена с зубцами, в блоках.
const FULL: [u8; COLS] = [3, 2, 3, 2, 3, 2, 3];
const LIFE: f32 = 900.0;
const BUILT: &[&str] = &["Крепость готова!", "К обороне!"];
const LOST: &[&str] = &["Моя крепость!", "Стена пала!"];

pub struct Fort {
    id: u32,
    key: isize,
    /// Центр стены от левого края поверхности.
    off: f32,
    h: [u8; COLS],
    age: f32,
    pub(super) done: bool,
}

impl World {
    // ---------- где можно строить ----------

    /// Участок поверхности, где разрешено строить, внутри отрезка lo..hi.
    pub(super) fn build_zone(&self, i: usize, lo: f32, hi: f32) -> Option<(f32, f32)> {
        let f = &self.surfaces[i];
        let c = &self.cfg;
        if (c.build_where == 1 && !f.ground) || (c.build_where == 2 && f.ground) {
            return None;
        }
        let mid = (lo + hi) / 2.0;
        let m = self.mons.iter().find(|m| mid >= m.l && mid < m.r)?;
        let known = self.mons.iter().any(|m| m.id + 1 == c.build_mon);
        if c.build_mon != 0 && known && m.id + 1 != c.build_mon {
            return None;
        }
        if !f.ground {
            return Some((lo, hi));
        }
        let (a, b) = (c.build_from.min(c.build_to), c.build_from.max(c.build_to));
        let (a, b) = (lo.max(m.l + (m.r - m.l) * a), hi.min(m.l + (m.r - m.l) * b));
        (b - a > 90.0 * self.s).then_some((a, b))
    }

    /// Ведёт персонажа туда, где строить можно. true, если он уже на месте.
    pub(super) fn reach_zone(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32) -> Option<(f32, f32)> {
        if let Some((a, b)) = self.build_zone(i, lo, hi) {
            if c.x >= a && c.x <= b {
                c.tries = 0;
                return Some((a, b));
            }
            c.tx = self.rng.range(a + (b - a) * 0.3, a + (b - a) * 0.7);
            c.act = Act::Walk;
        } else if self.cfg.build_where == 2 || !self.surfaces[i].ground {
            self.hop(c, if self.cfg.build_where == 2 { None } else { Some(NO_KEY) });
        } else {
            // Нужен другой экран: идём к его стороне и перепрыгиваем.
            let to = self.mons.iter().find(|m| m.id + 1 == self.cfg.build_mon).map(|m| (m.l + m.r) / 2.0);
            let edge = if to.is_some_and(|x| x > c.x) { hi } else { lo };
            if (edge - c.x).abs() > 12.0 {
                c.tx = edge;
                c.act = Act::Walk;
            } else {
                self.hop(c, Some(NO_KEY));
            }
        }
        c.tries += 1;
        if c.tries > 12 {
            c.tries = 0;
            c.asked_build = false;
            c.asked_fort = false;
            c.next_build = 40.0;
            c.next_fort = 90.0;
        }
        None
    }

    // ---------- крепость ----------

    fn block(&self) -> (f32, f32) {
        let k = self.s * self.cfg.size;
        (13.0 * k, 10.5 * k)
    }

    /// Левый край и основание стены, если её сейчас видно.
    fn fort_at(&self, f: &Fort) -> Option<(f32, f32)> {
        let s = self.surfaces.iter().find(|s| s.key == f.key)?;
        let x = s.x + f.off;
        (s.open(x) && !s.bare).then(|| (x - self.block().0 * COLS as f32 / 2.0, s.foot(x) + 2.0))
    }

    pub fn ask_fort(&mut self, who: u8) {
        let c = self.actor(who);
        c.asked_fort = true;
        c.next_fort = 0.0;
        if matches!(c.act, Act::Sleep | Act::Idle | Act::Walk | Act::Dance) {
            c.act = Act::Idle;
            c.dur = 0.0;
        }
    }

    pub(super) fn step_forts(&mut self, dt: f32) {
        for f in &mut self.forts {
            f.age += dt;
        }
        let keys: Vec<isize> = self.surfaces.iter().map(|s| s.key).collect();
        self.forts.retain(|f| f.age < LIFE && keys.contains(&f.key) && !(f.done && f.h.iter().all(|h| *h == 0)));
    }

    /// Снежок попал в стену: верхний блок в этом месте разлетается.
    pub(super) fn fort_stops(&mut self, x: f32, y: f32, r: f32) -> bool {
        let (bw, bh) = self.block();
        for n in 0..self.forts.len() {
            let Some((x0, y0)) = self.fort_at(&self.forts[n]) else { continue };
            let k = ((x - x0) / bw).floor();
            if k < 0.0 || k >= COLS as f32 {
                continue;
            }
            let h = &mut self.forts[n].h[k as usize];
            let top = y0 - *h as f32 * bh;
            if *h > 0 && y + r > top && y - r < y0 {
                *h -= 1;
                self.puff(x, top, 16, 170.0);
                return true;
            }
        }
        false
    }

    /// Начать новую крепость или помочь достроить чужую. true, если есть чем заняться.
    pub(super) fn fort_work(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32) -> bool {
        let closed = self.surfaces[i].bare || self.mon_at(c.x, c.y).is_some_and(|m| m.full);
        if closed {
            if c.asked_fort {
                self.talk(c, fest::CANT);
            }
            c.asked_fort = false;
            return false;
        }
        let wall = self.block().0 * COLS as f32;
        let (key, sx) = (self.surfaces[i].key, self.surfaces[i].x);
        if let Some(f) = self.forts.iter().find(|f| f.key == key && !f.done) {
            let mid = sx + f.off;
            let side = if c.x < mid { -1.0 } else { 1.0 };
            let at = (mid + side * (wall / 2.0 + 30.0 * self.s)).clamp(lo, hi);
            if (mid - c.x).abs() < 600.0 * self.s {
                c.man = f.id;
                c.dir = -side;
                c.tx = at;
                c.act = if (at - c.x).abs() < 14.0 * self.s { Act::Fort } else { Act::Walk };
                return true;
            }
        }
        let asked = c.asked_fort;
        if !(asked || (self.cfg.fort && c.next_fort <= 0.0 && self.forts.is_empty())) {
            return false;
        }
        if !self.falling && !asked && self.surfaces[i].snow_near(c.x, 160.0 * self.s) < 700.0 * self.s {
            c.next_fort = 40.0;
            return false;
        }
        let Some((a, b)) = self.reach_zone(c, i, lo, hi) else { return true };
        let need = wall / 2.0 + 34.0 * self.s;
        let right = c.x + need + wall / 2.0 < b;
        let left = c.x - need - wall / 2.0 > a;
        if !right && !left {
            c.next_fort = 60.0;
            if asked {
                self.talk(c, fest::CANT);
            }
            c.asked_fort = false;
            return false;
        }
        c.dir = if right && (!left || c.dir > 0.0) { 1.0 } else { -1.0 };
        c.asked_fort = false;
        self.forts.truncate(1);
        let id = self.next_id;
        self.next_id += 1;
        self.forts.push(Fort { id, key, off: c.x + c.dir * need - sx, h: [0; COLS], age: 0.0, done: false });
        c.man = id;
        c.tx = c.x;
        c.act = Act::Fort;
        true
    }

    /// Строит стену или обороняется за ней.
    pub(super) fn step_fort_act(&mut self, c: &mut Claude, i: usize, lo: f32, hi: f32, dt: f32) {
        let s = self.s;
        let Some(n) = self.forts.iter().position(|f| f.id == c.man && f.key == self.surfaces[i].key).filter(|_| !self.surfaces[i].bare) else {
            if c.act == Act::Guard {
                self.talk(c, LOST);
                c.emote = Some((Emote::Anger, 1.5));
            }
            c.act = Act::Idle;
            c.t = 0.0;
            c.dur = 1.0;
            c.next_fort = self.rng.range(150.0, 400.0);
            return;
        };
        let mid = self.surfaces[i].x + self.forts[n].off;
        if c.act == Act::Fort {
            c.step += dt * 7.5;
            if self.forts[n].done {
                c.act = Act::Guard;
                c.t = 0.0;
                c.phase = 0;
                c.dur = self.rng.range(24.0, 45.0);
                return;
            }
            if c.t > 0.42 {
                c.t = 0.0;
                if !self.falling {
                    self.surfaces[i].dig(c.x, 120.0 * s, 0.7 * s);
                }
                let f = &mut self.forts[n];
                // Кладём снизу вверх, начиная со стороны строителя.
                let order: Vec<usize> = if c.dir > 0.0 { (0..COLS).collect() } else { (0..COLS).rev().collect() };
                if let Some(k) = order.into_iter().filter(|&k| f.h[k] < FULL[k]).min_by_key(|&k| f.h[k]) {
                    f.h[k] += 1;
                    let (bw, bh) = self.block();
                    let (x, y) = (mid + (k as f32 - 3.0) * bw, c.y - self.forts[n].h[k] as f32 * bh);
                    self.puff(x, y, 2, 60.0);
                }
                if self.forts[n].h == FULL {
                    self.forts[n].done = true;
                    c.next_fort = self.rng.range(200.0, 420.0);
                    self.talk(c, BUILT);
                }
            }
            return;
        }
        // Оборона: перебегает за стену, прячется и выглядывает.
        let at = (mid + (c.who as f32 % 3.0 - 1.0) * 26.0 * s).clamp(lo.min(c.x), hi.max(c.x));
        let d = at - c.x;
        let v = 130.0 * s * dt;
        if d.abs() > v {
            c.x += d.signum() * v;
            c.dir = d.signum();
            c.step += dt * 12.0;
            c.t = 0.0;
        } else {
            c.dir = if self.cursor.0 > c.x { 1.0 } else { -1.0 };
            let turn = (c.t / 3.4) as usize;
            let near = (self.cursor.0 - c.x).hypot(self.cursor.1 - c.y) < 1000.0 * s;
            if c.t % 3.4 > 2.8 && c.phase <= turn {
                c.phase = turn + 1;
                if self.cfg.fights && near && self.rng.f() < 0.75 {
                    let (x, y) = (c.x + c.dir * 24.0 * s, c.y - 44.0 * s);
                    self.throw_at(x, y, self.cursor, 1000.0, c.who, true);
                }
            }
        }
        if c.t > c.dur {
            c.act = Act::Happy;
            c.t = 0.0;
            c.dur = 1.2;
        }
    }

    /// Снежок по навесной траектории. `fuse`: разлетается у цели, а не летит дальше.
    pub(super) fn throw_at(&mut self, x: f32, y: f32, to: (f32, f32), speed: f32, by: u8, fuse: bool) {
        let s = self.s;
        let (dx, dy) = (to.0 - x, to.1 - y);
        let t = ((dx * dx + dy * dy).sqrt() / (speed * s)).clamp(0.35, 0.95);
        let vy = (dy - 0.5 * GRAVITY * s * t * t) / t;
        self.balls.push(Ball { x, y, vx: dx / t, vy, r: 7.0 * s, gentle: false, fuse: fuse.then_some(t), by });
    }

    pub(super) fn draw_forts(&self, cv: &mut Canvas) {
        let (bw, bh) = self.block();
        for f in &self.forts {
            let Some((x0, y0)) = self.fort_at(f) else { continue };
            let fade = ((LIFE - f.age) / 20.0).clamp(0.0, 1.0);
            for (k, h) in f.h.iter().enumerate() {
                for j in 0..*h {
                    // Кладка со сдвигом через ряд.
                    let x = x0 + k as f32 * bw;
                    let y = y0 - (j + 1) as f32 * bh;
                    let tone = crate::draw::mix(SNOW, SNOW_SHADE, 0.18 + 0.16 * ((k + j as usize) % 2) as f32 + 0.12 * (2 - j.min(2)) as f32);
                    cv.rect(x, y, bw, bh, SNOW_EDGE, 0.75 * fade);
                    cv.rect(x + 1.0, y + 1.0, bw - 2.0, bh - 2.0, tone, fade);
                    cv.rect(x + 1.0, y + 1.0, bw - 2.0, bh * 0.22, SNOW, fade);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{run, shot, world, H};
    use super::*;

    #[test]
    fn builds_guards_and_loses_a_fort() {
        for seed in 1..25u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 7919);
            w.sync(&[], &[false]);
            w.cfg.build = false;
            w.cfg.shovel = false;
            w.claude.x = 600.0;
            w.claude.y = 650.0;
            run(&mut w, 0.7, (900.0, 300.0));
            w.ask_fort(0);
            let mut threw = false;
            let mut hid = false;
            for _ in 0..40 * 30 {
                w.step(1.0 / 30.0, (900.0, 400.0));
                hid |= w.claude.act == Act::Guard;
                threw |= hid && w.balls.iter().any(|b| b.by == 0);
                if seed == 1 && hid && w.claude.t > 1.0 && w.claude.t < 1.04 {
                    shot(&w, &wins, "fort");
                }
            }
            assert!(hid && threw, "seed {seed}: построил и отбивается");
            assert!(w.forts[0].done);
            // Обстрел сверху разбирает стену. Клод отходит, чтобы не закрывать её головой.
            w.claude_on = false;
            for _ in 0..250 {
                let x = w.surfaces[0].x + w.forts.first().map_or(0.0, |f| f.off) + w.rng.range(-46.0, 46.0);
                w.balls.push(Ball { x, y: H as f32 - 90.0, vx: 0.0, vy: 500.0, r: 8.0, gentle: false, fuse: None, by: USER });
                run(&mut w, 0.3, (0.0, 0.0));
                if w.forts.is_empty() {
                    break;
                }
            }
            assert!(w.forts.is_empty(), "seed {seed}: стена разбита");
        }
    }

    #[test]
    fn builds_only_in_the_chosen_place() {
        for seed in 1..20u64 {
            let (mut w, wins) = world();
            w.rng = Rng(seed * 104729);
            w.cfg.shovel = false;
            w.cfg.fort = true;
            w.cfg.build_where = 1;
            w.cfg.build_from = 0.6;
            w.cfg.build_to = 0.95;
            let mut built = 0;
            for i in 0..500 * 30 {
                w.step(1.0 / 30.0, (0.0, 0.0));
                if i % 900 == 0 {
                    w.claude.next_build = 0.0;
                    w.sync(&wins, &[false]);
                }
                for m in &w.men {
                    built += 1;
                    assert!(m.key == -1 && m.off > 1280.0 * 0.6 - 30.0 && m.off < 1280.0 * 0.95 + 30.0, "seed {seed}: {}", m.off);
                }
                for f in &w.forts {
                    assert!(f.key == -1 && f.off > 1280.0 * 0.6 - 30.0, "seed {seed}");
                }
            }
            assert!(built > 0, "seed {seed}");
        }
        let (mut w, _) = world();
        w.cfg.build_where = 2;
        w.claude.next_build = 0.0;
        for _ in 0..240 * 30 {
            w.step(1.0 / 30.0, (0.0, 0.0));
            assert!(w.men.iter().all(|m| m.key > 0), "только на окнах");
        }
        assert!(!w.men.is_empty());
    }
}
