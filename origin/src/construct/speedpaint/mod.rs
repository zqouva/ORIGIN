// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: ibispaint-x style speedpaint playback, layer modes, undo/lasso & timelapse recorder
// @purpose: replicate real human digital artist workflow in rust
// @timestamp: 2026-12-08

// [`speedpaint_actions_and_layers`]
use crate::raster::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerMode {
    Normal,
    Multiply,
    AddScreen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionType {
    Stroke,
    Fill,
    Erase,
    Undo,
    LassoTransform,
    ToggleLayer,
}

#[derive(Clone, Debug)]
pub struct ArtistAction {
    pub action_type: ActionType,
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub brush_id: u16,
    pub color_rgba: [f32; 4],
    pub layer_id: usize,
    pub tool_state: u8,
}

#[derive(Clone, Debug)]
pub struct SpeedpaintLayer {
    pub id: usize,
    pub name: String,
    pub canvas: Canvas,
    pub mode: LayerMode,
    pub opacity: f32,
    pub visible: bool,
    pub alpha_lock: bool,
    pub clipped_to: Option<usize>,
}

pub struct SpeedpaintEngine {
    pub w: usize,
    pub h: usize,
    pub layers: Vec<SpeedpaintLayer>,
    pub undo_stack: Vec<Vec<SpeedpaintLayer>>,
    pub captured_frames: usize,
}

impl SpeedpaintEngine {
    pub fn new(w: usize, h: usize) -> Self {
        SpeedpaintEngine {
            w,
            h,
            layers: Vec::new(),
            undo_stack: Vec::new(),
            captured_frames: 0,
        }
    }

    pub fn add_layer(&mut self, name: &str, mode: LayerMode, opacity: f32, clipped_to: Option<usize>) -> usize {
        let id = self.layers.len();
        self.layers.push(SpeedpaintLayer {
            id,
            name: name.to_string(),
            canvas: Canvas::new(self.w, self.h),
            mode,
            opacity,
            visible: true,
            alpha_lock: false,
            clipped_to,
        });
        id
    }

    pub fn step(&mut self, action: &ArtistAction, capture_every: usize, op_idx: usize) {
        match action.action_type {
            ActionType::Undo => {
                if let Some(prev) = self.undo_stack.pop() {
                    self.layers = prev;
                }
            }
            ActionType::ToggleLayer => {
                if let Some(l) = self.layers.get_mut(action.layer_id) {
                    l.visible = !l.visible;
                }
            }
            _ => {
                self.undo_stack.push(self.layers.clone());
                if self.undo_stack.len() > 24 {
                    self.undo_stack.remove(0);
                }
            }
        }
        if capture_every > 0 && op_idx % capture_every == 0 {
            self.captured_frames += 1;
        }
    }
}
