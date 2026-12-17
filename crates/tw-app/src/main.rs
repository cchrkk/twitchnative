//! twitchnative: native Twitch client for LG webOS.
//!
//! Boot and frame loop follow plx-native's `app/boot.rs` + `app/run.rs` (GPL-3.0-or-later): SDL +
//! GLES2 window, transparent UI plane over the video plane, the plx_ui dispatcher.

mod chat;
mod crashtrace;
mod edge;
mod ffi;
mod host;
mod i18n;
mod images;
mod input;
mod paths;
#[cfg_attr(windows, allow(dead_code))]
mod player;
mod preview;
mod update;
mod screens;
mod sdl;
mod settings;
mod store;
mod ui;
mod work;
#[cfg_attr(windows, path = "sim/wl.rs")]
mod wl;

#[cfg(not(windows))]
mod luna;
#[cfg(not(windows))]
mod plane;
#[cfg(windows)]
mod sim;

#[cfg_attr(windows, path = "sim/remote.rs")]
mod remote;

use host::{AppRig, Arg, TwHost};
use crate::player::Phase;
use plx_machine::machine::{InputKind, MachineId, NavOp, Tick};
use plx_ui::containers::transition::PageDip;
use plx_ui::dispatch::{Dispatcher, NoTap};
use std::ffi::CString;
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

pub fn now_us() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

pub fn log(s: &str) {
    plx_base::eventlog::log(s);
    eprintln!("{s}");
}

/// The exported SDL window the TV's video plane renders into (webOS 5+).
static EXPORTED_WINDOW: OnceLock<Option<String>> = OnceLock::new();

pub fn exported_window_id() -> Option<String> {
    EXPORTED_WINDOW.get().cloned().flatten()
}

#[cfg(not(windows))]
fn exported_window() -> Option<String> {
    use ffi::{dlopen, sym, SdlRect, RTLD_NOW};
    type Create = unsafe extern "C" fn(i32) -> *const std::ffi::c_char;
    type Set = unsafe extern "C" fn(*const std::ffi::c_char, *mut SdlRect, *mut SdlRect) -> u32;
    unsafe {
        let me = dlopen(std::ptr::null(), RTLD_NOW);
        let create: Create = sym(me, "SDL_webOSCreateExportedWindow")?;
        let set: Option<Set> = sym(me, "SDL_webOSSetExportedWindow");
        let id = create(0);
        if id.is_null() {
            return None;
        }
        let id_s = std::ffi::CStr::from_ptr(id).to_string_lossy().into_owned();
        if let Some(set) = set {
            let mut src = SdlRect { x: 0, y: 0, w: 1920, h: 1080 };
            let mut dst = SdlRect { x: 0, y: 0, w: 1920, h: 1080 };
            set(id, &mut src, &mut dst);
            crate::plane::init(&id_s, set);
        }
        Some(id_s).filter(|s| !s.is_empty())
    }
}

/// Persistent, writable data folder (settings, favorites, history, sign-in). On the TV it tries
/// the Homebrew/Developer Mode `/media/developer/<id>-data`, then a `data` folder next to the app
/// (shipped writable in the IPK), then `/tmp` as the last resort.
#[cfg(not(windows))]
fn data_dir() -> std::path::PathBuf {
    let id = plx_base::paths::app_id();
    let own = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("data")));
    let candidates: Vec<std::path::PathBuf> =
        [Some(std::path::PathBuf::from(format!("/media/developer/{id}-data"))), own, Some(std::path::PathBuf::from(format!("/media/internal/.{id}")))].into_iter().flatten().collect();
    for p in &candidates {
        if std::fs::create_dir_all(p).is_ok() {
            let probe = p.join(format!(".probe.{}", std::process::id()));
            let ok = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
            let _ = std::fs::remove_file(&probe);
            if ok {
                log(&format!("data: {}", p.display()));
                return p.clone();
            }
        }
    }
    let p = std::path::PathBuf::from("/tmp/twitchnative/data");
    let _ = std::fs::create_dir_all(&p);
    log(&format!("data: {} (temporary: settings are lost at restart)", p.display()));
    p
}

#[cfg(windows)]
fn data_dir() -> std::path::PathBuf {
    let d = sim::base_dir();
    let _ = std::fs::create_dir_all(&d);
    d
}

#[cfg(windows)]
unsafe fn sim_window() -> *mut std::os::raw::c_void {
    use std::os::raw::c_void;
    let (w, h) = std::env::var("TWITCHNATIVE_SIM_WINDOW")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))))
        .unwrap_or((1920, 1080));
    let mut flags = sdl::SDL_WINDOW_OPENGL;
    if std::env::var_os("TWITCHNATIVE_SIM_HIDDEN").is_some() {
        flags |= sdl::SDL_WINDOW_HIDDEN;
    }
    let title = CString::new("twitchnative (simulator)").unwrap();
    let attempts: [(&str, Option<(i32, i32, i32)>); 3] = [
        ("GL 4.1 core", Some((sdl::SDL_GL_CONTEXT_PROFILE_CORE, 4, 1))),
        ("GLES 2.0", Some((sdl::SDL_GL_CONTEXT_PROFILE_ES, 2, 0))),
        ("driver default", None),
    ];
    for (name, profile) in attempts {
        sdl::SDL_GL_ResetAttributes();
        if let Some((mask, major, minor)) = profile {
            sdl::SDL_GL_SetAttribute(sdl::SDL_GL_CONTEXT_PROFILE_MASK, mask);
            sdl::SDL_GL_SetAttribute(sdl::SDL_GL_CONTEXT_MAJOR_VERSION, major);
            sdl::SDL_GL_SetAttribute(sdl::SDL_GL_CONTEXT_MINOR_VERSION, minor);
        }
        for (a, v) in [(sdl::SDL_GL_RED_SIZE, 8), (sdl::SDL_GL_GREEN_SIZE, 8), (sdl::SDL_GL_BLUE_SIZE, 8), (sdl::SDL_GL_ALPHA_SIZE, 8)] {
            sdl::SDL_GL_SetAttribute(a, v);
        }
        let win = sdl::SDL_CreateWindow(title.as_ptr(), sdl::SDL_WINDOWPOS_CENTERED, sdl::SDL_WINDOWPOS_CENTERED, w, h, flags);
        if win.is_null() {
            log(&format!("sim: SDL_CreateWindow failed: {}", sdl::error()));
            std::process::exit(1);
        }
        if !unsafe { sdl::SDL_GL_CreateContext(win) }.is_null() {
            log(&format!("sim: {w}x{h} window, {name} context"));
            sim::gl::load();
            return win as *mut c_void;
        }
        log(&format!("sim: {name} context refused: {}", sdl::error()));
        unsafe { sdl::SDL_DestroyWindow(win) };
    }
    log("sim: no usable OpenGL context");
    std::process::exit(1);
}

#[cfg(not(windows))]
fn hide_cursor() {
    type F = unsafe extern "C" fn(std::ffi::c_int) -> std::ffi::c_int;
    static FN: OnceLock<Option<F>> = OnceLock::new();
    let f = FN.get_or_init(|| {
        let name = CString::new("SDL_webOSCursorVisibility").unwrap();
        let p = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
        if p.is_null() {
            None
        } else {
            Some(unsafe { std::mem::transmute::<*mut libc::c_void, F>(p) })
        }
    });
    if let Some(f) = f {
        unsafe { f(0) };
    }
}
#[cfg(windows)]
fn hide_cursor() {}

/// The mini player's three small buttons along its bottom-right: pause/play, expand, close.
fn pip_buttons(r: plx_ui::Rect) -> (plx_ui::Rect, plx_ui::Rect, plx_ui::Rect) {
    let y = r.y + r.h - 39.0;
    let close = plx_ui::Rect::new(r.x + r.w - 36.0, y, 28.0, 28.0);
    let expand = plx_ui::Rect::new(close.x - 34.0, y, 28.0, 28.0);
    let pause = plx_ui::Rect::new(expand.x - 34.0, y, 28.0, 28.0);
    (pause, expand, close)
}

fn in_rect(x: f32, y: f32, r: plx_ui::Rect) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

/// The mini player's pointer share: clicks and hovering over its window stay out of the page under
/// it (the buttons act here, the body expands the playback back to the full player).
fn pip_input(inputs: &mut Vec<plx_machine::machine::InputEvent<u32>>, rig: &mut AppRig, d: &mut Dispatcher<TwHost>) {
    if !rig.pip_active() {
        return;
    }
    let r = rig.pip_rect();
    let (bp, be, bc) = pip_buttons(r);
    let mut expand = false;
    let mut changed = false;
    inputs.retain(|ev| match &ev.kind {
        InputKind::Pointer { x, y, .. } | InputKind::Drag { x, y, .. } if in_rect(*x, *y, r) => {
            changed = true;
            false
        }
        InputKind::Click { x, y, .. } if in_rect(*x, *y, r) => {
            changed = true;
            if in_rect(*x, *y, bc) {
                rig.close_pip();
            } else if in_rect(*x, *y, bp) {
                rig.pip_toggle_pause();
            } else if in_rect(*x, *y, be) || in_rect(*x, *y, r) {
                expand = true;
            }
            false
        }
        _ => true,
    });
    if expand {
        if let Some(arg) = rig.pip_arg() {
            d.request(MachineId::Nav, NavOp::Push(Arg::Player(arg)));
        }
    }
    if changed || expand {
        ui::animating();
    }
}

/// The mini player drawn over the page after the dispatcher: a transparent hole for the video
/// plane at the PiP rectangle, its frame, title, progress line and pause / expand / close buttons.
fn pip_draw(rig: &mut AppRig, show: bool) {
    if !show || !rig.pip_active() {
        return;
    }
    use plx_ui::Rect;
    let r = rig.pip_rect();
    let p = plx_ui::Painter::root();
    // Make the UI plane transparent where the video plane sits (shows through the compositor).
    plx_gfx::gfx::clip_set(r.x, r.y, r.w, r.h);
    plx_gfx::gfx::frame_clear_through();
    plx_gfx::gfx::clip_clear();
    #[cfg(windows)]
    rig.player.draw_video(r);
    let v = &rig.player_view;
    let m = rig.measure();
    let (bp, be, bc) = pip_buttons(r);
    let status = match &v.phase {
        Phase::Failed(_) => Some(crate::i18n::tr("This video could not be played.")),
        Phase::Ended => Some(crate::i18n::tr(if v.live { "Stream ended" } else { "Video ended" })),
        Phase::Loading => Some(crate::i18n::tr("Loading…")),
        _ => None,
    };
    if let Some(msg) = status {
        ui::fill(p, r, 0.0, [0.0, 0.0, 0.0, 0.62]);
        ui::text_cut(p, m, msg, r.x + r.w / 2.0, r.y + r.h / 2.0 - 16.0, r.w - 32.0, 22, ui::WHITE, ui::ALIGN_CENTER, true);
    }
    // Bottom strip with the title and the three buttons.
    let strip = Rect::new(r.x, r.y + r.h - 44.0, r.w, 44.0);
    ui::fill(p, strip, 0.0, [0.0, 0.0, 0.0, 0.62]);
    let title = if v.title.is_empty() { v.channel.clone() } else { v.title.clone() };
    ui::text_cut(p, m, &title, r.x + 12.0, strip.y + 11.0, bp.x - r.x - 20.0, 20, ui::WHITE, ui::ALIGN_LEFT, true);
    let (play_kind, play_filled) = if v.paused { (ui::icon::Kind::Play, true) } else { (ui::icon::Kind::Pause, true) };
    for (br, kind, filled) in [(bp, play_kind, play_filled), (be, ui::icon::Kind::Expand, false), (bc, ui::icon::Kind::Close, false)] {
        ui::fill(p, br, 14.0, [0.0, 0.0, 0.0, 0.68]);
        let ink = if kind == ui::icon::Kind::Close { [1.0, 1.0, 1.0, 0.88] } else { ui::WHITE };
        ui::icon::draw(p, kind, Rect::new(br.x + 7.0, br.y + 7.0, 14.0, 14.0), ink, filled);
    }
    // Frame along the four edges, accent like the player's focus pills.
    let acc = ui::accent();
    let ring = 3.0;
    for q in [
        Rect::new(r.x, r.y, r.w, ring),
        Rect::new(r.x, r.y + r.h - ring, r.w, ring),
        Rect::new(r.x, r.y + ring, ring, r.h - 2.0 * ring),
        Rect::new(r.x + r.w - ring, r.y + ring, ring, r.h - 2.0 * ring),
    ] {
        ui::fill(p, q, 0.0, acc);
    }
    if !v.live && v.duration_ms > 0 {
        let share = (v.position_ms as f32 / v.duration_ms as f32).clamp(0.0, 1.0);
        let bar = Rect::new(r.x + ring, r.y + r.h - ring - 4.0, r.w - 2.0 * ring, 4.0);
        ui::fill(p, bar, 0.0, [1.0, 1.0, 1.0, 0.28]);
        ui::fill(p, Rect::new(bar.x, bar.y, bar.w * share, bar.h), 0.0, acc);
    }
}

/// The focused-card live preview: punches a transparent hole where the card is so the video plane
/// underneath shows through, and frames it with a small LIVE / muted badge.
fn preview_draw(rig: &mut AppRig) {
    let Some(r) = rig.preview_rect() else { return };
    let p = plx_ui::Painter::root();
    plx_gfx::gfx::clip_set(r.x, r.y, r.w, r.h);
    plx_gfx::gfx::frame_clear_through();
    plx_gfx::gfx::clip_clear();
    #[cfg(windows)]
    rig.player.draw_video(r);
    let acc = ui::accent();
    let ring = 3.0;
    for q in [
        plx_ui::Rect::new(r.x, r.y, r.w, ring),
        plx_ui::Rect::new(r.x, r.y + r.h - ring, r.w, ring),
        plx_ui::Rect::new(r.x, r.y + ring, ring, r.h - 2.0 * ring),
        plx_ui::Rect::new(r.x + r.w - ring, r.y + ring, ring, r.h - 2.0 * ring),
    ] {
        ui::fill(p, q, 0.0, acc);
    }
    let label = if rig.preview_audio_on() { crate::i18n::tr("LIVE preview · audio") } else { crate::i18n::tr("LIVE preview · no audio") };
    let w = ui::text_width(rig.measure(), label, 18, true) + 24.0;
    let badge = plx_ui::Rect::new(r.x + 10.0, r.y + 10.0, w.min(r.w - 20.0), 30.0);
    ui::fill(p, badge, 8.0, [0.0, 0.0, 0.0, 0.72]);
    ui::text_raw(p, label, badge.x + 12.0, badge.y + 5.0, 18, ui::WHITE, ui::ALIGN_LEFT, true);
}

fn main() {
    crashtrace::install();
    START.get_or_init(Instant::now);
    #[cfg(windows)]
    if std::env::var_os("PLXNATIVE_RUNTIME_DIR").is_none() {
        let run = sim::base_dir().join("run");
        let _ = std::fs::create_dir_all(&run);
        std::env::set_var("PLXNATIVE_RUNTIME_DIR", run);
    }
    std::env::set_var("SDL_WEBOS_ACCESS_POLICY_KEYS_BACK", "true");
    std::env::set_var("SDL_WEBOS_ACCESS_POLICY_KEYS_EXIT", "true");
    #[cfg(not(windows))]
    let _ = plx_platform::tv::install(&wl::PORT);
    if let Some(arg) = std::env::args().nth(1) {
        plx_platform::tv::launch::offer(&arg);
    }
    let dd = data_dir();
    paths::set_data_dir(dd.clone());
    log("twitchnative: boot");

    unsafe {
        sdl::SDL_SetMainReady();
        let hint = |k: &str, v: &str| {
            let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
            sdl::SDL_SetHint(k.as_ptr(), v.as_ptr());
        };
        hint("SDL_VIDEO_ALLOW_SCREENSAVER", "1");
        if sdl::SDL_Init(sdl::SDL_INIT_VIDEO) != 0 {
            log(&format!("SDL_Init failed: {}", sdl::error()));
            std::process::exit(1);
        }
        #[cfg(windows)]
        let win = sim_window();
        #[cfg(not(windows))]
        let win = {
            for (a, v) in [
                (sdl::SDL_GL_CONTEXT_PROFILE_MASK, sdl::SDL_GL_CONTEXT_PROFILE_ES),
                (sdl::SDL_GL_CONTEXT_MAJOR_VERSION, 2),
                (sdl::SDL_GL_CONTEXT_MINOR_VERSION, 0),
                (sdl::SDL_GL_RED_SIZE, 8),
                (sdl::SDL_GL_GREEN_SIZE, 8),
                (sdl::SDL_GL_BLUE_SIZE, 8),
                (sdl::SDL_GL_ALPHA_SIZE, 8),
                (sdl::SDL_GL_BUFFER_SIZE, 32),
                (sdl::SDL_GL_DEPTH_SIZE, 0),
                (sdl::SDL_GL_STENCIL_SIZE, 0),
            ] {
                sdl::SDL_GL_SetAttribute(a, v);
            }
            let title = CString::new("twitchnative").unwrap();
            let win = sdl::SDL_CreateWindow(title.as_ptr(), 0, 0, 1920, 1080, sdl::SDL_WINDOW_OPENGL | sdl::SDL_WINDOW_FULLSCREEN);
            if win.is_null() {
                log(&format!("SDL_CreateWindow failed: {}", sdl::error()));
                std::process::exit(1);
            }
            if sdl::SDL_GL_CreateContext(win).is_null() {
                log(&format!("SDL_GL_CreateContext failed: {}", sdl::error()));
                std::process::exit(1);
            }
            win
        };
        plx_base::surface::probe(win);
        sdl::SDL_GL_SetSwapInterval(1);
        plx_platform::tv::window::bind_window(win);
        plx_platform::tv::window::grab(win);
        plx_gfx::gfx::init_gl();
        plx_gfx::text::init_text();
        plx_gfx::gfx::init_image();
        plx_gfx::gfx::init_blur();
        plx_platform::i18n::initialize(plx_platform::i18n::Preference::System, false);
        plx_ui::tex::install(&*images::THUMBS);
        log("twitchnative: graphics ready");

        #[cfg(not(windows))]
        {
            let id = exported_window();
            log(&format!("exported window: {id:?}"));
            let _ = EXPORTED_WINDOW.set(id);
        }

        let mut rig = AppRig::new();
        let mut d = Dispatcher::<TwHost>::with_transition(Box::new(PageDip::new()));
        d.request(MachineId::Nav, NavOp::Root(Arg::Root));
        let mut remote = remote::Remote::open();
        let mut ev = [0u8; 128];
        let mut prev = 0u32;
        let mut running = true;
        let (mut mouse_down, mut last_wheel) = (false, 0u32);
        let (mut mouse_down_at, mut mouse_long_sent) = (0u32, false);
        let mut mouse_down_xy: (f32, f32) = (0.0, 0.0);
        let mut pointer_at: Option<(f32, f32)> = None;
        let (mut edge_v, mut edge_h) = (edge::Glide::default(), edge::Glide::default());
        let (mut cursor_motion_at, mut cursor_hidden) = (0u32, true);
        let mut last_pip_tick = 0u32;
        let mut foreground = true;
        let mut last_input = sdl::SDL_GetTicks();
        while running {
            let now = sdl::SDL_GetTicks();
            let dt = if prev == 0 { 0.016 } else { ((now.wrapping_sub(prev)) as f32 / 1000.0).min(0.05) };
            prev = now;
            let tick = Tick { ms: now, dt_us: (dt * 1e6) as u32 };
            let mut inputs = Vec::new();
            while sdl::SDL_PollEvent(ev.as_mut_ptr().cast()) != 0 {
                match input::rd_u32(&ev, 0) {
                    sdl::SDL_QUIT => running = false,
                    sdl::SDL_MOUSEMOTION => {
                        cursor_motion_at = now;
                        cursor_hidden = false;
                        let (x, y) = input::pointer_xy(&ev);
                        pointer_at = Some((x, y));
                        inputs.push(if mouse_down { input::drag(x, y, tick) } else { input::pointer(x, y, tick) });
                    }
                    sdl::SDL_MOUSEBUTTONDOWN if ev[16] == 1 => {
                        let (x, y) = input::pointer_xy(&ev);
                        mouse_down = true;
                        mouse_down_at = now;
                        mouse_long_sent = false;
                        mouse_down_xy = (x, y);
                        inputs.push(input::click(x, y, tick));
                    }
                    sdl::SDL_MOUSEBUTTONUP if ev[16] == 1 => {
                        mouse_down = false;
                        mouse_long_sent = false;
                        inputs.push(input::release(tick));
                    }
                    sdl::SDL_MOUSEWHEEL => {
                        let dy = input::rd_i32(&ev, 20);
                        if dy != 0 && now.wrapping_sub(last_wheel) > 150 {
                            last_wheel = now;
                            if ui::wheel_scrolls_page(d.top_screen().map(|s| s.name())) {
                                inputs.push(input::wheel_event(dy.signum() as f32, tick));
                            } else {
                                inputs.extend(input::wheel(dy, tick));
                            }
                        }
                    }
                    sdl::SDL_KEYDOWN | sdl::SDL_KEYUP => {
                        let (state, wcode, sym) = input::decode_key(&ev);
                        if state & 0xff != 0 && !cursor_hidden && sym & (1 << 30) != 0 && (79..=82).contains(&(sym & 0xff)) {
                            hide_cursor();
                            cursor_hidden = true;
                            pointer_at = None;
                        }
                        if wcode == 505 && state & 0xff != 0 {
                            running = false;
                        }
                        let k = input::key_input(sym, wcode, state, tick);
                        if matches!(k.kind, InputKind::PointerHidden | InputKind::Key { .. }) {
                            pointer_at = None;
                        }
                        inputs.push(k);
                    }
                    sdl::SDL_APP_WILLENTERBACKGROUND | sdl::SDL_APP_DIDENTERBACKGROUND => {
                        if foreground {
                            log("lifecycle: background");
                        }
                        foreground = false;
                        rig.on_background();
                        wl::release();
                    }
                    sdl::SDL_APP_DIDENTERFOREGROUND => {
                        log("lifecycle: foreground");
                        foreground = true;
                        last_input = now;
                        rig.on_foreground();
                        wl::grab(win);
                    }
                    _ => {}
                }
            }
            if let Some(r) = remote.as_mut() {
                let mut quit = false;
                for e in r.poll(tick, &mut quit) {
                    inputs.push(e);
                }
                if quit {
                    running = false;
                }
                // Simulator: the `end` token runs the playing video to its end.
                #[cfg(windows)]
                if r.take_end() && rig.player.active() {
                    let end = if rig.player_view.duration_ms > 0 { rig.player_view.duration_ms as f64 / 1000.0 } else { rig.player.duration_s() };
                    if end > 0.0 {
                        rig.player.seek(end);
                    }
                }
            }
            if !inputs.is_empty() {
                last_input = now;
            }
            // Pointer long press in the player: send BACK (same as S0undTV's gesture).
            if mouse_down && !mouse_long_sent && d.top_screen().map(|s| s.name()) == Some("player") && now.wrapping_sub(mouse_down_at) >= 700 {
                let still = pointer_at.map_or(true, |(x, y)| (x - mouse_down_xy.0).abs() < 36.0 && (y - mouse_down_xy.1).abs() < 36.0);
                if still {
                    mouse_long_sent = true;
                    inputs.push(input::key_input(0, 482, 1, tick));
                    inputs.push(input::key_input(0, 482, 0, tick));
                }
            }
            pip_input(&mut inputs, &mut rig, &mut d);
            if let Some((x, y)) = pointer_at {
                if rig.pip_active() && in_rect(x, y, rig.pip_rect()) {
                    pointer_at = None;
                }
            }
            let had_input = !inputs.is_empty();
            // Pointer resting at the top / bottom edge of the screen scrolls a shelf page.
            {
                const V_BAND: f32 = 44.0;
                let top = d.top_screen().map(|s| s.name());
                let v_side = pointer_at.filter(|_| !mouse_down && top != Some("player")).and_then(|(_, y)| {
                    if y < V_BAND {
                        Some((1i8, y, V_BAND))
                    } else if y >= 1080.0 - V_BAND {
                        Some((-1i8, 1080.0 - y, V_BAND))
                    } else {
                        None
                    }
                });
                if ui::wheel_scrolls_page(top) {
                    if let Some((dir, share, dt2)) = edge_v.frame(v_side, now) {
                        inputs.push(input::wheel_event(dir as f32 * 3.0 * share * dt2, tick));
                    }
                } else if let Some(dir) = edge_v.step(v_side, now, 6.0) {
                    inputs.extend(input::wheel(dir as i32, tick));
                }
                let _ = &mut edge_h;
            }
            if !cursor_hidden && !mouse_down && now.wrapping_sub(cursor_motion_at) > 4000 {
                hide_cursor();
                cursor_hidden = true;
                pointer_at = None;
                inputs.push(plx_machine::machine::InputEvent {
                    at: tick,
                    source: plx_machine::machine::Source::Sdl,
                    kind: InputKind::PointerHidden,
                });
            }
            let step_t0 = Instant::now();
            images::THUMBS.deliver();
            let results = rig.drain(now);
            let r = d.frame_with(&mut rig, tick, inputs, results, &mut NoTap, false);
            let _step_us = step_t0.elapsed().as_micros();
            d.prune(&r.unmounted);
            plx_ui::tex::note_queued(&mut d.budget);
            let _ = last_input;
            if rig.pip_active() && rig.player_view.duration_ms > 0 && now.wrapping_sub(last_pip_tick) >= 500 {
                last_pip_tick = now;
                ui::animating();
            }
            let present = foreground && (r.presented || had_input || ui::take_animating() || plx_machine::idle::should_present(now) || plx_ui::tex::has_pending());
            #[cfg(windows)]
            let present = present || remote.as_ref().is_some_and(|r| r.shot_pending());
            if present {
                plx_gfx::text::begin_frame();
                plx_ui::card_motion::begin_frame(now);
                plx_gfx::gfx::straighten::frame_begin();
                let top_name = d.top_screen().map(|s| s.name());
                let pip_mode = top_name != Some("player") && top_name != Some("chatinput") && rig.pip_active();
                // Docked mini player: scale the whole UI into the space beside the PiP video so
                // the stream does not cover pages or menus.
                if pip_mode {
                    let s = &rig.store.settings;
                    plx_base::surface::set_ui_rect(ui::pip_ui_rect(s.pip_corner, s.pip_size));
                } else {
                    plx_base::surface::set_ui_rect(None);
                }
                let (x, y, w, h) = plx_base::surface::viewport();
                sdl::glViewport(x, y, w, h);
                let video = top_name == Some("player") || d.top_screen().map(|s| s.render()) == Some(plx_ui::screen::RenderStrategy::VideoPlane);
                if video {
                    plx_gfx::gfx::frame_clear_through();
                } else {
                    let c = ui::bg_rgb();
                    plx_gfx::gfx::frame_clear(c.0, c.1, c.2);
                }
                // Simulator: draw the decoded video behind the player UI (HUD and chat go over it).
                #[cfg(windows)]
                if top_name == Some("player") {
                    if let Some(r) = rig.sim_video_rect(top_name) {
                        rig.player.draw_video(r);
                    }
                }
                plx_ui::guard(|| {
                    d.draw(&mut rig, true);
                });
                if pip_mode {
                    // The PiP window and its frame live in full-screen coordinates.
                    plx_base::surface::set_ui_rect(None);
                    let (x, y, w, h) = plx_base::surface::viewport();
                    sdl::glViewport(x, y, w, h);
                }
                pip_draw(&mut rig, top_name != Some("player") && top_name != Some("chatinput"));
                if top_name != Some("player") && top_name != Some("chatinput") {
                    preview_draw(&mut rig);
                }
                #[cfg(windows)]
                if let Some(r) = remote.as_mut() {
                    let (mut dw, mut dh) = (0, 0);
                    sdl::SDL_GL_GetDrawableSize(win, &mut dw, &mut dh);
                    r.take_shots(dw, dh);
                }
                sdl::SDL_GL_SwapWindow(win);
                plx_gfx::gfx::blur_frame_end();
                plx_gfx::gfx::region_frame_end();
                plx_gfx::gfx::snapshot_frame_end();
                plx_gfx::gfx::field_frame_end();
                plx_gfx::gfx::ground_probes_frame_end();
                plx_machine::idle::note_present(now);
            } else {
                plx_gfx::text::warm_fonts_idle(2000, now_us);
                sdl::SDL_Delay(plx_machine::idle::IDLE_POLL_MS);
            }
        }
        log("twitchnative: exit");
        #[cfg(not(windows))]
        {
            rig.player.stop();
            libc::_exit(0);
        }
        #[cfg(windows)]
        sdl::SDL_Quit();
    }
}
