//! Accessibility support, provided by [AccessKit][accesskit].
//!
//! There are user-facing guide-level docs [here](crate::_accessibility).
//!
//! ## Architecture
//!
//! ```text
//!                              ┌────────────────────────────────┐   ┌─────────────────────┐
//!                           ┌─▶│ AccessKit Adapter (MacOS)      │◀─▶│ MacOS System APIs   │
//!                           │  └────────────────────────────────┘   └─────────────────────┘
//!                           │
//! ┌──────┐   ┌───────────┐  │  ┌────────────────────────────────┐   ┌─────────────────────┐
//! │ GPUI │◀─▶│ AccessKit │◀─┼─▶│ AccessKit Adapter (Windows)    │◀─▶│ Windows System APIs │
//! └──────┘   └───────────┘  │  └────────────────────────────────┘   └─────────────────────┘
//!                           │
//!                           │  ┌────────────────────────────────┐   ┌─────────────────────┐
//!                           └─▶│ AccessKit Adapter (Linux)      │◀─▶│ dbus                │
//!                              └────────────────────────────────┘   └─────────────────────┘
//! ```
//!
//! In order for GPUI apps to be usable for people using assistive technology,
//! we must do a few things:
//! - Inform the system when the UI changes meaningfully. This includes:
//!   - Reporting new/removed/changed UI elements
//!   - *Not* reporting irrelevant UI changes, e.g. an invisible `div()` being
//!     added.
//!   - Reporting the appearance and capabilities of each UI element. For example:
//!     - What does this piece of text say?
//!     - How far along is this progress bar?
//!     - Can this node be focused?
//!     - Can this node have a value directly assigned? (e.g. a slider)
//! - Allowing the system to interact with the UI by dispatching actions to
//!   nodes. Note that AccessKit has its own [`Action`] type, which is not the
//!   [`crate::Action`] trait.
//! - Activate and deactivate accessibility features when requested by the
//!   system.
//!
//! Activating and deactivating at the right time is trivial, so I won't go into
//! detail here. The other two are almost orthogonal in implementation.
//!
//! The state for both lives in the [`A11y`] struct in this module.
//!
//! ### Reporting UI changes
//!
//! Every frame, we build a [`TreeUpdate`] and send it to the platform-specific
//! adapter. A [`TreeUpdate`] is a representation of a subset of the UI tree.
//! When the adapter receives the update, it diffs it against the previous
//! update, and calls platform-specific APIs to inform screen readers about the
//! changes. Nodes may have been created, destroyed, or updated.
//!
//! Each node has an ID, and this ID *should* be stable across frames. If a
//! node's ID changes, then, from AccessKit's point of view, it is a different
//! node.
//!
//! We derive the node ID from the [`GlobalElementId`] in
//! [`GlobalElementId::accesskit_node_id`]. Nodes without [`GlobalElementId`]s
//! cannot produce an AccessKit [`NodeId`], and so are not included in the
//! accessibility tree. We try to warn when using accessibility APIs on
//! [`div()`] without setting an ID.
//!
//! This all happens in [`Drawable::prepaint`]. The [`A11y`] struct maintains a
//! stack of nodes during prepainting, which we can use to calculate the
//! [`NodeId`]s, and record parent-child relationships. Once all [`Element`]s in
//! a frame have been prepainted, we send the resulting [`TreeUpdate`] object to
//! the adapter and the screen reader can announce the changes.
//!
//! #### Synthetic children
//!
//! Additionally, some nodes can register "synthetic children" using
//! [`Element::a11y_synthetic_children`]. Normally, one accesskit node is pushed
//! for every [`Element`] with a role and id. However, sometimes a single
//! element may want to produce many accesskit nodes. These extra nodes are
//! referred to as "synthetic children" of the element providing a non-default
//! [`Element::a11y_synthetic_children`] implementation.
//!
//! The user is provided a builder-style API using [`A11ySubtreeBuilder`], which
//! allows them to create push nodes that are children of the current node, as
//! well as modify the current node itself.
//!
//! GPUI calls this callback *after* prepainting (and just before popping the
//! corresponding element), since this step may need prepaint information to be
//! available. In the future, we may want to add prepaint information more
//! generally to [`Element::write_a11y_info`], but for now that's not necessary.
//!
//! ### Responding to actions
//!
//! On adapter creation, we provide a callback to the adapter, which can be used
//! to dispatch actions. This callback forwards to [`A11y::action_listeners`], a
//! mapping from [`NodeId`]s to action handlers (basically just `Box<dyn
//! Fn()>`).
//!
//! This is populated in:
//! - [`Window::on_a11y_action`], which is called by:
//! - [`Interactivity::paint`], which is called by:
//! - [`StatefulInteractiveElement::on_a11y_action`], which is a public-facing API
//!
//! These are cleared at the start of a frame, and re-populated during painting.
//!
//! [`NodeId`]: accesskit::NodeId

use crate::*;

pub(crate) mod debug;

use crate::{App, Bounds, FocusId, Pixels, SharedString, Window};
use accesskit::{Action, NodeId, TreeUpdate};
use collections::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use std::hash::{Hash, Hasher};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// The fixed AccessKit node ID used for the root of every window's a11y tree.
pub(crate) const ROOT_NODE_ID: NodeId = NodeId(0);

/// A listener for an accessibility action on a specific node.
pub(crate) type A11yActionListener =
    Box<dyn FnMut(Option<&accesskit::ActionData>, &mut Window, &mut App) + 'static>;

/// Per-window accessibility state.
///
/// Manages the AccessKit tree that is built each frame and the mappings
/// needed to dispatch incoming action requests back to the right elements.
pub(crate) struct A11y {
    /// Whether accessibility has been [forcibly disabled] for this window.
    ///
    /// [forcibly disabled]: crate::Application::new_inaccessible
    force_disabled: bool,
    /// Whether a11y features have been requested by the system.
    ///
    /// Updated by AccessKit using callbacks provided to the adapter. Can change
    /// halfway through a frame.
    active_flag: Arc<AtomicBool>,
    /// Whether a11y features are active for *this specific frame*.
    ///
    /// At the start of each frame, we load [`Self::active_flag`] (using
    /// [`Self::sync_active_flag`]) and use this to determine whether we
    /// should construct a [`TreeUpdate`] for this frame. It's important that
    /// this value is stable within a frame, because the builder API exposed by
    /// this type maintains a stack of nodes and each must be pushed and popped
    /// exactly once.
    ///
    /// At the end of the frame, we re-call [`Self::sync_active_flag`] to
    /// determine whether we should actually send the finished [`TreeUpdate`].
    active_this_frame: bool,
    pub(crate) nodes: A11yNodeBuilder,
    pub(crate) focus_ids: FxHashMap<NodeId, FocusId>,
    pub(crate) node_bounds: FxHashMap<NodeId, Bounds<Pixels>>,
    pub(crate) action_listeners: FxHashMap<NodeId, Vec<(Action, A11yActionListener)>>,
    /// The window's title, used to label the root node so assistive
    /// technology can tell windows apart.
    window_title: Option<SharedString>,
    /// The focus id we most recently reported as having no accessibility node,
    /// used to log at most once per focus change rather than every frame.
    last_focus_without_node: Option<FocusId>,
    /// Retains the last tree update (and, in debug builds, per-node provenance)
    /// so it can be dumped via [`crate::Window::debug_a11y_tree_json`].
    debug: debug::A11yDebug,
    /// Maps a view's [`EntityId`] to its `Render` type name
    #[cfg(debug_assertions)]
    pub(crate) view_type_names: FxHashMap<EntityId, &'static str>,
}

impl A11y {
    pub(crate) fn new(
        active_flag: Arc<AtomicBool>,
        force_disabled: bool,
        window_title: Option<SharedString>,
    ) -> Self {
        Self {
            force_disabled,
            active_flag,
            active_this_frame: false,
            nodes: A11yNodeBuilder::new(),
            focus_ids: FxHashMap::default(),
            node_bounds: FxHashMap::default(),
            action_listeners: FxHashMap::default(),
            window_title,
            last_focus_without_node: None,
            debug: debug::A11yDebug::default(),
            #[cfg(debug_assertions)]
            view_type_names: FxHashMap::default(),
        }
    }

    /// Logs (once per focus change) that the focused element is not exposed to
    /// assistive technology because it has no accessibility node. When this
    /// happens, screen readers fall back to announcing the whole window instead
    /// of the focused element. The fix is to give the element both an
    /// `.id(...)` and a `.role(...)`.
    pub(crate) fn note_focus_without_node(&mut self, focus_id: FocusId, reason: &str) {
        if self.last_focus_without_node != Some(focus_id) {
            self.last_focus_without_node = Some(focus_id);
            log::info!(
                "a11y: focused element ({focus_id:?}) has no accessibility node \
                 ({reason}); assistive technology will announce the whole window \
                 instead. Give it both an `.id(...)` and a `.role(...)` to expose it."
            );
        }
    }

    pub(crate) fn set_window_title(&mut self, title: impl Into<SharedString>) {
        self.window_title = Some(title.into());
    }

    /// Ensures that [`Self::is_active`] returns up to date information.
    ///
    /// See the docs for [`Self::active_flag`] and [`Self::active_this_frame`]
    /// for more commentary.
    pub(crate) fn sync_active_flag(&mut self) {
        self.active_this_frame = self.is_enabled() && self.active_flag.load(Ordering::SeqCst);
    }

    pub(crate) fn is_enabled(&self) -> bool {
        !self.force_disabled
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active_this_frame
    }

    pub(crate) fn set_focusable(&mut self, node_id: NodeId, focus_id: FocusId) {
        self.focus_ids.insert(node_id, focus_id);
    }

    /// Report `node_id` as the currently-focused node, if it is present in the
    /// tree.
    ///
    /// Must only be called once per frame.
    pub(crate) fn set_focus(&mut self, node_id: NodeId) {
        // A focused node must have been registered as focusable this frame.
        if !self.focus_ids.contains_key(&node_id) {
            if cfg!(debug_assertions) {
                panic!("set_focus called for a node that was not registered with set_focusable");
            } else {
                log::warn!(
                    "a11y: set_focus called for a node that was not registered with \
                     set_focusable ({node_id:?})"
                );
            }
        }
        if self.nodes.has_node(node_id) {
            // The focused element is properly exposed; reset the dedup so a
            // later focus on a node-less element logs again.
            self.last_focus_without_node = None;
            self.nodes.set_focus(node_id);
        } else if let Some(field) = self.nodes.enclosing_text_field() {
            // Trek: a text field's node is on its frame, and the keyboard goes to the editor
            // inside it, which has none: the field has the focus. Without this a screen reader
            // says the window's title when a field gets the keyboard, and nothing as one types.
            self.last_focus_without_node = None;
            self.nodes.set_focus(field);
        } else {
            // The element registered a focus handle and an id, but never got a
            // node because it has no role.
            if let Some(focus_id) = self.focus_ids.get(&node_id).copied() {
                self.note_focus_without_node(focus_id, "it has an id but no role");
            }
        }
    }

    pub(crate) fn set_active_descendant(&mut self, node_id: NodeId) {
        // The active descendant must be a descendant of the focused container,
        // not the focused node itself.
        if self.nodes.node_is_focused(node_id) {
            if cfg!(debug_assertions) {
                panic!("set_active_descendant called on the focused node");
            } else {
                log::warn!("a11y: set_active_descendant called on the focused node ({node_id:?})");
            }
            return;
        }
        if !self.nodes.has_node(node_id) {
            return;
        }
        if self.nodes.focus_is_ancestor_of_current() {
            self.nodes.set_active_descendant(node_id);
        } else {
            self.nodes.beside_field = Some(node_id);
        }
    }

    /// Clear per-frame state and push the root node to start a new frame.
    pub(crate) fn begin_frame(&mut self) {
        self.focus_ids.clear();
        self.node_bounds.clear();
        self.action_listeners.clear();
        self.nodes.begin_frame(self.window_title.as_ref());
    }

    /// Trek: the window's own node is as large as the window (the frame just begun). On Wayland,
    /// where a window can't tell its place on the screen, this is all there is to go by.
    pub(crate) fn set_window_size(&mut self, size: crate::Size<crate::Pixels>, scale: f32) {
        if let Some(root) = self.nodes.current_node_mut() {
            root.set_bounds(accesskit::Rect {
                x0: 0.,
                y0: 0.,
                x1: (size.width.0 * scale) as f64,
                y1: (size.height.0 * scale) as f64,
            });
        }
    }

    /// Finalize the tree and produce a [`TreeUpdate`] for the platform adapter.
    pub(crate) fn end_frame(&mut self, frame: debug::FrameDebugInfo) -> TreeUpdate {
        let update = self.nodes.finalize();
        self.debug.capture(
            &update,
            self.nodes.focus,
            self.nodes.active_descendant,
            self.window_title.as_ref(),
            frame,
        );
        #[cfg(debug_assertions)]
        self.debug.capture_node_info(&self.nodes.node_info);
        update
    }

    pub(crate) fn debug_tree_json(&self) -> Option<String> {
        self.debug.to_json()
    }

    /// Trek: see `Window::activate_a11y`.
    pub(crate) fn activate(&self) {
        self.active_flag.store(true, Ordering::SeqCst);
    }

    /// Trek: see `Window::last_a11y_tree`.
    pub(crate) fn last_tree_update(&self) -> Option<TreeUpdate> {
        self.debug.last_tree_update()
    }
}

/// Builder API for synthetic children. See the docs for
/// [`Element::a11y_synthetic_children`].
pub struct A11ySubtreeBuilder<'a> {
    parent_id: NodeId,
    nodes: &'a mut A11yNodeBuilder,
    /// Provenance of the real element whose `a11y_synthetic_children` is
    /// running.
    #[cfg(debug_assertions)]
    creator: debug::NodeCreator,
}

impl<'a> A11ySubtreeBuilder<'a> {
    pub(crate) fn new(parent_id: NodeId, nodes: &'a mut A11yNodeBuilder) -> Self {
        Self {
            parent_id,
            nodes,
            #[cfg(debug_assertions)]
            creator: debug::NodeCreator::default(),
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn with_creator(mut self, creator: debug::NodeCreator) -> Self {
        self.creator = creator;
        self
    }

    /// Derive a [`NodeId`] for a synthetic child.
    ///
    /// The generated ID is based on the hash of `key`, as well as the parent's
    /// ID. This means that `key`s must be unique within the same
    /// [`Element::a11y_synthetic_children`] call, but may be duplicated across
    /// different calls.
    pub fn synthetic_node_id(&self, key: impl Hash) -> NodeId {
        let mut hasher = std::hash::DefaultHasher::default();
        self.parent_id.0.hash(&mut hasher);
        key.hash(&mut hasher);
        NodeId(hasher.finish())
    }

    /// Append a synthetic leaf node as a child of this element's node.
    ///
    /// Returns `false` if a node with this id is already present in the tree,
    /// in which case the node is discarded.
    pub fn push_child(&mut self, id: NodeId, node: accesskit::Node) -> bool {
        let pushed = self.nodes.push_leaf(id, node);
        #[cfg(debug_assertions)]
        if pushed {
            self.nodes.record_node_info(
                id,
                debug::NodeDebugInfo {
                    synthetic: true,
                    view: self.creator.view,
                    element_id: self.creator.element_id.clone(),
                    source_location: self.creator.source_location,
                },
            );
        }
        pushed
    }

    /// A mutable reference to the parent node.
    pub fn parent_node(&mut self) -> &mut accesskit::Node {
        self.nodes
            .current_node_mut()
            .expect("A11ySubtreeBuilder exists only while its element's node is on the stack")
    }
}

pub(crate) struct A11yNodeBuilder {
    ids_stack: SmallVec<[NodeId; 16]>,
    nodes_stack: SmallVec<[accesskit::Node; 16]>,
    /// Trek: for each node on the stack, whether anything in it so far gives it words to read
    /// (a label of its own, a run of text, a named child). A node that only has a tooltip takes
    /// the tooltip for its name when it has none of these (`pop`).
    named_stack: SmallVec<[bool; 16]>,
    /// Trek: where each finished node is in `all_nodes`, and which have words to be read by, for
    /// a labelled group to name the one control in it that has none (`pop`).
    index_of: FxHashMap<NodeId, usize>,
    named_ids: FxHashSet<NodeId>,
    /// This is the exact type required by accesskit, so we can't just make it a
    /// `HashMap<NodeId, Node>` to remove the need for `seen_ids`
    all_nodes: Vec<(NodeId, accesskit::Node)>,
    seen_ids: FxHashSet<NodeId>,
    /// The node that GPUI considers focused. Note that this may be different to
    /// what is reported to accesskit - see [`Self::active_descendant`]
    focus: Option<NodeId>,
    /// If a node calls `.aria_active_descendant()`, AND an ancestor is focused,
    /// override it as the focused node. This supports the "active descendant"
    /// pattern, which allows a focused container to act as if a descendant is
    /// focused.
    active_descendant: Option<NodeId>,
    /// Trek: the row that asked for the same with no focused ancestor: of a list walked with the
    /// arrow keys while a text field keeps the keyboard (a palette, what's offered as one types).
    /// It counts if a text field turns out to have the focus (`finalize`), which may only be known
    /// once the whole frame is built. Without this the arrows are silent there, as the field that
    /// has the focus doesn't change.
    beside_field: Option<NodeId>,
    #[cfg(debug_assertions)]
    node_info: FxHashMap<NodeId, debug::NodeDebugInfo>,
}

impl A11yNodeBuilder {
    fn new() -> Self {
        Self {
            ids_stack: SmallVec::new(),
            nodes_stack: SmallVec::new(),
            named_stack: SmallVec::new(),
            index_of: FxHashMap::default(),
            named_ids: FxHashSet::default(),
            all_nodes: Vec::new(),
            seen_ids: FxHashSet::default(),
            focus: None,
            active_descendant: None,
            beside_field: None,
            #[cfg(debug_assertions)]
            node_info: FxHashMap::default(),
        }
    }

    /// Records provenance for a node already pushed this frame. Debug builds only.
    #[cfg(debug_assertions)]
    pub(crate) fn record_node_info(&mut self, id: NodeId, info: debug::NodeDebugInfo) {
        self.node_info.insert(id, info);
    }

    #[must_use]
    fn can_push(&mut self, id: NodeId) -> bool {
        debug_assert!(!self.ids_stack.is_empty(), "node pushed before push_root");

        if !self.seen_ids.insert(id) {
            // Trek: logged, not a debug panic. Roles are inferred for every clickable element
            // (`Interactivity::inferred_role`), so a debug build would otherwise stop on the
            // first two siblings that share an id, which GPUI itself tolerates.
            log::debug!("a11y: duplicate node id {id:?}; the second node is left out of the tree");
            return false;
        }

        true
    }

    /// Push a new node onto the stack. It becomes a child of the current
    /// top-of-stack node.
    ///
    /// Returns `true` if the node was successfully pushed.
    pub(crate) fn push(&mut self, id: NodeId, node: accesskit::Node) -> bool {
        if !self.can_push(id) {
            return false;
        }

        if let Some(parent) = self.nodes_stack.last_mut() {
            parent.push_child(id);
        }
        self.named_stack.push(gives_words(&node));
        self.ids_stack.push(id);
        self.nodes_stack.push(node);
        true
    }

    /// Trek: an id for a node whose element has none (a run of text): the id of the node it sits
    /// in and how many children that node has so far. It holds from frame to frame while what's
    /// around it does.
    pub(crate) fn anonymous_id(&self) -> NodeId {
        let mut hasher = std::hash::DefaultHasher::default();
        "trek-anonymous-a11y-node".hash(&mut hasher);
        self.ids_stack.last().map(|id| id.0).hash(&mut hasher);
        self.nodes_stack
            .last()
            .map_or(0, |parent| parent.children().len())
            .hash(&mut hasher);
        NodeId(hasher.finish())
    }

    /// Add a leaf node as a child of the current top-of-stack node, without
    /// pushing it onto the stack. Semantically equivalent to a [`Self::push`]
    /// followed by a [`Self::pop`].
    ///
    /// Returns `true` if the node was successfully pushed.
    pub(crate) fn push_leaf(&mut self, id: NodeId, node: accesskit::Node) -> bool {
        if !self.can_push(id) {
            return false;
        }

        if let Some(parent) = self.nodes_stack.last_mut() {
            parent.push_child(id);
        }
        if gives_words(&node) {
            if let Some(named) = self.named_stack.last_mut() {
                *named = true;
            }
            self.named_ids.insert(id);
        }
        self.index_of.insert(id, self.all_nodes.len());
        self.all_nodes.push((id, node));
        true
    }

    /// Trek: the innermost text field being built, if the element now prepainting is in one.
    fn enclosing_text_field(&self) -> Option<NodeId> {
        let field =
            |(id, node): (&NodeId, &accesskit::Node)| is_text_field(node.role()).then_some(*id);
        (self.ids_stack.iter().zip(&self.nodes_stack))
            .rev()
            .find_map(field)
    }

    pub(crate) fn current_node_mut(&mut self) -> Option<&mut accesskit::Node> {
        self.nodes_stack.last_mut()
    }

    /// Pop the current node off the stack and finalize it into the all_nodes
    /// list.
    pub(crate) fn pop(&mut self) {
        debug_assert!(self.ids_stack.len() > 1, "pop would remove the root node");

        if let (Some(id), Some(mut node)) = (self.ids_stack.pop(), self.nodes_stack.pop()) {
            let mut named = self.named_stack.pop().unwrap_or(false);
            // Trek: a control whose only words are in its tooltip (an icon button) is named by
            // it; one that has words of its own keeps the tooltip as its help.
            if let Some(tooltip) = node.tooltip().map(str::to_owned) {
                if !named && node.label().is_none() {
                    node.set_label(tooltip);
                    named = true;
                } else if node.description().is_none() && node.label() != Some(tooltip.as_str()) {
                    node.set_description(tooltip);
                }
            }
            // Trek: words a live region holds as its value are its name too. macOS announces a
            // region's value, Windows and Linux its name: with the value alone, NVDA, Narrator
            // and Orca said nothing. A status keeps its name when it's no longer announced.
            let spoken = node.role() == accesskit::Role::Status
                || node.live().is_some_and(|live| live != accesskit::Live::Off);
            if spoken && node.label().is_none() {
                if let Some(words) = node.value().map(str::to_owned) {
                    node.set_label(words);
                    named = true;
                }
            }
            // Trek: a dialog with no name of its own has its first words' (its title, or what it
            // asks), so it's heard as it opens and takes the focus.
            if is_dialog(node.role()) && node.label().is_none() {
                if let Some(words) = self.first_words(&node) {
                    node.set_label(words);
                    named = true;
                }
            }
            // Trek: a labelled group (a settings row: its title, then a switch) names the one
            // control in it that has no words of its own.
            if node.role() == accesskit::Role::Group {
                if let Some(label) = node.label().map(str::to_owned) {
                    self.name_lone_control(&node, &label);
                }
            }
            if named {
                if let Some(parent) = self.named_stack.last_mut() {
                    *parent = true;
                }
                self.named_ids.insert(id);
            }
            self.index_of.insert(id, self.all_nodes.len());
            self.all_nodes.push((id, node));
        }
    }

    /// Trek: the first text in a node whose children are all built, in reading order.
    fn first_words(&self, node: &accesskit::Node) -> Option<String> {
        let mut stack: SmallVec<[NodeId; 16]> = node.children().iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            let Some(&ix) = self.index_of.get(&id) else {
                continue;
            };
            let node = &self.all_nodes[ix].1;
            // The words in a button are its own.
            if is_control(node.role()) {
                continue;
            }
            if node.role() == accesskit::Role::Label {
                let words = node.label().or(node.value()).unwrap_or_default().trim();
                if !words.is_empty() {
                    return Some(words.to_owned());
                }
            }
            stack.extend(node.children().iter().rev().copied());
        }
        None
    }

    /// Trek: see `pop`. Only when there's exactly one such control: with two, which is which
    /// can't be told from the group's label.
    fn name_lone_control(&mut self, group: &accesskit::Node, label: &str) {
        let mut unnamed = None;
        let mut stack: SmallVec<[NodeId; 16]> = group.children().iter().copied().collect();
        while let Some(id) = stack.pop() {
            let Some(&ix) = self.index_of.get(&id) else {
                continue;
            };
            let node = &self.all_nodes[ix].1;
            if is_control(node.role()) {
                if !self.named_ids.contains(&id)
                    && node.label().is_none()
                    && node.placeholder().is_none()
                {
                    if unnamed.replace(ix).is_some() {
                        return;
                    }
                }
                continue;
            }
            stack.extend(node.children().iter().copied());
        }
        if let Some(ix) = unnamed {
            let (id, node) = &mut self.all_nodes[ix];
            node.set_label(label.to_string());
            self.named_ids.insert(*id);
        }
    }

    /// Push the root node to start a new frame.
    fn begin_frame(&mut self, window_title: Option<&SharedString>) {
        self.all_nodes.clear();
        self.ids_stack.clear();
        self.nodes_stack.clear();
        self.named_stack.clear();
        self.index_of.clear();
        self.named_ids.clear();
        self.seen_ids.clear();
        #[cfg(debug_assertions)]
        self.node_info.clear();
        let mut root_node = accesskit::Node::new(accesskit::Role::Window);
        if let Some(title) = window_title {
            root_node.set_label(title.to_string());
        }

        self.ids_stack.push(ROOT_NODE_ID);
        self.nodes_stack.push(root_node);
        self.named_stack.push(false);
        self.focus = None;
        self.active_descendant = None;
        self.beside_field = None;
    }

    /// Returns whether a node with the given ID has been pushed in this frame.
    pub(crate) fn has_node(&self, id: NodeId) -> bool {
        id == ROOT_NODE_ID || self.seen_ids.contains(&id)
    }

    /// Returns whether `id` is the node currently reported as focused.
    pub(crate) fn node_is_focused(&self, id: NodeId) -> bool {
        self.focus == Some(id)
    }

    pub(crate) fn focus_is_ancestor_of_current(&self) -> bool {
        let Some(focus) = self.focus else {
            return false;
        };

        // The current node is on top of the stack; everything below it is an
        // ancestor.
        let ancestor_count = self.ids_stack.len().saturating_sub(1);
        self.ids_stack[..ancestor_count].contains(&focus)
    }

    pub(crate) fn set_active_descendant(&mut self, id: NodeId) {
        if self
            .active_descendant
            .is_some_and(|existing| existing != id)
        {
            if cfg!(debug_assertions) {
                panic!("active descendant claimed by multiple nodes in one frame");
            } else {
                log::warn!(
                    "a11y: multiple nodes claimed the active descendant this frame; \
                     using last-wins ({id:?})"
                );
            }
        }
        self.active_descendant = Some(id);
    }

    pub(crate) fn set_focus(&mut self, id: NodeId) {
        // Trek: last wins in every build. Two elements can track the one focus handle (a
        // control and the row it sits in); now that roles are inferred, both have nodes.
        if self.focus.is_some_and(|focus| focus != id) {
            log::debug!(
                "a11y: set_focus called more than once in a single frame; using last-wins ({id:?})"
            );
        }
        self.focus = Some(id);
    }

    fn finalize(&mut self) -> TreeUpdate {
        // Stack should contain only the root node
        debug_assert_eq!(self.ids_stack.len(), 1);
        debug_assert_eq!(self.ids_stack[0], ROOT_NODE_ID);

        if self.ids_stack.len() != 1 {
            log::error!(
                "a11y: Stack imbalance at end of frame: expected 1 (root), got {}. \
                 Some elements may have pushed without popping.",
                self.ids_stack.len()
            );
        }

        // Pop remaining nodes (should just be the root).
        while !self.ids_stack.is_empty() {
            if let (Some(id), Some(node)) = (self.ids_stack.pop(), self.nodes_stack.pop()) {
                self.all_nodes.push((id, node));
            }
        }

        let in_field = self.focus.is_some_and(|focus| {
            (self.all_nodes.iter()).any(|(id, node)| *id == focus && is_text_field(node.role()))
        });
        let beside_field = self.beside_field.filter(|_| in_field);
        let focus = match self.active_descendant.or(beside_field) {
            Some(id) if self.has_node(id) => id,
            Some(id) => {
                if cfg!(debug_assertions) {
                    panic!("active_descendant set to {id:?}, which is not in the tree");
                } else {
                    log::warn!("active_descendant set to {id:?}, which is not in the tree");
                    self.focus.unwrap_or(ROOT_NODE_ID)
                }
            }

            _ => self.focus.unwrap_or(ROOT_NODE_ID),
        };

        let nodes = std::mem::take(&mut self.all_nodes);
        let update = TreeUpdate {
            nodes,
            tree: Some(accesskit::Tree::new(ROOT_NODE_ID)),
            tree_id: accesskit::TreeId::ROOT,
            focus,
        };

        Self::repair_tree_update(update)
    }

    /// Accesskit panics on invalid [`TreeUpdate`]s. This function defensively
    /// checks invariants that accesskit panics on, and tries to fix them.
    fn repair_tree_update(mut update: TreeUpdate) -> TreeUpdate {
        let node_ids: FxHashSet<NodeId> = update.nodes.iter().map(|(id, _)| *id).collect();

        // Focus must point to a node in the tree.
        if !node_ids.contains(&update.focus) {
            log::error!(
                "a11y: Focused node {:?} is not in the tree ({} nodes). \
                 Falling back to root. This is a bug in the a11y tree builder.",
                update.focus,
                update.nodes.len()
            );
            update.focus = ROOT_NODE_ID;
        }

        // Every child reference must point to a node in the update.
        for (id, node) in &mut update.nodes {
            let has_invalid_child = node
                .children()
                .iter()
                .any(|child_id| !node_ids.contains(child_id));
            if has_invalid_child {
                let children = node.children();
                let invalid_count = children
                    .iter()
                    .filter(|child_id| !node_ids.contains(child_id))
                    .count();
                log::error!(
                    "a11y: Node {:?} references {} children not present in the tree. \
                     Stripping invalid child references.",
                    id,
                    invalid_count
                );
                let valid: Vec<NodeId> = children
                    .iter()
                    .copied()
                    .filter(|child_id| node_ids.contains(child_id))
                    .collect();
                node.set_children(valid);
            }
        }

        update
    }
}

/// Trek: a role a person operates, which needs a name of its own.
fn is_control(role: accesskit::Role) -> bool {
    use accesskit::Role::*;
    matches!(
        role,
        Button
            | DefaultButton
            | CheckBox
            | Switch
            | RadioButton
            | Tab
            | Link
            | Slider
            | SpinButton
            | ComboBox
            | EditableComboBox
            | TextInput
            | MultilineTextInput
            | SearchInput
            | DisclosureTriangle
            | MenuItem
            | MenuItemCheckBox
            | MenuItemRadio
    )
}

/// Trek: a role that opens over the window and takes the focus.
fn is_dialog(role: accesskit::Role) -> bool {
    matches!(role, accesskit::Role::Dialog | accesskit::Role::AlertDialog)
}

/// Trek: a role a person types in.
fn is_text_field(role: accesskit::Role) -> bool {
    use accesskit::Role::*;
    matches!(
        role,
        TextInput
            | MultilineTextInput
            | SearchInput
            | DateInput
            | DateTimeInput
            | WeekInput
            | MonthInput
            | TimeInput
            | EmailInput
            | NumberInput
            | PasswordInput
            | PhoneNumberInput
            | UrlInput
            | EditableComboBox
            | SpinButton
    )
}

/// Trek: whether a node, by itself, gives its parent words to read: a label, or text.
fn gives_words(node: &accesskit::Node) -> bool {
    node.label().is_some_and(|l| !l.trim().is_empty())
        || (node.role() == accesskit::Role::Label
            && node.value().is_some_and(|v| !v.trim().is_empty()))
}

#[cfg(test)]
mod tests {
    // Import specific items rather than glob-importing `super`, which would pull
    // in gpui's own `test` attribute macro and shadow the standard one.
    use super::{A11y, A11yNodeBuilder, ROOT_NODE_ID};
    use crate::FocusId;
    use accesskit::{NodeId, Role};
    use std::sync::{Arc, atomic::AtomicBool};

    fn test_node() -> accesskit::Node {
        accesskit::Node::new(Role::GenericContainer)
    }

    fn new_builder() -> A11yNodeBuilder {
        let mut builder = A11yNodeBuilder::new();
        builder.begin_frame(None);
        builder
    }

    fn new_a11y() -> A11y {
        let mut a11y = A11y::new(Arc::new(AtomicBool::new(true)), false, None);
        a11y.begin_frame();
        a11y
    }

    #[test]
    fn accessibility_enabled_is_independent_of_activation() {
        for force_disabled in [false, true] {
            for active in [false, true] {
                let mut a11y = A11y::new(Arc::new(AtomicBool::new(active)), force_disabled, None);
                a11y.sync_active_flag();

                assert_eq!(a11y.is_enabled(), !force_disabled);
                assert_eq!(a11y.is_active(), !force_disabled && active);
            }
        }
    }

    #[test]
    fn active_descendant_honored_when_container_focused() {
        let mut builder = new_builder();
        let container = NodeId(1);
        let item = NodeId(2);

        assert!(builder.push(container, test_node()));
        builder.set_focus(container);
        assert!(builder.push(item, test_node()));

        // The item is on top of the stack; the focused container is its
        // ancestor, so the claim is honored.
        assert!(builder.focus_is_ancestor_of_current());
        builder.set_active_descendant(item);

        builder.pop(); // item
        builder.pop(); // container
        let update = builder.finalize();
        assert_eq!(update.focus, item);
    }

    #[test]
    fn active_descendant_honored_for_deep_descendant() {
        let mut builder = new_builder();
        let container = NodeId(1);
        let group = NodeId(2);
        let item = NodeId(3);

        assert!(builder.push(container, test_node()));
        builder.set_focus(container);
        assert!(builder.push(group, test_node()));
        assert!(builder.push(item, test_node()));

        // The item is a grandchild of the focused container; depth doesn't
        // matter, the focused ancestor is still on the stack.
        assert!(builder.focus_is_ancestor_of_current());
        builder.set_active_descendant(item);

        builder.pop(); // item
        builder.pop(); // group
        builder.pop(); // container
        let update = builder.finalize();
        assert_eq!(update.focus, item);
    }

    #[test]
    fn active_descendant_ignored_when_focus_in_other_subtree() {
        let mut builder = new_builder();
        let focused_container = NodeId(1);
        let focused_leaf = NodeId(2);
        let other_container = NodeId(3);
        let other_item = NodeId(4);

        // First subtree holds real focus.
        assert!(builder.push(focused_container, test_node()));
        assert!(builder.push(focused_leaf, test_node()));
        builder.set_focus(focused_leaf);
        builder.pop(); // focused_leaf
        builder.pop(); // focused_container

        // Second subtree: its item would claim the active descendant, but the
        // focus is not on any of its ancestors, so the gate rejects it.
        assert!(builder.push(other_container, test_node()));
        assert!(builder.push(other_item, test_node()));
        assert!(!builder.focus_is_ancestor_of_current());
        builder.pop(); // other_item
        builder.pop(); // other_container

        let update = builder.finalize();
        assert_eq!(update.focus, focused_leaf);
    }

    /// Trek: a list beside the text field that has the keyboard, drawn before it or after.
    #[test]
    fn active_descendant_honored_beside_a_focused_text_field() {
        for field_first in [true, false] {
            let mut a11y = new_a11y();
            let (field, list, row) = (NodeId(1), NodeId(2), NodeId(3));
            let type_in = |a11y: &mut A11y| {
                a11y.set_focusable(field, FocusId::default());
                assert!(a11y.nodes.push(field, accesskit::Node::new(Role::SearchInput)));
                a11y.set_focus(field);
                a11y.nodes.pop();
            };
            if field_first {
                type_in(&mut a11y);
            }
            assert!(a11y.nodes.push(list, test_node()));
            assert!(a11y.nodes.push(row, test_node()));
            a11y.set_active_descendant(row);
            a11y.nodes.pop();
            a11y.nodes.pop();
            if !field_first {
                type_in(&mut a11y);
            }
            assert_eq!(a11y.nodes.finalize().focus, row);
        }
    }

    #[test]
    fn active_descendant_ignored_when_nothing_focused() {
        let mut builder = new_builder();
        let container = NodeId(1);
        let item = NodeId(2);

        assert!(builder.push(container, test_node()));
        assert!(builder.push(item, test_node()));

        // Nothing is focused (focus defaults to the root window node), so the
        // gate rejects the claim.
        assert!(!builder.focus_is_ancestor_of_current());
        builder.pop();
        builder.pop();

        let update = builder.finalize();
        assert_eq!(update.focus, ROOT_NODE_ID);
    }

    #[test]
    fn regular_focus_used_when_no_active_descendant() {
        let mut builder = new_builder();
        let focused = NodeId(1);

        assert!(builder.push(focused, test_node()));
        builder.set_focus(focused);
        builder.pop();

        let update = builder.finalize();
        assert_eq!(update.focus, focused);
    }

    /// Trek: the editor inside a text field has the keyboard and no node: the field is told as
    /// focused. Focus with no node anywhere else stays with the window.
    #[test]
    fn a_text_fields_editor_gives_it_the_focus() {
        for (role, focused) in [
            (Role::MultilineTextInput, NodeId(1)),
            (Role::SearchInput, NodeId(1)),
            (Role::Group, ROOT_NODE_ID),
        ] {
            let mut a11y = new_a11y();
            assert!(a11y.nodes.push(NodeId(1), accesskit::Node::new(role)));
            assert!(a11y.nodes.push(NodeId(2), test_node()));
            a11y.set_focusable(NodeId(3), FocusId::default());
            a11y.set_focus(NodeId(3));
            a11y.nodes.pop();
            a11y.nodes.pop();
            assert_eq!(a11y.nodes.finalize().focus, focused, "{role:?}");
        }
    }

    /// Trek: a dialog is named by its first words, not by the button before them; a name of its
    /// own stands.
    #[test]
    fn a_dialog_is_named_by_its_first_words() {
        for (own, expected) in [
            (None, Some("Remove project?")),
            (Some("Remove"), Some("Remove")),
        ] {
            let mut builder = new_builder();
            let mut dialog = accesskit::Node::new(Role::Dialog);
            if let Some(own) = own {
                dialog.set_label(own);
            }
            assert!(builder.push(NodeId(1), dialog));
            assert!(builder.push(NodeId(5), accesskit::Node::new(Role::Button)));
            let mut inside = accesskit::Node::new(Role::Label);
            inside.set_label("Back");
            assert!(builder.push_leaf(NodeId(6), inside));
            builder.pop();
            for (id, role, words) in [
                (2, Role::Button, "Close"),
                (3, Role::Label, "Remove project?"),
                (4, Role::Label, "Its files stay."),
            ] {
                let mut node = accesskit::Node::new(role);
                node.set_label(words);
                assert!(builder.push_leaf(NodeId(id), node));
            }
            builder.pop();
            let update = builder.finalize();
            let (_, node) = update
                .nodes
                .iter()
                .find(|(id, _)| *id == NodeId(1))
                .unwrap();
            assert_eq!(node.label(), expected);
        }
    }

    /// Trek: what a live region holds as its value is its name too, which is what Windows and
    /// Linux announce; other nodes keep their value to themselves.
    #[test]
    fn a_live_region_is_named_by_its_words() {
        let mut builder = new_builder();
        let polite = Some(accesskit::Live::Polite);
        for (id, role, live) in [
            (1, Role::Label, polite),
            (2, Role::Status, None),
            (3, Role::Label, None),
        ] {
            let mut node = accesskit::Node::new(role);
            if let Some(live) = live {
                node.set_live(live);
            }
            node.set_value("Claude Code finished");
            assert!(builder.push(NodeId(id), node));
            builder.pop();
        }
        let update = builder.finalize();
        let label = |id| {
            let (_, node) = update.nodes.iter().find(|(n, _)| *n == NodeId(id)).unwrap();
            node.label().map(str::to_owned)
        };
        assert_eq!(label(1).as_deref(), Some("Claude Code finished"));
        assert_eq!(label(2).as_deref(), Some("Claude Code finished"));
        assert_eq!(label(3), None);
    }

    #[test]
    fn focus_is_ancestor_excludes_self_and_non_ancestors() {
        let mut builder = new_builder();
        let container = NodeId(1);
        let item = NodeId(2);

        assert!(builder.push(container, test_node()));
        builder.set_focus(container);

        // With the focused container itself on top, it is not its own (strict)
        // ancestor, so the gate is false.
        assert!(!builder.focus_is_ancestor_of_current());

        assert!(builder.push(item, test_node()));
        // Now the focused container is a strict ancestor of the item on top.
        assert!(builder.focus_is_ancestor_of_current());

        builder.pop();
        builder.pop();
    }

    // The double-claim guard panics only in debug builds; in release it falls
    // back to last-wins with a warning.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "active descendant claimed by multiple nodes")
    )]
    fn multiple_active_descendant_claims_panic_in_debug() {
        let mut builder = new_builder();
        builder.set_active_descendant(NodeId(1));
        builder.set_active_descendant(NodeId(2));
    }

    // Trek: setting focus twice in one frame (two elements tracking one focus
    // handle) keeps the last, in every build.
    #[test]
    fn setting_focus_twice_keeps_the_last() {
        let mut builder = new_builder();
        assert!(builder.push(NodeId(1), test_node()));
        builder.set_focus(NodeId(1));
        builder.pop();
        assert!(builder.push(NodeId(2), test_node()));
        builder.set_focus(NodeId(2));
        builder.pop();
        assert_eq!(builder.finalize().focus, NodeId(2));
    }

    // Focusing a node that was never registered as focusable is a bug: panic in
    // debug, warn in release.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "was not registered with set_focusable")
    )]
    fn set_focus_without_set_focusable() {
        let mut a11y = new_a11y();
        let node = NodeId(1);
        assert!(a11y.nodes.push(node, test_node()));
        // set_focusable was never called for `node`.
        a11y.set_focus(node);
    }

    // The focused node cannot also be its own active descendant: panic in
    // debug, warn in release.
    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "on the focused node"))]
    fn set_active_descendant_on_focused_node() {
        let mut a11y = new_a11y();
        let node = NodeId(1);
        assert!(a11y.nodes.push(node, test_node()));
        a11y.set_focusable(node, FocusId::default());
        a11y.set_focus(node);
        a11y.set_active_descendant(node);
    }

    // Two sibling children of a focused container both claim the active
    // descendant (both pass the focus gate). The second claim is a bug: panic
    // in debug, last-wins + warn in release.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "active descendant claimed by multiple nodes")
    )]
    fn two_siblings_claiming_active_descendant() {
        let mut a11y = new_a11y();
        let container = NodeId(1);
        let first = NodeId(2);
        let second = NodeId(3);

        assert!(a11y.nodes.push(container, test_node()));
        a11y.set_focusable(container, FocusId::default());
        a11y.set_focus(container);

        assert!(a11y.nodes.push(first, test_node()));
        a11y.set_active_descendant(first);
        a11y.nodes.pop(); // first

        assert!(a11y.nodes.push(second, test_node()));
        a11y.set_active_descendant(second);
        a11y.nodes.pop(); // second

        a11y.nodes.pop(); // container
    }

    // Node A is focused; node C (a child of the unfocused node B) claims the
    // active descendant. The final tree must still report A as focused.
    #[test]
    fn active_descendant_in_unfocused_subtree_keeps_real_focus() {
        let mut a11y = new_a11y();
        let a = NodeId(1);
        let b = NodeId(2);
        let c = NodeId(3);

        assert!(a11y.nodes.push(a, test_node()));
        a11y.set_focusable(a, FocusId::default());
        a11y.set_focus(a);
        a11y.nodes.pop(); // a

        assert!(a11y.nodes.push(b, test_node()));
        assert!(a11y.nodes.push(c, test_node()));
        a11y.set_active_descendant(c);
        a11y.nodes.pop(); // c
        a11y.nodes.pop(); // b

        let update = a11y.end_frame(Default::default());
        assert_eq!(update.focus, a);
    }
}
