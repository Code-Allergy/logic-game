//! The Rust example: no standard library, the devices as raw addresses.
//!
//!     riscv/sw/build.sh hello_rs
//!
//! (rustup target add riscv32i-unknown-none-elf)
#![no_std]
#![no_main]

use core::panic::PanicInfo;
use core::ptr::write_volatile;

const SCREEN: *mut u8 = 0x2000_0000 as *mut u8;
const TERMINAL: *mut u8 = 0x3000_0000 as *mut u8;
const LEDS: *mut u32 = 0x4000_0010 as *mut u32;

fn print(row: usize, text: &str) {
    for (i, byte) in text.bytes().enumerate() {
        // SAFETY: the terminal is 32 x 16 bytes of write-only memory.
        unsafe { write_volatile(TERMINAL.add(row * 32 + i), byte) };
    }
}

/// The start-up code calls this, as it calls a C `main`.
#[no_mangle]
pub extern "C" fn main() -> i32 {
    print(0, "Hello from Rust!");
    print(2, "Primes below 100 on the LEDs,");
    print(3, "a diagonal on the screen.");
    for i in 0..128 {
        // SAFETY: the screen is 128 x 128 bytes of write-only memory.
        unsafe { write_volatile(SCREEN.add(i * 128 + i), 0x1C) };
    }
    let mut count = 0;
    for n in 2..100u32 {
        if (2..n).take_while(|d| d * d <= n).all(|d| n % d != 0) {
            count += 1;
        }
    }
    // SAFETY: a device register.
    unsafe { write_volatile(LEDS, count) };
    0
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
