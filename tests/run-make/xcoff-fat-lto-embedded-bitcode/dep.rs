#![feature(no_core)]
#![no_core]
#![crate_type = "rlib"]

extern crate minicore;

#[inline(never)]
pub fn answer() -> u32 {
    42
}
