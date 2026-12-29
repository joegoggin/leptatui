//! Reactive dynamic child storage for render-tree views.

use std::{
    cell::RefCell,
    fmt,
    rc::Rc,
    sync::{Arc, RwLock, Weak},
};

use crossterm::event::{Event, KeyEvent};
use leptos::prelude::untrack;
use leptos::reactive::graph::{
    AnySource, AnySubscriber, ReactiveNode, ReactiveNodeState, Source, Subscriber, ToAnySubscriber,
    WithObserver,
};

use crate::{
    LayoutSize,
    app::{AppControl, Result, request_redraw},
    component::{FocusedControl, KeyControl, LayoutPhase, RenderCtx},
    view::core::measurement::AvailableSpace,
};

use crate::view::{AnyView, IntoView, View};

/// Mutation applied to each child produced by a dynamic text-like element.
type DynamicConfigurator = Box<dyn Fn(&mut AnyView)>;
/// Key callback applied after the current dynamic child passes an event.
type DynamicKeyHandler = Box<dyn FnMut(KeyEvent) -> KeyControl>;

/// Shared dynamic child that preserves compatible child state between refreshes.
#[derive(Clone)]
pub struct DynamicView {
    inner: Rc<DynamicViewInner>,
}

/// Deferred dynamic view state shared by cloned dynamic boundaries.
struct DynamicViewInner {
    #[cfg(feature = "clap")]
    startup_boundary: bool,
    child: Box<dyn Fn() -> AnyView>,
    /// Property update applied to the retained node under dependency tracking.
    binding: Option<Box<dyn Fn(AnyView, bool) -> AnyView>>,
    invalidation: DynamicInvalidation,
    reconcile_on_refresh: bool,
    current: RefCell<Option<AnyView>>,
    subscriber: DynamicSubscriber,
    configurators: RefCell<Vec<(&'static str, DynamicConfigurator)>>,
    key_handler: RefCell<Option<DynamicKeyHandler>>,
}

/// Dependency policy used by one dynamic boundary.
enum DynamicInvalidation {
    /// Rebuilds when any signal read by the child factory changes.
    Child,
    /// Rebuilds without reconciliation when a tracked key changes value.
    Key(Box<dyn Fn() -> bool>),
}

/// Thread-safe reactive subscriber that wakes the terminal app when invalidated.
#[derive(Clone)]
struct DynamicSubscriber {
    inner: Arc<DynamicSubscriberInner>,
}

/// Mutable dependency state behind a dynamic subscriber.
struct DynamicSubscriberInner {
    state: RwLock<DynamicSubscriberState>,
}

/// Latest invalidation state and the reactive sources observed by a boundary.
struct DynamicSubscriberState {
    node: ReactiveNodeState,
    sources: Vec<AnySource>,
}

impl DynamicSubscriber {
    /// Creates a clean subscriber for a boundary with no retained child.
    ///
    /// # Returns
    ///
    /// A [`DynamicSubscriber`] ready to collect dependencies during the
    /// boundary's initial child construction.
    fn new() -> Self {
        Self {
            inner: Arc::new(DynamicSubscriberInner {
                state: RwLock::new(DynamicSubscriberState {
                    node: ReactiveNodeState::Clean,
                    sources: Vec::new(),
                }),
            }),
        }
    }

    /// Returns whether this boundary needs to reevaluate its observed closure.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether a tracked dependency changed.
    fn update_if_necessary(&self) -> bool {
        self.to_any_subscriber()
            .with_observer(|| self.inner.update_if_necessary())
    }

    /// Replaces prior dependencies with those read by `evaluate`.
    ///
    /// # Arguments
    ///
    /// * `evaluate` — Closure whose reactive reads should be observed.
    ///
    /// # Returns
    ///
    /// A `T` value returned by `evaluate`.
    fn track<T>(&self, evaluate: impl FnOnce() -> T) -> T {
        let subscriber = self.to_any_subscriber();
        self.inner.clear_sources(&subscriber);
        subscriber.with_observer(evaluate)
    }

    /// Removes this subscriber from every source it currently observes.
    fn dispose(&self) {
        let subscriber = self.to_any_subscriber();
        self.inner.clear_sources(&subscriber);
    }
}

impl ToAnySubscriber for DynamicSubscriber {
    fn to_any_subscriber(&self) -> AnySubscriber {
        let inner: Arc<dyn Subscriber + Send + Sync> = self.inner.clone();
        AnySubscriber(
            Arc::as_ptr(&self.inner) as usize,
            Arc::downgrade(&inner) as Weak<dyn Subscriber + Send + Sync>,
        )
    }
}

impl ReactiveNode for DynamicSubscriberInner {
    fn mark_dirty(&self) {
        self.state
            .write()
            .expect("dynamic subscriber poisoned")
            .node = ReactiveNodeState::Dirty;
        request_redraw();
    }

    fn mark_check(&self) {
        let mut state = self.state.write().expect("dynamic subscriber poisoned");
        if state.node == ReactiveNodeState::Clean {
            state.node = ReactiveNodeState::Check;
        }
        drop(state);
        request_redraw();
    }

    fn mark_subscribers_check(&self) {}

    fn update_if_necessary(&self) -> bool {
        let mut state = self.state.write().expect("dynamic subscriber poisoned");
        match state.node {
            ReactiveNodeState::Clean => false,
            ReactiveNodeState::Dirty => {
                state.node = ReactiveNodeState::Clean;
                true
            }
            ReactiveNodeState::Check => {
                state.node = ReactiveNodeState::Clean;
                let sources = state.sources.clone();
                drop(state);
                sources
                    .into_iter()
                    .any(|source| source.update_if_necessary())
            }
        }
    }
}

impl Subscriber for DynamicSubscriberInner {
    fn add_source(&self, source: AnySource) {
        let mut state = self.state.write().expect("dynamic subscriber poisoned");
        if !state.sources.contains(&source) {
            state.sources.push(source);
        }
    }

    fn clear_sources(&self, subscriber: &AnySubscriber) {
        let sources = std::mem::take(
            &mut self
                .state
                .write()
                .expect("dynamic subscriber poisoned")
                .sources,
        );
        for source in sources {
            source.remove_subscriber(subscriber);
        }
    }
}

impl Drop for DynamicViewInner {
    fn drop(&mut self) {
        self.subscriber.dispose();
    }
}

impl DynamicView {
    #[cfg(feature = "clap")]
    pub(crate) fn stop_startup_traversal(mut self) -> Self {
        Rc::get_mut(&mut self.inner)
            .expect("startup boundary must be marked before sharing")
            .startup_boundary = true;
        self
    }

    /// Creates a dynamic view boundary from a child-producing closure.
    pub(crate) fn new(child: impl Fn() -> AnyView + 'static) -> Self {
        Self {
            inner: Rc::new(DynamicViewInner {
                #[cfg(feature = "clap")]
                startup_boundary: false,
                child: Box::new(child),
                binding: None,
                invalidation: DynamicInvalidation::Child,
                reconcile_on_refresh: true,
                current: RefCell::new(None),
                subscriber: DynamicSubscriber::new(),
                configurators: RefCell::new(Vec::new()),
                key_handler: RefCell::new(None),
            }),
        }
    }

    /// Creates a dynamic boundary with explicit invalidation behavior.
    ///
    /// # Arguments
    ///
    /// * `child` — Callback building a replacement child.
    /// * `key_changed` — Tracked callback deciding whether to replace an existing child.
    /// * `reconcile_on_refresh` — Whether replacement children retain compatible state.
    ///
    /// # Returns
    ///
    /// A [`DynamicView`] governed by the supplied invalidation callbacks.
    fn new_with_invalidation(
        child: impl Fn() -> AnyView + 'static,
        key_changed: impl Fn() -> bool + 'static,
        reconcile_on_refresh: bool,
    ) -> Self {
        Self {
            inner: Rc::new(DynamicViewInner {
                #[cfg(feature = "clap")]
                startup_boundary: false,
                child: Box::new(child),
                binding: None,
                invalidation: DynamicInvalidation::Key(Box::new(key_changed)),
                reconcile_on_refresh,
                current: RefCell::new(None),
                subscriber: DynamicSubscriber::new(),
                configurators: RefCell::new(Vec::new()),
                key_handler: RefCell::new(None),
            }),
        }
    }

    /// Installs a key handler after the current child receives each key.
    ///
    /// # Arguments
    ///
    /// * `handler` — Callback invoked when the materialized child passes a key.
    ///
    /// # Returns
    ///
    /// A [`DynamicView`] containing the requested key handler.
    pub(crate) fn on_key_event(
        self,
        handler: impl FnMut(KeyEvent) -> KeyControl + 'static,
    ) -> Self {
        *self.inner.key_handler.borrow_mut() = Some(Box::new(handler));
        self
    }

    /// Applies an id to every child produced by this dynamic boundary.
    ///
    /// # Arguments
    ///
    /// * `id` — Id selector assigned to each produced child.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn with_id(self, id: impl Into<String>) -> Self {
        let id = id.into();
        self.set_configurator(
            "with_id",
            Box::new(move |child| {
                if let Some(metadata) = child.style_metadata_mut() {
                    metadata.set_id(id.clone());
                }
            }),
        );
        self
    }

    /// Applies classes to every child produced by this dynamic boundary.
    ///
    /// # Arguments
    ///
    /// * `classes` — Whitespace-separated classes assigned to each child.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn with_classes(self, classes: impl Into<String>) -> Self {
        let classes = classes.into();
        self.set_configurator(
            "with_classes",
            Box::new(move |child| {
                if let Some(metadata) = child.style_metadata_mut() {
                    metadata.set_classes(classes.clone());
                }
            }),
        );
        self
    }

    /// Applies an inline style to every child produced by this dynamic boundary.
    ///
    /// # Arguments
    ///
    /// * `style` — Inline style assigned to each produced child.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn with_inline_style(self, style: crate::TuiStyle) -> Self {
        self.set_configurator(
            "with_inline_style",
            Box::new(move |child| {
                if let Some(metadata) = child.style_metadata_mut() {
                    metadata.set_inline_style(style.clone());
                }
            }),
        );
        self
    }

    /// Applies table-cell alignment to every child produced by this boundary.
    ///
    /// # Arguments
    ///
    /// * `alignment` — Alignment assigned when the child is a table cell.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn alignment(self, alignment: crate::CellAlignment) -> Self {
        self.set_configurator(
            "alignment",
            Box::new(move |child| {
                if let Some(cell) = child.downcast_mut::<crate::TableCellView>() {
                    cell.alignment = alignment;
                }
            }),
        );
        self
    }

    /// Applies a code-block language to every child produced by this boundary.
    ///
    /// # Arguments
    ///
    /// * `language` — Syntax language assigned when the child is a code block.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn language(self, language: impl Into<String>) -> Self {
        let language = language.into();
        self.set_configurator(
            "language",
            Box::new(move |child| {
                if let Some(code) = child.downcast_mut::<crate::CodeBlockView>() {
                    *code = code.clone().language(language.clone());
                }
            }),
        );
        self
    }

    /// Applies line-number visibility to every child produced by this boundary.
    ///
    /// # Arguments
    ///
    /// * `line_numbers` — Whether produced code blocks show line numbers.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn line_numbers(self, line_numbers: bool) -> Self {
        self.set_configurator(
            "line_numbers",
            Box::new(move |child| {
                if let Some(code) = child.downcast_mut::<crate::CodeBlockView>() {
                    *code = code.clone().line_numbers(line_numbers);
                }
            }),
        );
        self
    }

    /// Applies a button action to every child produced by this boundary.
    ///
    /// Return `()` to keep running, or [`AppControl::Exit`] to quit.
    /// Explicit [`AppControl::Continue`] returns are also accepted.
    ///
    /// # Arguments
    ///
    /// * `action` — Callback assigned when the child is a button.
    ///
    /// # Returns
    ///
    /// This [`DynamicView`] with the child configurator installed.
    #[doc(hidden)]
    pub fn on_press<R: Into<AppControl>>(self, action: impl Fn() -> R + 'static) -> Self {
        let action: crate::ButtonAction = Rc::new(move || action().into());
        self.set_configurator(
            "on_press",
            Box::new(move |child| {
                if let Some(button) = child.downcast_mut::<crate::ButtonView>() {
                    button.on_press = Some(Rc::clone(&action));
                }
            }),
        );
        self
    }

    /// Replaces a property configurator and applies it to an existing child.
    ///
    /// # Arguments
    ///
    /// * `key` — Stable property identity.
    /// * `configure` — Mutation retained for subsequent child refreshes.
    fn set_configurator(&self, key: &'static str, configure: DynamicConfigurator) {
        if let Some(child) = self.inner.current.borrow_mut().as_mut() {
            configure(child);
        }
        let mut configurators = self.inner.configurators.borrow_mut();
        if let Some(entry) = configurators.iter_mut().find(|entry| entry.0 == key) {
            entry.1 = configure;
        } else {
            configurators.push((key, configure));
        }
    }

    /// Refreshes the current child and reads it for the duration of `read`.
    pub(crate) fn with_view<R>(&self, read: impl FnOnce(&AnyView) -> R) -> R {
        self.refresh();

        let current = self.inner.current.borrow();
        read(current.as_ref().expect("dynamic view should be refreshed"))
    }

    /// Reads the retained child, refreshing bound properties and initializing it if needed.
    ///
    /// # Arguments
    ///
    /// * `read` — Callback receiving the retained child.
    ///
    /// # Returns
    ///
    /// An `R` value returned by `read`.
    fn with_current_view<R>(&self, read: impl FnOnce(&AnyView) -> R) -> R {
        if self.inner.current.borrow().is_none() || self.inner.binding.is_some() {
            self.refresh();
        }
        let current = self.inner.current.borrow();
        read(
            current
                .as_ref()
                .expect("dynamic view should be initialized"),
        )
    }

    /// Mutates the retained child after initializing it and refreshing bound properties.
    ///
    /// # Arguments
    ///
    /// * `write` — Callback receiving the retained mutable child.
    ///
    /// # Returns
    ///
    /// An `R` value returned by `write`.
    fn with_current_view_mut<R>(&self, write: impl FnOnce(&mut AnyView) -> R) -> R {
        if self.inner.current.borrow().is_none() || self.inner.binding.is_some() {
            self.refresh();
        }
        let mut current = self.inner.current.borrow_mut();
        write(
            current
                .as_mut()
                .expect("dynamic view should be initialized"),
        )
    }

    /// Rebuilds an invalidated child and optionally reconciles compatible state.
    fn refresh(&self) {
        if self.inner.current.borrow().is_some() && !self.inner.subscriber.update_if_necessary() {
            return;
        }

        if let Some(binding) = &self.inner.binding {
            let previous = self.inner.current.borrow_mut().take();
            let initial = previous.is_none();
            let mut next = self.inner.subscriber.track(|| {
                let child = previous.unwrap_or_else(|| (self.inner.child)());
                binding(child, initial)
            });
            for (_, configure) in self.inner.configurators.borrow().iter() {
                configure(&mut next);
            }
            *self.inner.current.borrow_mut() = Some(next);
            return;
        }

        let mut next = match &self.inner.invalidation {
            DynamicInvalidation::Child => self.inner.subscriber.track(|| (self.inner.child)()),
            DynamicInvalidation::Key(key_changed) => {
                let should_refresh = self.inner.subscriber.track(key_changed);
                if self.inner.current.borrow().is_some() && !should_refresh {
                    return;
                }
                untrack(|| (self.inner.child)())
            }
        };
        for (_, configure) in self.inner.configurators.borrow().iter() {
            configure(&mut next);
        }
        let mut current = self.inner.current.borrow_mut();

        if self.inner.reconcile_on_refresh
            && let Some(previous) = current.as_ref()
        {
            next.reconcile_from(previous);
        }

        *current = Some(next);
    }
}

impl View for DynamicView {
    crate::view::core::events::impl_builtin_event_dispatch!();

    fn render(&self, ctx: &mut RenderCtx<'_, '_>) -> Result<()> {
        if ctx.layout_phase() == LayoutPhase::Paint {
            self.with_current_view(|child| child.render(ctx))
        } else {
            self.with_view(|child| child.render(ctx))
        }
    }

    fn measure(
        &self,
        known_dimensions: LayoutSize<Option<f32>>,
        available_space: LayoutSize<AvailableSpace>,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        if ctx.layout_phase() == LayoutPhase::Inactive {
            self.with_view(|child| child.measure(known_dimensions, available_space, ctx))
        } else {
            self.with_current_view(|child| child.measure(known_dimensions, available_space, ctx))
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    #[cfg(feature = "clap")]
    fn __visit_startup(&self, visitor: &mut dyn FnMut(&AnyView)) {
        if !self.inner.startup_boundary {
            self.with_current_view(|child| visitor(child));
        }
    }

    fn __visit_layout_children(
        &self,
        ctx: &mut RenderCtx<'_, '_>,
        visitor: &mut dyn FnMut(&AnyView, &mut RenderCtx<'_, '_>),
    ) {
        if ctx.layout_phase() == LayoutPhase::Build {
            self.refresh();
        }
        self.with_current_view(|child| visitor(child, ctx));
    }

    fn __is_layout_transparent(&self) -> bool {
        true
    }

    fn reconcile(&mut self, previous: &dyn View) {
        if let Some(previous) = previous.as_any().downcast_ref::<Self>() {
            self.inner = previous.inner.clone();
        }
    }

    fn can_reconcile_from(&self, previous: &dyn View) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|previous| Rc::ptr_eq(&self.inner, &previous.inner))
    }

    fn __dispatch_event(&mut self, event: &Event) -> Result<AppControl> {
        self.with_current_view_mut(|child| child.__dispatch_event(event))
    }

    fn __dispatch_key_event(&mut self, key: KeyEvent) -> Result<KeyControl> {
        let control = self.with_current_view_mut(|child| child.__dispatch_key_event(key))?;
        if control != KeyControl::Pass {
            return Ok(control);
        }

        Ok(self
            .inner
            .key_handler
            .borrow_mut()
            .as_mut()
            .map_or(KeyControl::Pass, |handler| handler(key)))
    }

    fn __flush_pending_input(&mut self) -> Option<AppControl> {
        self.with_current_view_mut(AnyView::__flush_pending_input)
    }

    fn __focusable_count(&self) -> usize {
        self.with_current_view(AnyView::__focusable_count)
    }

    fn __focused_index_inner(&self, index: &mut usize) -> Option<usize> {
        self.with_current_view(|child| child.__focused_index_inner(index))
    }

    fn __set_focus_by_index_inner(&mut self, target: usize, index: &mut usize) {
        self.with_current_view_mut(|child| child.__set_focus_by_index_inner(target, index));
    }

    fn __focusable_index_at_position_inner(
        &self,
        column: u16,
        row: u16,
        index: &mut usize,
    ) -> Option<(usize, u64)> {
        self.with_current_view(|child| {
            child.__focusable_index_at_position_inner(column, row, index)
        })
    }

    fn __focused_control_span(&self, ctx: &mut RenderCtx<'_, '_>) -> Option<(u32, u32)> {
        self.with_current_view(|child| child.__focused_button_span(ctx))
    }

    fn __activate_focused_button(&self) -> Result<Option<AppControl>> {
        self.with_current_view(AnyView::__activate_focused_button)
    }

    fn __handle_focused_input_key(&mut self, key: KeyEvent) -> Option<KeyControl> {
        self.with_current_view_mut(|child| child.__handle_focused_input_key(key))
    }

    fn __focused_control(&self) -> Option<FocusedControl> {
        self.with_current_view(AnyView::__focused_control)
    }

    fn __handle_form_key(&mut self, key: KeyEvent) -> Option<KeyControl> {
        self.with_current_view_mut(|child| child.__handle_form_key(key))
    }

    fn __scroll_first_overflowing(&mut self, delta: crate::Axes<i16>) -> bool {
        self.with_current_view_mut(|child| child.__scroll_first_overflowing(delta))
    }

    fn __scroll_first_overflowing_to_top(&mut self) -> bool {
        self.with_current_view_mut(AnyView::__scroll_first_overflowing_to_top)
    }

    fn __scroll_first_overflowing_to_bottom(&mut self) -> bool {
        self.with_current_view_mut(AnyView::__scroll_first_overflowing_to_bottom)
    }

    fn __has_overflowing_scroll_target(&self) -> bool {
        self.with_current_view(AnyView::__has_overflowing_scroll_target)
    }

    fn __scroll_overflowing_at_position(
        &mut self,
        column: u16,
        row: u16,
        delta: crate::Axes<i16>,
    ) -> bool {
        self.with_current_view_mut(|child| {
            child.__scroll_overflowing_at_position(column, row, delta)
        })
    }

    fn __scroll_target_at_position(
        &self,
        column: u16,
        row: u16,
        delta: crate::Axes<i16>,
    ) -> Option<u64> {
        self.with_current_view(|child| child.__scroll_target_at_position(column, row, delta))
    }

    fn __scroll_target_by_paint_order(&mut self, order: u64, delta: crate::Axes<i16>) -> bool {
        self.with_current_view_mut(|child| child.__scroll_target_by_paint_order(order, delta))
    }

    fn __set_scroll_to_top_key_pending(&self, pending: bool) -> bool {
        self.with_current_view(|child| child.__set_scroll_to_top_key_pending(pending))
    }

    fn __take_scroll_to_top_key_pending(&self) -> bool {
        self.with_current_view(AnyView::__take_scroll_to_top_key_pending)
    }

    fn __focused_link_target(&self) -> Option<crate::LinkTarget> {
        self.with_current_view(AnyView::__focused_link_target)
    }

    fn __request_scroll_to_id(&mut self, id: &str) -> bool {
        self.with_current_view_mut(|child| child.__request_scroll_to_id(id))
    }

    fn __has_scroll_to_anchor_request(&self) -> bool {
        self.with_current_view(AnyView::__has_scroll_to_anchor_request)
    }

    fn __navigate_markdown_history(&mut self, back: bool) -> bool {
        self.with_current_view_mut(|child| child.__navigate_markdown_history(back))
    }

    fn __clear_hit_areas(&self) {
        self.with_current_view(AnyView::__clear_hit_areas);
    }
}

impl PartialEq for DynamicView {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl fmt::Debug for DynamicView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DynamicView")
            .finish_non_exhaustive()
    }
}

/// Retains a once-produced child behind a cloneable structural boundary.
///
/// # Arguments
///
/// * `view` — Already constructed child.
///
/// # Returns
///
/// A [`DynamicView`] sharing the retained child.
pub(crate) fn retained(view: AnyView) -> DynamicView {
    let boundary = DynamicView::new(|| unreachable!("retained child was removed"));
    *boundary.inner.current.borrow_mut() = Some(view);
    boundary
}

/// Binds properties to a retained concrete node.
///
/// # Arguments
///
/// * `view` — Node constructed once with its callbacks and children.
/// * `update` — Fluent setters receiving the retained node and whether this is its initial value.
///
/// # Returns
///
/// A [`DynamicView`] retaining the same node between property updates.
#[doc(hidden)]
pub fn __bind<V: View>(view: V, update: impl Fn(V, bool) -> V + 'static) -> DynamicView {
    let initial = RefCell::new(Some(view));
    DynamicView {
        inner: Rc::new(DynamicViewInner {
            #[cfg(feature = "clap")]
            startup_boundary: false,
            child: Box::new(move || {
                initial
                    .borrow_mut()
                    .take()
                    .expect("binding initialized twice")
                    .into_view()
            }),
            binding: Some(Box::new(move |view, initial| {
                update(view.into_typed::<V>(), initial).into_view()
            })),
            invalidation: DynamicInvalidation::Child,
            reconcile_on_refresh: false,
            current: RefCell::new(None),
            subscriber: DynamicSubscriber::new(),
            configurators: RefCell::new(Vec::new()),
            key_handler: RefCell::new(None),
        }),
    }
}

/// Creates a reactive dynamic child boundary.
///
/// # Arguments
///
/// * `child` — Closure that rebuilds after one of its tracked dependencies changes.
///
/// # Returns
///
/// A [`DynamicView`] retaining compatible child state between reactive refreshes.
pub fn dynamic<V>(child: impl Fn() -> V + 'static) -> DynamicView
where
    V: IntoView,
{
    DynamicView::new(move || child().into_view())
}

/// Creates a reactive child that rebuilds only when its key changes.
///
/// The current child remains mounted while consecutive keys compare equal.
/// A different key replaces the retained child and resets its local view state.
///
/// # Arguments
///
/// * `key` — Callback returning the current invalidation key.
/// * `child` — Callback building the child for a new key.
///
/// # Returns
///
/// A [`DynamicView`] that retains its child across equal keys.
pub fn keyed<K, V>(key: impl Fn() -> K + 'static, child: impl Fn() -> V + 'static) -> DynamicView
where
    K: PartialEq + 'static,
    V: IntoView,
{
    let current_key = RefCell::new(None::<K>);
    DynamicView::new_with_invalidation(
        move || child().into_view(),
        move || {
            let next_key = key();
            let mut current_key = current_key.borrow_mut();
            if current_key.as_ref() == Some(&next_key) {
                false
            } else {
                *current_key = Some(next_key);
                true
            }
        },
        false,
    )
}

#[cfg(test)]
/// Tests for reactive redraw wakeups from dynamic boundaries.
mod tests {
    use std::time::Duration;

    use leptos::prelude::{Get, Owner, RwSignal, Set};
    use tokio::time::timeout;

    use crate::{
        app::{redraw_test_lock, subscribe_redraws},
        text,
    };

    use super::dynamic;

    /// Verifies changing a tracked signal wakes the terminal app loop.
    ///
    /// # Example Under Test
    ///
    /// ```text
    /// dynamic(move || text(label.get()))
    /// label.set("Saved")
    /// ```
    ///
    /// # Assertions
    ///
    /// - The initial child evaluation subscribes to the signal.
    /// - Updating the signal delivers a redraw request before timeout.
    #[tokio::test(flavor = "current_thread")]
    async fn tracked_signal_change_requests_redraw() {
        let _redraw_guard = redraw_test_lock().await;
        let owner = Owner::new();
        let (label, view) = owner.with(|| {
            let label = RwSignal::new(String::from("Idle"));
            let view = dynamic(move || text(label.get()));
            view.with_view(|_| ());
            (label, view)
        });
        let mut redraws = subscribe_redraws();

        label.set(String::from("Saved"));

        timeout(Duration::from_secs(1), redraws.changed())
            .await
            .expect("signal invalidation should request a redraw")
            .expect("redraw sender should stay available");
        drop(view);
    }
    /// Verifies generated bindings wake redraws and unsubscribe when dropped.
    ///
    /// # Example Under Test
    ///
    /// ```text
    /// view! { <Input value=value /> }
    /// value.set("updated"), drop(view), value.set("disposed")
    /// ```
    ///
    /// # Assertions
    ///
    /// - A live binding receives invalidation through the application redraw channel.
    /// - Dropping its last boundary removes its signal subscriptions.
    /// - Later writes do not invalidate the disposed subscriber.
    ///
    /// # Why
    ///
    /// Inspect the subscriber directly because unrelated tests also publish to
    /// the application-wide redraw channel.
    #[tokio::test(flavor = "current_thread")]
    async fn generated_binding_redraw_and_disposal() {
        let _redraw_guard = redraw_test_lock().await;
        let owner = Owner::new();
        let (value, view) = owner.with(|| {
            let value = RwSignal::new(String::from("initial"));
            let view = crate::view! { <Input value=value /> };
            view.with_view(|_| ());
            (value, view)
        });
        let mut redraws = subscribe_redraws();
        value.set(String::from("updated"));
        timeout(Duration::from_secs(1), redraws.changed())
            .await
            .expect("binding should wake the application")
            .expect("redraw channel remains open");
        view.with_view(|_| ());
        let subscriber = view.inner.subscriber.clone();
        assert!(!subscriber.update_if_necessary());
        drop(view);
        assert!(
            subscriber
                .inner
                .state
                .read()
                .expect("dynamic subscriber poisoned")
                .sources
                .is_empty()
        );
        value.set(String::from("disposed"));
        assert!(!subscriber.update_if_necessary());
    }
}
