---
title: 异常
---

# 异常

**异常**（exception）是 CPU 提供的一种机制，让内核有机会处理各种事件，比如访问尚未映射的内存、执行未定义指令，以及发起系统调用。

如果你用过 C++ 或 Java，可以把它想象成一个由硬件帮忙实现的 `try-catch`。平时，CPU 就像在执行 `try` 块里的代码。一旦遇到需要内核介入的情况，它就跳到内核事先准备好的异常处理程序里，相当于进入了 `catch` 块。

有趣的地方在于，`catch` 块执行完以后，我们通常不会回到抛出异常的那一行。可内核有时能让 CPU **重新执行刚才出错的那条指令**。比如，程序读到一个还没映射的页面时，内核可以先把这个页面映射好，再让 CPU 重试刚才的读取。对程序来说，就像什么都没发生过一样。是不是很酷？

内核自己也会触发异常。如果 QEMU 里的内核突然没了动静，串口上连上一章的 panic 消息都没有，就有可能是 CPU 遇到了异常。写 JavaScript 时，你也许会一开始就监听 `unhandledrejection`，免得漏掉没人处理的 Promise 错误。出于同样的考虑，我建议尽早写好异常处理程序。这样，即使内核遇到了无法恢复的错误，至少也能在停下来之前告诉我们哪里出了问题。

## 异常的生命周期

假设内核执行了一条未定义指令。异常是由当前执行的指令直接引起的，叫作**同步异常**（synchronous exception）。在我们的 QEMU 环境里，处理过程如下：

1. CPU 在 EL1 执行到这条未定义指令，触发同步异常。这个异常由 EL1 处理，CPU 仍然运行在 EL1。
2. CPU 把返回地址和当前的[处理器状态](./02-assembly.md#pstate)分别保存到 `ELR_EL1` 和 `SPSR_EL1`，并在 `ESR_EL1` 中记录异常原因。
3. CPU 在异常向量表中找到对应的入口，从那里开始执行内核准备好的指令。
4. 从这里开始就轮到内核了。CPU 没有自动保存 `x0` 到 `x30`。入口处的汇编代码先把需要保留的通用寄存器保存到栈上，再调用 Rust 函数处理异常。
5. 如果可以继续执行，内核就恢复保存的通用寄存器，执行 `eret` 指令。CPU 从 `SPSR_EL1` 恢复处理器状态，跳到 `ELR_EL1` 指定的地址。

处理同步异常时，内核主要会用到下面几个系统寄存器：

| 寄存器 | 内容 |
| --- | --- |
| `ESR_EL1` | 异常原因。其中第 31～26 位是异常类别（Exception Class，简称 EC）。 |
| `FAR_EL1` | 对于某些内存访问异常，记录引发异常的虚拟地址。未定义指令异常用不到它。 |
| `ELR_EL1` | 异常返回地址。遇到未定义指令时，它指向这条指令本身。 |
| `SPSR_EL1` | 发生异常前的处理器状态（`PSTATE`），包括异常级别、条件标志和中断屏蔽位等。 |

试想一下，如果我们只打印一行错误消息，原样恢复寄存器就执行 `eret`，会发生什么？CPU 又会执行同一条未定义指令，再次触发异常！所以，遇到这种内核错误时，我们就用上一章的 `panic!` 打印出错的位置和原因，然后停下来。

## 异常向量表

不同的异常可能需要不同的处理程序。发生异常时，CPU 怎么知道该跳到哪里呢？

在 AArch64 中，CPU 通过**异常向量表**（exception vector table）找到异常处理程序的入口。它根据异常的来源和类型选出对应的入口，从那里开始执行。

那么，CPU 怎么知道这张表在哪里呢？还记得[第 2 章](./02-assembly.md#特权指令)提到的 `VBAR_EL1` 吗？内核事先把 EL1 异常向量表的起始地址写进这个寄存器。

表里的每个入口占 128 字节，里面存放的是 CPU 可以直接执行的指令。通常，我们会在入口处放一条跳转指令，跳到相应的异常处理程序。

AArch64 的异常向量表有 16 个入口，分成四组。每组依次处理同步异常、普通中断（IRQ）、快速中断（FIQ）和系统错误（SError）。下面的地址都是相对于表头的偏移量：

| 异常来自哪里 | 同步异常 | IRQ | FIQ | SError |
| --- | --- | --- | --- | --- |
| 当前异常级别，使用 `SP_EL0` | `0x000` | `0x080` | `0x100` | `0x180` |
| 当前异常级别，使用本级的栈指针 | **`0x200`** | `0x280` | `0x300` | `0x380` |
| 更低异常级别，执行 AArch64 代码 | `0x400` | `0x480` | `0x500` | `0x580` |
| 更低异常级别，执行 AArch32 代码 | `0x600` | `0x680` | `0x700` | `0x780` |

回到刚才的例子。第 4 章里我们看到的 `EL1h` 表示内核在 EL1 运行，使用 `SP_EL1`。这次同步异常也由 EL1 处理，所以要看表格的第二行、第一列。跳过前四个入口，正好是 `4 × 128 = 512` 字节。也就是说，CPU 会从 `VBAR_EL1 + 0x200` 处开始执行。

在 `kernel/src/vectors.S` 里，先写好这张表：

```asm [kernel/src/vectors.S]
.section .text.vectors, "ax" // a：分配内存，x：可执行
.macro vector target        // 定义一个生成向量表入口的宏
    b \target               // 跳转指令占 4 字节，处理程序放在表外
    .space 124              // 补上 124 字节，每个入口正好占 128 字节
.endm

.balign 2048                // 表头按 2 KiB 对齐
.global vectors
vectors:
    .rept 4                 // 将下面到 .endr 之间的内容重复 4 次
        vector unexpected   // 前 4 个入口暂时都跳到 unexpected
    .endr
    vector sync_el1         // 第 5 个入口（偏移 0x200）处理同步异常
    .rept 11                // 最后 11 个入口也暂时跳到 unexpected
        vector unexpected
    .endr

unexpected:
    b unexpected            // 在这里原地循环
```

在 `exception.rs` 里用 `global_asm!` 把汇编代码编进内核，再把 `vectors` 的地址写进 `VBAR_EL1`。`isb` 保证后续指令在新的配置下执行。

```rust [kernel/src/exception.rs]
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
```

::: tip 延伸阅读
Arm 的 [Learn the Architecture — Exception model（PDF）](https://developer.arm.com/-/media/Arm%20Developer%20Community/PDF/Learn%20the%20Architecture/Exception%20model.pdf?revision=a62f2bf2-b08a-4a4f-8cbe-38c67ddf4434#page=16) 里有一张完整的异常向量表。试着在表里找到 `0x200`，再看看来自 EL0 的 AArch64 程序触发同步异常时，CPU 会选哪个入口。
:::

## 异常处理程序

现在来写我们的第一个异常处理程序！上一节里，第五个入口用一条 `b sync_el1` 跳到了这里。接下来，我们要在 `sync_el1` 里调用 Rust 函数。调用之前，得先把现场保存好。

还记得第 2 章里函数调用时用来传参的 `x0` 和 `x1` 吗？异常可能恰好发生在一个函数准备好参数、还没来得及调用另一个函数的时候。如果我们直接拿这两个寄存器给 Rust 函数传参，原来的参数就丢了。

因此，`sync_el1` 先在栈上留出一块空间，保存被打断的代码稍后还要用的值。我们把这块空间里的数据叫作**异常帧**（trap frame）。先用 Rust 描述它的布局：

```rust [kernel/src/exception.rs]
#[repr(C)]
struct TrapFrame {
    x: [u64; 31],
    elr: u64,
    spsr: u64,
}
```

`#[repr(C)]` 让我们可以按照字段的声明顺序计算偏移量。前 31 个 `u64` 占了 248 字节，所以 `elr` 和 `spsr` 分别从第 248 和 256 字节处开始（从 0 算起）。一共 264 字节。调用 Rust 函数时，栈指针必须保持 16 字节对齐，所以我们再多留 8 字节。

执行下面的 `sub` 后，`sp` 指向异常帧的起始地址。要保存 `x0`，就用 `str` 把它写到 `sp` 指向的位置。再往后数 8 字节是 `x1` 的位置，16 字节是 `x2` 的位置，以此类推。

```asm [kernel/src/vectors.S]
sync_el1:
    sub sp, sp, #272          // 为异常帧留出空间，保持栈的 16 字节对齐
    str x0, [sp, #0]          // 保存 x0 的原值
    str x1, [sp, #8]          // 每个寄存器占 8 字节，x1 紧跟在 x0 后面
    str x2, [sp, #16]         // 保存 x2，偏移量为 2 × 8 字节
    // ……依次保存 x3 到 x29
    str x30, [sp, #240]       // 保存 x30，后面的 bl 会改写它
    mrs x0, ELR_EL1           // 读出异常返回地址
    str x0, [sp, #248]        // 保存到异常帧的 elr 字段
    mrs x1, SPSR_EL1          // 读出异常发生前的处理器状态
    str x1, [sp, #256]        // 保存到异常帧的 spsr 字段
    mov x0, sp                // 第一个参数：异常帧的地址
    mrs x1, ESR_EL1           // 第二个参数：记录异常原因的 ESR_EL1 值
    bl handle_sync            // 调用 Rust 函数处理同步异常
```

::: warning 别忘了保存寄存器原来的值
异常入口是内核里最容易出错的地方之一。试着把上面的 `mrs x0, ELR_EL1` 挪到 `str x0, [sp, #0]` 前面，想想栈里保存的会是什么。

如果原来的 `x0` 里恰好放着一个局部变量，等异常处理程序返回时，这个变量就会莫名其妙地变成一条指令的地址。仔细检查一下保存和恢复寄存器的顺序，别把宝贵的周六晚上花在调试这种问题上！
:::

现在我们可以放心地用 `x0` 传入异常帧的地址，用 `x1` 传入异常原因了。按照 AArch64 的调用约定，这正好是下面这个 `extern "C"` 函数的两个参数：

```rust [kernel/src/exception.rs]
#[unsafe(no_mangle)]
extern "C" fn handle_sync(frame: &TrapFrame, esr: u64) {
    let ec = (esr >> 26) & 0x3f;
    // 这里先省略下一节实验用到的 SVC 分支。
    panic!(
        "unexpected exception: EC={ec:#04x}, ESR_EL1={esr:#010x}, ELR_EL1={:#018x}",
        frame.elr
    );
}
```

`#[unsafe(no_mangle)]` 保证汇编里可以用 `handle_sync` 这个名字找到函数。我们把 `ESR_EL1` 右移 26 位，取出低 6 位，得到异常类别。这里还特意打印了 `frame.elr`。一会儿你会看到，光靠 `panic!` 打印的行号还找不到出错的指令。

这次调用以 panic 结束。如果处理的是可以恢复的异常，`handle_sync` 返回后，汇编代码就从异常帧里取回 `ELR_EL1` 和 `SPSR_EL1`，用 `ldr` 逐个恢复通用寄存器，把 `sp` 加回 272，最后执行 `eret`。

::: details 展开查看完整的 vectors.S
<<< @/../examples/ch08-exception/kernel/src/vectors.S{asm}
:::

## 运行试试

在 `main.rs` 开头加上 `mod exception;`。等串口初始化好，就可以在 `kernel_main` 里安装异常向量表，故意执行一条未定义指令 `udf #0` 了：

```rust [kernel/src/main.rs]
let uart = Uart::take().unwrap();
let mut console = Console::new(uart);
exception::install();
writeln!(console, "Hello World!").unwrap();

// 故意触发同步异常。向量表已安装，串口也已经初始化。
unsafe { asm!("udf #0") };
writeln!(console, "unreachable here!").unwrap();
```

::: info 为什么用 `udf #0`？
AArch64 特意留出了一组保证会触发未定义指令异常的编码，汇编时可以用 `udf` 写出来。其中 `udf #0` 的机器码恰好是 `0x00000000`。如果 CPU 跳到了一片全是零的可执行内存里，你也会看到同样的异常。
:::

从[教程仓库](https://github.com/ChuanyuXue/operating-system-in-1000-lines/tree/main/examples/ch08-exception)根目录运行：

```sh
cd examples/ch08-exception
sh run.sh
```

::: details 查看运行结果（客机串口）
```text
Hello World!
panicked at kernel/src/exception.rs:37:5:
unexpected exception: EC=0x00, ESR_EL1=0x02000000, ELR_EL1=0x0000000040401608
```
:::

`Hello World!` 打印出来了，`unreachable here!` 没有。这里的 `EC=0x00` 表示原因未知（Unknown reason），执行 `udf` 就会得到这个结果。仅凭这个值，还不能断定是哪条指令触发了异常。

打开 `exception.rs` 的第 37 行，你会发现那里写的是 `panic!`。那我们怎么找到真正触发异常的那一行呢？

按下 Ctrl+A，松开后按 X 退出 QEMU。我们在 `Cargo.toml` 的 `[profile.release]` 里加了 `debug = "line-tables-only"`，这样即使是优化过的内核，也能查到指令对应的源码位置。用 LLDB 打开刚才运行的内核，把下面两处地址换成你自己的 `ELR_EL1`：

```sh
lldb --batch target/aarch64-unknown-none-softfloat/release/kernel \
    -o 'image lookup -a 0x40401608' \
    -o 'disassemble -s 0x40401608 -c 1'
```

::: details 查看 LLDB 输出（节选）
```text
Summary: kernel`kernel_main + 580 at main.rs:46:14
kernel[0x40401608] <+580>: udf    #0x0
```
:::

找到了！`main.rs` 第 46 行正是我们写下 `asm!("udf #0")` 的地方。现在，即使出错的那行代码没有调用 `panic!`，我们也能从串口输出一路查回那条指令了。


## 从异常中返回

刚才，`handle_sync` 调用了 `panic!`，所以我们还没机会执行 `eret`。这次换一条指令试试。假如在两次打印之间插入一条 `svc #42`，第二行还能打印出来吗？

在 `udf #0` 前面加上这段代码。示例里已经写好了，打开 `svc` 这个 Cargo feature 就会把它编进内核。

```rust [kernel/src/main.rs]
#[cfg(feature = "svc")]
{
    writeln!(console, "Before SVC").unwrap();
    // 串口空闲，向量表已安装。处理程序返回后从下一条指令继续。
    unsafe { asm!("svc #42") };
    writeln!(console, "After SVC").unwrap();
}
```

`svc`（Supervisor Call）会主动触发同步异常。我们还是在 EL1 使用 `SP_EL1`，所以 CPU 仍然从 `VBAR_EL1 + 0x200` 进入，和刚才的 `udf` 走的是同一个入口。那怎么区分这两条指令呢？

看看 `ESR_EL1`。执行 AArch64 的 `svc` 时，异常类别是 `0x15`，低 16 位还会告诉我们指令里写的那个数。这里的 `42` 是我们随手选的。把下面这段放在 `handle_sync` 算出 `ec` 之后、调用 `panic!` 之前：

```rust [kernel/src/exception.rs]
if ec == 0x15 {
    use crate::{console::Console, uart::Uart};
    use core::fmt::Write;

    let imm = esr & 0xffff; // SVC 指令中的 16 位立即数
    // 单核且中断已屏蔽，调用方在两次串口输出之间触发 SVC。
    let mut console = Console::new(unsafe { Uart::steal() });
    let _ = writeln!(console, "Received SVC #{imm}");
    return; // ELR_EL1 已指向 svc 的下一条指令
}
```

还记得上一章的 `Uart::steal()` 吗？这次原来的 `console` 还会继续使用。好在执行 `svc` 时，第一次打印已经结束，第二次还没开始。当前只有一个核心在运行，中断也已屏蔽。等原来的代码恢复执行时，处理程序里的临时句柄已经销毁了。

注意这里的 `return` 只会回到 `bl handle_sync` 后面的汇编代码。等它恢复好寄存器，执行 `eret`，CPU 才会回到 `kernel_main`。对于 `udf`，`ELR_EL1` 指向出错的指令本身。对于 `svc`，CPU 保存的已经是**下一条指令的地址**，我们直接用它就行了。

在 `examples/ch08-exception` 目录下运行：

```sh
sh run.sh --features svc
```

::: details 查看运行结果（客机串口）
```text
Hello World!
Before SVC
Received SVC #42
After SVC
panicked at kernel/src/exception.rs:37:5:
unexpected exception: EC=0x00, ESR_EL1=0x02000000, ELR_EL1=0x00000000404018ec
```
:::

`After SVC` 打印出来了！接下来的 panic 是原来那条 `udf #0` 触发的。试着把 `42` 改成别的数，看看哪一行输出会跟着变。

这次我们从 EL1 进入异常处理程序，又回到了 EL1。等到第 14 章实现系统调用时，我们会让运行在 EL0 的用户程序执行 `svc`，请 EL1 的内核替它做事。
