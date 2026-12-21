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

sync_el1:
    sub sp, sp, #272          // 为异常帧留出空间，保持栈的 16 字节对齐
    stp x0, x1, [sp, #0]      // 成对保存 x0 和 x1 的原值
    stp x2, x3, [sp, #16]     // 从偏移 16 字节处接着保存 x2 和 x3
    stp x4, x5, [sp, #32]
    stp x6, x7, [sp, #48]
    stp x8, x9, [sp, #64]
    stp x10, x11, [sp, #80]
    stp x12, x13, [sp, #96]
    stp x14, x15, [sp, #112]
    stp x16, x17, [sp, #128]
    stp x18, x19, [sp, #144]
    stp x20, x21, [sp, #160]
    stp x22, x23, [sp, #176]
    stp x24, x25, [sp, #192]
    stp x26, x27, [sp, #208]
    stp x28, x29, [sp, #224]
    str x30, [sp, #240]       // 单独保存 x30，后面的 bl 会改写它
    mrs x0, ELR_EL1           // 读出异常返回地址
    mrs x1, SPSR_EL1          // 读出异常发生前的处理器状态
    stp x0, x1, [sp, #248]    // 分别存入异常帧的 elr 和 spsr 字段
    mov x0, sp                // 第一个参数：异常帧的地址
    mrs x1, ESR_EL1           // 第二个参数：记录异常原因的 ESR_EL1 值
    bl handle_sync            // 调用 Rust 函数处理同步异常

    ldp x0, x1, [sp, #248]
    msr ELR_EL1, x0
    msr SPSR_EL1, x1
    ldr x30, [sp, #240]
    ldp x0, x1, [sp, #0]
    ldp x2, x3, [sp, #16]
    ldp x4, x5, [sp, #32]
    ldp x6, x7, [sp, #48]
    ldp x8, x9, [sp, #64]
    ldp x10, x11, [sp, #80]
    ldp x12, x13, [sp, #96]
    ldp x14, x15, [sp, #112]
    ldp x16, x17, [sp, #128]
    ldp x18, x19, [sp, #144]
    ldp x20, x21, [sp, #160]
    ldp x22, x23, [sp, #176]
    ldp x24, x25, [sp, #192]
    ldp x26, x27, [sp, #208]
    ldp x28, x29, [sp, #224]
    add sp, sp, #272
    eret
