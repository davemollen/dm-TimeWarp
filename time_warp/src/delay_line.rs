use std::{f32::consts::PI, mem};

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub enum Interpolation {
  Step,
  Linear,
  Cosine,
  Cubic,
  Spline,
}

#[derive(Clone)]
pub struct DelayLine {
  buffer: Vec<f32>,
  write_pointer: usize,
  sample_rate: f64,
  wrap: usize,
}

impl DelayLine {
  pub fn new(length: usize, sample_rate: f32) -> Self {
    let size = length.next_power_of_two();
    Self {
      buffer: vec![0.0; size],
      write_pointer: 0,
      sample_rate: sample_rate as f64,
      wrap: size - 1,
    }
  }

  pub fn read(&self, time: f64, interp: Interpolation) -> f32 {
    match interp {
      Interpolation::Step => self.step_interp(time),
      Interpolation::Linear => self.linear_interp(time),
      Interpolation::Cosine => self.cosine_interp(time),
      Interpolation::Cubic => self.cubic_interp(time),
      Interpolation::Spline => self.spline_interp(time),
    }
  }

  /// Can N samples be read together, or is one of them only written while they are played?
  pub fn has_chunk<const N: usize>(&self, time: f64, step: f64) -> bool {
    let start = self.mstosamps(time);
    let end = start + self.mstosamps(step) * (N - 1) as f64;
    start.min(end) >= (N + 1) as f64 && start.max(end) < self.buffer.len() as f64
  }

  /// N reads with linear interpolation: `time` is the first, in ms, and moves by `step` every sample
  #[inline(always)]
  pub fn read_chunk<const N: usize>(&self, time: f64, step: f64) -> [f32; N] {
    // 32.32 fixed point
    const ONE: f64 = 4294967296.;
    let start = (self.write_pointer + self.buffer.len()) as f64 - self.mstosamps(time).max(1.);
    let mut pointer = (start * ONE) as u64;
    let increment = ((1. - self.mstosamps(step)) * ONE) as i64 as u64;
    let buffer = &self.buffer[..];
    let wrap = buffer.len() - 1;
    let (mut x, mut y, mut mix) = ([0.; N], [0.; N], [0.; N]);
    for i in 0..N {
      let index = (pointer >> 32) as usize;
      x[i] = buffer[index & wrap];
      y[i] = buffer[(index + 1) & wrap];
      mix[i] = ((pointer as u32) >> 8) as i32 as f32 * (1. / 16777216.);
      pointer = pointer.wrapping_add(increment);
    }
    std::array::from_fn(|i| x[i] + (y[i] - x[i]) * mix[i])
  }

  pub fn write(&mut self, value: f32) {
    self.buffer[self.write_pointer] = value;
    self.write_pointer = self.write_pointer + 1 & self.wrap;
  }

  pub fn set_values(&mut self, values: Vec<f32>) -> Vec<f32> {
    mem::replace(&mut self.buffer, values)
  }

  pub fn set_write_pointer(&mut self, index: usize) {
    self.write_pointer = index & self.wrap;
  }

  pub fn get_size(&self) -> usize {
    self.buffer.len()
  }

  fn step_interp(&self, time: f64) -> f32 {
    let read_pointer =
      (self.write_pointer + self.buffer.len()) as f64 - (self.mstosamps(time) - 0.5).max(1.);
    let index = read_pointer.trunc() as usize;

    self.buffer[index & self.wrap]
  }

  fn linear_interp(&self, time: f64) -> f32 {
    self.read_chunk::<1>(time, 0.)[0]
  }

  fn cosine_interp(&self, time: f64) -> f32 {
    let read_pointer =
      (self.write_pointer + self.buffer.len()) as f64 - self.mstosamps(time).max(1.);
    let rounded_read_pointer = read_pointer.trunc();
    let mix = read_pointer - rounded_read_pointer;
    let index = rounded_read_pointer as usize;

    let cosine_mix = ((1. - (mix * PI as f64).cos()) / 2.) as f32;
    let x = self.buffer[index & self.wrap];
    let y = self.buffer[index + 1 & self.wrap];
    x + (y - x) * cosine_mix
  }

  fn cubic_interp(&self, time: f64) -> f32 {
    let read_pointer =
      (self.write_pointer + self.buffer.len()) as f64 - self.mstosamps(time).max(2.);
    let rounded_read_pointer = read_pointer.trunc();
    let mix = read_pointer - rounded_read_pointer;
    let index = rounded_read_pointer as usize;

    let w = self.buffer[index & self.wrap];
    let x = self.buffer[index + 1 & self.wrap];
    let y = self.buffer[index + 2 & self.wrap];
    let z = self.buffer[index + 3 & self.wrap];

    let mix = mix as f32;
    let a1 = 1. + mix;
    let aa = mix * a1;
    let b = 1. - mix;
    let b1 = 2. - mix;
    let bb = b * b1;
    let fw = -0.1666667 * bb * mix;
    let fx = 0.5 * bb * a1;
    let fy = 0.5 * aa * b1;
    let fz = -0.1666667 * aa * b;
    w * fw + x * fx + y * fy + z * fz
  }

  fn spline_interp(&self, time: f64) -> f32 {
    let read_pointer =
      (self.write_pointer + self.buffer.len()) as f64 - self.mstosamps(time).max(2.);
    let rounded_read_pointer = read_pointer.trunc();
    let mix = read_pointer - rounded_read_pointer;
    let index = rounded_read_pointer as usize;

    let w = self.buffer[index & self.wrap];
    let x = self.buffer[index + 1 & self.wrap];
    let y = self.buffer[index + 2 & self.wrap];
    let z = self.buffer[index + 3 & self.wrap];

    let mix = mix as f32;
    let c0 = x;
    let c1 = (0.5) * (y - w);
    let c2 = w - (2.5) * x + y + y - (0.5) * z;
    let c3 = (0.5) * (z - w) + (1.5) * (x - y);
    ((c3 * mix + c2) * mix + c1) * mix + c0
  }

  fn mstosamps(&self, time: f64) -> f64 {
    time * 0.001 * self.sample_rate
  }
}

#[cfg(test)]
mod tests {
  use super::DelayLine;

  #[test]
  fn should_set_values() {
    let mut delay_line = DelayLine::new(2, 1000.);
    let values = vec![0.4, 0.2, -0.2, -0.4];
    delay_line.set_values(values.to_vec());
    assert_eq!(values.len(), 4);
    assert_eq!(delay_line.buffer.len(), 4);
    delay_line
      .buffer
      .iter()
      .zip(values)
      .for_each(|(actual, expected)| {
        assert_eq!(*actual, expected);
      });
  }
}
