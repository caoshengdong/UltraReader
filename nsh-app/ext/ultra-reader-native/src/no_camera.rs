//! What stands in for `src/ffi.cpp` on a phone, where a tap turns the page and no camera watches
//! the hand: the gestures never start.

use std::ffi::{c_char, c_int};

use crate::{RawGesture, RawImage};

pub unsafe fn ultra_image_free(_image: *mut RawImage) {}

pub unsafe fn ultra_gesture_start(_palm: *const c_char, _landmark: *const c_char, _sensitivity: f32, _preview: bool,
                                  _camera: *const c_char) -> bool {
    false
}

pub unsafe fn ultra_gesture_stop() {}

pub unsafe fn ultra_gesture_poll(_output: *mut RawGesture) -> bool {
    false
}

pub unsafe fn ultra_gesture_status() -> *const c_char {
    std::ptr::null()
}

pub unsafe fn ultra_gesture_camera() -> *const c_char {
    std::ptr::null()
}

pub unsafe fn ultra_gesture_cameras() -> *const c_char {
    std::ptr::null()
}

pub unsafe fn ultra_gesture_select_camera(_name: *const c_char) {}

pub unsafe fn ultra_gesture_preview(_output: *mut RawImage) -> bool {
    false
}

pub unsafe fn ultra_gesture_sensitivity(_sensitivity: f32) {}

pub unsafe fn ultra_gesture_allow(_kinds: u32) {}

pub unsafe fn ultra_gesture_rotation(_degrees: c_int) {}

pub unsafe fn ultra_screen_turn(_x: f64, _y: f64) -> c_int {
    0
}

pub unsafe fn ultra_gesture_reset() {}

pub unsafe fn ultra_gesture_recording() -> *const c_char {
    std::ptr::null()
}

pub unsafe fn ultra_gesture_record(_directory: *const c_char) {}

pub unsafe fn ultra_gesture_label(_label: *const c_char) {}
