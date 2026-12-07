// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Rust, zero-dependency core linked into Gecko (`gkrust`) for Zen Browser Lite.
//!
//! Houses the boosts color filter, accent cache, style math, compact-mode mouse
//! bounds, timed tab unloader, and their `extern "C"` FFI boundary.

#![deny(unsafe_code)]

pub mod boosts_accent_cache;
pub mod boosts_color_filter;
pub mod boosts_style;
pub mod ffi;
pub mod mouse_bounds;
pub mod tab_unloader;
