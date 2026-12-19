#![deny(unreachable_code)]

use leptatui::prelude::*;

#[component]
fn Toolbar() -> impl IntoView {
    let _loaded = Resource::new(|| (), |_| async {});
    todo!()
}

#[component]
fn Footer() -> impl IntoView {
    ::core::todo!("finish footer")
}

fn main() {}
