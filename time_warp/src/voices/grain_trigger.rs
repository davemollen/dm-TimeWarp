use crate::shared::{delta::Delta, phasor::Phasor};

#[derive(Clone)]
pub struct GrainTrigger {
  phasor: Phasor,
  delta: Delta,
}

impl GrainTrigger {
  pub fn new(sample_rate: f32) -> Self {
    Self {
      phasor: Phasor::new(sample_rate as f64),
      delta: Delta::new(),
    }
  }

  pub fn reset(&mut self) {
    self.phasor.reset();
    self.delta.reset();
  }

  pub fn process(&mut self, freq: f64, reset: bool) -> bool {
    if reset {
      self.phasor.reset();
      self.delta.reset();
      return true;
    }
    let phase = self.phasor.process(freq);
    self.delta.process(phase) < 0.
  }

  /// Skips `steps` samples; false if one of them triggers a grain
  pub fn try_advance(&mut self, freq: f64, steps: usize) -> bool {
    (0..steps).all(|_| !self.process(freq, false))
  }
}
