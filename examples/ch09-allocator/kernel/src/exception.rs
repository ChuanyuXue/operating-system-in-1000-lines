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
    elr: u64,  // 异常返回地址
    spsr: u64, // Pstate
}

// 由 sync_el1 调用，x0 指向栈上的异常帧，x1 是 ESR_EL1。
// esr: Exception Syndrome Register，异常综合寄存器，包含异常类型和附加信息。
#[unsafe(no_mangle)]
extern "C" fn handle_sync(frame: &TrapFrame, esr: u64) {
    let ec = (esr >> 26) & 0x3f;
    // EC=0x15 是 SVC 指令异常，这里从 EL1 进入 EL1 的异常处理程序。
    if ec == 0x15 {
        use crate::{console::Console, uart::Uart};
        use core::fmt::Write;

        let imm = esr & 0xffff; // SVC 指令中的 16 位立即数
        // 单核且中断已屏蔽，调用方在两次串口输出之间触发 SVC。
        let mut console = Console::new(unsafe { Uart::steal() });
        let _ = writeln!(console, "Received SVC #{imm}");
        return; // ELR_EL1 已指向 svc 的下一条指令
    }

    panic!(
        "unexpected exception: EC={ec:#04x}, ESR_EL1={esr:#010x}, ELR_EL1={:#018x}",
        frame.elr
    );
}
