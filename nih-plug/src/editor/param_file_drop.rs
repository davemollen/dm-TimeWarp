use nih_plug_vizia::vizia::{icons::ICON_CHEVRON_DOWN, prelude::*};
use rfd::FileDialog;
use std::{
  path::PathBuf,
  sync::{Arc, Mutex},
};
use time_warp::WorkerRequest;

enum ParamFileDropEvent {
  PickFileFromDialog,
  SetFilePath(PathBuf),
}

pub struct ParamFileDrop {
  worker_sender: crossbeam_channel::Sender<WorkerRequest>,
  file_path: Arc<Mutex<String>>,
}

impl ParamFileDrop {
  pub fn new<L>(
    cx: &mut Context,
    worker_sender: crossbeam_channel::Sender<WorkerRequest>,
    file_path: Arc<Mutex<String>>,
    lens: L,
    label_text: String,
  ) -> Handle<'_, Self>
  where
    L: Lens<Target = String>,
  {
    Self {
      worker_sender,
      file_path,
    }
    .build(cx, |cx| {
      VStack::new(cx, |cx| {
        Label::new(cx, &label_text)
          .font_size(11.0)
          .font_weight(FontWeightKeyword::SemiBold)
          .child_space(Stretch(1.0));

        Button::new(
          cx,
          |cx| cx.emit(ParamFileDropEvent::PickFileFromDialog),
          |cx| {
            Label::new(cx, lens)
              .font_size(9.0)
              .font_weight(FontWeightKeyword::Bold)
              .text_wrap(false)
              .hoverable(false)
              .width(Pixels(72.0))
              .left(Pixels(4.0))
              .class("file-path");
            Label::new(cx, ICON_CHEVRON_DOWN)
              .class("icon")
              .right(Pixels(0.0))
              .hoverable(false)
          },
        )
        .class("filedrop")
        .on_drop(|cx, data| {
          if let DropData::File(path_buf) = data {
            cx.emit(ParamFileDropEvent::SetFilePath(path_buf));
          }
        });
      })
      .size(Auto)
      .child_space(Stretch(1.0))
      .row_between(Pixels(3.0));
    })
  }
}

impl View for ParamFileDrop {
  fn element(&self) -> Option<&'static str> {
    Some("param-filedrop")
  }

  fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
    event.map(|param_event, meta| match param_event {
      ParamFileDropEvent::SetFilePath(path_buf) => {
        let file_path = path_buf.to_string_lossy().into_owned();
        *self.file_path.lock().unwrap() = file_path.clone();
        self
          .worker_sender
          .try_send(WorkerRequest::LoadFile(file_path))
          .ok();

        meta.consume();
      }

      ParamFileDropEvent::PickFileFromDialog => {
        if cx.is_disabled() {
          meta.consume();
          return;
        }

        cx.spawn(move |cx_proxy| {
          if let Some(path_buf) = FileDialog::new()
            .add_filter(
              "audio_file",
              &[
                "aac", "aif", "aiff", "caf", "flac", "m4a", "mka", "mkv", "mp1", "mp2", "mp3",
                "mp4", "oga", "ogg", "opus", "raw", "wav", "wv", "webm",
              ],
            )
            .pick_file()
          {
            cx_proxy
              .emit(ParamFileDropEvent::SetFilePath(path_buf))
              .ok();
          }
        });

        meta.consume();
      }
    });
  }
}
