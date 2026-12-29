mod events;
mod state;
use lv2::prelude::*;
use std::string::String;
use time_warp::{Bypass, Notes, Params, SampleMode, TimeWarp};

#[derive(PortCollection)]
struct Ports {
  record: InputPort<InPlaceControl>,
  play: InputPort<InPlaceControl>,
  erase: InputPort<InPlaceControl>,
  scan: InputPort<InPlaceControl>,
  spray: InputPort<InPlaceControl>,
  freeze: InputPort<InPlaceControl>,
  stretch: InputPort<InPlaceControl>,
  size: InputPort<InPlaceControl>,
  density: InputPort<InPlaceControl>,
  stereo: InputPort<InPlaceControl>,
  detune: InputPort<InPlaceControl>,
  pitch: InputPort<InPlaceControl>,
  sample_mode: InputPort<InPlaceControl>,
  time: InputPort<InPlaceControl>,
  length: InputPort<InPlaceControl>,
  highpass: InputPort<InPlaceControl>,
  lowpass: InputPort<InPlaceControl>,
  recycle: InputPort<InPlaceControl>,
  feedback: InputPort<InPlaceControl>,
  attack: InputPort<InPlaceControl>,
  decay: InputPort<InPlaceControl>,
  sustain: InputPort<InPlaceControl>,
  release: InputPort<InPlaceControl>,
  midi_enabled: InputPort<InPlaceControl>,
  sync_position: InputPort<InPlaceControl>,
  voices: InputPort<InPlaceControl>,
  dry: InputPort<InPlaceControl>,
  wet: InputPort<InPlaceControl>,
  control: InputPort<AtomPort>,
  notify: OutputPort<AtomPort>,
  input_left: InputPort<InPlaceAudio>,
  input_right: InputPort<InPlaceAudio>,
  output_left: OutputPort<InPlaceAudio>,
  output_right: OutputPort<InPlaceAudio>,
  enabled: InputPort<InPlaceControl>,
}

#[derive(FeatureCollection)]
struct InitFeatures<'a> {
  map: LV2Map<'a>,
}

#[uri("https://github.com/davemollen/dm-TimeWarp#sample")]
struct Sample;

#[derive(URIDCollection)]
struct URIDs {
  atom: AtomURIDCollection,
  midi: MidiURIDCollection,
  unit: UnitURIDCollection,
  patch: PatchURIDCollection,
  log: LogURIDCollection,
  sample: URID<Sample>,
}

#[uri("https://github.com/davemollen/dm-TimeWarp")]
struct DmTimeWarp {
  time_warp: TimeWarp,
  params: Params,
  bypass: Bypass,
  urids: URIDs,
  notes: Notes,
  activated: bool,
  worker_is_initialized: bool,
  file_path: String,
  time_stamp: i64,
}

impl DmTimeWarp {
  pub fn set_param_values(&mut self, ports: &mut Ports, sample_count: u32) {
    self.params.set(
      ports.record.get() == 1.,
      ports.play.get() == 1.,
      ports.erase.get() == 1.,
      ports.scan.get(),
      ports.spray.get(),
      ports.freeze.get() == 1.,
      ports.stretch.get(),
      ports.size.get(),
      ports.density.get(),
      ports.stereo.get(),
      ports.detune.get(),
      ports.pitch.get(),
      match ports.sample_mode.get() {
        1. => SampleMode::Delay,
        2. => SampleMode::Looper,
        _ => SampleMode::Sampler,
      },
      ports.time.get(),
      ports.length.get(),
      ports.recycle.get(),
      ports.feedback.get(),
      ports.attack.get(),
      ports.decay.get(),
      ports.sustain.get(),
      ports.release.get(),
      ports.midi_enabled.get() == 1.,
      ports.sync_position.get() == 1.,
      ports.dry.get(),
      ports.wet.get(),
      sample_count as usize,
    );

    self
      .time_warp
      .get_filter()
      .set_cutoff_frequencies(ports.highpass.get(), ports.lowpass.get());

    if self.params.should_erase_buffer() {
      self.file_path = "".to_string();
      self.write_set_file(ports);
      self.time_warp.erase_delay_line();
    }

    if self.params.should_remove_notes() {
      self.notes.remove_notes();
    }

    self.notes.set_voice_count(ports.voices.get() as usize);
  }
}

impl Plugin for DmTimeWarp {
  type Ports = Ports;
  type InitFeatures = InitFeatures<'static>;
  type AudioFeatures = ();

  fn new(plugin_info: &PluginInfo, features: &mut Self::InitFeatures) -> Option<Self> {
    let sample_rate = plugin_info.sample_rate() as f32;

    Some(Self {
      time_warp: TimeWarp::new(sample_rate),
      params: Params::new(sample_rate),
      bypass: Bypass::new(sample_rate),
      urids: features.map.populate_collection()?,
      notes: Notes::new(),
      activated: false,
      worker_is_initialized: false,
      file_path: "".to_string(),
      time_stamp: 0,
    })
  }

  fn run(&mut self, ports: &mut Ports, _features: &mut Self::AudioFeatures, sample_count: u32) {
    if self.activated && !self.worker_is_initialized {
      let file_path = self.file_path.to_string();
      if !file_path.is_empty() {
        self.time_warp.load_file(self.file_path.to_string());
      }
      self.worker_is_initialized = true;
    }

    self.bypass.set_enabled(ports.enabled.get() == 0., || {
      self
        .time_warp
        .reset(self.params.sample_mode == Some(SampleMode::Delay));
      self.notes.remove_notes();
      self.params.reset();
    });

    if self.bypass.is_done_activating() {
      ports.output_left.copy_from(&ports.input_left, sample_count);
      ports
        .output_right
        .copy_from(&ports.input_right, sample_count);
      return;
    }

    self.time_warp.handle_worker_response(&mut self.params);
    self.set_param_values(ports, sample_count);
    self.handle_events(ports);

    let input_channels = ports.input_left.iter().zip(ports.input_right.iter());
    let mut output_channels = ports.output_left.iter().zip(ports.output_right.iter());
    let bypass = &mut self.bypass;
    self.time_warp.process_block(
      input_channels.map(|(left, right)| (left.get(), right.get())),
      |dry, wet| {
        if let Some((output_left, output_right)) = output_channels.next() {
          let output = bypass.process(dry, wet);
          output_left.set(output.0);
          output_right.set(output.1);
        }
      },
      &mut self.params,
      self.notes.get_notes(),
    );
  }

  fn extension_data(uri: &Uri) -> Option<&'static dyn std::any::Any> {
    match_extensions!(uri, StateDescriptor<Self>)
  }

  fn activate(&mut self, _features: &mut Self::InitFeatures) {
    self
      .time_warp
      .reset(self.params.sample_mode == Some(SampleMode::Delay));
    self.notes.remove_notes();
    self.params.reset();
    self.bypass.reset();
    self.activated = true;
  }

  fn deactivate(&mut self, _features: &mut Self::InitFeatures) {
    self.activated = false;
  }
}

// Generate the plugin descriptor function which exports the plugin to the outside world.
lv2_descriptors!(DmTimeWarp);
