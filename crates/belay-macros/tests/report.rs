//! `#[derive(Report)]` on the shapes it accepts.

use std::fmt::Display;
use std::marker::PhantomData;

use belay_core::{Report, Status};

#[derive(Report)]
#[report(done)]
struct Plain;

// The path form of the derive, without relying on the import.
#[derive(belay_core::Report)]
#[report(done)]
struct Generic<'a, T: Display, const N: usize>
where
    T: PartialEq,
{
    marker: PhantomData<&'a [T; N]>,
}

#[derive(Report)]
#[report(done)]
enum Outcome {
    Created,
    Unchanged,
}

fn assert_done(report: &impl Report) {
    assert_eq!(report.status(), Status::Done);
    assert!(report.warnings().is_empty());
}

#[test]
fn a_struct_is_done_without_warnings() {
    assert_done(&Plain);
}

#[test]
fn a_generic_struct_is_done_without_warnings() {
    let report: Generic<'_, String, 2> = Generic {
        marker: PhantomData,
    };
    let Generic { marker: _ } = report;
    assert_done(&report);
}

#[test]
fn every_variant_of_an_enum_is_done_without_warnings() {
    assert_done(&Outcome::Created);
    assert_done(&Outcome::Unchanged);
}
