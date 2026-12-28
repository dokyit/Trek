// Trek: the three interfaces of the accessibility bus an application calls, as atspi-proxies 0.13
// declares them. That crate is on zbus 5.

use atspi::ObjectRefOwned;
use zbus::ObjectPath;

#[zbus::proxy(
    interface = "org.a11y.Status",
    default_service = "org.a11y.Bus",
    default_path = "/org/a11y/bus"
)]
pub(crate) trait Status {
    #[zbus(property)]
    fn is_enabled(&self) -> zbus::Result<bool>;
}

#[zbus::proxy(
    interface = "org.a11y.Bus",
    default_service = "org.a11y.Bus",
    default_path = "/org/a11y/bus"
)]
pub(crate) trait Bus {
    fn get_address(&self) -> zbus::Result<String>;
}

#[zbus::proxy(
    interface = "org.a11y.atspi.Socket",
    default_service = "org.a11y.atspi.Registry",
    default_path = "/org/a11y/atspi/accessible/root"
)]
pub(crate) trait Socket {
    /// Registers the application: the name it has on the bus and the path of its root object. The
    /// answer is the registry's own root object.
    fn embed(&self, plug: &(&str, ObjectPath<'_>)) -> zbus::Result<ObjectRefOwned>;
}
