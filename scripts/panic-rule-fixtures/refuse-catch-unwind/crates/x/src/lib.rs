fn f() {
    let _ = 0;
    let _ = std::panic::catch_unwind(|| 1);
}
