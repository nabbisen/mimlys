//! **Part of the mimlys program, not a library.** A fixture.
//!
pub(crate) mod a;
pub(super) mod b;
pub(in crate::a) mod c;
mod d {
    pub fn inside_a_private_module() {}
}
#[cfg(test)]
mod tests;
fn private() {}
