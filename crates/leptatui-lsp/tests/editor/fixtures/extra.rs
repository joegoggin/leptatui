use leptatui::prelude::*;
#[component]
pub fn Panel(children: leptatui::Children) -> impl IntoView {
    drop(children);
    view! { <Text>"Panel"</Text> }
}
#[component]
pub fn RepeatPanel(children: ChildrenFn) -> impl IntoView {
    drop(children);
    view! { <Text>"Repeat"</Text> }
}
#[component]
pub fn MutPanel(children: ChildrenMut) -> impl IntoView {
    drop(children);
    view! { <Text>"Mutable"</Text> }
}
#[component]
pub fn DefaultPanel(#[prop(default = Box::new(Vec::new))] children: Children) -> impl IntoView {
    drop(children);
    view! { <Text>"Default"</Text> }
}

use crate::widgets::{Greeting, GreetingProps};
pub fn extra() {
    let _ = view! { <Greeting title="Extra"></Greeting> };
    let _ = Greeting::with_props(GreetingProps::builder().title("Builder").build());
}
