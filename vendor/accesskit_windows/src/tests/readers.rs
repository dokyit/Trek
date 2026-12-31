//! Trek: what a screen reader needs of a text field, asked for as a reader asks, through UI Automation.

use accesskit::{
    ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, Tree, TreeId, TreeUpdate,
};

use super::*;
use crate::context::Context;
use crate::node::NodeWrapper;
use crate::util::{QueuedEvent, StringBuffer};

const WINDOW: NodeId = NodeId(0);
const PLAIN: NodeId = NodeId(1);
const SECRET: NodeId = NodeId(2);
const ROW: NodeId = NodeId(3);

struct Fields;

impl ActivationHandler for Fields {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let mut root = Node::new(Role::Window);
        root.set_children(vec![PLAIN, SECRET, ROW]);
        let mut plain = Node::new(Role::TextInput);
        plain.set_label("Name");
        plain.set_value("Maple");
        let mut secret = Node::new(Role::PasswordInput);
        secret.set_label("Key");
        let mut row = Node::new(Role::ListBoxOption);
        row.set_label("Second");
        row.set_position_in_set(1);
        row.set_size_of_set(3);
        Some(TreeUpdate {
            nodes: vec![(WINDOW, root), (PLAIN, plain), (SECRET, secret), (ROW, row)],
            tree: Some(Tree::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: PLAIN,
        })
    }
}

struct NoActions;

impl ActionHandler for NoActions {
    fn do_action(&mut self, _request: ActionRequest) {}
}

fn field(s: &Scope, name: &str) -> Result<IUIAutomationElement> {
    unsafe {
        let root = s.uia.ElementFromHandle(s.window.0)?;
        let named = s
            .uia
            .CreatePropertyCondition(UIA_NamePropertyId, &name.into())?;
        root.FindFirst(TreeScope_Descendants, &named)
    }
}

/// NVDA looks an element's app up by its process. With none said it took a typed letter for one no
/// app would tell it of, and said it a second time. (Asked of the element itself: Windows fills it
/// in for whoever asks from the same process, as the tests here do.)
#[test]
fn an_element_says_whose_process_it_is_in() -> Result<()> {
    let tree = accesskit_consumer::Tree::new(Fields.request_initial_tree().unwrap(), true);
    let field = tree.state().focus_id().unwrap();
    let actions = Arc::new(ActionHandlerWrapper::new(NoActions));
    let context = Context::new(HWND::default().into(), tree, actions, false);
    let element: IRawElementProviderSimple =
        context.get_or_create_platform_node(field).into_interface();
    let said = unsafe { element.GetPropertyValue(UIA_ProcessIdPropertyId) }?;
    assert_eq!(i32::try_from(&said)?, std::process::id() as i32);
    Ok(())
}

/// Narrator says "edit" of a field with a value to ask for. A field for a secret has one, always
/// empty, as Windows' own has.
#[test]
fn a_field_for_a_secret_is_a_field_and_gives_nothing() -> Result<()> {
    scope("Readers", Fields, NoActions, |s| unsafe {
        let secret = field(s, "Key")?;
        assert_eq!(secret.CurrentControlType()?, UIA_EditControlTypeId);
        assert!(secret.CurrentIsPassword()?.as_bool());
        let value: IUIAutomationValuePattern = secret.GetCurrentPatternAs(UIA_ValuePatternId)?;
        assert_eq!(value.CurrentValue()?.to_string(), "");
        let plain: IUIAutomationValuePattern =
            field(s, "Name")?.GetCurrentPatternAs(UIA_ValuePatternId)?;
        assert_eq!(plain.CurrentValue()?.to_string(), "Maple");
        Ok(())
    })
}

/// Shown at the press of a button and hidden again, a secret isn't in the events sent of it.
#[test]
fn a_secret_that_is_shown_isnt_sent_along() {
    let with = |role, value| {
        let mut root = Node::new(Role::Window);
        root.set_children(vec![SECRET]);
        let mut field = Node::new(role);
        field.set_label("Key");
        if let Some(value) = value {
            field.set_value(value);
        }
        accesskit_consumer::Tree::new(
            TreeUpdate {
                nodes: vec![(WINDOW, root), (SECRET, field)],
                tree: Some(Tree::new(WINDOW)),
                tree_id: TreeId::ROOT,
                focus: SECRET,
            },
            true,
        )
    };
    let hidden = || with(Role::PasswordInput, None);
    let shown = |value| with(Role::TextInput, Some(value));
    for (old, new, sent) in [
        (hidden(), shown("maple"), false),
        (shown("maple"), hidden(), false),
        (shown("maple"), shown("birch"), true),
    ] {
        let actions = Arc::new(ActionHandlerWrapper::new(NoActions));
        let id = new.state().focus_id().unwrap();
        let context = Context::new(HWND::default().into(), new, actions, false);
        let element = context.get_or_create_platform_node(id).into_interface();
        let tree = context.read_tree();
        let (mut before, mut after) = (StringBuffer::acquire(), StringBuffer::acquire());
        let (was, is) = (old.state().focus().unwrap(), tree.state().focus().unwrap());
        let mut was = NodeWrapper {
            node: &was,
            string_buffer: &mut before,
        };
        let mut is = NodeWrapper {
            node: &is,
            string_buffer: &mut after,
        };
        let mut queue = vec![];
        is.enqueue_property_changes(&mut queue, &context, &element, &mut was);
        let of_value = |event: &QueuedEvent| {
            matches!(event, QueuedEvent::PropertyChanged { property_id, .. }
                if *property_id == UIA_ValueValuePropertyId)
        };
        assert_eq!(queue.iter().any(of_value), sent);
    }
}

#[test]
fn a_row_says_its_own_place_and_of_how_many() -> Result<()> {
    scope("Readers", Fields, NoActions, |s| unsafe {
        let row: IUIAutomationElement4 = field(s, "Second")?.cast()?;
        assert_eq!(
            (row.CurrentPositionInSet()?, row.CurrentSizeOfSet()?),
            (2, 3)
        );
        Ok(())
    })
}
