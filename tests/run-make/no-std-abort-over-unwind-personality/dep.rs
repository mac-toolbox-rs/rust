#![no_std]

// Built with panic=unwind: `call` has a landing pad (the guard is dropped when `side` unwinds),
// so its unwind information names the personality routine.

pub struct Guard(pub u32);

impl Drop for Guard {
    fn drop(&mut self) {
        unsafe { side(self.0) }
    }
}

unsafe extern "C-unwind" {
    fn side(x: u32);
}

#[inline(never)]
pub fn call(x: u32) -> u32 {
    let _guard = Guard(x);
    unsafe { side(x + 1) };
    x + 2
}
