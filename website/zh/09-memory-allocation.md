---
title: 内存分配
---

# 内存分配

在本章中，我们将实现一个简单的内存分配器。

## 重新审视链接器脚本

在实现内存分配器之前，让我们定义要由分配器管理的内存区域：

```ld [kernel/kernel.ld] {5-9}
    .stack (NOLOAD) : ALIGN(16) {
        . += 128K;
        __stack_top = .;
    }
    .frame_ram (NOLOAD) : ALIGN(4096) {
        __frame_ram_start = .;
        . += 64 * 1024 * 1024;
        __frame_ram_end = .;
    }
}
```

这里添加了两个新符号，`__frame_ram_start` 和 `__frame_ram_end`。它们标记了栈后面一块内存的起始地址和结束地址（不包含结束地址）。64 MiB 是我们随手选的大小，`ALIGN(4096)` 确保这块内存的起始地址按 4 KiB 对齐。

在链接器脚本中定义这块区域，链接器就能根据内核和栈的大小决定它的位置。这样，即使内核变大了，我们也不用手动修改起始地址来避免重叠。

> [!TIP]
>
> 在 x86-64 上的实际操作系统是在启动时通过从硬件获取信息来确定可用内存区域的（例如，UEFI 的 `GetMemoryMap`）。

## 世界上最简单的内存分配算法

我们来实现一个动态分配内存的函数。它不像 `malloc` 那样按字节分配，而是以一个更大的单位 *“页”* 来分配。在我们的内核里，一页是 4 KiB（4096 字节）。一页大小的物理内存也叫作**页帧**（page frame），这就是代码里 `frame` 的由来。

> [!TIP]
>
> 4 KiB = 4096 = 0x1000（十六进制）。因此，按页对齐的地址写成十六进制时，最后三位总是 `000`。

下面的 `alloc_pages` 函数分配连续的 `num_pages` 页内存并返回起始地址。我们把它放在 `kernel/src/alloc.rs` 里：

<<< @/../examples/ch09-allocator/kernel/src/alloc.rs

你会发现以下关键点：

- `PAGE_SIZE` 表示一页的大小。
- `Allocator::new()` 用 `&raw mut` 取得链接器符号的地址，和第 4 章清空 `.bss` 时一样。`next_frame` 最初指向 `__frame_ram_start`。
- `next_frame` 是 `Allocator` 的一个字段。只要一直用同一个分配器，下一次调用就会从上次停下的地方继续。试想一下，如果每次分配之前都调用一次 `Allocator::new()`，会发生什么？
- 每次分配时，我们先记下 `next_frame` 的旧值，再把它往后挪 `num_pages * PAGE_SIZE` 字节。由于起点按页对齐，每次又只移动整页，返回的地址自然也按页对齐。
- 用剩余字节数除以 `PAGE_SIZE`，就知道还能分配多少页。请求的页数为零或超过剩余页数时，函数返回 `None`，`next_frame` 保持不变。
- 返回地址之前，我们用 `core::ptr::write_bytes` 把分配到的内存清零，避免读到残留数据。它的第三个参数是元素个数。这里用的是 `*mut u8`，每个元素占一个字节，所以传入的正好是字节数。

很简单，不是吗？然而，这个内存分配算法有一个大问题：分配的内存不能被释放！话虽如此，对于我们简单的业余操作系统来说，这已经足够了。

> [!TIP]
>
> 这个算法被称为**碰撞指针分配器**（bump allocator）或**线性分配器**，它实际上在不需要释放的场景中使用。这是一个很有吸引力的分配算法，只需几行代码就能实现，而且速度非常快。
>
> 在实现释放时，通常使用基于位图的算法或使用称为伙伴系统的算法。

## 试试内存分配

接下来测试我们实现的内存分配函数。在 `kernel/src/main.rs` 开头声明模块并引入 `Allocator`：

```rust [kernel/src/main.rs]
mod alloc;
use alloc::Allocator;
```

把上一章 `kernel_main` 末尾故意触发异常的 `udf` 和紧随其后的打印语句换成下面几行。先分配两页，再分配一页。如果内存耗尽，`alloc_pages` 返回 `None`，`expect` 就会触发 panic，打印出 `out of memory`。

```rust [kernel/src/main.rs]
let mut allocator = Allocator::new();
let paddr0 = allocator.alloc_pages(2).expect("out of memory");
let paddr1 = allocator.alloc_pages(1).expect("out of memory");
writeln!(console, "alloc_pages test: paddr0={paddr0:#x}").unwrap();
writeln!(console, "alloc_pages test: paddr1={paddr1:#x}").unwrap();
```

从[教程仓库](https://github.com/ChuanyuXue/operating-system-in-1000-lines/tree/main/examples/ch09-allocator)根目录运行：

```sh
cd examples/ch09-allocator
sh run.sh
```

::: details 查看运行结果（客机串口）
```text
Hello World!
alloc_pages test: paddr0=0x40424000
alloc_pages test: paddr1=0x40426000
```
:::

按下 Ctrl+A，松开后按 X 退出 QEMU。让我们在链接器生成的 `kernel.map` 里找找那两个符号：

```sh
grep __frame_ram kernel.map
```

```text
        40424000         40424000        0     1         __frame_ram_start = .
        44424000         44424000        0     1         __frame_ram_end = .
```

第一个地址 `paddr0` 正好是 `__frame_ram_start` 的地址。再算算两个地址的差，`0x40426000 - 0x40424000 = 0x2000`，正好是第一次分配的两页，也就是 8 KiB！

你的内核大小可能和我的不同，起始地址也可能不一样。只要第一个地址和你自己的 `__frame_ram_start` 一致，第二个地址比它大 `0x2000` 就行了。
