use crate::core::{SD2FileInfo, SD2ToWAVConverter};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::io::Cursor;

pub struct AudioPreviewPlayer {
    stream: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    pub playing_item_id: Option<u64>,
}

impl AudioPreviewPlayer {
    pub fn new() -> Self {
        Self {
            stream: None,
            sink: None,
            playing_item_id: None,
        }
    }

    pub fn is_playing(&mut self, item_id: u64) -> bool {
        if let Some(sink) = &self.sink {
            if sink.empty() {
                self.stop();
                return false;
            }
            return self.playing_item_id == Some(item_id);
        }
        false
    }

    pub fn toggle_preview(
        &mut self,
        item_id: u64,
        info: &SD2FileInfo,
        partner_info: Option<&SD2FileInfo>,
    ) {
        if self.is_playing(item_id) {
            self.stop();
            return;
        }
        self.play_preview(item_id, info, partner_info);
    }

    pub fn play_preview(
        &mut self,
        item_id: u64,
        info: &SD2FileInfo,
        partner_info: Option<&SD2FileInfo>,
    ) {
        self.stop();

        let Ok(wav_data) = SD2ToWAVConverter::build_preview_wav_data(info, partner_info, 15) else {
            return;
        };

        if self.stream.is_none() {
            if let Ok(pair) = OutputStream::try_default() {
                self.stream = Some(pair);
            } else {
                return;
            }
        }

        let Some((_, handle)) = &self.stream else {
            return;
        };
        let Ok(sink) = Sink::try_new(handle) else {
            return;
        };
        let Ok(source) = Decoder::new_wav(Cursor::new(wav_data)) else {
            return;
        };

        sink.append(source);
        sink.play();
        self.sink = Some(sink);
        self.playing_item_id = Some(item_id);
    }

    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.playing_item_id = None;
    }
}

impl Default for AudioPreviewPlayer {
    fn default() -> Self {
        Self::new()
    }
}
