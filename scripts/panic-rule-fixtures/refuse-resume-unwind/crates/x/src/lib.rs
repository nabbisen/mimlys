fn f(p: Box<dyn std::any::Any + Send>) {
    std::panic::resume_unwind(p);
}
