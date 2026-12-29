use crate::shared::phasor::Phasor;

#[derive(Clone)]
pub struct StartPositionPhasor {
  phasor: Phasor,
  offset: f64,
}

impl StartPositionPhasor {
  pub fn new(sample_rate: f32) -> Self {
    Self {
      phasor: Phasor::new(sample_rate as f64),
      offset: 0.,
    }
  }

  pub fn process(&mut self, freq: f64, speed: f64, stretch: f64, is_in_granular_mode: bool) -> f32 {
    let freq = Self::get_freq(freq, speed, stretch, is_in_granular_mode);
    (self.phasor.process(freq) + self.offset).fract() as f32
  }

  pub fn advance(
    &mut self,
    freq: f64,
    speed: f64,
    stretch: f64,
    is_in_granular_mode: bool,
    steps: usize,
  ) {
    let freq = Self::get_freq(freq, speed, stretch, is_in_granular_mode);
    for _ in 0..steps {
      self.phasor.process(freq);
    }
  }

  fn get_freq(freq: f64, speed: f64, stretch: f64, is_in_granular_mode: bool) -> f64 {
    if is_in_granular_mode {
      freq * (stretch - 1.)
    } else {
      freq * (speed * stretch.signum() - 1.)
    }
  }

  pub fn reset(&mut self, offset: f32) {
    self.phasor.reset();
    self.offset = offset as f64;
  }
}
