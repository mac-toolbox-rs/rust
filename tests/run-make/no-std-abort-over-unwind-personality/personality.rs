#![no_std]
#![no_main]
#![feature(lang_items)]
#![allow(internal_features)]

extern crate dep;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}

#[lang = "eh_personality"]
fn personality() {}

#[unsafe(no_mangle)]
pub extern "C" fn entry(x: u32) -> u32 {
    dep::call(x)
}
