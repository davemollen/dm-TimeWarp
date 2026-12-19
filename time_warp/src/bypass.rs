use crate::{
  params::{LinearSmooth, Smoother},
  shared::float_ext::FloatExt,
};

const FADE_TIME_IN_MS: f32 = 1.;

pub struct Bypass {
  mix_factor: LinearSmooth,
  prev_done_activating: bool,
}

impl Bypass {
  pub fn new(sample_rate: f32) -> Self {
    Self {
      mix_factor: LinearSmooth::new(sample_rate, 1000. / FADE_TIME_IN_MS),
      prev_done_activating: false,
    }
  }

  pub fn reset(&mut self) {
    self.mix_factor.reset(1.);
  }

  pub fn set_enabled<F: FnMut()>(&mut self, enabled: bool, mut on_done_activating: F) {
    let done_activating = self.is_done_activating();
    if !self.prev_done_activating && done_activating {
      on_done_activating();
    }
    self.mix_factor.set_target(if enabled { 0. } else { 1. });
    self.prev_done_activating = done_activating;
  }

  pub fn is_done_activating(&self) -> bool {
    self.mix_factor.target == 0. && self.mix_factor.current == 0.
  }

  pub fn process(&mut self, dry: (f32, f32), wet: (f32, f32)) -> (f32, f32) {
    let mix_factor = self.mix_factor.next().cubic_spline_curve();
    (dry.0.mix(wet.0, mix_factor), dry.1.mix(wet.1, mix_factor))
  }
}
