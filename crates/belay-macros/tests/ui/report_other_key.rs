#[derive(belay_core::Report)]
#[report(findings)]
struct OtherKey;

#[derive(belay_core::Report)]
#[report]
struct NoList;

#[derive(belay_core::Report)]
#[report()]
struct EmptyList;

#[derive(belay_core::Report)]
#[report = "done"]
struct NameValue;

#[derive(belay_core::Report)]
#[report(done = true)]
struct KeyWithValue;

#[derive(belay_core::Report)]
#[report(done,)]
struct TrailingComma;

fn main() {}
