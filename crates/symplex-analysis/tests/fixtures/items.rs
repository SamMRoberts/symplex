// fn pretend() {}
pub mod api {
    pub struct First;
    struct Second;
    pub(crate) fn été<T>(x: T) -> T { x }
    impl First {
        pub fn run(&self) {}
    }
    impl Second {
        fn run(&self) {}
    }
}
fn broken() { call(1; }
fn neighbor() {}
