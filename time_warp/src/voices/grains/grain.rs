use crate::{
  delay_line::{DelayLine, Interpolation},
  shared::float_ext::FloatExt,
  CHUNK,
};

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

  pub fn process(
    &mut self,
    delay_line: &DelayLine,
    time: f64,
    phase_step_size: f64,
    speed: f64,
    window_factor: f64,
    fade_factor: f64,
    fade_offset: f64,
    position_step: f64,
  ) -> (f32, f32, f32) {
    let speed = self.get_speed(speed);
    let position_a = Self::wrap(self.position) * 2.;
    let position_b = Self::wrap(self.position + 0.5) * 2.;
    let position_a_fade = Self::get_playhead_fade(position_a, fade_factor, fade_offset);
    let position_b_fade = 1. - position_a_fade;
    let grain_fade = self.get_grain_fade(window_factor);
    let next_phase = self.phase + phase_step_size;
    if next_phase < 1. {
      self.phase = next_phase;
    } else {
      self.is_active = false;
    }

    self.position += position_step * speed;
    let delay_out = Self::read_from_delay(
      delay_line,
      time,
      position_a,
      position_b,
      grain_fade,
      position_a_fade,
      position_b_fade,
    );
    (delay_out * self.gain.0, delay_out * self.gain.1, grain_fade)
  }

  /// Is this grain's next chunk one uninterrupted glide?
  pub fn is_steady(&self, phase_step_size: f64, position_step: f64, speed: f64) -> bool {
    let n = CHUNK as f64;
    let half = self.position + 0.5;
    let end = position_step * self.get_speed(speed) * n;
    self.phase + phase_step_size * n < 1.
      && self.position.floor() == (self.position + end).floor()
      && half.floor() == (half + end).floor()
  }

  fn get_speed(&self, speed: f64) -> f64 {
    (if self.is_reversed {
      1. + speed
    } else {
      1. - speed
    }) * 0.5
  }

  /// process() for CHUNK samples of a steady grain. Adds to `out` and `gain`; false, with nothing
  /// changed, if it plays too close to the write head.
  #[inline(always)]
  pub fn add_chunk(
    &self,
    delay_line: &DelayLine,
    time: f64,
    phase_step_size: f64,
    speed: f64,
    window_factor: f64,
    fade_factor: f64,
    fade_offset: f64,
    position_step: f64,
    out: &mut ([f32; CHUNK], [f32; CHUNK]),
    gain: &mut [f32; CHUNK],
  ) -> bool {
    let step = position_step * self.get_speed(speed) * 2.;
    let position_a = Self::wrap(self.position) * 2.;
    let position_b = Self::wrap(self.position + 0.5) * 2.;
    let (Some((ax, ay, am)), Some((bx, by, bm))) = (
      delay_line.read_chunk(position_a * time, step * time),
      delay_line.read_chunk(position_b * time, step * time),
    ) else {
      return false;
    };

    let grain_in = (self.phase * window_factor) as f32;
    let grain_out = ((1. - self.phase) * window_factor) as f32;
    let grain_step = (phase_step_size * window_factor) as f32;
    let head_in = (position_a * fade_factor) as f32;
    let head_out = ((fade_offset - position_a) * fade_factor) as f32;
    let head_step = (step * fade_factor) as f32;
    for i in 0..CHUNK {
      let n = i as f32;
      let grain_fade = ((grain_in + n * grain_step).min(1.) * (grain_out - n * grain_step).min(1.))
        .cubic_spline_curve();
      let a_fade = ((head_in + n * head_step).min(1.)
        * (head_out - n * head_step).min(1.).max(0.))
      .cubic_spline_curve();
      let a = ax[i] + (ay[i] - ax[i]) * am[i];
      let b = bx[i] + (by[i] - bx[i]) * bm[i];
      let sound = a * a_fade.min(grain_fade) + b * (1. - a_fade).min(grain_fade);
      out.0[i] += sound * self.gain.0;
      out.1[i] += sound * self.gain.1;
      gain[i] += grain_fade;
    }
    true
  }

  pub fn advance_chunk(&mut self, phase_step_size: f64, position_step: f64, speed: f64) {
    self.position += position_step * self.get_speed(speed) * CHUNK as f64;
    self.phase += phase_step_size * CHUNK as f64;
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

  fn read_from_delay(
    delay_line: &DelayLine,
    time: f64,
    position_a: f64,
    position_b: f64,
    grain_fade: f32,
    position_a_fade: f32,
    position_b_fade: f32,
  ) -> f32 {
    let time_a = position_a * time;
    let time_b = position_b * time;

    delay_line
        .read(time_a, Interpolation::Linear)
         * position_a_fade.min(grain_fade) // take the minimum of both fades to prevent audible decreasing gain
         + delay_line
            .read(time_b, Interpolation::Linear)
            * position_b_fade.min(grain_fade)
  }

  pub fn is_active(&self) -> bool {
    self.is_active
  }

  fn get_grain_fade(&self, window_factor: f64) -> f32 {
    let fade_in = (self.phase * window_factor).min(1.);
    let fade_out = ((1. - self.phase) * window_factor).min(1.);
    let fade = fade_in * fade_out;
    fade.cubic_spline_curve() as f32
  }

  fn get_playhead_fade(position: f64, fade_factor: f64, fade_offset: f64) -> f32 {
    let fade =
      (position * fade_factor).min(1.) * ((fade_offset - position) * fade_factor).clamp(0., 1.);
    fade.cubic_spline_curve() as f32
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
