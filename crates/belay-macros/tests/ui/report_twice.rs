#[derive(belay_core::Report)]
#[report(done)]
#[report(done)]
struct TwoAttributes;

#[derive(belay_core::Report)]
#[report(done, done)]
struct TwoKeys;

#[derive(belay_core::Report)]
#[report(done)]
enum OnVariant {
    #[report(done)]
    Created,
}

#[derive(belay_core::Report)]
#[report(done)]
struct OnStructField {
    #[report(done)]
    count: u32,
}

#[derive(belay_core::Report)]
#[report(done)]
enum OnVariantField {
    Created(#[report(done)] u32),
}

// Not a second attribute, but the only other input the derive rejects.
#[derive(belay_core::Report)]
#[report(done)]
union Bits {
    count: u32,
}

fn main() {}
