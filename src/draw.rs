//! Программная отрисовка в буфер BGRA с предумноженной альфой.

pub type Rgb = (u8, u8, u8);

pub const SNOW: Rgb = (255, 255, 255);
pub const SNOW_SHADE: Rgb = (190, 212, 236);
pub const SNOW_EDGE: Rgb = (120, 150, 188);

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

#[inline]
fn div255(v: u32) -> u32 {
    (v + 128 + ((v + 128) >> 8)) >> 8
}

#[inline]
fn over(d: u32, c: Rgb, a: u32) -> u32 {
    let k = 255 - a;
    let ch = |s: u8, sh: u32| (div255(s as u32 * a) + div255(((d >> sh) & 255) * k)).min(255) << sh;
    ch(c.2, 0) | ch(c.1, 8) | ch(c.0, 16) | (a + div255((d >> 24) * k)).min(255) << 24
}

/// Холст одного монитора. Координаты рисования мировые (экранные).
pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub ox: i32,
    pub oy: i32,
    pub dirty: &'a mut Vec<[i32; 4]>,
}

impl Canvas<'_> {
    /// Стирает только то, что было нарисовано в прошлом кадре.
    pub fn clear(&mut self) {
        for [x0, y0, x1, y1] in self.dirty.drain(..) {
            for y in y0..y1 {
                let row = (y * self.w) as usize;
                self.px[row + x0 as usize..row + x1 as usize].fill(0);
            }
        }
    }

    /// Переводит мировой прямоугольник в обрезанный локальный и помечает его грязным.
    fn clip(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) -> Option<[i32; 4]> {
        let r = [
            (x0.floor() as i32 - self.ox).max(0),
            (y0.floor() as i32 - self.oy).max(0),
            (x1.ceil() as i32 - self.ox).min(self.w),
            (y1.ceil() as i32 - self.oy).min(self.h),
        ];
        if r[0] >= r[2] || r[1] >= r[3] {
            return None;
        }
        self.dirty.push(r);
        Some(r)
    }

    #[inline]
    fn put(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        let i = (y * self.w + x) as usize;
        self.px[i] = over(self.px[i], c, (a.clamp(0.0, 1.0) * 255.0) as u32);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        // Округляем края, а не ширину: тогда соседние клетки всегда стыкуются без щелей.
        let (l, t) = (x.round(), y.round());
        let (r, b) = ((x + w).round().max(l + 1.0), (y + h).round().max(t + 1.0));
        if let Some([x0, y0, x1, y1]) = self.clip(l, t, r, b) {
            for py in y0..y1 {
                for px in x0..x1 {
                    self.put(px, py, c, a);
                }
            }
        }
    }

    /// Снежный шар с тенью снизу-справа и тонким контуром (чтобы был виден и на белом).
    pub fn ball(&mut self, cx: f32, cy: f32, r: f32, a: f32) {
        let Some([x0, y0, x1, y1]) = self.clip(cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0) else {
            return;
        };
        for py in y0..y1 {
            for px in x0..x1 {
                let dx = (px + self.ox) as f32 + 0.5 - cx;
                let dy = (py + self.oy) as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let mut c = mix(SNOW, SNOW_SHADE, (dx * 0.35 + dy * 0.9) / r * 0.8 + 0.1);
                    c = mix(c, SNOW_EDGE, (d - r + 1.6).clamp(0.0, 1.0) * 0.55);
                    self.put(px, py, c, cov * a);
                }
            }
        }
    }

    /// Мягкая снежинка с голубоватым ореолом.
    pub fn flake(&mut self, cx: f32, cy: f32, r: f32, a: f32) {
        let hr = r + 1.0;
        let Some([x0, y0, x1, y1]) = self.clip(cx - hr, cy - hr, cx + hr, cy + hr) else {
            return;
        };
        for py in y0..y1 {
            for px in x0..x1 {
                let dx = (px + self.ox) as f32 + 0.5 - cx;
                let dy = (py + self.oy) as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let halo = (hr - d).clamp(0.0, 1.0);
                if halo > 0.0 {
                    let core = (r - d + 0.3).clamp(0.0, 1.0);
                    self.put(px, py, mix(SNOW_EDGE, SNOW, core), a * (halo * 0.4 + core * 0.6));
                }
            }
        }
    }

    /// Отрезок с круглыми концами.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Rgb) {
        let r = w / 2.0;
        let Some([x0, y0, x1, y1]) = self.clip(
            a.0.min(b.0) - r - 1.0,
            a.1.min(b.1) - r - 1.0,
            a.0.max(b.0) + r + 1.0,
            a.1.max(b.1) + r + 1.0,
        ) else {
            return;
        };
        let (vx, vy) = (b.0 - a.0, b.1 - a.1);
        let len2 = (vx * vx + vy * vy).max(0.001);
        for py in y0..y1 {
            for px in x0..x1 {
                let qx = (px + self.ox) as f32 + 0.5 - a.0;
                let qy = (py + self.oy) as f32 + 0.5 - a.1;
                let t = ((qx * vx + qy * vy) / len2).clamp(0.0, 1.0);
                let d = ((qx - vx * t).powi(2) + (qy - vy * t).powi(2)).sqrt();
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.put(px, py, c, cov);
                }
            }
        }
    }

    /// Пиксельный рисунок из строк: любой символ кроме пробела закрашивается.
    pub fn glyph(&mut self, rows: &[&str], x: f32, y: f32, p: f32, c: Rgb) {
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                if ch != b' ' {
                    self.rect(x + i as f32 * p, y + j as f32 * p, p, p, c, 1.0);
                }
            }
        }
    }

    /// Столбик сугроба шириной 1 px от `top` до `bottom`.
    pub fn drift_column(&mut self, x: i32, top: f32, bottom: f32) {
        let lx = x - self.ox;
        if lx < 0 || lx >= self.w {
            return;
        }
        let y0 = ((top - 1.0).floor() as i32 - self.oy).max(0);
        let y1 = (bottom.ceil() as i32 - self.oy).min(self.h);
        for y in y0..y1 {
            let d = (y + self.oy) as f32 + 0.5 - top;
            if d < -0.5 {
                self.put(lx, y, SNOW_EDGE, (1.5 + d) * 0.35);
            } else {
                self.put(lx, y, mix(SNOW, SNOW_SHADE, (d - 2.0) / 26.0), d + 0.5);
            }
        }
    }

    /// Мягкое свечение.
    pub fn glow(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, a: f32) {
        let Some([x0, y0, x1, y1]) = self.clip(cx - r, cy - r, cx + r, cy + r) else {
            return;
        };
        for py in y0..y1 {
            for px in x0..x1 {
                let dx = (px + self.ox) as f32 + 0.5 - cx;
                let dy = (py + self.oy) as f32 + 0.5 - cy;
                let k = 1.0 - (dx * dx + dy * dy).sqrt() / r;
                if k > 0.0 {
                    self.put(px, py, c, a * k * k);
                }
            }
        }
    }

    /// Готовая надпись.
    pub fn mask(&mut self, m: &crate::text::Mask, x: f32, y: f32, c: Rgb, a: f32) {
        let (x, y) = (x.round(), y.round());
        let Some([x0, y0, x1, y1]) = self.clip(x, y, x + m.w as f32, y + m.h as f32) else {
            return;
        };
        for py in y0..y1 {
            let row = (py + self.oy - y as i32) * m.w;
            for px in x0..x1 {
                let v = m.a[(row + px + self.ox - x as i32) as usize];
                if v > 0 {
                    self.put(px, py, c, a * v as f32 / 255.0);
                }
            }
        }
    }

    pub fn mark(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.clip(x0, y0, x1, y1);
    }
}
