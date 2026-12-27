pub mod client;
pub mod engine;
pub mod models;
mod timing;
pub mod worker;

use es_model::studio::Ticks;
use serde::{Deserialize, Serialize};

/// Words are in order and never overlap, and each ends after it starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    pub language: String,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub text: String,
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub start: Ticks,
    pub end: Ticks,
    pub confidence: f32,
}
