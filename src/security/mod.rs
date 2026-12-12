//! Cross-cutting security primitives.

pub mod authorization;
pub mod crypto;
pub mod identity;
pub mod protection;
pub mod redaction;
pub mod secrets;

#[cfg(test)]
mod property_tests;
