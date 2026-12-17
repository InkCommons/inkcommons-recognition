//! Private timing probe for js/offline.mjs, using the package byte buffer.
#[path = "../src/buffer.rs"]
mod buffer;
use buffer::{reply, BUFFER};
use inkcommons_recognizer::{decode::BeamOptions, offline::OfflineRecognizer, v2::ImageSource};
use std::sync::OnceLock;

static READER: OnceLock<OfflineRecognizer> = OnceLock::new();

#[no_mangle]
pub extern "C" fn load_image_model(weights: usize) -> u32 {
    let bytes = BUFFER.take();
    reply((|| {
        let (w, a) = bytes
            .split_at_checked(weights)
            .ok_or("invalid model length")?;
        let model = OfflineRecognizer::from_bytes(w, a)?;
        READER.set(model).map_err(|_| "already loaded")?;
        Ok(Vec::new())
    })())
}

#[no_mangle]
pub extern "C" fn read_line(width: u32, height: u32, english: bool) -> u32 {
    reply((|| {
        let reader = READER.get().ok_or("no image model")?;
        let source = ImageSource {
            id: "line".into(),
            revision: "1".into(),
            width,
            height,
            orientation: 0,
        };
        let language = if english { "en" } else { "fr" };
        let beam = BeamOptions {
            width: 1,
            max_candidates: 1,
            ..Default::default()
        };
        let result = reader.recognize(&BUFFER.take(), &source, language, beam)?;
        serde_json::to_vec(&result).map_err(|e| e.to_string())
    })())
}
