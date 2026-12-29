mod grain;
use {
  super::Timing,
  crate::{delay_line::DelayLine, CHUNK, MAX_DENSITY},
  grain::Grain,
};

const GRAIN_COUNT: usize = MAX_DENSITY as usize + 4; // extra grains to allow for speed changes without voice stealing

#[derive(Clone)]
pub struct Grains {
  grains: [Grain; GRAIN_COUNT],
  gain: f32,
}

impl Grains {
  pub fn new() -> Self {
    Self {
      grains: [Grain::new(); GRAIN_COUNT],
      gain: 1.,
    }
  }

  pub fn reset(&mut self) {
    self.grains.iter_mut().for_each(|grain| grain.reset());
  }

  pub fn get_gain(&self) -> f32 {
    self.gain
  }

  pub fn process(
    &mut self,
    delay_line: &DelayLine,
    trigger: bool,
    scan: f32,
    spray: f32,
    stereo: f32,
    time: f32,
    start_position_phase: f32,
    speed: f64,
    is_reversed: bool,
    timing: &Timing,
  ) -> (f32, f32) {
    if trigger {
      let inactive_grain = self.grains.iter_mut().find(|grain| !grain.is_active());
      match inactive_grain {
        Some(grain) => {
          grain.set_parameters(scan, spray, stereo, time, start_position_phase, is_reversed)
        }
        _ => {}
      }
    }

    let ((left, right), _) = self.process_grains::<1>(delay_line, time, speed, timing);
    (left[0], right[0])
  }

  /// process() for CHUNK samples in which no grain starts: the sound and its gain.
  /// None, with nothing changed, if a grain has to go sample by sample.
  pub fn process_chunk(
    &mut self,
    delay_line: &DelayLine,
    time: f32,
    speed: f64,
    timing: &Timing,
  ) -> Option<(([f32; CHUNK], [f32; CHUNK]), [f32; CHUNK])> {
    self
      .grains
      .iter()
      .filter(|grain| grain.is_active())
      .all(|grain| grain.has_chunk::<CHUNK>(delay_line, time as f64, speed, timing))
      .then(|| self.process_grains(delay_line, time, speed, timing))
  }

  #[inline(always)]
  fn process_grains<const N: usize>(
    &mut self,
    delay_line: &DelayLine,
    time: f32,
    speed: f64,
    timing: &Timing,
  ) -> (([f32; N], [f32; N]), [f32; N]) {
    let mut out = ([0.; N], [0.; N]);
    let mut gain = [0.; N];
    for grain in self.grains.iter_mut().filter(|grain| grain.is_active()) {
      grain.process(delay_line, time as f64, speed, timing, &mut out, &mut gain);
    }
    self.gain = gain[N - 1];
    (out, gain)
  }
}
