//! Launch nested routes directly from the command line with the clap feature.

use leptatui::prelude::*;

#[derive(RouteParams)]
struct ProjectParams {
    project: String,
}

#[derive(RouteParams)]
struct IssueParams {
    project: String,
    id: u64,
}

#[derive(QueryParams)]
struct IssueQuery {
    line: Option<usize>,
}

#[component]
fn ProjectLayout() -> impl IntoView {
    view! {
        <Div>
            <Text>"Project tracker"</Text>
            <Outlet />
        </Div>
    }
}

#[component(route_params = ProjectParams)]
fn ProjectOverview() -> ViewResult<impl IntoView> {
    let params = use_params()?;
    let title = format!("Overview for {}", params.project);
    view! {
        <Div>
            <Text>{title}</Text>
            <A href="/projects/design/issues/42?line=10">"Open example issue"</A>
        </Div>
    }
}

#[component(route_params = IssueParams, query_params = IssueQuery)]
fn IssuePage() -> ViewResult<impl IntoView> {
    let params = use_params()?;
    let query = use_query()?;
    let title = match query.line {
        Some(line) => format!("{} issue #{} · line {line}", params.project, params.id),
        None => format!("{} issue #{}", params.project, params.id),
    };
    view! { <Text>{title}</Text> }
}

#[component]
fn Root() -> impl IntoView {
    use_key_event(KeyEventKind::Press, |key| {
        if key.code == KeyCode::Char('q') && key.modifiers == KeyModifiers::NONE {
            KeyControl::Exit
        } else {
            KeyControl::Pass
        }
    });

    view! {
        <Router>
            <Routes fallback=|| view! { <Text>"Page not found"</Text> }>
                <Route path="/" view=|| view! { <A href="/projects/design">"Open project (q to quit)"</A> } />
                <Route path="/settings" command="settings" view=|| view! { <Text>"Settings"</Text> } />
                <ParentRoute path="/projects/:project" view=ProjectLayout command="project">
                    <Route path="/" view=ProjectOverview />
                    <Route path="/issues/:id" view=IssuePage command="issue" />
                    <Route path="/activity" subcommand="activity" view=|| view! { <Text>"Activity"</Text> } />
                </ParentRoute>
                <ParentRoute path="/archive/:project" view=ProjectLayout command="archive">
                    <Route path="/" view=ProjectOverview subcommand="overview" />
                    <Route path="/issues/:id" view=IssuePage subcommand="issue" />
                </ParentRoute>
                <ParentRoute path="/workspaces/:project" view=ProjectLayout>
                    <Route path="/issues/:id" view=IssuePage command="workspace-issue" />
                </ParentRoute>
            </Routes>
        </Router>
    }
}

#[tokio::main]
async fn main() -> leptatui::app::Result<()> {
    App::new(view! { <Root /> }).run().await
}
