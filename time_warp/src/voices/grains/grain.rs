use crate::{delay_line::DelayLine, shared::float_ext::FloatExt, voices::Timing};

#[derive(Clone, Copy)]
pub struct Grain {
  phase: f64,
  position: f64,
  gain: (f32, f32),
  is_reversed: bool,
  is_active: bool,
}

impl Grain {
  pub fn new() -> Self {
    Self {
      phase: 0.,
      position: 0.,
      gain: (0.5, 0.5),
      is_reversed: false,
      is_active: false,
    }
  }

  /// Can the next N samples be played in one go? Not if the grain ends, one of its playheads
  /// jumps or it plays too close to the write head.
  pub fn has_chunk<const N: usize>(
    &self,
    delay_line: &DelayLine,
    time: f64,
    speed: f64,
    timing: &Timing,
  ) -> bool {
    let step = timing.position_step * self.get_speed(speed);
    let end = self.position + step * N as f64;
    let (position_a, position_b) = self.get_positions();
    self.phase + timing.phase_step_size * (N as f64) < 1.
      && self.position.floor() == end.floor()
      && (self.position + 0.5).floor() == (end + 0.5).floor()
      && delay_line.has_chunk::<N>(position_a * time, step * 2. * time)
      && delay_line.has_chunk::<N>(position_b * time, step * 2. * time)
  }

  /// Adds the next N samples to `out` and their fades to `gain`
  #[inline(always)]
  pub fn process<const N: usize>(
    &mut self,
    delay_line: &DelayLine,
    time: f64,
    speed: f64,
    timing: &Timing,
    out: &mut ([f32; N], [f32; N]),
    gain: &mut [f32; N],
  ) {
    let Timing {
      phase_step_size,
      window_factor,
      fade_factor,
      fade_offset,
      position_step,
      ..
    } = *timing;
    let step = position_step * self.get_speed(speed);
    let (position_a, position_b) = self.get_positions();
    let a = delay_line.read_chunk::<N>(position_a * time, step * 2. * time);
    let b = delay_line.read_chunk::<N>(position_b * time, step * 2. * time);

    let grain_in = (self.phase * window_factor) as f32;
    let grain_out = ((1. - self.phase) * window_factor) as f32;
    let grain_step = (phase_step_size * window_factor) as f32;
    let a_in = (position_a * fade_factor) as f32;
    let a_out = ((fade_offset - position_a) * fade_factor) as f32;
    let a_step = (step * 2. * fade_factor) as f32;
    for i in 0..N {
      let n = i as f32;
      let grain_fade = Self::get_fade(grain_in + n * grain_step, grain_out - n * grain_step);
      let a_fade = Self::get_fade(a_in + n * a_step, a_out - n * a_step);
      // take the minimum of both fades to prevent audible decreasing gain
      let delay_out = a[i] * a_fade.min(grain_fade) + b[i] * (1. - a_fade).min(grain_fade);
      out.0[i] += delay_out * self.gain.0;
      out.1[i] += delay_out * self.gain.1;
      gain[i] += grain_fade;
    }

    self.position += step * N as f64;
    let next_phase = self.phase + phase_step_size * N as f64;
    if next_phase < 1. {
      self.phase = next_phase;
    } else {
      self.is_active = false;
    }
  }

  pub fn reset(&mut self) {
    self.phase = 0.;
    self.position = 0.;
    self.is_active = false;
  }

  pub fn set_parameters(
    &mut self,
    scan: f32,
    spray: f32,
    stereo: f32,
    time: f32,
    start_position_phase: f32,
    is_reversed: bool,
  ) {
    let spray = fastrand::f32() * spray / time;

    self.phase = 0.;
    self.position = (1. - (scan + spray + start_position_phase).fract() * 0.5) as f64;
    self.is_active = true;
    self.is_reversed = is_reversed;
    self.set_panning(stereo);
  }

  pub fn is_active(&self) -> bool {
    self.is_active
  }

  fn get_speed(&self, speed: f64) -> f64 {
    (if self.is_reversed {
      1. + speed
    } else {
      1. - speed
    }) * 0.5
  }

  fn get_positions(&self) -> (f64, f64) {
    (
      Self::wrap(self.position) * 2.,
      Self::wrap(self.position + 0.5) * 2.,
    )
  }

  #[inline(always)]
  fn get_fade(fade_in: f32, fade_out: f32) -> f32 {
    (fade_in.min(1.) * fade_out.min(1.).max(0.)).cubic_spline_curve()
  }

  fn wrap(x: f64) -> f64 {
    x - x.floor()
  }

  fn set_panning(&mut self, stereo: f32) {
    if stereo == 0. {
      self.gain = (0.5, 0.5);
      return;
    }
    if stereo == 1. {
      self.gain = if fastrand::bool() { (1., 0.) } else { (0., 1.) };
      return;
    }

    if stereo > 0.8 {
      let stereo_factor = (stereo - 0.8) * 2.5;
      let hard_panning = if fastrand::bool() { 1. } else { 0. };
      let random_panning = (fastrand::f32() - 0.5) + 0.5;
      let panning = random_panning.mix(hard_panning, stereo_factor);
      self.gain = (panning, 1. - panning)
    } else {
      let stereo_factor = stereo * 1.25;
      let panning = (fastrand::f32() - 0.5) * stereo_factor + 0.5;
      self.gain = (panning, 1. - panning);
    }
  }
}
