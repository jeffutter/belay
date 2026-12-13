use std::iter;

use serde::{Serialize, Serializer, ser::SerializeStruct};

/// The kind of a failure. It fixes the error code, the process exit status and
/// the HTTP status.
///
/// Tools build categories through [`Categorize`]. Matching on one needs a
/// wildcard arm, because categories are added over time:
///
/// ```
/// use belay_core::Category;
///
/// fn retryable(category: Category) -> bool {
///     match category {
///         Category::Unavailable => true,
///         _ => false,
///     }
/// }
/// assert!(retryable(Category::Unavailable));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Category {
    Failure,
    Usage,
    NotFound,
    Invalid,
    Refused,
    Conflict,
    Storage,
    Busy,
    Unavailable,
}

impl Category {
    /// The stable code that identifies the category in an [`ErrorBody`].
    pub fn code(self) -> &'static str {
        match self {
            Self::Failure => "failure",
            Self::Usage => "usage",
            Self::NotFound => "not_found",
            Self::Invalid => "invalid",
            Self::Refused => "refused",
            Self::Conflict => "conflict",
            Self::Storage => "storage",
            Self::Busy => "busy",
            Self::Unavailable => "unavailable",
        }
    }

    /// The process exit status.
    pub fn exit(self) -> u8 {
        match self {
            Self::Failure => 1,
            Self::Usage => 2,
            Self::NotFound => 3,
            Self::Invalid | Self::Refused => 4,
            Self::Conflict => 5,
            Self::Unavailable => 6,
            Self::Storage | Self::Busy => 8,
        }
    }

    /// The HTTP response status.
    pub fn http_status(self) -> u16 {
        match self {
            Self::Usage => 400,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::Invalid | Self::Refused => 422,
            Self::Failure | Self::Storage => 500,
            Self::Busy | Self::Unavailable => 503,
        }
    }
}

/// An error that knows its [`Category`].
pub trait Categorize: std::error::Error {
    fn category(&self) -> Category;
}

/// An error as a tool reports it. It serializes as
/// `{"error":{"code":..,"message":..}}`.
///
/// The fields are public so that an adapter can report a code that has no
/// [`Category`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorBody {
    pub code: &'static str,
    pub message: String,
}

impl ErrorBody {
    /// Describes `error`. The message is its text followed by each of its
    /// sources, outermost first, so an error's own text should not repeat its
    /// source.
    pub fn new<E: Categorize + ?Sized>(error: &E) -> Self {
        let mut message = error.to_string();
        for cause in iter::successors(error.source(), |cause| cause.source()) {
            message.push_str(": ");
            message.push_str(&cause.to_string());
        }
        Self {
            code: error.category().code(),
            message,
        }
    }
}

impl Serialize for ErrorBody {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Inner<'a> {
            code: &'a str,
            message: &'a str,
        }

        let mut body = serializer.serialize_struct("ErrorBody", 1)?;
        body.serialize_field(
            "error",
            &Inner {
                code: self.code,
                message: &self.message,
            },
        )?;
        body.end()
    }
}

#[cfg(test)]
mod tests {
    use thiserror::Error;

    use super::*;

    #[derive(Debug, Error)]
    #[error("ticket BEL-9 not found")]
    struct Missing;

    impl Categorize for Missing {
        fn category(&self) -> Category {
            Category::NotFound
        }
    }

    #[derive(Debug, Error)]
    #[error("cannot save the ticket")]
    struct Save(#[source] Write);

    #[derive(Debug, Error)]
    #[error("cannot write the database")]
    struct Write(#[source] Disk);

    #[derive(Debug, Error)]
    #[error("disk full")]
    struct Disk;

    impl Categorize for Save {
        fn category(&self) -> Category {
            Category::Storage
        }
    }

    #[test]
    fn every_category_maps_to_its_code_exit_and_http_status() {
        let table = [
            (Category::Failure, "failure", 1, 500),
            (Category::Usage, "usage", 2, 400),
            (Category::NotFound, "not_found", 3, 404),
            (Category::Invalid, "invalid", 4, 422),
            (Category::Refused, "refused", 4, 422),
            (Category::Conflict, "conflict", 5, 409),
            (Category::Storage, "storage", 8, 500),
            (Category::Busy, "busy", 8, 503),
            (Category::Unavailable, "unavailable", 6, 503),
        ];
        for (category, code, exit, http_status) in table {
            assert_eq!(category.code(), code, "{category:?}");
            assert_eq!(category.exit(), exit, "{category:?}");
            assert_eq!(category.http_status(), http_status, "{category:?}");
        }
    }

    #[test]
    fn body_serializes_under_an_error_key() {
        let json = serde_json::to_string(&ErrorBody::new(&Missing)).unwrap();
        assert_eq!(
            json,
            r#"{"error":{"code":"not_found","message":"ticket BEL-9 not found"}}"#
        );
    }

    #[test]
    fn message_carries_the_cause_chain_outermost_first() {
        let body = ErrorBody::new(&Save(Write(Disk)));
        assert_eq!(body.code, "storage");
        assert_eq!(
            body.message,
            "cannot save the ticket: cannot write the database: disk full"
        );
    }

    #[test]
    fn body_builds_from_a_trait_object() {
        let error: &dyn Categorize = &Missing;
        assert_eq!(ErrorBody::new(error), ErrorBody::new(&Missing));
    }
}
