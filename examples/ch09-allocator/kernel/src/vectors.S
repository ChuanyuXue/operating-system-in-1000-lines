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
    str x0, [sp, #0]          // 保存 x0 的原值
    str x1, [sp, #8]          // 每个寄存器占 8 字节，x1 紧跟在 x0 后面
    str x2, [sp, #16]         // 保存 x2，偏移量为 2 × 8 字节
    str x3, [sp, #24]
    str x4, [sp, #32]
    str x5, [sp, #40]
    str x6, [sp, #48]
    str x7, [sp, #56]
    str x8, [sp, #64]
    str x9, [sp, #72]
    str x10, [sp, #80]
    str x11, [sp, #88]
    str x12, [sp, #96]
    str x13, [sp, #104]
    str x14, [sp, #112]
    str x15, [sp, #120]
    str x16, [sp, #128]
    str x17, [sp, #136]
    str x18, [sp, #144]
    str x19, [sp, #152]
    str x20, [sp, #160]
    str x21, [sp, #168]
    str x22, [sp, #176]
    str x23, [sp, #184]
    str x24, [sp, #192]
    str x25, [sp, #200]
    str x26, [sp, #208]
    str x27, [sp, #216]
    str x28, [sp, #224]
    str x29, [sp, #232]
    str x30, [sp, #240]       // 保存 x30，后面的 bl 会改写它
    mrs x0, ELR_EL1           // 读出异常返回地址
    str x0, [sp, #248]        // 保存到异常帧的 elr 字段
    mrs x1, SPSR_EL1          // 读出异常发生前的处理器状态
    str x1, [sp, #256]        // 保存到异常帧的 spsr 字段
    mov x0, sp                // 第一个参数：异常帧的地址
    mrs x1, ESR_EL1           // 第二个参数：记录异常原因的 ESR_EL1 值
    bl handle_sync            // 调用 Rust 函数处理同步异常

    ldr x0, [sp, #248]        // 取回异常返回地址
    msr ELR_EL1, x0
    ldr x1, [sp, #256]        // 取回异常发生前的处理器状态
    msr SPSR_EL1, x1
    ldr x0, [sp, #0]          // 从原来的位置逐个恢复通用寄存器
    ldr x1, [sp, #8]
    ldr x2, [sp, #16]
    ldr x3, [sp, #24]
    ldr x4, [sp, #32]
    ldr x5, [sp, #40]
    ldr x6, [sp, #48]
    ldr x7, [sp, #56]
    ldr x8, [sp, #64]
    ldr x9, [sp, #72]
    ldr x10, [sp, #80]
    ldr x11, [sp, #88]
    ldr x12, [sp, #96]
    ldr x13, [sp, #104]
    ldr x14, [sp, #112]
    ldr x15, [sp, #120]
    ldr x16, [sp, #128]
    ldr x17, [sp, #136]
    ldr x18, [sp, #144]
    ldr x19, [sp, #152]
    ldr x20, [sp, #160]
    ldr x21, [sp, #168]
    ldr x22, [sp, #176]
    ldr x23, [sp, #184]
    ldr x24, [sp, #192]
    ldr x25, [sp, #200]
    ldr x26, [sp, #208]
    ldr x27, [sp, #216]
    ldr x28, [sp, #224]
    ldr x29, [sp, #232]
    ldr x30, [sp, #240]
    add sp, sp, #272          // 恢复原来的栈指针
    eret
