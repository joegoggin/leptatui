//! Expansion support for the `component` attribute macro.
//!
//! This module validates component function signatures and emits the component
//! type, view conversion, and render implementation used by the runtime crate.
//!
//! # Modules
//!
//! - [`mod@expand`] — Component wrapper, props, constructor, and trait generation.
//! - [`signature`] — Component function signature validation and prop analysis.

mod expand;
mod signature;

use proc_macro::TokenStream;

use syn::{Error, ItemFn, parse_macro_input};

/// Expands a `#[component]` function into a Leptatui component type.
///
/// # Arguments
///
/// * `args` — Attribute arguments supplied to `#[component]`.
/// * `input` — Function item annotated with `#[component]`.
///
/// # Returns
///
/// A [`TokenStream`] containing generated component code or compile errors.
pub(crate) fn expand(args: TokenStream, input: TokenStream) -> TokenStream {
    let mut route = None;
    let mut query = None;
    let parser = syn::meta::parser(|meta| {
        let slot = if meta.path.is_ident("route_params") {
            &mut route
        } else if meta.path.is_ident("query_params") {
            &mut query
        } else {
            return Err(meta.error("expected route_params or query_params"));
        };
        if slot.is_some() {
            return Err(meta.error("duplicate parameter model"));
        }
        *slot = Some(meta.value()?.parse::<syn::Type>()?);
        Ok(())
    });
    parse_macro_input!(args with parser);
    let input_fn = parse_macro_input!(input as ItemFn);
    expand::component(input_fn, route, query)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
