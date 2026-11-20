// SPDX-License-Identifier: GPL-3.0-only

//! Last known player position. Connection-owned so play/visibility does not
//! leak its types into the pipeline.

#[derive(Clone, Copy, Debug)]
pub struct PlayerPose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

impl PlayerPose {
    pub fn new(x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> Self {
        Self {
            x,
            y,
            z,
            yaw,
            pitch,
        }
    }
}
