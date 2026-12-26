//! Exercise the real Rust window procedures with the test host's simulated dialogs.
#![no_main]
#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused,
    unreachable_code
)]
#![deny(static_mut_refs)]
extern crate homecraft;
#[path = "../src/windows.rs"]
mod windows;
