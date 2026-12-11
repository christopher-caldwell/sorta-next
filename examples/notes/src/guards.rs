//! A guard is an axum extractor: a page that takes it as a parameter only runs when the
//! guard passes. Otherwise the visitor gets the guard's rejection, here a redirect.

use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
    response::Redirect,
};

/// A visitor with the `admin=1` cookie. A real site checks a signed session here.
pub struct Admin;

impl<S: Send + Sync> FromRequestParts<S> for Admin {
    type Rejection = Redirect;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let cookies = parts.headers.get(header::COOKIE).and_then(|value| value.to_str().ok()).unwrap_or("");
        if cookies.split(';').any(|cookie| cookie.trim() == "admin=1") { Ok(Self) } else { Err(Redirect::to("/login")) }
    }
}
