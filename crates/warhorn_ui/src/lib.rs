//! Menus, conversations and presentations. The screen is the one of interface
//! meshes: x from 0 to 1 to the right, y from 0 to 0.75 up.
//!
//! What a screen shows is built without a window, as a [`Canvas`]; the plugin
//! only draws it and reports what the player presses.

mod atlas;
mod canvas;
mod choices;
mod desk;
mod hud;
mod layout;
mod markup;
mod options;
mod panels;
mod parts;
mod plugin;
mod pointer;
mod session;
mod stain;
mod text;

pub use canvas::{Area, Canvas, FIGURES, Figure, Lie, Picture, Piece, Rail, Stance, Strip};
pub use desk::{Board, Button, Cell, Column, Content, Deed, Desk, Press, Print, Row, Tab, Unit};
pub use hud::{Hud, Offer, draw_hud};
pub use layout::{Frame, TalkLayout, draw};
pub use markup::{Markup, Spot, fill};
pub use options::{Knob, PAGES, Setting, Sheet, Slide, Turn};
pub use parts::Meshes;
pub use plugin::{Figures, HudPlugin, Shown, Style, UiPlugin, WindowUi, to_screen, to_window};
pub use pointer::{Buttons, Pointer};
pub use session::{
    About, Action, Call, Choices, Label, Overview, Popup, Question, Remark, Screen, Session, Stand,
    TAKEN, Wish,
};
pub use text::{Align, line_height, width, wrap};
