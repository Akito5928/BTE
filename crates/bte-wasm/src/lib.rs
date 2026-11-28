//! WebAssembly API of BTE.
//!
//! A thin `wasm-bindgen` layer over [`engine::Engine`]; all behaviour lives in
//! the engine and in the BTE core it calls.

pub mod engine;

use engine::{Engine, pack_cells};
use wasm_bindgen::prelude::*;

/// Installs a panic hook that prints Rust panics to the browser console.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// Version of the BTE core this module was built from.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

fn js_err(message: String) -> JsError {
    JsError::new(&message)
}

/// One rendered frame.
#[wasm_bindgen]
pub struct FrameData {
    cols: u32,
    rows: u32,
    cells: Vec<u8>,
}

#[wasm_bindgen]
impl FrameData {
    /// Width in cells.
    #[wasm_bindgen(getter)]
    pub fn cols(&self) -> u32 {
        self.cols
    }

    /// Height in cells.
    #[wasm_bindgen(getter)]
    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// `cols * rows * 4` bytes: `[dot mask, r, g, b]` per cell.
    #[wasm_bindgen(getter)]
    pub fn cells(&self) -> Vec<u8> {
        self.cells.clone()
    }
}

/// A rendering session: one loaded image/GIF plus the current settings.
#[wasm_bindgen]
pub struct Session {
    engine: Engine,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Session {
    /// Creates an empty session with default settings.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Session {
        Session {
            engine: Engine::new(),
        }
    }

    /// Loads an image or GIF; returns media information as JSON.
    pub fn load(&mut self, bytes: &[u8]) -> Result<String, JsError> {
        let info = self.engine.load(bytes).map_err(js_err)?;
        serde_json::to_string(&info).map_err(|e| js_err(e.to_string()))
    }

    /// Loads RGBA pixels decoded by the browser; returns media information as JSON.
    #[wasm_bindgen(js_name = loadRgba)]
    pub fn load_rgba(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<String, JsError> {
        let info = self.engine.load_rgba(rgba, width, height).map_err(js_err)?;
        serde_json::to_string(&info).map_err(|e| js_err(e.to_string()))
    }

    /// Drops the loaded media and caches (memory is released).
    pub fn clear(&mut self) {
        self.engine.clear();
    }

    /// Applies render settings given as JSON. Invalid settings are rejected
    /// with an error and leave the previous settings in place.
    #[wasm_bindgen(js_name = setSettings)]
    pub fn set_settings(&mut self, json: &str) -> Result<(), JsError> {
        self.engine.set_settings_json(json).map_err(js_err)
    }

    /// Number of frames of the loaded media.
    #[wasm_bindgen(js_name = frameCount)]
    pub fn frame_count(&self) -> u32 {
        self.engine.frame_count() as u32
    }

    /// Renders frame `index` of the loaded image or GIF.
    #[wasm_bindgen(js_name = renderFrame)]
    pub fn render_frame(&mut self, index: u32) -> Result<FrameData, JsError> {
        let frame = self.engine.render_frame(index as usize).map_err(js_err)?;
        Ok(FrameData {
            cols: frame.cols() as u32,
            rows: frame.rows() as u32,
            cells: pack_cells(frame),
        })
    }

    /// Renders RGBA pixels that are already at dot resolution (video frames
    /// scaled according to [`Session::plan`]).
    #[wasm_bindgen(js_name = renderRgba)]
    pub fn render_rgba(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<FrameData, JsError> {
        let frame = self
            .engine
            .render_rgba(rgba, width, height)
            .map_err(js_err)?;
        Ok(FrameData {
            cols: frame.cols() as u32,
            rows: frame.rows() as u32,
            cells: pack_cells(frame),
        })
    }

    /// Dot-grid size and crop for a source of `srcW` x `srcH` pixels, as JSON.
    pub fn plan(&self, src_w: u32, src_h: u32) -> Result<String, JsError> {
        serde_json::to_string(&self.engine.plan(src_w, src_h)).map_err(|e| js_err(e.to_string()))
    }

    /// Braille text of the last rendered frame.
    #[wasm_bindgen(js_name = exportText)]
    pub fn export_text(&self, blank_braille: bool) -> Result<String, JsError> {
        self.engine.export_text(blank_braille).map_err(js_err)
    }

    /// ANSI-coloured text of the last rendered frame
    /// (`depth`: `truecolor`, `256`, `16` or `mono`).
    #[wasm_bindgen(js_name = exportAnsi)]
    pub fn export_ansi(&self, depth: &str) -> Result<String, JsError> {
        self.engine.export_ansi(depth).map_err(js_err)
    }

    /// Standalone HTML page of the last rendered frame.
    #[wasm_bindgen(js_name = exportHtml)]
    pub fn export_html(&self, title: &str, mono: bool) -> Result<String, JsError> {
        self.engine.export_html(title, mono).map_err(js_err)
    }
}
