// `iced::widget::Component`/`component` are deprecated since iced 0.13 but still
// available (feature `lazy`) in 0.14.
#![allow(deprecated)]

pub mod style;

pub mod widget;
pub use widget::{
    amp_cabinet_label, button, checkbox, dsp, dsp_cell, hslider, knob, label, modal, panel_title,
    pick_list, radio, settings_checkbox, switch, text_input, toggler, value_label,
};

pub mod amp;
pub mod cabinet;
pub mod compressor;
pub mod delay;
pub mod effect;
pub mod noise_gate;
pub mod reverb;
pub mod utility_settings;
pub mod wah_expr;

pub mod app;
pub use app::APP_NAME;

pub mod jstation;
use jstation::JStation;

pub mod midi;
