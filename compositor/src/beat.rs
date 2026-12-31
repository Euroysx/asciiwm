const BANDS: usize = 16;
const RIPPLE: f32 = 0.16;
const RISE: f32 = 0.03;
const FALL: f32 = 0.34;
const SILENCE: f32 = 0.25;

#[derive(Default)]
pub struct TitleBeat {
    target: [f32; BANDS],
    level: [f32; BANDS],
    usual: [f32; BANDS],
    quiet: f32,
    force: f32,
    age: f32,
    alive: bool,
}

fn bounce(age: f32) -> f32 {
    if age <= 0.0 || age >= RISE + FALL {
        0.0
    } else if age < RISE {
        age / RISE
    } else {
        (1.0 - (age - RISE) / FALL).powi(2)
    }
}

impl TitleBeat {
    pub fn hear(&mut self, levels: &[f32], hit: f32) {
        for (n, target) in self.target.iter_mut().enumerate() {
            *target = levels.get(n).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        }
        self.quiet = 0.0;
        if hit > 0.0 {
            (self.force, self.age) = (hit.min(1.0), 0.0);
        }
        self.alive |= hit > 0.0 || self.target.iter().any(|&t| t > 0.01);
    }

    pub fn alive(&self) -> bool {
        self.alive
    }

    pub fn rest(&mut self) {
        *self = Self::default();
    }

    pub fn step(&mut self, dt: f32) {
        self.quiet += dt;
        self.age += dt;
        if self.quiet > SILENCE {
            self.target = [0.0; BANDS];
        }
        if self.age > RIPPLE + RISE + FALL {
            self.force = 0.0;
        }
        let ease = |from: f32, to: f32, rate: f32| from + (to - from) * (1.0 - (-dt * rate).exp());
        for n in 0..BANDS {
            let to = self.target[n];
            let rate = if to > self.level[n] { 55.0 } else { 11.0 };
            self.level[n] = ease(self.level[n], to, rate);
            self.usual[n] = ease(self.usual[n], to, 1.6);
        }
        self.alive = self.force > 0.0 || self.level.iter().any(|&l| l > 0.012);
    }

    pub fn heat(&self, side: f32) -> f32 {
        let side = side.clamp(0.0, 1.0);
        let band = (side * 11.0) as usize;
        let swing = (self.level[band] - self.usual[band] - 0.04).max(0.0);
        let ripple = self.force * bounce(self.age - side * RIPPLE);
        (ripple * 0.95 + swing * 0.9).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beat_runs_outwards_and_ends() {
        let mut beat = TitleBeat::default();
        assert!(!beat.alive());
        beat.hear(&[], 1.0);
        beat.step(0.04);
        assert!(beat.heat(0.0) > 0.7 && beat.heat(1.0) == 0.0);
        beat.step(0.16);
        assert!(beat.heat(1.0) > 0.7 && beat.heat(1.0) > beat.heat(0.0));
        beat.step(0.4);
        assert!(!beat.alive() && beat.heat(0.5) == 0.0);
    }

    #[test]
    fn a_held_note_stays_dark_and_silence_ends_it() {
        let mut beat = TitleBeat::default();
        for _ in 0..240 {
            beat.hear(&[0.7; BANDS], 0.0);
            beat.step(0.016);
        }
        assert!(beat.alive() && beat.heat(0.5) == 0.0);
        for _ in 0..60 {
            beat.step(0.016);
        }
        assert!(!beat.alive());
    }

    #[test]
    fn strange_levels_are_harmless() {
        let mut beat = TitleBeat::default();
        beat.hear(&[9.0, -4.0], 50.0);
        beat.step(0.03);
        for side in [-1.0, 0.0, 0.5, 1.0, 7.0] {
            assert!((0.0..=1.0).contains(&beat.heat(side)));
        }
    }
}
