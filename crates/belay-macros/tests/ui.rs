//! Inputs that `#[derive(Specs)]` must reject at build time.

#[test]
fn rejected_inputs_fail_to_build() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
