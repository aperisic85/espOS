//! Trap handler — srce kernela.
//!
//! Arhitektura (Direct mod):
//!   trap → hardver postavi mepc/mcause/mtval, skoči na `_trap_entry`
//!        → asm: spremi SVE caller-saved + ostale registre na stack
//!        → poziv `trap_dispatch(&mut TrapFrame)` (Rust, siguran teren)
//!        → asm: vrati registre, `mret`
//!
//! Zašto asm na ulazu: kompajler NE SMIJE generirati nijednu instrukciju
//! prije nego su registri spremljeni — Rust funkcija bi odmah dirala
//! sp/ra/a0. Zato je entry `#[naked]`-stil čisti asm blok.

use core::arch::global_asm;
use esp_println::println;

/// Snimka svih general-purpose registara u trenutku trapa.
/// Layout MORA odgovarati offsetima u asm bloku ispod (redoslijed x1..x31,
/// bez x0 koji je hardverski nula). 31 registra × 4 bajta = 124 B po trapu.
#[repr(C)]
#[derive(Debug)]
pub struct TrapFrame {
    pub ra: usize,  // x1  — return address
    pub sp: usize,  // x2  — stack pointer (vrijednost PRIJE trapa)
    pub gp: usize,  // x3
    pub tp: usize,  // x4
    pub t0: usize,  // x5
    pub t1: usize,  // x6
    pub t2: usize,  // x7
    pub s0: usize,  // x8
    pub s1: usize,  // x9
    pub a0: usize,  // x10 — syscall arg0 / povratna vrijednost
    pub a1: usize,  // x11
    pub a2: usize,  // x12
    pub a3: usize,  // x13
    pub a4: usize,  // x14
    pub a5: usize,  // x15
    pub a6: usize,  // x16
    pub a7: usize,  // x17 — syscall broj (Linux konvencija)
    pub s2: usize,  // x18
    pub s3: usize,  // x19
    pub s4: usize,  // x20
    pub s5: usize,  // x21
    pub s6: usize,  // x22
    pub s7: usize,  // x23
    pub s8: usize,  // x24
    pub s9: usize,  // x25
    pub s10: usize, // x26
    pub s11: usize, // x27
    pub t3: usize,  // x28
    pub t4: usize,  // x29
    pub t5: usize,  // x30
    pub t6: usize,  // x31
}

// Entry point trapa. Poravnat na 4 (zahtjev mtvec Direct moda).
// Spremamo svih 31 registara na trenutni stack (za sada dijelimo stack
// s prekinutim kodom — kad dođu user taskovi, ovdje ulazi mscratch swap
// na zaseban kernel stack).
global_asm!(
    r#"
    .section .trap, "ax"
    .global _trap_entry
    .align 4
_trap_entry:
    addi sp, sp, -124        # prostor za TrapFrame (31 * 4)
    sw   ra,   0(sp)
    sw   x2,   4(sp)         # sp prije trapa = sp + 124, popravimo dolje
    sw   gp,   8(sp)
    sw   tp,  12(sp)
    sw   t0,  16(sp)
    sw   t1,  20(sp)
    sw   t2,  24(sp)
    sw   s0,  28(sp)
    sw   s1,  32(sp)
    sw   a0,  36(sp)
    sw   a1,  40(sp)
    sw   a2,  44(sp)
    sw   a3,  48(sp)
    sw   a4,  52(sp)
    sw   a5,  56(sp)
    sw   a6,  60(sp)
    sw   a7,  64(sp)
    sw   s2,  68(sp)
    sw   s3,  72(sp)
    sw   s4,  76(sp)
    sw   s5,  80(sp)
    sw   s6,  84(sp)
    sw   s7,  88(sp)
    sw   s8,  92(sp)
    sw   s9,  96(sp)
    sw   s10, 100(sp)
    sw   s11, 104(sp)
    sw   t3, 108(sp)
    sw   t4, 112(sp)
    sw   t5, 116(sp)
    sw   t6, 120(sp)

    # Popravi spremljeni sp: vrijednost prije trapa je sp + 124
    addi t0, sp, 124
    sw   t0, 4(sp)

    # a0 = &mut TrapFrame → argument Rust dispatchu
    mv   a0, sp
    call trap_dispatch

    lw   ra,   0(sp)
    # sp (4) preskačemo — vraćamo ga na kraju kroz addi
    lw   gp,   8(sp)
    lw   tp,  12(sp)
    lw   t0,  16(sp)
    lw   t1,  20(sp)
    lw   t2,  24(sp)
    lw   s0,  28(sp)
    lw   s1,  32(sp)
    lw   a0,  36(sp)
    lw   a1,  40(sp)
    lw   a2,  44(sp)
    lw   a3,  48(sp)
    lw   a4,  52(sp)
    lw   a5,  56(sp)
    lw   a6,  60(sp)
    lw   a7,  64(sp)
    lw   s2,  68(sp)
    lw   s3,  72(sp)
    lw   s4,  76(sp)
    lw   s5,  80(sp)
    lw   s6,  84(sp)
    lw   s7,  88(sp)
    lw   s8,  92(sp)
    lw   s9,  96(sp)
    lw   s10, 100(sp)
    lw   s11, 104(sp)
    lw   t3, 108(sp)
    lw   t4, 112(sp)
    lw   t5, 116(sp)
    lw   t6, 120(sp)
    addi sp, sp, 124
    mret
    "#
);

extern "C" {
    fn _trap_entry();
}

/// Instalira `_trap_entry` u mtvec (Direct mod).
///
/// # Safety
/// Poziva se točno jednom, nakon što je stack validan. Nakon ovoga svaki
/// trap prolazi kroz naš kod — bug ovdje znači brick do reseta.
pub unsafe fn install() {
    let addr = _trap_entry as usize;
    debug_assert_eq!(addr & 0b11, 0, "mtvec zahtijeva 4-bajtno poravnanje");
    // Donja 2 bita = 00 → Direct mod
    core::arch::asm!("csrw mtvec, {0}", in(reg) addr);
}

pub fn read_mtvec() -> usize {
    let v: usize;
    // SAFETY: čitanje CSR-a nema nuspojava
    unsafe { core::arch::asm!("csrr {0}, mtvec", out(reg) v) };
    v
}

/// Rust dio handlera. Ovdje smo na sigurnom terenu: registri su spremljeni,
/// imamo &mut TrapFrame i normalan Rust.
///
/// PRAVILO: mepc/mcause/mtval čitamo ODMAH, prije ikakvog koda koji bi
/// mogao (kasnije, kad dopustimo nested interrupte) biti prekinut.
#[no_mangle]
extern "C" fn trap_dispatch(frame: &mut TrapFrame) {
    let mcause: usize;
    let mepc: usize;
    let mtval: usize;
    // SAFETY: čitanje CSR-ova nema nuspojava
    unsafe {
        core::arch::asm!("csrr {0}, mcause", out(reg) mcause);
        core::arch::asm!("csrr {0}, mepc",   out(reg) mepc);
        core::arch::asm!("csrr {0}, mtval",  out(reg) mtval);
    }

    let is_interrupt = (mcause >> 31) & 1 == 1;
    let code = mcause & 0x7fff_ffff;

    if is_interrupt {
        handle_interrupt(code, frame);
    } else {
        handle_exception(code, mepc, mtval, frame);
    }
}

fn handle_interrupt(code: usize, _frame: &mut TrapFrame) {
    match code {
        7 => {
            // Machine timer — ovdje kasnije ulazi scheduler tick
            println!("[trap] timer interrupt");
        }
        _ => println!("[trap] interrupt, kod = {code}"),
    }
}

fn handle_exception(code: usize, mepc: usize, mtval: usize, _frame: &mut TrapFrame) {
    match code {
        11 => {
            // ecall iz M-moda — budući syscall ulaz.
            // KLJUČNO: mepc pokazuje NA ecall instrukciju; bez +4 bismo se
            // vratili na nju i vrtjeli trap u beskonačnoj petlji.
            println!("[trap] ecall (M-mode), mepc = {mepc:#010x}");
            // SAFETY: ecall je 4-bajtna (nekomprimirana) instrukcija
            unsafe { core::arch::asm!("csrw mepc, {0}", in(reg) mepc + 4) };
        }
        2 => panic!("[trap] illegal instruction @ {mepc:#010x}, instr = {mtval:#010x}"),
        5 => panic!("[trap] load access fault @ {mepc:#010x}, addr = {mtval:#010x}"),
        7 => panic!("[trap] store access fault @ {mepc:#010x}, addr = {mtval:#010x}"),
        _ => panic!("[trap] exception kod {code} @ {mepc:#010x}, mtval = {mtval:#010x}"),
    }
}