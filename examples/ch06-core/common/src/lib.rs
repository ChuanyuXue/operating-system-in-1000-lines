#![no_std]

pub struct Buffer(pub [u8; 6]);

pub fn prepare(mut buf: Buffer) -> Buffer {
    buf.0.fill(0xa5);
    buf.0[..3].copy_from_slice(b"abc");
    buf
}
