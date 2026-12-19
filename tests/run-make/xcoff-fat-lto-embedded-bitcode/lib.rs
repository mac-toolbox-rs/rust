#![feature(no_core)]
#![no_core]
#![crate_type = "staticlib"]

extern crate dep;
extern crate minicore;

#[unsafe(no_mangle)]
pub extern "C" fn entry() -> u32 {
    dep::answer()
}
