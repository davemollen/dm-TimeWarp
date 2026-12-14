mod audio_file_processor;
use crate::{worker::audio_file_processor::AudioFileData, DelayLine, Params};
use audio_file_processor::AudioFileProcessor;
use std::thread;

pub enum WorkerRequest {
  LoadFile(String),
  Reset,
  Deallocate(Vec<f32>),
}

struct Reconfiguration {
  id: u64,
  sample_rate: f32,
  delay_line_size: usize,
}

enum WorkerEvent {
  Request(WorkerRequest),
  Reconfigure(Reconfiguration),
}

pub enum WorkerResponse {
  AudioFileData { id: u64, data: AudioFileData },
  EmptyBuffer { id: u64, buffer: Vec<f32> },
}

pub struct Worker {
  pub tx_to_worker: crossbeam_channel::Sender<WorkerRequest>,
  pub rx_from_worker: crossbeam_channel::Receiver<WorkerResponse>,
  tx_reconfigure: crossbeam_channel::Sender<Reconfiguration>,
  id: u64,
}

impl Worker {
  pub fn new(sample_rate: f32, delay_line_size: usize) -> Self {
    let (tx_to_worker, rx_for_worker) = crossbeam_channel::bounded::<WorkerRequest>(1);
    let (tx_reconfigure, rx_reconfigure) = crossbeam_channel::unbounded::<Reconfiguration>();
    let (tx_from_worker, rx_from_worker) = crossbeam_channel::bounded::<WorkerResponse>(1);

    thread::Builder::new()
      .name("time_warp_worker".into())
      .spawn(move || {
        let mut audio_file_processor = AudioFileProcessor::new(sample_rate, delay_line_size);
        let mut current_id = 0;
        let mut current_delay_line_size = delay_line_size;

        loop {
          let event = match crossbeam_channel::select! {
            recv(rx_reconfigure) -> message => message.map(WorkerEvent::Reconfigure),
            recv(rx_for_worker) -> message => message.map(WorkerEvent::Request),
          } {
            Ok(event) => event,
            Err(_) => break,
          };

          match event {
            WorkerEvent::Reconfigure(reconfiguration) => {
              audio_file_processor = AudioFileProcessor::new(
                reconfiguration.sample_rate,
                reconfiguration.delay_line_size,
              );
              current_id = reconfiguration.id;
              current_delay_line_size = reconfiguration.delay_line_size;
            }
            WorkerEvent::Request(task) => match task {
              WorkerRequest::Deallocate(buffer) => {
                drop(buffer);
              }
              WorkerRequest::LoadFile(file_path) => {
                let id = current_id;
                let audio_file_data = match audio_file_processor.read(&file_path) {
                  Ok(data) => data,
                  Err(_) => {
                    continue;
                  }
                };

                tx_from_worker
                  .try_send(WorkerResponse::AudioFileData {
                    id,
                    data: audio_file_data,
                  })
                  .ok();
              }
              WorkerRequest::Reset => {
                let empty_buffer = vec![0.; current_delay_line_size];
                tx_from_worker
                  .try_send(WorkerResponse::EmptyBuffer {
                    id: current_id,
                    buffer: empty_buffer,
                  })
                  .ok();
              }
            },
          }
        }
      })
      .ok();

    Self {
      tx_to_worker,
      rx_from_worker,
      tx_reconfigure,
      id: 0,
    }
  }

  pub fn reconfigure(&mut self, sample_rate: f32, delay_line_size: usize) {
    self.id = self.id.wrapping_add(1);
    self
      .tx_reconfigure
      .send(Reconfiguration {
        id: self.id,
        sample_rate,
        delay_line_size,
      })
      .ok();
  }

  pub fn handle_response_data(&mut self, params: &mut Params, delay_line: &mut DelayLine) {
    match self.rx_from_worker.try_recv() {
      Ok(WorkerResponse::AudioFileData { id, data }) => {
        if id == self.id {
          let old_buffer = delay_line.set_values(data.samples);
          delay_line.set_write_pointer(data.duration_in_samples);
          params.set_file_duration(data.duration_in_ms);
          params.reset_playback();

          self
            .tx_to_worker
            .try_send(WorkerRequest::Deallocate(old_buffer))
            .ok();
        } else {
          self
            .tx_to_worker
            .try_send(WorkerRequest::Deallocate(data.samples))
            .ok();
        }
      }
      Ok(WorkerResponse::EmptyBuffer { id, buffer }) => {
        if id == self.id {
          let old_buffer = delay_line.set_values(buffer);
          delay_line.set_write_pointer(0);

          self
            .tx_to_worker
            .try_send(WorkerRequest::Deallocate(old_buffer))
            .ok();
        } else {
          self
            .tx_to_worker
            .try_send(WorkerRequest::Deallocate(buffer))
            .ok();
        }
      }
      _ => (),
    }
  }
}
