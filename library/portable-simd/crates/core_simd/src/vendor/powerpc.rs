use crate::simd::*;

#[cfg(target_arch = "powerpc")]
use core::arch::powerpc::*;

#[cfg(target_arch = "powerpc64")]
use core::arch::powerpc64::*;

from_transmute! { unsafe u8x16 => vector_unsigned_char }
from_transmute! { unsafe i8x16 => vector_signed_char }
from_transmute! { unsafe u16x8 => vector_unsigned_short }
from_transmute! { unsafe i16x8 => vector_signed_short }
from_transmute! { unsafe u32x4 => vector_unsigned_int }
from_transmute! { unsafe i32x4 => vector_signed_int }
from_transmute! { unsafe f32x4 => vector_float }

from_transmute! { unsafe f64x2 => vector_double }
from_transmute! { unsafe i64x2 => vector_signed_long }
from_transmute! { unsafe u64x2 => vector_unsigned_long }
