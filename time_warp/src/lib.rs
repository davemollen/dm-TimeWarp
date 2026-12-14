mod bypass;
mod delay_line;
mod filter;
mod mix;
mod notes;
mod params;
mod voices;
mod worker;
pub mod shared {
  pub mod delta;
  pub mod float_ext;
  pub mod macros;
  pub mod phasor;
  pub mod tuple_ext;
}

use {
  crate::shared::tuple_ext::TupleExt, filter::Filter, mix::Mix, notes::Note, params::Smoother,
  shared::float_ext::FloatExt, voices::Voices, worker::Worker,
};
pub use {
  bypass::Bypass,
  delay_line::{DelayLine, Interpolation},
  notes::Notes,
  params::{Params, SampleMode},
  worker::{WorkerRequest, WorkerResponse},
};

const FADE_TIME: f64 = 5.;
pub const MIN_DELAY_TIME: f32 = 10.; // double of FADE_TIME
const MAX_DELAY_TIME: f32 = 60000.;
pub const MIN_DENSITY: f64 = 1.;
pub const MAX_DENSITY: f64 = 16.;
pub const CENTER_GRAIN_DURATION: f32 = 500.;
pub const MAX_VOICE_COUNT: usize = 8;

pub struct TimeWarp {
  delay_line: DelayLine,
  voices: Voices,
  filter: Filter,
  mix: Mix,
  worker: Worker,
}

impl TimeWarp {
  pub fn new(sample_rate: f32) -> Self {
    let delay_line = DelayLine::new(
      (sample_rate * (MAX_DELAY_TIME + FADE_TIME as f32) / 1000.) as usize,
      sample_rate,
    );
    let delay_line_size = delay_line.get_size();
    let worker = Worker::new(sample_rate, delay_line_size);

    Self {
      delay_line,
      voices: Voices::new(sample_rate),
      filter: Filter::new(sample_rate),
      mix: Mix::new(),
      worker,
    }
  }

  pub fn reinitialize(&mut self, sample_rate: f32) {
    self.delay_line = DelayLine::new(
      (sample_rate * (MAX_DELAY_TIME + FADE_TIME as f32) / 1000.) as usize,
      sample_rate,
    );
    let delay_line_size = self.delay_line.get_size();
    self.voices = Voices::new(sample_rate);
    self.filter = Filter::new(sample_rate);
    self.mix = Mix::new();
    self.worker.reconfigure(sample_rate, delay_line_size);
  }

  pub fn reset(&mut self, should_reset_delay_line: bool) {
    if should_reset_delay_line {
      self.worker.tx_to_worker.try_send(WorkerRequest::Reset).ok();
    }
    self.voices.reset();
    self.filter.reset();
  }

  pub fn process(
    &mut self,
    input: (f32, f32),
    params: &mut Params,
    notes: &mut Vec<Note>,
  ) -> (f32, f32) {
    let Params {
      scan,
      spray,
      size,
      stereo,
      speed,
      stretch,
      midi_enabled,
      sync_position,
      should_reset_playback,
      start_offset_phase,
      ..
    } = *params;

    let density = params.density.next();
    let recording_gain = params.recording_gain.next();
    let playback_gain = params.playback_gain.next();
    let time = params.time.next();
    let recycle = params.recycle.next();
    let feedback = params.feedback.next();
    let dry = params.dry.next();
    let wet = params.wet.next();
    let attack = params.attack.next();
    let decay = params.decay.next();
    let sustain = params.sustain.next();
    let release = params.release.next();

    let (grains_out, grains_gain) = self.voices.process(
      &self.delay_line,
      notes,
      size,
      time,
      density as f64,
      stereo,
      speed as f64,
      stretch as f64,
      scan,
      spray,
      midi_enabled,
      sync_position,
      attack,
      decay,
      sustain,
      release,
      should_reset_playback,
      start_offset_phase,
    );
    let gain_compensation = if grains_gain == 0. {
      0.
    } else {
      grains_gain.recip().sqrt()
    };
    let grains_out = grains_out.multiply(playback_gain * gain_compensation);
    self.write_to_delay(input, time, grains_out, recycle, feedback, recording_gain);
    let output = input.multiply(dry).add(grains_out.multiply(wet));
    params.settle();

    output
  }

  pub fn load_file(&self, file_path: String) {
    self
      .worker
      .tx_to_worker
      .try_send(WorkerRequest::LoadFile(file_path))
      .ok();
  }

  pub fn worker_sender(&self) -> crossbeam_channel::Sender<WorkerRequest> {
    self.worker.tx_to_worker.clone()
  }

  pub fn handle_worker_response(&mut self, params: &mut Params) {
    self
      .worker
      .handle_response_data(params, &mut self.delay_line);
  }

  pub fn erase_delay_line(&self) {
    self.worker.tx_to_worker.try_send(WorkerRequest::Reset).ok();
  }

  pub fn get_filter(&mut self) -> &mut Filter {
    &mut self.filter
  }

  fn write_to_delay(
    &mut self,
    input: (f32, f32),
    time: f32,
    grains_out: (f32, f32),
    recycle: f32,
    feedback: f32,
    recording_gain: f32,
  ) {
    let input = input.0 + input.1;
    let grains_out = grains_out.0 + grains_out.1;
    let delay_out = self.delay_line.read(time as f64, Interpolation::Linear);
    let feedback = self.get_feedback(delay_out, grains_out, recycle, feedback);
    let delay_in = self
      .mix
      .process(delay_out, input + feedback, recording_gain);
    self.delay_line.write(delay_in);
  }

  fn get_feedback(&mut self, delay_out: f32, grains_out: f32, recycle: f32, feedback: f32) -> f32 {
    if feedback == 0. {
      return 0.;
    }
    let feedback_signal = delay_out.mix(grains_out, recycle) * feedback;
    self.filter.process(feedback_signal)
  }
}
