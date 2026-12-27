use std::sync::{Condvar, Mutex};
use mimlys_core::guard::{Guarded, Waiting};
fn f(m: &Mutex<u8>, c: &Condvar) -> u8 {
    let g = m.recovered();
    let g = c.wait_recovered(g);
    let e = m.ending();
    let _ = mimlys_core::guard::contain(|| 1);
    *g + *e
}
