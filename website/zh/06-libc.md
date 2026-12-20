---
title: 所有权、借用与 unsafe
---

# 所有权、借用与 unsafe

在原书中，我们需要自己实现 `memcpy`、`memset` 等 C 标准库函数。而在 Rust 中，即使使用了 `#![no_std]`，我们仍然可以使用 `core` 库提供的这些功能。

既然 Rust 已经帮我们实现了这些函数，我们就借这个机会，用上一章的串口来学习 Rust 中一个非常重要的概念——所有权（Ownership），以及在编写操作系统时经常会遇到的 `unsafe`。

## 写了 no_std，为什么还有库可以用？

仔细想想，并不是所有的标准库函数都需要操作系统。例如，`memcpy` 只需要把数据从一块内存复制到另一块内存，而 `strlen` 只需要遍历字符串。事实上，原书在这一章实现的几个 libc 函数也都不依赖操作系统。相比之下，打开文件、创建线程等操作通常需要通过系统调用（System Call）请求操作系统的帮助。

Rust 把不依赖操作系统、也不需要堆分配器的基础功能放在了 `core` 库中。因此，即使写了 `#![no_std]`，我们仍然可以使用 `core`。上一章用来格式化字符串的 `core::fmt` 就是其中的一部分。

往一块已有的内存里填几个字节，当然也不需要操作系统。试试看：

```rust
let mut buf = [0u8; 6];
buf.fill(0xa5);
buf[..3].copy_from_slice(b"abc");
```

`fill` 把六个字节都填成了 `0xa5`。接着，`copy_from_slice` 把前三个字节改成了 `a`、`b`、`c`，也就是十六进制的 `61 62 63`。这就完成了原书中 `memset` 和 `memcpy` 的工作。

> 编译器可能把这些操作编译成几条指令，也可能生成对 `memcpy` 等底层函数的调用。我们的裸机目标可以由 `compiler_builtins` 提供这些实现，无需链接整套 libc。

## 谁在使用串口？

上一章，我们用这两行代码初始化串口，创建控制台：

```rust
uart::init();
let mut console = Console;
```

如果再写一行 `let mut another = Console;`，会发生什么？

两个控制台都能往同一个串口写数据。再看看上一章的 `uart::put_byte`，你甚至可以绕过控制台，直接调用它。假如有一天我们想把这个串口留给调试器用，怎么知道还有哪些地方在往里面打日志呢？

我们可以让使用串口的代码先拿到一个 `Uart`。这个值代表使用串口的权利，通常叫作**句柄**（handle）。整个内核只发放一个这样的句柄。

```rust
let uart = Uart::take().unwrap();
let mut console = Console::new(uart);
```

先看看 `Console::new` 做了什么：

```rust
pub struct Console {
    uart: Uart,
}

impl Console {
    pub fn new(uart: Uart) -> Self {
        Self { uart }
    }
}
```

原来 `Console` 是个空结构体，现在它有了一个字段，用来保存传进来的串口句柄。试着在创建控制台之后再加一行：

```rust
let another = Console::new(uart); // 编译错误
```

编译器会告诉我们 `use of moved value: uart`。第一次调用 `Console::new(uart)` 时，句柄的所有权就从变量 `uart` 转移到了函数参数，随后又存进了返回的 `Console`。Rust 把这样的转移叫作**移动**（move）。现在，想用这个串口，就得通过 `console` 了。

## 为什么字节可以复制？

如果把同一个字节发两次呢？在把串口交给控制台之前，试试下面的代码：

```rust
let mut uart = Uart::take().unwrap();
let byte = b'A';
uart.put_byte(byte);
uart.put_byte(byte);
```

这段代码会打印两个 `A`。同样是按值传参，为什么第二次还能用 `byte`？

因为 `u8` 实现了 `Copy`，每次传给函数的都是一份副本。复制一个字节很容易理解。可如果把串口寄存器的地址复制一份，板子上会多出一个串口吗？两个地址仍然指向同一个设备。这就是我们没有给 `Uart` 实现 `Copy` 的原因。

等等，第二次调用时，为什么 `uart` 也还能用？

## 借用

看看 `put_byte` 的第一个参数：

```rust
pub fn put_byte(&mut self, byte: u8)
```

这里的 `&mut self` 相当于 `self: &mut Uart`。调用 `uart.put_byte(byte)` 时，Rust 会自动帮我们借用 `uart`，相当于写了 `Uart::put_byte(&mut uart, byte)`。这次调用结束，借用也就结束了。串口仍然归我们所有，可以接着发下一个字节。

现在再看上一章实现过的 `write_str`，你应该能看出它借用了哪两样东西：

<<< @/../examples/ch06-core/kernel/src/console.rs

- `&mut self` 可变借用控制台。为了调用 `put_byte`，我们需要独占地借用里面的 `uart`。
- `text: &str` 共享借用字符串。我们只读取它的字节，其他代码也可以同时读。

回头看开头的 `buf[..3].copy_from_slice(b"abc")`，道理是一样的。目标切片需要修改，所以用可变借用。源切片只用来读，所以用共享借用。

## 第一个句柄从哪儿来？

所有权规则能阻止我们把同一个句柄交给两个控制台。可如果再调用一次 `Uart::take()` 呢？编译器怎么知道板子上有几个串口？

它不知道。我们得在 `uart.rs` 里把这个限制写出来：

<<< @/../examples/ch06-core/kernel/src/uart.rs

`dr` 是私有字段，模块外的代码不能自己构造一个 `Uart`。调用 `take` 时，`TAKEN.swap(true, Ordering::Relaxed)` 把标记设为 `true`，同时返回原来的值。这两步合起来是一次原子操作。只需要保证有一个调用者能拿到原来的 `false`，因此这里用 `Relaxed` 就够了。

第一次调用会初始化串口，返回 `Some(Uart { ... })`。之后再调用就会得到 `None`。即使丢弃句柄也不会重置标记。我们的内核只在启动时获取一次串口，所以在 `kernel_main` 里直接用 `unwrap()` 取出句柄。

## 为什么还需要 unsafe？

我们已经独占了串口，为什么往里面写一个字节还要用 `unsafe`？

```rust
unsafe { self.dr.write_volatile(u32::from(byte)) };
```

试想一下，如果把 `UART_BASE` 写错了，前面所有的借用检查仍然能通过。Rust 知道这个句柄归谁，却不知道 QEMU 的 `virt` 板把什么设备放在了 `0x0900_0000`。

这里的 `dr` 是一个裸指针（`*mut u32`）。通过它写寄存器之前，我们要根据板子的内存布局和串口手册，确认地址映射到了数据寄存器、地址满足对齐要求，而且设备允许按 32 位写入。`volatile` 告诉编译器这次写入本身就有意义，不能把它当作一次无用的赋值删掉。它不会帮我们检查地址。

这些需要人工确认的细节都留在了 `uart.rs` 里。调用 `console` 打印一行字，仍然和上一章一样简单。

## 运行一下

从[教程仓库](https://github.com/ChuanyuXue/operating-system-in-1000-lines/tree/main/examples/ch06-core)根目录运行：

```sh
cd examples/ch06-core
sh run.sh
```

```text
Hello World!
1 + 2 = 3, 1234abcd
```

输出和上一章完全一样。试着在 `Console::new(uart)` 后面分别加上下面两行，每次只加一行：

```rust
let another = Console::new(uart);
let another = Uart::take().unwrap();
```

哪一行会在编译时出错？哪一行能编译，却让串口一直没有输出？下一章，我们就让内核把 panic 的原因打印出来。
