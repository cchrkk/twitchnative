//! Windows simulator video: decodes the resolved stream with the local `ffmpeg` (HLS / MP4 /
//! local proxy) into RGBA frames on a background thread and draws the latest frame on an OpenGL
//! texture behind the UI plane, so the simulator shows the real picture (video only, no audio).

use plx_ui::Rect;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const FW: u32 = 640;
const FH: u32 = 360;
const FRAME_BYTES: usize = (FW * FH * 4) as usize;

extern "C" {
    fn glGenTextures(n: i32, textures: *mut u32);
    fn glDeleteTextures(n: i32, textures: *const u32);
    fn glBindTexture(target: u32, texture: u32);
    fn glTexParameteri(target: u32, pname: i32, param: i32);
    fn glPixelStorei(pname: u32, param: i32);
    fn glTexImage2D(
        target: u32,
        level: i32,
        internal: i32,
        width: i32,
        height: i32,
        border: i32,
        format: u32,
        ty: u32,
        pixels: *const std::ffi::c_void,
    );
}

pub struct SimVideo {
    child: Option<Child>,
    stop: Arc<AtomicBool>,
    frame: Arc<Mutex<Option<Vec<u8>>>>,
    gen: Arc<AtomicU64>,
    uploaded_gen: u64,
    tex: u32,
    url: String,
    live: bool,
}

impl Default for SimVideo {
    fn default() -> Self {
        Self::new()
    }
}

impl SimVideo {
    pub fn new() -> SimVideo {
        SimVideo { child: None, stop: Arc::new(AtomicBool::new(false)), frame: Arc::new(Mutex::new(None)), gen: Arc::new(AtomicU64::new(0)), uploaded_gen: 0, tex: 0, url: String::new(), live: false }
    }

    fn kill(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Starts decoding `url` at `start` seconds (VOD/clip) or at the live edge (`live`), paced at
    /// real time; `rate` is the VOD playback speed (1.0 normal).
    pub fn play(&mut self, url: &str, start: f64, live: bool, rate: f32) {
        self.kill();
        self.frame.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.gen.store(0, Ordering::Relaxed);
        self.uploaded_gen = 0;
        self.url = url.to_string();
        self.live = live;
        if url.is_empty() {
            return;
        }
        let rate = if live { 1.0 } else { rate.clamp(0.25, 2.0) };
        let stop = Arc::new(AtomicBool::new(false));
        let frame = Arc::new(Mutex::new(None));
        let gen = Arc::new(AtomicU64::new(0));
        let (s2, f2, g2) = (stop.clone(), frame.clone(), gen.clone());
        let url2 = url.to_string();
        let spawned = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-readrate".to_string(), format!("{rate:.2}")])
            .args(if !live && start > 1.0 { vec!["-ss".to_string(), format!("{start:.2}")] } else { Vec::new() })
            .arg("-i")
            .arg(&url2)
            .args(["-an", "-vf", &format!("fps=12,scale={FW}:{FH}"), "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(mut child) => {
                let mut out = match child.stdout.take() {
                    Some(o) => o,
                    None => {
                        self.child = Some(child);
                        return;
                    }
                };
                std::thread::Builder::new()
                    .name("sim-video".into())
                    .spawn(move || {
                        let _ = g2.fetch_add(1, Ordering::Relaxed);
                        g2.fetch_sub(1, Ordering::Relaxed);
                        while !s2.load(Ordering::Relaxed) {
                            let mut buf = vec![0u8; FRAME_BYTES];
                            if out.read_exact(&mut buf).is_err() {
                                break;
                            }
                            if s2.load(Ordering::Relaxed) {
                                break;
                            }
                            *f2.lock().unwrap_or_else(|e| e.into_inner()) = Some(buf);
                            g2.fetch_add(1, Ordering::Relaxed);
                            plx_machine::present::wake_from_worker();
                            crate::ui::animating();
                        }
                    })
                    .ok();
                self.child = Some(child);
                self.stop = stop;
                self.frame = frame;
                self.gen = gen;
                crate::log(&format!("sim video: ffmpeg {} {url2}", if live { "live" } else { "vod" }));
            }
            Err(e) => {
                crate::log(&format!("sim video: could not start ffmpeg: {e}"));
            }
        }
    }

    /// Stops decoding but keeps the last frame on screen (paused).
    pub fn pause(&mut self) {
        self.kill();
    }

    pub fn stop(&mut self) {
        self.kill();
        self.url.clear();
        self.frame.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.gen.store(0, Ordering::Relaxed);
        self.uploaded_gen = 0;
    }

    pub fn has_frame(&self) -> bool {
        self.gen.load(Ordering::Relaxed) > 0
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Draws the latest decoded frame into `r` (call inside a presented frame).
    pub fn draw(&mut self, r: Rect) {
        let gen = self.gen.load(Ordering::Relaxed);
        if gen == 0 {
            return;
        }
        if self.uploaded_gen != gen {
            let frame = self.frame.lock().unwrap_or_else(|e| e.into_inner());
            let Some(bytes) = frame.as_ref() else { return };
            unsafe {
                if self.tex == 0 {
                    glGenTextures(1, &mut self.tex);
                }
                glBindTexture(0x0DE1, self.tex);
                glTexParameteri(0x0DE1, 0x2801, 0x2601);
                glTexParameteri(0x0DE1, 0x2800, 0x2601);
                glTexParameteri(0x0DE1, 0x2802, 0x812F);
                glTexParameteri(0x0DE1, 0x2803, 0x812F);
                glPixelStorei(0x0CF5, 1);
                glTexImage2D(0x0DE1, 0, 0x1908, FW as i32, FH as i32, 0, 0x1908, 0x1401, bytes.as_ptr() as *const std::ffi::c_void);
            }
            self.uploaded_gen = gen;
        }
        let tint = [1.0f32, 1.0, 1.0, 1.0];
        plx_gfx::gfx::draw_tex(self.tex, r.x, r.y, r.w, r.h, 0.0, tint.as_ptr());
    }
}
