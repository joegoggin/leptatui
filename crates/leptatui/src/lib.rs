//! Public runtime crate for Leptatui.
//!
//! Leptatui combines Leptos reactive primitives with Ratatui rendering helpers
//! and a managed Crossterm terminal app loop.
//!
//! # Modules
//!
//! - [`action`] — Signal-backed async mutation state helpers.
//! - [`app`] — Terminal setup, event polling, and app-loop runtime APIs.
//! - [`mod@component`] — Component construction support and frame contexts.
//! - [`context`] — Typed render-scope context APIs with Leptos owner fallback.
//! - [`editor`] — Restored-terminal editing for files and reactive text.
//! - [`file_system`] — Root-scoped asynchronous filesystem operations.
//! - [`file_selector`] — Standalone reactive file selection.
//! - `executor` — Leptos executor integration for async reactive work.
//! - `markdown` — CommonMark parsing and semantic view conversion.
//! - [`route`] — Signal-backed route state helpers for page switches.
//! - [`resource`] — Signal-backed async resource state helpers.
//! - [`mod@view`] — Terminal view types and low-level construction interfaces.
//! - [`prelude`] — Common imports for application code.
//! - [`prop`] — Constant and deferred component data inputs.
//! - [`style`] — Styling and spacing helpers built on Ratatui types.
//! - `terminal_image` — Terminal graphics detection, caching, and fallbacks.
//!
//! # Public API Shape
//!
//! Author application structure with [`macro@view`] and styles with
//! [`macro@stylesheet`]. Direct constructors and fluent style builders are
//! low-level escape hatches and an anti-pattern for ordinary application UI.
//! Application code should normally import [`prelude`] and run a root component
//! with `App::new(view).run().await`. Explicit module or top-level imports remain
//! available for lower-level manual rendering and style inspection.
//!
//! ```no_run
//! use leptatui::prelude::*;
//!
//! #[component]
//! fn Root() -> impl IntoView {
//!     view! { <Text>"Hello from Leptatui"</Text> }
//! }
//!
//! #[tokio::main]
//! async fn main() -> leptatui::app::Result<()> {
//!     let view = view! { <Root /> };
//!     App::new(view).run().await
//! }
//! ```
//!
//! Component setup that can fail returns [`ViewResult<impl IntoView>`]. The
//! [`macro@component`] supports `?` and automatically wraps the final bare
//! view expression. [`view_error!`] returns an intentional custom error:
//!
//! ```
//! use leptatui::prelude::*;
//!
//! #[component]
//! fn Fallible() -> ViewResult<impl IntoView> {
//!     let result: std::io::Result<()> = Ok(());
//!     if let Err(error) = result {
//!         view_error!("failed to prepare the view: {error}");
//!     }
//!     view! { <Text>"Ready"</Text> }
//! }
//! # let _ = Fallible::new();
//! ```
//!
//! Component bodies own their local signals and can provide shared signals or
//! services through typed context. [`use_app_handle`] returns the scoped
//! [`AppHandle`] when a component needs to queue synchronous work that must run
//! while the managed terminal is temporarily restored.
//!
//! The [`macro@view`] and [`macro@component`] macros are Leptatui terminal UI
//! macros. They use Leptos-style syntax and Leptos reactive primitives, but
//! they create values implementing Leptatui's [`View`] protocol rather than
//! Leptos DOM nodes.
//!
//! # Layout and Styling
//!
//! [`DivView`] is the generic multi-child layout container and defaults to
//! block flow. [`BlockView`] adds bordered single-child chrome while using the
//! same computed layout path. [`macro@stylesheet`] declarations configure block,
//! flexbox, grid, overflow, positioning, stacking, and terminal-relative geometry
//! without exposing
//! layout-engine types.
//!
//! ```
//! use leptatui::prelude::*;
//!
//! #[component]
//! fn Layout() -> impl IntoView {
//!     stylesheet! {
//!         .layout {
//!             display: Display::Flex;
//!             gap: Axes::all(Length::cells(1.0));
//!             size: LayoutSize::new(
//!                 Dimension::from(Length::percent(100.0)),
//!                 Dimension::Auto,
//!             );
//!         }
//!     }
//!     view! {
//!         <Div class="layout"><Text>"Main"</Text><Text>"Sidebar"</Text></Div>
//!     }
//! }
//! ```
//!
//! Visible styleable views retain a [`LayoutGeometry`] snapshot containing
//! border, padding, content, viewport, and accumulated clip rectangles.
//! Layout uses floating-point calculations and rounds sibling geometry
//! cumulatively into terminal cells. See [`style`] for the complete typed
//! vocabulary and current intrinsic-sizing differences.
//!
//! Use standard components as PascalCase tags in [`macro@view`]. `Input` and
//! `TextArea` are controlled editable views:
//! callers supply a [`RwSignal<String>`](leptos::prelude::RwSignal), which edits
//! update automatically. `view!` tracks the bound signal while retaining editing
//! state. An optional zero-argument `on_input` notification runs after each edit
//! updates the signal. Editable controls start in Vim-style normal mode and support
//! insert, normal, and visual editing commands, including submit and cancel
//! integration when they are nested in a `Form`. `Image` uses path-backed
//! [`ImageSource`] values, renders through supported terminal graphics
//! protocols, and falls back to deterministic text when graphics support is
//! unavailable. `ProgressBar` renders a clamped `0.0..=1.0` gauge with an
//! optional label. Use `<Link href="https://example.com">"label"</Link>`
//! for a standalone URL or local-path control.
//! Links receive focus with Tab or Shift+Tab and activate with Enter or Space.
//! Moving the pointer over an interactive control focuses it, left-clicking a
//! button or link activates it, and vertical or horizontal mouse-wheel events
//! scroll the overflowing layout under the pointer.
//!
//! # Semantic Documents and Markdown
//!
//! Use `H1` through `H6` for semantic headings and `Paragraph` for unmodified
//! body text. `CodeBlock` creates a bordered, width-aware source view with
//! optional syntax highlighting through
//! the terminal's ANSI palette and optional line numbers. `OrderedList` and
//! `UnorderedList` group block-oriented `ListItem` values with terminal
//! markers. `Table` groups semantic table sections, rows, and aligned cells
//! into a bordered responsive grid. These semantic views accept
//! owned Ratatui rich text, wrap to the available width, and contribute their
//! wrapped height to parent layouts. Code wraps instead of scrolling
//! horizontally, unknown language tokens retain plain source, and table cells
//! contain inline text rather than nested block views in the v1 API.
//!
//! Use [`macro@view`] attributes for ordered-list starts, table-cell alignment,
//! code presentation, and [`macro@stylesheet`] for semantic type selectors:
//!
//! ```
//! use leptatui::prelude::*;
//!
//! #[component]
//! fn Document() -> impl IntoView {
//!     stylesheet! {
//!         H1 { fg: Color::LightCyan; }
//!         OrderedList { fg: Color::LightGreen; }
//!         TableHead { fg: Color::LightCyan; }
//!         CodeBlock { fg: Color::LightBlue; }
//!     }
//!     view! {
//!         <Div>
//!             <H1>"Guide"</H1>
//!             <OrderedList start=3>
//!                 <ListItem>
//!                     <Paragraph>"Parent item"</Paragraph>
//!                     <UnorderedList>
//!                         <ListItem><Paragraph>"Nested item"</Paragraph></ListItem>
//!                     </UnorderedList>
//!                 </ListItem>
//!             </OrderedList>
//!             <Table>
//!                 <TableHead>
//!                     <TableRow>
//!                         <TableCell>"Component"</TableCell>
//!                         <TableCell alignment={CellAlignment::Center}>"Status"</TableCell>
//!                     </TableRow>
//!                 </TableHead>
//!                 <TableBody>
//!                     <TableRow>
//!                         <TableCell>"CodeBlock"</TableCell>
//!                         <TableCell alignment={CellAlignment::Right}>"Ready"</TableCell>
//!                     </TableRow>
//!                 </TableBody>
//!             </Table>
//!             <CodeBlock language="rust" line_numbers=true>
//!                 "fn main() {}"
//!             </CodeBlock>
//!         </Div>
//!     }
//! }
//! ```
//!
//! [`markdown()`] and [`markdown_with_options`] convert in-memory CommonMark.
//! [`markdown_file`] and [`markdown_file_with_options`] synchronously load
//! UTF-8 paths before returning a view. The path-backed `Markdown` tag loads
//! asynchronously through a volume-rooted [`file_system::FileSystem`].
//! Use the `source` prop to render in-memory text and track reactive changes.
//!
//! ```no_run
//! use leptatui::prelude::*;
//!
//! let source = "# Guide\n\n```rust\nfn main() {}\n```";
//! let default_document = view! { <Div>{markdown(source)}</Div> };
//! let configured_document = view! {
//!     <Markdown source=source line_numbers=true />
//! };
//! let file_document = view! { <Div>{markdown_file("README.md")}</Div> };
//! let tagged_document = view! {
//!     <Markdown src="README.md" editable=true line_numbers=true />
//! };
//! # let _ = (default_document, configured_document, file_document, tagged_document);
//! ```
//!
//! The `editable` attribute defaults to `false`. When enabled, the Markdown
//! element handles unmodified `e` by editing its original `src` and unmodified
//! `r` by refetching it. A successful editor session also triggers a refetch;
//! editor and reload failures use the standard [`ViewError`] screen.
//!
//! Markdown compatibility covers CommonMark plus tables. Optional GFM
//! extensions are deferred. Links retain their inline labels and participate
//! in normal focus traversal. Inside a file-backed Markdown view, local
//! `.md`/`.markdown` links open in the same reader and non-empty fragments
//! scroll to GitHub-style heading anchors. Shift+H and Shift+L move through
//! cached page history. Other local targets and all URLs use the system
//! handler; in-memory Markdown and standalone [`LinkView`] values keep that
//! external behavior. Images become descriptive text without fetching local
//! or remote targets, and raw HTML or unsupported blocks retain readable
//! fallbacks. Synchronous file readers render a path-aware fallback for
//! unreadable or non-UTF-8 input; the `Markdown` tag surfaces those failures
//! through the standard [`ViewError`] screen.
//!
//! Shared app state is usually stored with typed context via
//! [`context::provide_context`], [`context::use_context`], and
//! [`context::expect_context`]. Multi-page apps declare URL-like paths with
//! [`Router`], `Routes`, and `Route` tags, read reactive location state with
//! [`use_location`], convert matched values through [`RouteParams`] and
//! [`QueryParams`] models, and navigate with [`use_navigate`]. Matched route
//! components call [`use_params`] and [`use_query`], propagating conversion
//! failures with `?`. Derived query models serialize into locations through
//! [`with_query`]. Asynchronous reads and mutations use [`Resource::new`] and
//! [`Action::new`] to expose loading, pending, and output state.
//! Application errors remain ordinary typed [`std::result::Result`] values
//! returned by resource fetchers or action handlers.
//!
//! # Deferred Scope
//!
//! The first baseline intentionally does not expose a Leptos DOM renderer or
//! raw terminal session customization APIs. Generated-code and runtime wiring
//! hooks live under `__private` and are not supported as user APIs.

mod executor;
mod markdown;

pub mod action;
pub mod app;
pub mod component;
pub mod context;
pub mod editor;
pub mod file_selector;
pub mod file_system;
pub mod prelude;
pub mod prop;
pub mod resource;
pub use prop::Prop;
pub mod route;
pub mod style;
pub mod view;

mod terminal_image;

extern crate self as leptatui;

pub use action::Action;
pub use anyhow::Error as ViewError;
pub use app::{App, AppControl, AppHandle, AppRoot, Error, Result, use_app_handle};
pub use component::{Children, ChildrenFn, ChildrenMut, KeyControl, RenderCtx, use_key_event};
pub use editor::{Editor, EditorStatus, use_editor};
pub use executor::{spawn, spawn_local};
pub use file_selector::{FileSelector, FileSelectorOptions, use_file_selector};
pub use leptatui_macros::{QueryParams, RouteParams, component, stylesheet, view};
pub use markdown::{
    MarkdownOptions, MarkdownView, markdown, markdown_file, markdown_file_with_options,
    markdown_source_with_options, markdown_with_options,
};
pub use resource::Resource;
pub use route::{
    History, Location, Navigate, NavigateOptions, Outlet, ParamsError, ParamsMap, QueryParams,
    RouteParams, RouteViewFactory, Router, RouterProps, use_history, use_location, use_navigate,
    use_params, use_query, with_query,
};
pub use style::{
    AlignContent, AlignItems, AlignSelf, Axes, BorderType, Borders, BoxSizing, Color, Dimension,
    Display, Edges, FlexDirection, FlexWrap, Fraction, GridAutoFlow, GridLine, GridMaxTrackSize,
    GridMinTrackSize, GridPlacement, GridRepeat, GridTemplateTrack, GridTrackSize, JustifyContent,
    JustifyItems, JustifySelf, LayoutSize, Length, LengthAuto, MediaQuery, Modifier, Overflow,
    Position, StyleDeclarations, StyleModule, StyleRule, StyleSelector, StyleValue, Stylesheet,
    ThemeValue, ThemeVariables, TuiSize, TuiSpacing, TuiStyle, ViewportSize, ZIndex, theme_color,
};
pub use view::{
    AnyView, AvailableSpace, BlockView, ButtonAction, ButtonView, CellAlignment, CodeBlockView,
    ContainerView, DivView, DynamicView, EditableAction, EditableState, EditableView, FormAction,
    FormView, HeadingLevel, HeadingView, ImageSource, ImageView, InputView, IntoView, IntoViews,
    LayoutGeometry, LinkTarget, LinkView, ListItemView, ListKind, ListView, ParagraphView,
    ProgressBarView, RichText, RouteLinkView, StyleMetadata, StyledView, TableCellView,
    TableRowView, TableSectionKind, TableSectionView, TableView, TextAreaView, TextView,
    TextualView, View, ViewType, VimMode, block, button, code_block, component, div, dynamic, form,
    h1, h2, h3, h4, h5, h6, image, input, keyed, link, list_item, ordered_list, paragraph,
    progress_bar, route_link, table, table_body, table_cell, table_head, table_row, text,
    text_area, unordered_list,
};

/// Result type returned by fallible component setup functions.
///
/// [`ViewResult`] uses [`ViewError`] so component bodies can propagate any
/// thread-safe standard error with the `?` operator. The [`macro@component`]
/// converts an error into Leptatui's default interactive error screen.
pub type ViewResult<T> = std::result::Result<T, ViewError>;

/// Returns a custom error from a fallible component.
///
/// Pass a format string directly to create a message-only [`ViewError`], or
/// use `_ => { ... }` to compute the message in a block. To retain an
/// original error as the source, use [`ViewError::context`].
///
/// ```
/// use leptatui::prelude::*;
///
/// # fn load() -> std::io::Result<()> { Ok(()) }
/// #[component]
/// fn Example() -> ViewResult<impl IntoView> {
///     if let Err(error) = load() {
///         view_error!("failed to load the example: {error}");
///     }
///
///     view! { <Text>"Loaded"</Text> }
/// }
/// # let _ = Example::new();
/// ```
///
/// ```
/// use leptatui::{ViewResult, view_error};
///
/// fn fixed_message() -> ViewResult<()> {
///     view_error!("Could not load note.md")
/// }
///
/// fn computed_message(path: &str) -> ViewResult<()> {
///     view_error!(_ => {
///         let path = path.trim();
///         format!("Could not load {path}")
///     })
/// }
///
/// fn formatted_message(error: std::io::Error) -> ViewResult<()> {
///     view_error!("Could not load {error}")
/// }
///
/// for result in [
///     fixed_message(),
///     computed_message(" note.md "),
///     formatted_message(std::io::Error::other("note.md")),
/// ] {
///     let error = result.unwrap_err();
///     assert_eq!(error.to_string(), "Could not load note.md");
///     assert_eq!(error.chain().count(), 1);
/// }
/// ```
#[macro_export]
macro_rules! view_error {
    (_ => $message:block $(,)?) => {{
        let message: ::std::string::String = ::core::convert::Into::into($message);
        return ::core::result::Result::Err($crate::ViewError::msg(message));
    }};
    ($($message:tt)+) => {{
        return ::core::result::Result::Err(
            $crate::ViewError::msg(::std::format!($($message)+)),
        );
    }};
}

#[doc(hidden)]
/// Hidden implementation details used by generated macro code.
pub mod __private {
    pub use crate::{__route_command, __route_models};
    use crate::{AnyView, IntoView, View};
    use leptos::prelude::Get;

    pub use crate::component::{
        __register_stylesheet, __with_key_handler_registry, __with_stylesheet_registry,
        FocusedControl, KeyHandlerRegistry, StylesheetRegistry,
    };
    pub use crate::context::hooks::{
        __with_component_setup_context, __with_context_scope, __with_context_scope_if_missing,
    };
    pub use crate::markdown::__markdown_element;
    pub use crate::route::{
        __command_route, __optional_param, __outlet, __push_query_param, __required_param,
        __route_definition, __routes, ParameterModel, RouteModels,
    };
    pub use crate::view::boundary::dynamic::__bind;
    pub use crate::view::core::events::__handle_builtin_event_with_layout;
    pub use crate::view::error::__view_error;
    pub use crossterm::event::{Event, KeyEvent, MouseEvent};

    /// Converts a scalar, signal, prop, or callback within an existing tracking scope.
    pub trait ReadContent<T, Marker> {
        /// Returns the converted current content.
        ///
        /// # Returns
        ///
        /// A current `T` value.
        fn read_content(self) -> T;
    }

    impl<S: Into<T>, T> ReadContent<T, StaticContent> for S {
        fn read_content(self) -> T {
            self.into()
        }
    }
    impl<S: Get, T> ReadContent<T, ReactiveContent> for S
    where
        S::Value: Into<T>,
    {
        fn read_content(self) -> T {
            self.get().into()
        }
    }
    impl<F, S, T> ReadContent<T, ReactiveContentClosure> for F
    where
        F: Fn() -> S,
        S: Into<T>,
    {
        fn read_content(self) -> T {
            self().into()
        }
    }
    /// Marker distinguishing component prop handles from signal sources.
    pub struct PropContent;
    impl<S: Into<T> + 'static, T> ReadContent<T, PropContent> for crate::Prop<S> {
        fn read_content(self) -> T {
            self.get().into()
        }
    }

    /// Reads rich text while retaining the parent subscriber's tracking.
    ///
    /// # Arguments
    ///
    /// * `value` — Scalar content, readable source, or content callback.
    ///
    /// # Returns
    ///
    /// A current [`crate::RichText`] value.
    pub fn __read_rich_text<T, M>(value: T) -> crate::RichText
    where
        T: ReadContent<crate::RichText, M>,
    {
        value.read_content()
    }

    /// Reads plain text while retaining the parent subscriber's tracking.
    ///
    /// # Arguments
    ///
    /// * `value` — Scalar content, readable source, or content callback.
    ///
    /// # Returns
    ///
    /// A current [`String`] value.
    pub fn __read_string<T, M>(value: T) -> String
    where
        T: ReadContent<String, M>,
    {
        value.read_content()
    }

    /// Evaluates an expression with its destination type available for coercions.
    ///
    /// # Arguments
    ///
    /// * `source` — Generated expression forwarding its result to the receiver.
    ///
    /// # Returns
    ///
    /// A `T` produced by the expression.
    pub fn __read_expression<T>(source: impl FnOnce(&mut dyn FnMut(T))) -> T {
        let mut value = None;
        source(&mut |next| value = Some(next));
        value.expect("view expression did not produce a value")
    }

    /// Repeatable structural children exposed inside generated components.
    ///
    /// Clones share the original child nodes. Calling the handle returns those
    /// nodes, while converting it into a view defers the call until consumption.
    #[derive(Clone)]
    pub struct RetainedChildren {
        /// Shared callback returning handles to the original child nodes.
        callback: std::rc::Rc<dyn Fn() -> Vec<AnyView>>,
    }

    impl std::ops::Deref for RetainedChildren {
        type Target = dyn Fn() -> Vec<AnyView>;

        /// Returns the repeatable callback for callable children syntax.
        ///
        /// # Returns
        ///
        /// A shared reference to the retained children callback.
        fn deref(&self) -> &Self::Target {
            self.callback.as_ref()
        }
    }

    impl IntoView for RetainedChildren {
        /// Defers child consumption behind a layout-transparent boundary.
        ///
        /// # Returns
        ///
        /// An [`AnyView`] sharing the original child nodes.
        fn into_view(self) -> AnyView {
            crate::dynamic(move || __fragment(self())).into_view()
        }
    }

    /// Makes structural children repeatable without rerunning their factory.
    ///
    /// # Arguments
    ///
    /// * `children` — Factory invoked lazily in the consuming context.
    ///
    /// # Returns
    ///
    /// A [`RetainedChildren`] handle sharing the original child nodes.
    pub fn __retain_children(children: crate::Children) -> RetainedChildren {
        let factory = std::cell::RefCell::new(Some(children));
        let current = std::cell::RefCell::new(None::<Vec<crate::DynamicView>>);
        let callback = std::rc::Rc::new(move || {
            if current.borrow().is_none() {
                let children = factory
                    .borrow_mut()
                    .take()
                    .expect("children initialized twice")();
                *current.borrow_mut() = Some(
                    children
                        .into_iter()
                        .map(crate::view::boundary::dynamic::retained)
                        .collect(),
                );
            }
            current
                .borrow()
                .as_ref()
                .unwrap()
                .iter()
                .cloned()
                .map(IntoView::into_view)
                .collect()
        });
        RetainedChildren { callback }
    }

    /// Layout-transparent output of one tracked child expression.
    pub struct Fragment {
        /// Current children in source order.
        children: Vec<AnyView>,
    }

    impl View for Fragment {
        fn render(&self, ctx: &mut crate::RenderCtx<'_, '_>) -> crate::Result<()> {
            crate::view::containers::layout::render::render_fragment(&self.children, ctx)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn children(&self) -> &[AnyView] {
            &self.children
        }
        fn children_mut(&mut self) -> &mut [AnyView] {
            &mut self.children
        }
        fn __focused_control_span(&self, ctx: &mut crate::RenderCtx<'_, '_>) -> Option<(u32, u32)> {
            crate::view::containers::layout::render::focused_fragment_span(&self.children, ctx)
        }
        fn __is_layout_transparent(&self) -> bool {
            true
        }
    }

    /// Converts scalar or collection expression output to a transparent fragment.
    ///
    /// # Arguments
    ///
    /// * `value` — Current child expression output.
    ///
    /// # Returns
    ///
    /// A [`Fragment`] containing the converted children.
    pub fn __fragment<T>(value: T) -> Fragment
    where
        T: IntoViewChildren,
    {
        Fragment {
            children: __into_view_children(value),
        }
    }

    /// Marker for ordinary one-time text content.
    #[doc(hidden)]
    pub struct StaticContent;

    /// Marker for readable reactive text content.
    #[doc(hidden)]
    pub struct ReactiveContent;

    /// Marker for a reactive content-producing closure.
    #[doc(hidden)]
    pub struct ReactiveContentClosure;

    /// Converts one generated child expression into zero or more retained views.
    #[doc(hidden)]
    pub trait IntoViewChildren {
        /// Converts this value into the views contributed at one child position.
        fn into_view_children(self) -> Vec<AnyView>;
    }

    impl<V> IntoViewChildren for V
    where
        V: IntoView,
    {
        fn into_view_children(self) -> Vec<AnyView> {
            vec![self.into_view()]
        }
    }

    impl<V> IntoViewChildren for Vec<V>
    where
        V: IntoView,
    {
        fn into_view_children(self) -> Vec<AnyView> {
            self.into_iter().map(IntoView::into_view).collect()
        }
    }

    /// Converts a generated scalar or vector child expression into retained views.
    #[doc(hidden)]
    pub fn __into_view_children<C>(children: C) -> Vec<AnyView>
    where
        C: IntoViewChildren,
    {
        children.into_view_children()
    }

    /// Creates a component view from a generated component factory.
    ///
    /// # Arguments
    ///
    /// * `preserve_on_reconcile` — Whether reconciliation should retain the
    ///   previous component boundary.
    /// * `factory` — Closure that builds the component instance.
    ///
    /// # Returns
    ///
    /// An [`AnyView`] wrapping the generated component factory.
    pub fn __component_factory<C>(
        preserve_on_reconcile: bool,
        factory: impl FnOnce() -> C + 'static,
    ) -> AnyView
    where
        C: crate::View + 'static,
    {
        crate::view::component_factory(preserve_on_reconcile, factory)
    }

    /// Reconciles a generated view tree with a previous rendered tree.
    ///
    /// # Arguments
    ///
    /// * `next` — Newly generated view tree to update in place.
    /// * `previous` — Previously rendered view tree used as reconciliation input.
    pub fn __reconcile_view<N, P>(next: &mut N, previous: &P)
    where
        N: View,
        P: View,
    {
        crate::view::reconcile_views(next, previous);
    }
}

/// Semantic vocabulary used by the view macro's editor probes.
#[doc(hidden)]
pub mod __ide {
    leptatui_macros::__view_ide_catalog!();

    /// Connects a component tag to its props without requiring a props import.
    pub trait __Component {
        /// Generated props available on this component.
        type Props;
    }
}

/// Delays parsing editor probes until the rust-analyzer configuration is active.
#[doc(hidden)]
#[macro_export]
macro_rules! __view_ide_probe {
    ($($tokens:tt)*) => { $($tokens)* };
}
