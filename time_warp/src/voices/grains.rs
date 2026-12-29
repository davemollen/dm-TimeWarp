mod grain;
use {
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
    phase_step_size: f64,
    speed: f64,
    is_reversed: bool,
    window_factor: f64,
    fade_factor: f64,
    fade_offset: f64,
    position_step: f64,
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

    let (grains_left, grains_right, gain) = self
      .grains
      .iter_mut()
      .filter(|grain| grain.is_active())
      .fold(
        (0., 0., 0.),
        |(left_output, right_output, acc_gain), grain| {
          let (left_grain, right_grain, grain_gain) = grain.process(
            delay_line,
            time as f64,
            phase_step_size,
            speed,
            window_factor,
            fade_factor,
            fade_offset,
            position_step,
          );
          (
            left_output + left_grain,
            right_output + right_grain,
            acc_gain + grain_gain,
          )
        },
      );

    self.gain = gain;

    (grains_left, grains_right)
  }

  /// process() for CHUNK samples in which no grain starts or ends: the sound and its gain.
  /// None, with nothing changed, if a grain has to go sample by sample.
  pub fn process_chunk(
    &mut self,
    delay_line: &DelayLine,
    time: f32,
    phase_step_size: f64,
    speed: f64,
    window_factor: f64,
    fade_factor: f64,
    fade_offset: f64,
    position_step: f64,
  ) -> Option<(([f32; CHUNK], [f32; CHUNK]), [f32; CHUNK])> {
    let mut out = ([0.; CHUNK], [0.; CHUNK]);
    let mut gain = [0.; CHUNK];
    let active = || self.grains.iter().filter(|grain| grain.is_active());
    if !active().all(|grain| grain.is_steady(phase_step_size, position_step, speed)) {
      return None;
    }
    for grain in active() {
      if !grain.add_chunk(
        delay_line,
        time as f64,
        phase_step_size,
        speed,
        window_factor,
        fade_factor,
        fade_offset,
        position_step,
        &mut out,
        &mut gain,
      ) {
        return None;
      }
    }
    for grain in self.grains.iter_mut().filter(|grain| grain.is_active()) {
      grain.advance_chunk(phase_step_size, position_step, speed);
    }
    self.gain = gain[CHUNK - 1];
    Some((out, gain))
  }
}
