#![no_std]
#![no_main]

mod console;
mod exception;
mod uart;

use console::Console;
use core::arch::{asm, global_asm};
use core::fmt::Write;
use core::panic::PanicInfo;
use uart::Uart;

global_asm!(
    r#"
    .section .text.boot, "ax"
    .global boot
boot:
    ldr x0, =__stack_top
    mov sp, x0
    b kernel_main
"#
);

#[unsafe(no_mangle)]
pub extern "C" fn kernel_main() -> ! {
    // boot 已设置好栈，当前只有一个核心，尚未使用 .bss 中的静态变量。
    unsafe {
        clear_bss();
    };

    let uart = Uart::take().unwrap();
    let mut console = Console::new(uart);
    exception::install();
    writeln!(console, "Hello World!").unwrap();

    #[cfg(feature = "svc")]
    {
        writeln!(console, "Before SVC").unwrap();
        // 串口空闲，向量表已安装。处理程序返回后从下一条指令继续。
        unsafe { asm!("svc #42") };
        writeln!(console, "After SVC").unwrap();
    }

    // 故意触发同步异常。向量表已安装，串口也已经初始化。
    unsafe { asm!("udf #0") };
    writeln!(console, "unreachable here!").unwrap();

    loop {
        // 在内核中等待事件。被唤醒后继续等待。
        unsafe { asm!("wfe", options(nomem, nostack, preserves_flags)) }
    }
}

// 只能在启动时、首次使用静态变量之前调用。
unsafe fn clear_bss() {
    unsafe extern "C" {
        static mut __bss_start: u8;
        static mut __bss_end: u8;
    }

    let start = &raw mut __bss_start as usize;
    let end = &raw mut __bss_end as usize;
    for addr in start..end {
        unsafe { (addr as *mut u8).write_volatile(0) };
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // 当前只有一个核心，尚未启用中断，panic 后也不会恢复正常执行。
    let uart = unsafe { Uart::steal() };
    let mut console = Console::new(uart);
    let _ = writeln!(console, "{info}");
    loop {
        core::hint::spin_loop();
    }
}
