//! Dirty-region tracking for partial QSPI framebuffer updates.
//!
//! Pure, allocation-free, host-testable rectangle math and coalescing.

pub const MAX_DIRTY_RECTS: usize = 8;

/// Signed-origin rectangle bounded to display dimensions (`412x412`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: u16,
    pub h: u16,
}

impl Rect {
    pub const fn new(x: i16, y: i16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    #[inline]
    pub fn right(&self) -> i32 {
        self.x as i32 + self.w as i32
    }

    #[inline]
    pub fn bottom(&self) -> i32 {
        self.y as i32 + self.h as i32
    }

    #[inline]
    pub fn area(&self) -> u32 {
        (self.w as u32) * (self.h as u32)
    }

    #[inline]
    pub fn contains(&self, px: i32, py: i32) -> bool {
        !self.is_empty()
            && px >= self.x as i32
            && px < self.right()
            && py >= self.y as i32
            && py < self.bottom()
    }

    /// Clips this rectangle to `[0, max_w) x [0, max_h)`.
    pub fn clip(&self, max_w: u16, max_h: u16) -> Self {
        if self.is_empty() {
            return Self::default();
        }
        let x0 = (self.x as i32).max(0);
        let y0 = (self.y as i32).max(0);
        let x1 = self.right().min(max_w as i32);
        let y1 = self.bottom().min(max_h as i32);
        if x1 <= x0 || y1 <= y0 {
            Self::default()
        } else {
            Self::new(x0 as i16, y0 as i16, (x1 - x0) as u16, (y1 - y0) as u16)
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        (self.x as i32) < other.right()
            && self.right() > (other.x as i32)
            && (self.y as i32) < other.bottom()
            && self.bottom() > (other.y as i32)
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x0 = (self.x as i32).min(other.x as i32);
        let y0 = (self.y as i32).min(other.y as i32);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::new(x0 as i16, y0 as i16, (x1 - x0) as u16, (y1 - y0) as u16)
    }
}

/// Fixed-capacity dirty rectangle tracker with overlap/efficiency coalescing.
/// Automatically promotes to a full-frame flush when dirty coverage > 60%.
#[derive(Debug, Clone)]
pub struct DirtyTracker {
    rects: [Rect; MAX_DIRTY_RECTS],
    count: usize,
    full_screen: bool,
    screen_w: u16,
    screen_h: u16,
}

impl DirtyTracker {
    pub const fn new(screen_w: u16, screen_h: u16) -> Self {
        Self {
            rects: [Rect::new(0, 0, 0, 0); MAX_DIRTY_RECTS],
            count: 0,
            full_screen: false,
            screen_w,
            screen_h,
        }
    }

    pub fn clear(&mut self) {
        self.count = 0;
        self.full_screen = false;
    }

    pub fn mark_full(&mut self) {
        self.full_screen = true;
        self.count = 0;
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        !self.full_screen && self.count == 0
    }

    #[inline]
    pub fn is_full(&self) -> bool {
        self.full_screen
    }

    pub fn rects(&self) -> &[Rect] {
        if self.full_screen {
            &[]
        } else {
            &self.rects[..self.count]
        }
    }

    pub fn mark(&mut self, rect: Rect) {
        if self.full_screen {
            return;
        }
        let clipped = rect.clip(self.screen_w, self.screen_h);
        if clipped.is_empty() {
            return;
        }

        // Coalesce with an existing rect if overlapping or bounding-box waste <= 25%.
        for i in 0..self.count {
            let existing = self.rects[i];
            let merged = existing.union(&clipped);
            let sum_area = existing.area().saturating_add(clipped.area());
            if existing.intersects(&clipped) || merged.area() <= sum_area.saturating_add(sum_area / 4) {
                self.rects[i] = merged;
                self.check_full_threshold();
                return;
            }
        }

        if self.count < MAX_DIRTY_RECTS {
            self.rects[self.count] = clipped;
            self.count += 1;
            self.check_full_threshold();
        } else {
            // Merge into the slot that adds the least wasted area.
            let mut best_idx = 0;
            let mut best_waste = u32::MAX;
            for i in 0..self.count {
                let merged = self.rects[i].union(&clipped);
                let waste = merged.area().saturating_sub(self.rects[i].area());
                if waste < best_waste {
                    best_waste = waste;
                    best_idx = i;
                }
            }
            self.rects[best_idx] = self.rects[best_idx].union(&clipped);
            self.check_full_threshold();
        }
    }

    fn check_full_threshold(&mut self) {
        let total_screen = (self.screen_w as u32) * (self.screen_h as u32);
        let dirty_area: u32 = self.rects[..self.count].iter().map(|r| r.area()).sum();
        if total_screen > 0 && dirty_area * 10 >= total_screen * 6 {
            self.mark_full();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_and_union_work() {
        let r = Rect::new(-10, 5, 30, 20).clip(412, 412);
        assert_eq!(r, Rect::new(0, 5, 20, 20));
        let u = r.union(&Rect::new(10, 10, 20, 20));
        assert_eq!(u, Rect::new(0, 5, 30, 25));
    }

    #[test]
    fn coalesces_overlapping_rects() {
        let mut dt = DirtyTracker::new(412, 412);
        dt.mark(Rect::new(10, 10, 40, 40));
        dt.mark(Rect::new(30, 30, 40, 40));
        assert_eq!(dt.rects().len(), 1);
        assert_eq!(dt.rects()[0], Rect::new(10, 10, 60, 60));
    }

    #[test]
    fn promotes_to_full_above_60_percent() {
        let mut dt = DirtyTracker::new(100, 100);
        dt.mark(Rect::new(0, 0, 100, 60));
        assert!(dt.is_full());
    }
}
