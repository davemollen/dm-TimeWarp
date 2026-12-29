mod adsr;
mod grain_trigger;
mod grains;
mod start_position_phasor;
use {
  crate::{
    delay_line::DelayLine,
    notes::{ADSRStage, Note},
    shared::float_ext::FloatExt,
    CENTER_GRAIN_DURATION, CHUNK, FADE_TIME, MAX_DENSITY, MAX_VOICE_COUNT, MIN_DELAY_TIME, MIN_DENSITY,
  },
  adsr::ADSR,
  grain_trigger::GrainTrigger,
  grains::Grains,
  start_position_phasor::StartPositionPhasor,
};

/// Everything that only depends on size, time and density: seven divisions that would
/// otherwise be done for every sample, while the knobs mostly stand still.
#[derive(Clone, Copy, Default)]
struct Timing {
  size: f32,
  time: f32,
  density: f64,
  phase_step_size: f64,
  window_factor: f64,
  fade_factor: f64,
  fade_offset: f64,
  freq: f64,
  trigger_freq: f64,
  position_step: f64,
}

impl Timing {
  fn new(size: f32, time: f32, density: f64, sample_rate: f64) -> Self {
    let grain_duration = Voices::map_size_to_grain_duration(size, time);
    let normalized_density = (density - MIN_DENSITY) / (MAX_DENSITY - MIN_DENSITY);
    let extended_grain_duration = grain_duration + FADE_TIME * (1. - normalized_density);
    let min_window_factor = 2.;
    let max_window_factor = extended_grain_duration / FADE_TIME;
    let fade_factor = time as f64 / FADE_TIME;

    Self {
      size,
      time,
      density,
      phase_step_size: extended_grain_duration.mstosamps(sample_rate).recip(),
      window_factor: max_window_factor.mix(min_window_factor, normalized_density),
      fade_factor,
      fade_offset: fade_factor.recip() + 1.,
      freq: 1000. / time as f64,
      trigger_freq: 1000. / grain_duration * density,
      position_step: 1000. / sample_rate / time as f64,
    }
  }
}

pub struct Voices {
  timing: Timing,
  grains: Vec<Grains>,
  adsrs: Vec<ADSR>,
  phasors: Vec<StartPositionPhasor>,
  grain_triggers: Vec<GrainTrigger>,
  sample_rate: f64,
  has_active_notes: bool,
}

impl Voices {
  pub fn new(sample_rate: f32) -> Self {
    Self {
      timing: Timing::default(),
      grains: vec![Grains::new(); MAX_VOICE_COUNT],
      adsrs: vec![ADSR::new(sample_rate, 5.); MAX_VOICE_COUNT],
      phasors: vec![StartPositionPhasor::new(sample_rate); MAX_VOICE_COUNT],
      grain_triggers: vec![GrainTrigger::new(sample_rate); MAX_VOICE_COUNT],
      sample_rate: sample_rate as f64,
      has_active_notes: false,
    }
  }

  pub fn reset(&mut self) {
    for grain in &mut self.grains {
      grain.reset();
    }
    for adsr in &mut self.adsrs {
      adsr.reset();
    }
    for phasor in &mut self.phasors {
      phasor.reset(0.);
    }
    for grain_trigger in &mut self.grain_triggers {
      grain_trigger.reset();
    }
    self.has_active_notes = false;
  }

  pub fn process(
    &mut self,
    delay_line: &DelayLine,
    notes: &mut Vec<Note>,
    size: f32,
    time: f32,
    density: f64,
    stereo: f32,
    speed: f64,
    stretch: f64,
    scan: f32,
    spray: f32,
    midi_enabled: bool,
    sync_position: bool,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    should_reset_playback: bool,
    phase_offset: f32,
  ) -> ((f32, f32), f32) {
    if size != self.timing.size || time != self.timing.time || density != self.timing.density {
      self.timing = Timing::new(size, time, density, self.sample_rate);
    }
    let Timing {
      phase_step_size,
      window_factor,
      fade_factor,
      fade_offset,
      freq,
      trigger_freq,
      position_step,
      ..
    } = self.timing;
    let is_in_granular_mode = size < 1. || density > 1.;

    if midi_enabled {
      if sync_position {
        let has_active_notes = notes
          .iter()
          .any(|note| *note.get_adsr_stage() != ADSRStage::Idle);
        let reset = (has_active_notes && !self.has_active_notes) || should_reset_playback;
        self.has_active_notes = has_active_notes;
        if reset {
          self.phasors[0].reset(phase_offset);
          self.grains.iter_mut().for_each(|grain| grain.reset());
        }
        let start_position_phase =
          self.phasors[0].process(freq, speed, stretch, is_in_granular_mode);
        notes
          .iter_mut()
          .zip(self.grains.iter_mut())
          .zip(self.adsrs.iter_mut())
          .zip(self.grain_triggers.iter_mut())
          .fold(
            ((0., 0.), 0.),
            |result, (((note, grains), adsr), grain_trigger)| {
              if *note.get_adsr_stage() == ADSRStage::Idle {
                return result;
              }
              let speed = speed * adsr.get_speed();
              let gain = adsr.process(note, attack, decay, sustain, release);
              let trigger = grain_trigger.process(trigger_freq, reset);
              let grains_out = grains.process(
                delay_line,
                trigger,
                scan,
                spray,
                stereo,
                time,
                start_position_phase,
                phase_step_size,
                speed,
                stretch < 0.,
                window_factor,
                fade_factor,
                fade_offset,
                position_step,
              );
              (
                (
                  result.0 .0 + grains_out.0 * gain,
                  result.0 .1 + grains_out.1 * gain,
                ),
                result.1 + grains.get_gain(),
              )
            },
          )
      } else {
        notes
          .iter_mut()
          .zip(self.grains.iter_mut())
          .zip(self.adsrs.iter_mut())
          .zip(self.phasors.iter_mut())
          .zip(self.grain_triggers.iter_mut())
          .fold(
            ((0., 0.), 0.),
            |result, ((((note, grains), adsr), phasor), grain_trigger)| {
              if *note.get_adsr_stage() == ADSRStage::Idle {
                return result;
              }
              let speed = speed * adsr.get_speed();
              let gain = adsr.process(note, attack, decay, sustain, release);
              let reset = adsr.get_trigger() || should_reset_playback;
              if reset {
                phasor.reset(phase_offset);
                grains.reset();
              }
              let start_position_phase = phasor.process(freq, speed, stretch, is_in_granular_mode);
              let trigger = grain_trigger.process(trigger_freq, reset);
              let grains_out = grains.process(
                delay_line,
                trigger,
                scan,
                spray,
                stereo,
                time,
                start_position_phase,
                phase_step_size,
                speed,
                stretch < 0.,
                window_factor,
                fade_factor,
                fade_offset,
                position_step,
              );
              (
                (
                  result.0 .0 + grains_out.0 * gain,
                  result.0 .1 + grains_out.1 * gain,
                ),
                result.1 + grains.get_gain(),
              )
            },
          )
      }
    } else {
      if should_reset_playback {
        self.phasors[0].reset(phase_offset);
        self.grains[0].reset();
      }
      let start_position_phase = self.phasors[0].process(freq, speed, stretch, is_in_granular_mode);
      let trigger = self.grain_triggers[0].process(trigger_freq, should_reset_playback);
      let grains_out = self.grains[0].process(
        delay_line,
        trigger,
        scan,
        spray,
        stereo,
        time,
        start_position_phase,
        phase_step_size,
        speed,
        stretch < 0.,
        window_factor,
        fade_factor,
        fade_offset,
        position_step,
      );
      ((grains_out.0, grains_out.1), self.grains[0].get_gain())
    }
  }

  /// process() for CHUNK samples without MIDI, with every knob standing still and no grain
  /// starting or ending. None, with nothing changed, if that does not hold.
  pub fn process_chunk(
    &mut self,
    delay_line: &DelayLine,
    size: f32,
    time: f32,
    density: f64,
    speed: f64,
    stretch: f64,
  ) -> Option<(([f32; CHUNK], [f32; CHUNK]), [f32; CHUNK])> {
    if size != self.timing.size || time != self.timing.time || density != self.timing.density {
      return None;
    }
    let t = self.timing;
    let mut trigger = self.grain_triggers[0].clone();
    if !trigger.try_advance(t.trigger_freq, CHUNK) {
      return None;
    }
    let result = self.grains[0].process_chunk(
      delay_line,
      time,
      t.phase_step_size,
      speed,
      t.window_factor,
      t.fade_factor,
      t.fade_offset,
      t.position_step,
    )?;
    self.grain_triggers[0] = trigger;
    self.phasors[0].advance(t.freq, speed, stretch, size < 1. || density > 1., CHUNK);
    Some(result)
  }

  fn map_size_to_grain_duration(size: f32, time: f32) -> f64 {
    if size < 0.5 {
      size * 2. * (CENTER_GRAIN_DURATION - MIN_DELAY_TIME) + MIN_DELAY_TIME
    } else {
      let range = (size - 0.5) * 2.;
      range * range * (time - CENTER_GRAIN_DURATION) + CENTER_GRAIN_DURATION
    }
    .min(time) as f64
  }
}
