#![no_std]
#![no_main]

extern crate dep;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}

#[unsafe(no_mangle)]
pub extern "C" fn entry(x: u32) -> u32 {
    dep::call(x)
}
