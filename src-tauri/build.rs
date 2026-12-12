fn main() {
    // 静态 frontendDist 由宏在编译期嵌入，cargo 默认不追踪 ui/ 变更，这里补上
    println!("cargo:rerun-if-changed=../ui");
    tauri_build::build()
}
