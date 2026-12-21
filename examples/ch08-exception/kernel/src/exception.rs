use core::arch::{asm, global_asm};

global_asm!(include_str!("vectors.S"));

pub fn install() {
    unsafe extern "C" {
        static vectors: u8;
    }
    // 启动在 EL1，vectors.S 保证表的起始地址按 2 KiB 对齐。
    unsafe {
        asm!("msr VBAR_EL1, {base}", "isb", base = in(reg) &raw const vectors);
    }
}

#[repr(C)]
struct TrapFrame {
    x: [u64; 31],
    elr: u64,
    spsr: u64,
}

// 由 sync_el1 调用，x0 指向栈上的异常帧，x1 是 ESR_EL1。
#[unsafe(no_mangle)]
extern "C" fn handle_sync(frame: &TrapFrame, esr: u64) {
    let ec = (esr >> 26) & 0x3f;
    panic!(
        "unexpected exception: EC={ec:#04x}, ESR_EL1={esr:#010x}, ELR_EL1={:#018x}",
        frame.elr
    );
}
