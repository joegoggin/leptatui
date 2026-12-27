use leptatui::prelude::*;
mod extra;

mod widgets {
    use leptatui::prelude::*;
    /// A reusable greeting.
    #[component]
    pub fn Greeting(
        /// The greeting's displayed title.
        #[prop(into)] title: String,
    ) -> impl IntoView {
        view! { <Text>{title.get()}</Text> }
    }
    #[component]
    pub fn Footer(#[prop(into)] title: String) -> impl IntoView {
        view! { <Text>{title.get()}</Text> }
    }
}
use widgets::{Greeting, GreetingProps};
use extra::{Panel, RepeatPanel, MutPanel, DefaultPanel};

#[derive(Clone)]
struct Person { name: String }

#[component]
fn App() -> impl IntoView {
    let person = Person { name: "Ada".into() };
    let other = person.clone();
    view! {
        <Div>
            <Greeting title={person.name.clone()} />
            <Button on_press={|| {}}>"Go"</Button>
            <Text>{other.name.clone()}</Text>
        </Div>
    }
}
fn main() {
    let _ = App::new();
    let _ = Greeting::with_props(GreetingProps::builder().title("Hello").build());
    let _ = widgets::Footer::with_props(widgets::FooterProps::builder().title("Footer").build());
}
