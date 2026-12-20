//! UIKit owns the returned view (+1). The separate board handle only queues
//! updates. Swift copies each event immediately and looks up the weak host by id.
use super::*;
use crate::surface::interaction::StrokeInput;
use rune::Phase;
use std::ffi::{CStr, c_char, c_void};

type Callback = extern "C" fn(u64, *const u8, usize);
#[derive(Clone, Copy)]
pub(super) struct Sink(u64, Callback);
impl Sink {
    pub(super) fn send(self, text: &str) {
        (self.1)(self.0, text.as_ptr(), text.len());
    }
}

// All calls originate from StageView on the main thread. Board pointers are
// borrowed for a single call and released once when the view is dismantled.
#[unsafe(no_mangle)]
unsafe extern "C" fn ac_stage_create(
    id: u64,
    callback: Callback,
    out: *mut *mut Board,
) -> *mut c_void {
    let app = application(false);
    let handle = app.handle();
    let view = rune::ios::view_app(app);
    handle.update(move |s, _| s.sink = Some(Sink(id, callback)));
    unsafe { *out = Box::into_raw(Box::new(Board { handle })) };
    view
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ac_stage_release(board: *mut Board) {
    unsafe { drop(Box::from_raw(board)) };
}

// The host lends nul-terminated UTF-8 strings. sync parses both before queuing.
#[unsafe(no_mangle)]
unsafe extern "C" fn ac_stage_sync(
    board: &Board,
    state: *const c_char,
    doc: *const c_char,
) -> bool {
    let Ok(input) = unsafe { CStr::from_ptr(state) }.to_str() else {
        return false;
    };
    let json = if doc.is_null() {
        None
    } else {
        let Ok(value) = unsafe { CStr::from_ptr(doc) }.to_str() else {
            return false;
        };
        Some(value.to_owned())
    };
    board.sync(input, json).is_ok()
}

#[unsafe(no_mangle)]
extern "C" fn ac_stage_camera(board: &Board, w: f32, h: f32, x: f32, y: f32, zoom: f32) {
    if !(zoom > 0. && [w, h, x, y, zoom].iter().all(|n| n.is_finite())) {
        return;
    }
    board.handle.update(move |s, tx| {
        s.stage = Rect::new(0., 0., w, h);
        s.camera = Some(Camera {
            center: (s.stage.size() * 0.5 - Point::new(x, y)) / zoom,
            zoom,
        });
        tx.instant();
    });
}

#[unsafe(no_mangle)]
extern "C" fn ac_stage_touch(
    board: &Board,
    phase: u8,
    x: f32,
    y: f32,
    start_x: f32,
    start_y: f32,
    taps: u32,
    stylus: bool,
    extend: bool,
) {
    let point = Point::new(x, y);
    let start = Point::new(start_x, start_y);
    let input = StrokeInput {
        phase: match phase {
            0 => Phase::Down,
            1 => Phase::Move,
            _ => Phase::Up,
        },
        point,
        start,
        delta: point - start,
        clicks: taps,
        mods: rune::Mods {
            shift: extend,
            ..Default::default()
        },
        cancelled: phase == 3,
    };
    board.handle.update(move |s, tx| {
        if s.blocked {
            return;
        }
        if stylus && s.tool == Tool::Select && input.phase == Phase::Down {
            s.choose(Tool::Pencil);
        }
        s.stroke(&input, tx);
        if input.cancelled && stylus {
            s.choose(Tool::Select);
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ac_stage_image(
    board: &Board,
    id: u64,
    w: u32,
    h: u32,
    data: *const u8,
    len: usize,
) -> bool {
    if w > 8192 || h > 8192 || len != w as usize * h as usize * 4 {
        return false;
    }
    // The CGContext's storage is borrowed only until we copy the RGBA bytes.
    let mut rgba = unsafe { std::slice::from_raw_parts(data, len) }.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        let a = u32::from(pixel[3]);
        if a > 0 && a < 255 {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    board.image(id as f64, w, h, rgba).is_ok()
}
