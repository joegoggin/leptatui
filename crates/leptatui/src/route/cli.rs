use std::{collections::BTreeSet, ffi::OsString};

use clap::{
    Arg, ArgMatches, Command,
    error::{Error as ClapError, ErrorKind},
};

use super::*;
use crate::app::{Error, Result};

#[derive(Clone, Copy)]
pub(super) struct Declaration {
    pub name: &'static str,
    pub nested: bool,
}

pub(super) struct StartupRoute {
    path: String,
    command: Option<Declaration>,
    models: RouteModels,
    children: Vec<StartupRoute>,
}

pub(super) fn register(
    router: &RouterContext,
    routes: &[RouteDefinition],
) -> Arc<Vec<StartupRoute>> {
    fn describe(routes: &[RouteDefinition]) -> Vec<StartupRoute> {
        routes
            .iter()
            .map(|route| StartupRoute {
                path: route.path.clone(),
                command: route.command,
                models: route.models,
                children: describe(&route.children),
            })
            .collect()
    }

    let startup = Arc::new(describe(routes));
    let mut registered = router.cli_routes.lock().expect("CLI routes mutex poisoned");
    registered.retain(|routes| routes.strong_count() > 0);
    registered.push(Arc::downgrade(&startup));
    startup
}

enum Segment {
    Literal(String),
    Parameter(String),
}

struct Destination {
    path: Vec<Segment>,
    models: RouteModels,
}

struct Entry {
    name: &'static str,
    parameters: Vec<String>,
    destination: Option<Destination>,
    children: Vec<Entry>,
}

pub(crate) fn prepare_cli(root: &AnyView) -> Result<bool> {
    prepare(root, std::env::args_os(), |error| {
        if error.use_stderr() {
            error.exit();
        }
        error.print()?;
        Ok(false)
    })
}

fn prepare(
    root: &AnyView,
    args: impl IntoIterator<Item = OsString>,
    report: impl FnOnce(ClapError) -> Result<bool>,
) -> Result<bool> {
    let mut routers = Vec::new();
    discover(root, &mut routers);
    let mut owner = None;
    for router in routers {
        let mut entries = Vec::new();
        for routes in router
            .cli_routes
            .lock()
            .expect("CLI routes mutex poisoned")
            .iter()
            .filter_map(std::sync::Weak::upgrade)
        {
            collect(&routes, "", &mut entries, None)?;
        }
        if !entries.is_empty() {
            if owner.is_some() {
                return Err(config("multiple routers declare CLI commands"));
            }
            owner = Some((router, entries));
        }
    }
    let Some((router, entries)) = owner else {
        return Ok(true);
    };
    let mut args = args.into_iter();
    let executable = args.next().unwrap_or_else(|| "app".into());
    let name = std::path::Path::new(&executable)
        .file_name()
        .unwrap_or(&executable);
    let mut command = add_children(Command::new(name.to_string_lossy().into_owned()), &entries)?;
    let matches = match command
        .clone()
        .try_get_matches_from(std::iter::once(executable).chain(args))
    {
        Ok(matches) => matches,
        Err(error) => return report(error),
    };
    let Some((name, matches)) = matches.subcommand() else {
        return Ok(true);
    };
    let entry = entries
        .iter()
        .find(|entry| entry.name == name)
        .expect("parsed command exists");
    let location = match entry.location(matches, ParamsMap::default()) {
        Ok(location) => location,
        Err(error) => return report(command.error(ErrorKind::ValueValidation, error.to_string())),
    };
    let location = ParsedLocation::parse(&location, "/");
    {
        let mut history = router
            .history
            .lock()
            .expect("router history mutex poisoned");
        history.entries = vec![location.clone()];
        history.index = 0;
    }
    router.publish(location);
    Ok(true)
}

fn discover(view: &AnyView, routers: &mut Vec<RouterContext>) {
    if let Some(router) = view.downcast_ref::<RouterView>() {
        routers.push(router.router.clone());
        router.with_context(|| discover(&router.child, routers));
    } else {
        view.as_view()
            .__visit_startup(&mut |child| discover(child, routers));
    }
}

fn config(message: impl Into<String>) -> Error {
    Error::RouterCli(message.into())
}

fn collect(
    routes: &[StartupRoute],
    prefix: &str,
    entries: &mut Vec<Entry>,
    parent: Option<(&mut Entry, usize)>,
) -> Result<()> {
    let mut parent = parent;
    for route in routes {
        let full = format!("{prefix}/{}", route.path.trim_matches('/'));
        let Some(declaration) = route.command else {
            collect(
                &route.children,
                &full,
                entries,
                parent
                    .as_mut()
                    .map(|(entry, offset)| (&mut **entry, *offset)),
            )?;
            continue;
        };
        let path = parse_segments(&full)?;
        let segment_count = path.len();
        let offset = if declaration.nested {
            parent
                .as_ref()
                .ok_or_else(|| {
                    config(format!(
                        "subcommand '{}' has no CLI ancestor",
                        declaration.name
                    ))
                })?
                .1
        } else {
            0
        };
        let parameters = path[offset..]
            .iter()
            .filter_map(|segment| match segment {
                Segment::Parameter(name) => Some(name.clone()),
                Segment::Literal(_) => None,
            })
            .collect();
        let target = if route.children.is_empty() {
            Some(route)
        } else {
            route.children.iter().find(|child| {
                child.path == "/" && child.command.is_none() && child.children.is_empty()
            })
        };
        let mut entry = Entry {
            name: declaration.name,
            parameters,
            destination: None,
            children: Vec::new(),
        };
        if let Some(target) = target {
            validate_fields(&path, target.models.path)?;
            entry.destination = Some(Destination {
                path,
                models: target.models,
            });
        }
        collect(
            &route.children,
            &full,
            entries,
            Some((&mut entry, segment_count)),
        )?;
        if entry.destination.is_none() && entry.children.is_empty() {
            return Err(config(format!(
                "command '{}' has no default page or subcommand",
                entry.name
            )));
        }
        if declaration.nested {
            parent
                .as_mut()
                .expect("CLI ancestor checked")
                .0
                .children
                .push(entry);
        } else {
            entries.push(entry);
        }
    }
    Ok(())
}

fn parse_segments(path: &str) -> Result<Vec<Segment>> {
    let mut parameters = BTreeSet::new();
    split_segments(path)
        .into_iter()
        .map(|segment| {
            if segment.starts_with('*') {
                return Err(config(format!(
                    "wildcard route '{path}' cannot expose a command"
                )));
            }
            if let Some(name) = segment.strip_prefix(':') {
                if name.is_empty() || !parameters.insert(name) {
                    return Err(config(format!(
                        "invalid or duplicate parameter '{name}' in '{path}'"
                    )));
                }
                Ok(Segment::Parameter(name.to_owned()))
            } else if matches!(segment, "." | "..") || segment.contains(['?', '#']) {
                Err(config(format!(
                    "invalid literal segment '{segment}' in '{path}'"
                )))
            } else {
                Ok(Segment::Literal(segment.to_owned()))
            }
        })
        .collect()
}

fn validate_fields(path: &[Segment], model: Option<ParameterModel>) -> Result<()> {
    if let Some(model) = model {
        let expected: BTreeSet<_> = path
            .iter()
            .filter_map(|part| match part {
                Segment::Parameter(name) => Some(name.as_str()),
                Segment::Literal(_) => None,
            })
            .collect();
        let fields: BTreeSet<_> = model.fields.iter().map(|(name, _)| *name).collect();
        if fields != expected {
            return Err(config(format!(
                "path model fields {fields:?} do not match route parameters {expected:?}"
            )));
        }
    }
    Ok(())
}

fn add_children(mut command: Command, entries: &[Entry]) -> Result<Command> {
    let mut names = BTreeSet::new();
    for entry in entries {
        if entry.name.is_empty()
            || entry.name.starts_with('-')
            || entry.name == "help"
            || entry.name.chars().any(char::is_whitespace)
            || !names.insert(entry.name)
        {
            return Err(config(format!(
                "invalid or duplicate command '{}'",
                entry.name
            )));
        }
        command = command.subcommand(entry.command()?);
    }
    Ok(command)
}

impl Entry {
    fn command(&self) -> Result<Command> {
        let mut command = Command::new(self.name).subcommand_required(self.destination.is_none());
        for name in &self.parameters {
            command = command.arg(
                Arg::new(format!("path:{name}"))
                    .value_name(name.to_ascii_uppercase())
                    .required(true),
            );
        }
        if let Some(model) = self.destination.as_ref().and_then(|page| page.models.query) {
            let mut options = BTreeSet::new();
            for &(name, optional) in model.fields {
                let option = name.replace('_', "-");
                if option.is_empty()
                    || option.starts_with('-')
                    || option.contains('=')
                    || option.chars().any(char::is_whitespace)
                    || option == "help"
                    || !options.insert(option.clone())
                {
                    return Err(config(format!(
                        "invalid or conflicting option '--{option}'"
                    )));
                }
                command = command.arg(
                    Arg::new(format!("query:{name}"))
                        .value_name(name.to_ascii_uppercase())
                        .long(option)
                        .required(!optional && self.children.is_empty()),
                );
            }
        }
        add_children(command, &self.children)
    }

    fn location(
        &self,
        matches: &ArgMatches,
        mut params: ParamsMap,
    ) -> std::result::Result<String, ParamsError> {
        for name in &self.parameters {
            let value = matches
                .get_one::<String>(&format!("path:{name}"))
                .ok_or_else(|| ParamsError::Missing { name: name.clone() })?;
            if value.is_empty() || value == "." || value == ".." {
                return Err(ParamsError::Parse {
                    name: name.clone(),
                    value: value.clone(),
                    target: "path segment",
                    message: "expected a non-empty location segment other than '.' or '..'".into(),
                });
            }
            params.0.insert(name.clone(), value.clone());
        }
        if let Some((name, child_matches)) = matches.subcommand() {
            if let Some(model) = self.destination.as_ref().and_then(|page| page.models.query) {
                for &(option, _) in model.fields {
                    if matches.contains_id(&format!("query:{option}")) {
                        return Err(ParamsError::Parse {
                            name: option.to_owned(),
                            value: format!("--{}", option.replace('_', "-")),
                            target: "default-page option",
                            message: format!("cannot be supplied with the '{name}' subcommand"),
                        });
                    }
                }
            }
            return self
                .children
                .iter()
                .find(|entry| entry.name == name)
                .expect("parsed command exists")
                .location(child_matches, params);
        }
        self.destination
            .as_ref()
            .expect("parsed command has a destination")
            .location(matches, &params)
    }
}

impl Destination {
    fn location(
        &self,
        matches: &ArgMatches,
        params: &ParamsMap,
    ) -> std::result::Result<String, ParamsError> {
        if let Some(model) = self.models.path {
            (model.validate)(params)?;
        }
        let mut location = String::new();
        for segment in &self.path {
            location.push('/');
            match segment {
                Segment::Literal(value) => location.push_str(value),
                Segment::Parameter(name) => location.push_str(
                    &utf8_percent_encode(&params.0[name], QUERY_COMPONENT_ENCODE_SET).to_string(),
                ),
            }
        }
        if location.is_empty() {
            location.push('/');
        }
        if let Some(model) = self.models.query {
            let query = ParamsMap(
                model
                    .fields
                    .iter()
                    .filter_map(|(name, _)| {
                        matches
                            .get_one::<String>(&format!("query:{name}"))
                            .map(|value| (name.to_string(), value.clone()))
                    })
                    .collect(),
            );
            let encoded = (model.validate)(&query)?;
            if !encoded.is_empty() {
                location.push('?');
                location.push_str(&encoded);
            }
        }
        Ok(location)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[derive(RouteParams)]
    struct PathParams {
        project: String,
        id: u64,
    }

    #[derive(QueryParams)]
    struct Query {
        #[param(name = "start_line")]
        line: Option<u64>,
    }

    #[component(route_params = PathParams, query_params = Query)]
    fn TestPage() -> ViewResult<impl IntoView> {
        let PathParams { project, id } = use_params()?;
        let _ = (project, id, use_query()?);
        fn unexpected_page() -> AnyView {
            panic!("startup must not construct the matched page");
        }
        unexpected_page()
    }

    #[component(query_params = Query)]
    fn Overview() -> impl IntoView {
        crate::text("overview")
    }

    #[component]
    fn Shell(children: Children) -> impl IntoView {
        view! { <Div>{children()}</Div> }
    }

    fn root() -> AnyView {
        view! {
            <Router initial_path="/fallback">
                <Shell>
                    <Routes fallback=|| crate::text("fallback")>
                        <ParentRoute path="/projects/:project" command="project" view=|| view! { <Outlet /> }>
                            <Route path="/" view=Overview />
                            <Route path="/activity" subcommand="activity" view=|| crate::text("activity") />
                            <ParentRoute path="/issues" subcommand="issues" view=|| view! { <Outlet /> }>
                                <Route path="/:id" subcommand="show" view=TestPage />
                            </ParentRoute>
                            <Route path="/issue/:id" command="issue" view=TestPage />
                        </ParentRoute>
                    </Routes>
                </Shell>
            </Router>
        }.into_view()
    }

    fn run(args: &[&str]) -> (String, usize, Option<ErrorKind>) {
        let root = root();
        let mut failure = None;
        prepare(&root, args.iter().map(OsString::from), |error| {
            failure = Some(error.kind());
            Ok(false)
        })
        .unwrap();
        let mut routers = Vec::new();
        discover(&root, &mut routers);
        let history = routers[0].history.lock().unwrap();
        let location = history.entries[0].clone();
        (
            if location.search.is_empty() {
                location.pathname
            } else {
                format!("{}?{}", location.pathname, location.search)
            },
            history.entries.len(),
            failure,
        )
    }

    #[test]
    fn resolves_default_promoted_and_deep_commands() {
        assert_eq!(run(&["test"]), ("/fallback".into(), 1, None));
        assert_eq!(
            run(&["test", "project", "design"]),
            ("/projects/design".into(), 1, None)
        );
        assert_eq!(
            run(&["test", "project", "design", "issues", "show", "42"]),
            ("/projects/design/issues/42".into(), 1, None)
        );
        assert_eq!(
            run(&["test", "issue", "design/ux", "42", "--start-line", "10"]),
            (
                "/projects/design%2Fux/issue/42?start_line=10".into(),
                1,
                None
            )
        );
    }

    #[test]
    fn default_page_options_are_scoped_to_the_parent() {
        assert_eq!(
            run(&["test", "project", "design", "activity"]),
            ("/projects/design/activity".into(), 1, None)
        );
        assert_eq!(
            run(&[
                "test",
                "project",
                "design",
                "--start-line",
                "10",
                "activity"
            ])
            .2,
            Some(ErrorKind::ValueValidation)
        );
    }

    #[test]
    fn rejects_literals_that_change_during_location_parsing() {
        for path in ["/a/./b", "/a/../b", "/a?b", "/a#b"] {
            assert!(matches!(
                parse_segments(path),
                Err(Error::RouterCli(message)) if message.contains("invalid literal segment")
            ));
        }
    }

    #[test]
    fn rejects_duplicate_commands_and_orphan_subcommands() {
        let duplicate = view! {
            <Router>
                <Routes fallback=|| crate::text("fallback")>
                    <Route path="/first" command="open" view=|| crate::text("first") />
                    <Route path="/second" command="open" view=|| crate::text("second") />
                </Routes>
            </Router>
        }
        .into_view();
        let orphan = view! {
            <Router>
                <Routes fallback=|| crate::text("fallback")>
                    <Route path="/first" subcommand="open" view=|| crate::text("first") />
                </Routes>
            </Router>
        }
        .into_view();

        for (root, expected) in [
            (duplicate, "duplicate command"),
            (orphan, "no CLI ancestor"),
        ] {
            let result = prepare(&root, [OsString::from("test")], |_| {
                panic!("unexpected Clap error")
            });
            assert!(matches!(result, Err(Error::RouterCli(message)) if message.contains(expected)));
        }
    }

    #[test]
    fn validates_before_building_the_page() {
        assert_eq!(
            run(&["test", "issue", "--help"]).2,
            Some(ErrorKind::DisplayHelp)
        );
        assert_eq!(
            run(&["test", "issue", "design"]).2,
            Some(ErrorKind::MissingRequiredArgument)
        );
        assert_eq!(
            run(&["test", "issue", "design", "abc"]).2,
            Some(ErrorKind::ValueValidation)
        );
        assert_eq!(
            run(&["test", "issue", "design", "42", "--start-line", "abc"]).2,
            Some(ErrorKind::ValueValidation)
        );
    }
}
