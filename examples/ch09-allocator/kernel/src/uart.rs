use core::sync::atomic::{AtomicBool, Ordering};

const UART_BASE: usize = 0x0900_0000;
const UARTDR: *mut u32 = UART_BASE as *mut u32;
const UARTFR: *const u32 = (UART_BASE + 0x18) as *const u32;
const UARTIBRD: *mut u32 = (UART_BASE + 0x24) as *mut u32;
const UARTFBRD: *mut u32 = (UART_BASE + 0x28) as *mut u32;
const UARTLCR_H: *mut u32 = (UART_BASE + 0x2c) as *mut u32;
const UARTCR: *mut u32 = (UART_BASE + 0x30) as *mut u32;
const TXFF: u32 = 1 << 5;

pub struct Uart {
    dr: *mut u32,
}

impl Uart {
    fn new() -> Self {
        Self { dr: UARTDR }
    }

    fn init(&mut self) {
        unsafe {
            // 禁用 UART
            UARTCR.write_volatile(0);
            // 设置波特率为 115200
            UARTIBRD.write_volatile(1);
            UARTFBRD.write_volatile(40);
            // 设置数据位为 8，启用 FIFO
            UARTLCR_H.write_volatile((1 << 4) | (3 << 5));
            // 启用 UART，启用发送和接收
            UARTCR.write_volatile((1 << 0) | (1 << 8) | (1 << 9));
        }
    }

    pub fn take() -> Option<Self> {
        static TAKEN: AtomicBool = AtomicBool::new(false);
        if TAKEN.swap(true, Ordering::Relaxed) {
            return None;
        }
        let mut uart = Self::new();
        uart.init();
        Some(uart)
    }

    /// 为异常和 panic 输出创建临时句柄，跳过单例检查和硬件初始化。
    ///
    /// # Safety
    /// 调用者必须保证使用期间没有其他执行流访问串口。
    pub unsafe fn steal() -> Self {
        Self::new()
    }

    pub fn put_byte(&mut self, byte: u8) {
        // 当前 virt 板把 PL011 映射在这个地址，两个寄存器均按 32 位访问。
        unsafe {
            while UARTFR.read_volatile() & TXFF != 0 {
                core::hint::spin_loop();
            }
            self.dr.write_volatile(u32::from(byte));
        }
    }
}
