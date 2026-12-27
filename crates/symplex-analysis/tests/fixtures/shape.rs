impl View {
    fn show(&self, (a, b): (bool, bool)) {
        if a {
            // Included in the parent length.

            let check = |x: bool| {
                if x { return; }
            };
            check(b);
        } else if b {
            loop { break; }
        }
    }
}
