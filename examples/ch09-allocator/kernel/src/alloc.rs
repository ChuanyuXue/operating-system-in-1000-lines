use core::ptr::write_bytes;

const PAGE_SIZE: usize = 4096;

pub struct Allocator {
    frame_ram_end: usize,
    next_frame: usize,
}

impl Allocator {
    pub fn new() -> Self {
        unsafe extern "C" {
            static mut __frame_ram_start: u8;
            static mut __frame_ram_end: u8;
        }

        let frame_ram_start = &raw mut __frame_ram_start as usize;
        let frame_ram_end = &raw mut __frame_ram_end as usize;

        Self {
            frame_ram_end,
            next_frame: frame_ram_start,
        }
    }

    pub fn alloc_pages(&mut self, num_pages: usize) -> Option<usize> {
        let remaining = self.frame_ram_end - self.next_frame;
        if num_pages == 0 || num_pages > remaining / PAGE_SIZE {
            return None;
        }

        let start_frame = self.next_frame;
        self.next_frame += num_pages * PAGE_SIZE;

        unsafe {
            write_bytes(start_frame as *mut u8, 0, num_pages * PAGE_SIZE);
        }

        Some(start_frame)
    }
}
