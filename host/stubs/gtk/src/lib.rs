//! The names of `gtk` that the signatures of tauri use. No value exists.
pub mod glib { pub trait IsA<T: ?Sized> {} impl<T> IsA<T> for T {} }
pub mod prelude { pub use crate::glib::IsA; }
macro_rules! empty { ($($n:ident),*) => { $(#[derive(Clone, Debug)] pub enum $n {})* } }
empty!(Widget, Container, Window, ApplicationWindow, Box, MenuBar, Menu);
macro_rules! isa { ($($a:ident => $b:ident),*) => { $(impl glib::IsA<$b> for $a {})* } }
isa!(ApplicationWindow => Window, ApplicationWindow => Container, ApplicationWindow => Widget,
     Window => Container, Window => Widget, Box => Container, Box => Widget);
impl AsRef<Window> for ApplicationWindow { fn as_ref(&self) -> &Window { match *self {} } }
