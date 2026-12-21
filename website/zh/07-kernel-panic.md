---
title: 内核恐慌（Kernel Panic）
---

# Kernel Panic

你在 Windows 上见过蓝屏吗？当内核遇到无法恢复的错误时，它会停下来，告诉你出了什么问题。这就是内核恐慌（kernel panic）。

其实，上一章末尾的第二个实验就触发了一次 panic。第二次调用 `Uart::take()` 得到的是 `None`，对它调用 `unwrap()` 就会触发 panic。那为什么串口上一片空白呢？

还记得启动内核时写的 `#[panic_handler]` 吗？当时我们只在里面写了一个死循环。现在，给它加上几行代码，让它在停下来之前把出错的原因打印出来。

```rust [kernel/src/main.rs]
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
```

在这个 `#![no_std]` 内核里，我们用 `#[panic_handler]` 指定发生 panic 时 Rust 要调用的函数。Rust 会把出错的位置和消息一并传给它。由于 `PanicInfo` 实现了 `Display`，用 `{info}` 就能把文件名、行号、列号和消息都打印出来。

返回类型 `!` 表示这个函数永远不会返回。打印完消息后，内核就一直待在循环里。`spin_loop()` 只是提示 CPU 正在忙等，真正让程序留在这里的是外面的 `loop`。

这里有两个细节值得一提。

第一个是 `Uart::steal()`。上一章我们费了好一番功夫，才保证 `Uart::take()` 只能成功一次。现在串口已经交给了 `kernel_main` 里的 `console`，panic 处理函数又访问不到这个局部变量。要是再写一次 `Uart::take().unwrap()`，会发生什么？

我们会在处理 panic 的时候再次触发 panic！为此，我们在 `uart.rs` 里给 `Uart` 加一个专供 panic 处理函数使用的方法：

```rust [kernel/src/uart.rs]
impl Uart {
    fn new() -> Self {
        Self { dr: UARTDR }
    }

    /// 为 panic 输出创建临时句柄，跳过单例检查和硬件初始化。
    ///
    /// # Safety
    /// 调用者必须保证使用期间没有其他执行流访问串口。
    pub unsafe fn steal() -> Self {
        Self::new()
    }
}
```

这里把上一章 `take()` 里构造句柄的那一行提取成了私有函数 `new()`。正常启动时，`take()` 仍然负责检查串口是否已经被取走，并在第一次取走时初始化硬件。`steal()` 只构造一个指向同一组寄存器的句柄，所以这里假定串口已经初始化好了。

原来的句柄还在，凭什么能再拿一个？目前只有一个 CPU 核心在运行，中断也还没启用。一旦进入 panic 处理函数，`kernel_main` 就再也没有机会用原来的句柄写串口了。这些条件编译器无法检查，所以我们把 `steal()` 声明为 `unsafe`，由调用者来保证。

第二个细节是 `let _ = writeln!(...)`。之前我们总是在 `writeln!` 后面加上 `.unwrap()`。但这里已经在处理 panic 了。如果打印失败，`unwrap()` 又会触发一次 panic。所以我们只尝试打印，忽略返回值。

## 让我们试试

你可以像使用 `println!` 一样给 `panic!` 传入一条消息。先打开 `examples/ch07-panic/kernel/src/main.rs`，把第二次获取串口的那行 `let _ = Uart::take().unwrap();` 临时换成下面两行：

```rust [kernel/src/main.rs]
panic!("booted!");
writeln!(console, "unreachable here!").unwrap();
```

从教程仓库根目录运行：

```sh
cd examples/ch07-panic
sh run.sh
```

编译器会警告你第二行永远不会执行（`unreachable statement`）。让我们看看 QEMU 的串口输出：

::: details 查看运行结果（客机串口）
```text
Hello World!
1 + 2 = 3, 1234abcd
panicked at kernel/src/main.rs:38:5:
booted!
```
:::

对照一下源码，报错的位置正是调用 `panic!` 的地方。虽然编译器在警告里显示了那行 `unreachable here!`，串口却没有打印它。

现在把刚才的两行换回去，再运行一次 `sh run.sh`：

```rust [kernel/src/main.rs]
let _ = Uart::take().unwrap();
```

::: details 查看运行结果（客机串口）
```text
Hello World!
1 + 2 = 3, 1234abcd
panicked at kernel/src/main.rs:38:26:
called `Option::unwrap()` on a `None` value
```
:::

这次，报错的位置指向了 `unwrap()`。上一章里，我们把这行代码放在第一次打印之前，所以连 `Hello World!` 都没看到。

平时看到 Windows 蓝屏或 Linux 的 kernel panic 大概会让人头疼。可写自己的内核时，看到它能在崩溃前告诉我们哪一行出了什么错，还挺让人高兴的！
