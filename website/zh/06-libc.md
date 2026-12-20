---
title: 所有权、借用与 unsafe
---

# 所有权、借用与 unsafe

在原书中，我们需要自己实现 `memcpy`、`memset` 等 C 标准库函数。而在 Rust 中，即使使用了 `#![no_std]`，我们仍然可以使用 `core` 库提供的这些功能。

既然 Rust 已经帮我们实现了这些函数，我们就借这个机会，通过它们来学习 Rust 中一个非常重要的概念——所有权（Ownership），以及在编写操作系统时经常会遇到的 `unsafe`。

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

## 谁拥有这六个字节？

假设我们想把刚才的操作放进一个函数里。先用一个结构体把数组包起来，给它取名叫 `Buffer`。`buf.0` 就是这个结构体的第一个字段，也就是刚才的数组。

本章把这段代码放在单独的 `common` 库里，方便以后和应用程序共用。

<<< @/../examples/ch06-core/common/src/lib.rs

在 `kernel_main` 里试着这样调用它：

```rust
let buf = Buffer([0; 6]);
let ready = prepare(buf);
writeln!(console, "{:02x?}", buf.0).unwrap(); // 编译错误
```

为什么不能打印 `buf` 了？创建 `Buffer` 时，`buf` 拥有这个值。调用 `prepare(buf)` 时，我们把值传给了函数，所有权也跟着转移了。Rust 把这个过程叫作**移动**（move）。函数返回时，调用者用 `ready` 接住了返回值。把最后一行的 `buf.0` 改成 `ready.0` 就能编译了。

这里特意把数组包了一层。你可以试着去掉这层包装，让 `prepare` 直接接收和返回 `[u8; 6]`。这次，原来的 `buf` 还能打印出来，而且里面仍然是六个零！

这是因为 `u8` 实现了 `Copy`，由它组成的数组也实现了 `Copy`。按值传参时，函数拿到的是一份副本。我们定义的 `Buffer` 没有实现 `Copy`，即使它里面只有一个数组。

## 借用一段内存

再看一眼 `prepare`。为什么调用了 `buf.0.fill(0xa5)` 之后，还能接着用同一个数组？看看切片上这两个方法的签名：

```rust
pub fn fill(&mut self, value: T) where T: Clone
pub fn copy_from_slice(&mut self, src: &[T]) where T: Copy
```

这里的 `T` 是元素类型，在我们的例子里就是 `u8`。`&mut self` 表示方法只需要临时借用这段内存来修改它。借用结束后，所有者就可以继续使用它了。

把复制的那一行拆开写，两个借用就很清楚了：

```rust
let src: &[u8] = b"abc";
let dst: &mut [u8] = &mut buf.0[..3];
dst.copy_from_slice(src);
```

- `src` 是共享引用。我们可以读取源切片，其他人也可以同时读。
- `dst` 是可变引用。在用它写入这三个字节期间，我们独占这段内存。

切片引用带着长度，所以不用再传一个参数告诉函数要复制多少字节。试着把 `[..3]` 改成 `[..4]`，代码可以编译，但运行时会触发 panic，因为两个切片的长度必须相等。下一章我们就来看看怎样把 panic 信息打印出来。

为什么还要写 `T: Copy`？复制以后，源切片里的元素仍然要能使用。假如元素拥有一块独占的内存，直接把它的地址复制一份，就可能产生两个都认为自己有权释放这块内存的所有者。

## 如果源和目标重叠呢？

现在把 `abc` 往右挪一个字节。先把接收返回值的那行改成 `let mut ready = prepare(buf);`，再试试：

```rust
ready.0[1..4].copy_from_slice(&ready.0[..3]); // 编译错误
```

画出两个切片就知道问题在哪儿了：

```text
下标       0   1   2   3   4   5
原来的值  61  62  63  a5  a5  a5
源        61  62  63
目标          61  62  63
```

下标 1 和 2 同时出现在两个切片里。要是从左往右逐个复制，第一步就会用 `a` 覆盖还没来得及读的 `b`。Rust 也不允许我们同时这样借用这两个切片。

切片有一个专门处理这种情况的方法。只借用一次整个数组，再告诉它源范围和目标起点就行了：

```rust
ready.0.copy_within(0..3, 1);
```

## 什么时候需要 unsafe？

既然有了 `fill`，第 04 章清零 `.bss` 的时候，为什么还要用 `unsafe`？

回头看看 `clear_bss`。链接器给了我们两个地址：

```rust
let start = &raw mut __bss_start as usize;
let end = &raw mut __bss_end as usize;
for addr in start..end {
    unsafe { (addr as *mut u8).write_volatile(0) };
}
```

刚才的数组是 Rust 创建的，编译器知道它有多大，也能检查谁正在借用它。现在我们只有两个地址。把一个整数转成裸指针 `*mut u8` 很容易，可谁能保证往这个地址写一个字节不会把正在使用的栈清掉？

这就要去看链接脚本和启动代码了。链接脚本把 `.bss` 放在可写的 RAM 中，栈在这段范围之外。启动时只有一个核心在执行这段代码，也还没有其他代码在使用这些静态变量。

这里有两处 `unsafe`，读代码时可以分别问两个问题：

- 看到 `unsafe fn clear_bss()`，问「调用它之前，我得保证什么？」这里要求在启动早期、使用这些静态变量之前清零。
- 看到 `unsafe { ...write_volatile(0) }`，问「凭什么可以往这里写？」答案就在前面的内存布局和启动顺序里。`volatile` 本身并不检查地址是否合法。

即使用 `core::slice::from_raw_parts_mut` 把地址和长度变成切片，再调用 `fill(0)`，创建切片的那一步仍然需要 `unsafe`。我们得先保证整段内存满足可变切片的要求，包括在借用期间独占它。把代码放进 `unsafe` 块也不会关掉借用检查器。

再想想上一章的串口。`uart::put_byte` 的调用者只需要给它一个字节。至于寄存器映射在哪儿、应该按多少位访问，这些细节都留在了 `uart.rs` 里。以后写驱动时，我们也会尽量把需要人工检查的代码集中在这样的地方。

## 运行一下

在[本章源码](https://github.com/ChuanyuXue/operating-system-in-1000-lines/tree/main/examples/ch06-core)中，`kernel/src/main.rs` 引入了 `use common::{Buffer, prepare};`。在上一章的两行输出之后，加上：

```rust
let buf = Buffer([0; 6]);
let mut ready = prepare(buf);
writeln!(console, "{:02x?}", ready.0).unwrap();

ready.0.copy_within(0..3, 1);
writeln!(console, "{:02x?}", ready.0).unwrap();
```

从教程仓库根目录运行：

```sh
cd examples/ch06-core
sh run.sh
```

```text
Hello World!
1 + 2 = 3, 1234abcd
[61, 62, 63, a5, a5, a5]
[61, 61, 62, 63, a5, a5]
```

最后一行有两个 `61`。想一想，为什么第一个 `a` 还在？这里的「往右挪一个字节」和前面讲的所有权移动有什么区别？
