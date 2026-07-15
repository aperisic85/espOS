//! c3os — minimalni edukativni kernel za ESP32-C3 (RV32IMC).
//!
//! Boot lanac: ROM bootloader → esp-riscv-rt (`_start`, stack, .bss) → `main`.
//! Od `main` nadalje sve je naše: mtvec, trap handler, kasnije PMP i scheduler.

#![no_std]
#![no_main]

mod trap;

use esp_backtrace as _;
use esp_hal::main;
use esp_println::println;
esp_bootloader_esp_idf::esp_app_desc!();

#[main]
fn main() -> ! {
    // Periferije preuzimamo samo da ih esp-hal ne dira dalje;
    // od ovog trenutka registri su naši.
    let _peripherals = esp_hal::init(esp_hal::Config::default());

    println!("c3os: boot OK");

    // Instaliraj NAŠ trap handler umjesto esp-hal defaulta.
    // SAFETY: adresa je validna funkcija s ispravnim ABI-jem (vidi trap.rs),
    // poravnata na 4 bajta, i postavljamo Direct mod (donja 2 bita = 00).
    unsafe { trap::install() };

    println!("c3os: mtvec instaliran, mtvec = {:#010x}", trap::read_mtvec());

    // Test 1: izazovi sinkroni exception — ecall iz M-moda (mcause = 11).
    // Handler bi trebao ispisati uzrok i vratiti se (mepc += 4).
    println!("c3os: testiram ecall...");
    unsafe { core::arch::asm!("ecall") };
    println!("c3os: vratili smo se iz ecall trapa — context save/restore radi!");

    // Ovdje kasnije dolazi: PMP setup → prvi user task → scheduler start.
    loop {
        riscv::asm::wfi(); // Wait For Interrupt — spavaj dok nešto ne dođe
    }
}