//! MCUI. All state and presentation is loaded from this native mod.
#![deny(unsafe_code)]
pub mod appearance;
pub mod lan;
pub mod layout;
pub mod update;

#[derive(Default)]
struct Mcui;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mcui {}
