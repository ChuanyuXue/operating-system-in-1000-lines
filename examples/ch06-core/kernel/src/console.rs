use crate::uart::Uart;
use core::fmt;

pub struct Console {
    uart: Uart,
}

impl Console {
    pub fn new(uart: Uart) -> Self {
        Self { uart }
    }
}

impl fmt::Write for Console {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            if byte == b'\n' {
                self.uart.put_byte(b'\r');
            }
            self.uart.put_byte(byte);
        }
        Ok(())
    }
}
