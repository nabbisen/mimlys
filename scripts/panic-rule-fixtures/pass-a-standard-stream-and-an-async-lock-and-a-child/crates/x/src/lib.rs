use std::io::Write;
async fn f(m: &tokio::sync::Mutex<u8>, mut child: std::process::Child) {
    let _ = std::io::stdout().lock().flush();
    let _ = std::io::stderr().lock().flush();
    let _ = m.lock().await;
    let _ = child.wait();
}
