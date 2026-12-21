---
title: 异常
---

# 异常

上一章里，我们故意对 `None` 调用了 `unwrap()`。Rust 知道这个操作会失败，所以能告诉我们是哪一行出了问题。如果出错的是 CPU 正在执行的指令呢？

例如，CPU 可能遇到一条未定义的指令，或者发现程序没有权限访问某个地址。这时，CPU 会暂停当前程序，转去执行一段事先安排好的代码。这个过程叫作**异常**（exception）。

异常也有用处。以后我们写的用户程序会故意执行一条 `svc` 指令，借助异常让内核替它做事。不过，这一章我们先来定位内核自己的错误。

## 异常的生命周期

假设内核执行了一条未定义指令。没有人调用 `panic!`，CPU 怎么知道接下来该执行哪里的代码呢？

还记得第 2 章提到的 `VBAR_EL1` 吗？内核事先把**异常向量表**（exception vector table）的起始地址写进这个寄存器。表里放的是一段段指令，每个入口占 128 字节。CPU 根据异常的来源和类型，选出一个入口开始执行。

上面的例子中，异常是由当前执行的指令直接引起的，叫作**同步异常**（synchronous exception）。在我们的 QEMU 环境里，处理过程如下：

1. CPU 在 EL1 执行到这条未定义指令，触发同步异常。这个异常由 EL1 处理，CPU 仍然运行在 EL1。
2. CPU 把返回地址和当前的处理器状态分别保存到 `ELR_EL1` 和 `SPSR_EL1`，并在 `ESR_EL1` 中记录异常原因。
3. 第 4 章里我们看到的 `EL1h` 表示内核正在使用 `SP_EL1`。对于发生在当前异常级别、使用 `SP_EL1` 时的同步异常，CPU 从 `VBAR_EL1 + 0x200` 处开始执行指令。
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

::: tip 延伸阅读
Arm 的 [Learn the Architecture — Exception model（PDF）](https://developer.arm.com/-/media/Arm%20Developer%20Community/PDF/Learn%20the%20Architecture/Exception%20model.pdf?revision=a62f2bf2-b08a-4a4f-8cbe-38c67ddf4434#page=16) 里有一张完整的异常向量表。试着在表里找到 `0x200`，再看看来自 EL0 的 AArch64 程序触发同步异常时，CPU 会选哪个入口。
:::

## 异常处理程序

先来看看 `0x200` 是怎么算出来的。AArch64 的异常向量表有 16 个入口，分成四组。每组依次处理同步异常、普通中断（IRQ）、快速中断（FIQ）和系统错误（SError）。下面的地址都是相对于表头的偏移量：

| 异常来自哪里 | 同步异常 | IRQ | FIQ | SError |
| --- | --- | --- | --- | --- |
| 当前异常级别，使用 `SP_EL0` | `0x000` | `0x080` | `0x100` | `0x180` |
| 当前异常级别，使用本级的栈指针 | **`0x200`** | `0x280` | `0x300` | `0x380` |
| 更低异常级别，执行 AArch64 代码 | `0x400` | `0x480` | `0x500` | `0x580` |
| 更低异常级别，执行 AArch32 代码 | `0x600` | `0x680` | `0x700` | `0x780` |

我们要用的是第二组的第一个入口。跳过前面四个入口，正好是 `4 × 128 = 512` 字节，也就是 `0x200`。

在 `kernel/src/vectors.S` 里，先写好这张表：

```asm [kernel/src/vectors.S]
.section .text.vectors, "ax"
.macro vector target
    b \target
    .space 124
.endm

.balign 2048
.global vectors
vectors:
    .rept 4
        vector unexpected
    .endr
    vector sync_el1
    .rept 11
        vector unexpected
    .endr

unexpected:
    b unexpected
```

`.balign 2048` 让表头按 2 KiB 对齐。`vector` 是我们定义的汇编宏，每次展开都会生成一条 4 字节的跳转指令，再用 `.space` 补上 124 字节。这样，即使处理程序写得再长，也不会挤占下一个入口。

例如，`.rept 4` 会把它和 `.endr` 之间的 `vector unexpected` 重复展开四次。前四个入口和最后十一个入口暂时都跳到 `unexpected` 原地循环。只有第五个入口跳到 `sync_el1`。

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

```asm [kernel/src/vectors.S]
sync_el1:
    sub sp, sp, #272
    stp x0, x1, [sp, #0]
    stp x2, x3, [sp, #16]
    // ……依次保存 x4 到 x29
    str x30, [sp, #240]
    mrs x0, ELR_EL1
    mrs x1, SPSR_EL1
    stp x0, x1, [sp, #248]
    mov x0, sp
    mrs x1, ESR_EL1
    bl handle_sync
```

`stp` 一次存两个寄存器，最后单独剩下的 `x30` 用 `str` 保存。注意顺序，`bl` 本身就会改写 `x30`，所以得在调用前保存它。

现在我们可以放心地用 `x0` 传入异常帧的地址，用 `x1` 传入异常原因了。按照 AArch64 的调用约定，这正好是下面这个 `extern "C"` 函数的两个参数：

```rust [kernel/src/exception.rs]
#[unsafe(no_mangle)]
extern "C" fn handle_sync(frame: &TrapFrame, esr: u64) {
    let ec = (esr >> 26) & 0x3f;
    panic!(
        "unexpected exception: EC={ec:#04x}, ESR_EL1={esr:#010x}, ELR_EL1={:#018x}",
        frame.elr
    );
}
```

`#[unsafe(no_mangle)]` 保证汇编里可以用 `handle_sync` 这个名字找到函数。我们把 `ESR_EL1` 右移 26 位，取出低 6 位，得到异常类别。这里还特意打印了 `frame.elr`。一会儿你会看到，光靠 `panic!` 打印的行号还找不到出错的指令。

这次调用以 panic 结束。如果以后处理的是可以恢复的异常，`handle_sync` 返回后，汇编代码就从异常帧里取回 `ELR_EL1` 和 `SPSR_EL1`，用 `ldp` 和 `ldr` 恢复通用寄存器，把 `sp` 加回 272，最后执行 `eret`。

::: details 展开查看完整的 vectors.S
<<< @/../examples/ch08-exception/kernel/src/vectors.S{asm}
:::

最后，在 `exception.rs` 里用 `global_asm!` 把汇编代码编进内核，再把 `vectors` 的地址写进 `VBAR_EL1`。`isb` 保证后续指令在新的配置下执行。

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

## 运行试试

从[教程仓库](https://github.com/ChuanyuXue/operating-system-in-1000-lines/tree/main/examples/ch08-exception)根目录运行：

```sh
cd examples/ch08-exception
sh run.sh
```

::: details 查看运行结果（客机串口）
```text
Hello World!
panicked at kernel/src/exception.rs:26:5:
unexpected exception: EC=0x00, ESR_EL1=0x02000000, ELR_EL1=0x0000000040401538
```
:::

`Hello World!` 打印出来了，`unreachable here!` 没有。这里的 `EC=0x00` 表示原因未知（Unknown reason），执行 `udf` 就会得到这个结果。仅凭这个值，还不能断定是哪条指令触发了异常。

打开 `exception.rs` 的第 26 行，你会发现那里写的是 `panic!`。那我们怎么找到真正触发异常的那一行呢？

按下 Ctrl+A，松开后按 X 退出 QEMU。我们在 `Cargo.toml` 的 `[profile.release]` 里加了 `debug = "line-tables-only"`，这样即使是优化过的内核，也能查到指令对应的源码位置。用 LLDB 打开刚才运行的内核，把下面两处地址换成你自己的 `ELR_EL1`：

```sh
lldb --batch target/aarch64-unknown-none-softfloat/release/kernel \
    -o 'image lookup -a 0x40401538' \
    -o 'disassemble -s 0x40401538 -c 1'
```

::: details 查看 LLDB 输出（节选）
```text
Summary: kernel`kernel_main + 580 at main.rs:38:14
kernel[0x40401538] <+580>: udf    #0x0
```
:::

找到了！`main.rs` 第 38 行正是我们写下 `asm!("udf #0")` 的地方。现在，即使出错的那行代码没有调用 `panic!`，我们也能从串口输出一路查回那条指令了。
