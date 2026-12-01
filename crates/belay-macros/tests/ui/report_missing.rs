#[derive(belay_core::Report)]
struct Plain;

#[derive(belay_core::Report)]
enum Outcome {
    Created,
}

// An attribute on a variant does not stand in for the one on the type.
#[derive(belay_core::Report)]
enum OnVariantOnly {
    #[report(done)]
    Created,
}

fn main() {}
