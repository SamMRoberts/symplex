pub use crate::client::{fetch as load, send};
impl Left { fn get(&self) {} }
impl Right { fn get(&self) {} }
fn run(id: Id) {
    left.get(id);
    right.get(id);
    load(id);
    load(id);
    { let load = other; load(id); }
    unknown();
}
