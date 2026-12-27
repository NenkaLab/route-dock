//! The blocks and links of a canvas, as `canvas` builds them.

use std::collections::HashMap;

/// (card id, exit block id, by a router rule)
pub type Way = (String, String, bool);

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// block id ("<id>/out" for the output half of a wireless pair, "pc" for the PC block)
    pub key: String,
    pub kind: i32,
    pub title: String,
    pub detail: String,
    pub x: f64,
    pub y: f64,
    pub ins: usize,
    pub outs: usize,
    pub in_labels: Vec<String>,
    pub out_labels: Vec<String>,
    /// pass-through: input lane -> output lane
    pub wires: Vec<(usize, usize)>,
    /// pass-through: wired freely (its two sides added to apart)
    pub routed: bool,
    /// pass-through: open as a box (named lanes, wiring edited inside); folded = the small block
    pub open: bool,
    /// "#rrggbb" or "" (automatic)
    pub color: String,
    /// the card this block is (inbound blocks)
    pub card: String,
    /// the lines under the title: text and tone (0 normal, 1 warning, 2 muted, 3 via
    /// chain, 4 on); a card's state line is added by the window (it changes without a new canvas)
    pub lines: Vec<(String, i32)>,
    /// the colour its links leave in ("" = the default): its own, or what comes into it
    pub swatch: String,
    /// a router / IF: each output's key (rule id / "default"), own colour and the colour its link has
    pub out_colors: Vec<(String, String, String)>,
    /// a router / IF: a manual switch's position (None = not a switch: its rules decide)
    pub switch: Option<bool>,
    /// a router / IF: which rule outputs have a condition (the engine skips the others)
    pub conds: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub from: String,
    pub out: usize,
    pub to: String,
    pub inp: usize,
    pub color: String,
    /// a mix of several colours
    pub mixed: bool,
    /// its own shape ("" = the board's) and the points it bends at (`lines`)
    pub shape: String,
    pub points: Vec<(f64, f64)>,
}

#[derive(Default, Debug)]
pub struct View {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    /// the shape of the links without one of their own (`lines::SHAPES`; "" = "curve")
    pub shape: String,
    /// (card id, exit block id, sent there by a router rule) -> indexes into links that this card's traffic going
    /// that way runs along (a rule and the default can both lead to one exit, on different links)
    pub paths: HashMap<Way, Vec<usize>>,
}
