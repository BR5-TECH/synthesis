//! RNB-FR-STUB: a menu that no window shows. The items keep their own state, so
//! this is the layer of `muda` for a system with no menu, and the functions that
//! take a GTK type.

#[path = "../noop/mod.rs"]
mod noop;
pub(crate) use noop::*;

use crate::{dpi::Position, MenuItemKind};

impl PlatformMenu {
    pub(crate) fn destroy(&mut self, _: &[MenuItemKind]) {}

    pub(crate) fn init_for_gtk_window<W, C>(
        &mut self,
        _: &[MenuItemKind],
        _: &W,
        _: Option<&C>,
    ) -> crate::Result<()> {
        Ok(())
    }

    pub(crate) fn remove_for_gtk_window<W>(
        &mut self,
        _: &[MenuItemKind],
        _: &W,
    ) -> crate::Result<()> {
        Ok(())
    }

    pub(crate) fn hide_for_gtk_window<W>(&mut self, _: &W) -> crate::Result<()> {
        Ok(())
    }

    pub(crate) fn show_for_gtk_window<W>(&self, _: &W) -> crate::Result<()> {
        Ok(())
    }

    pub(crate) fn is_visible_on_gtk_window<W>(&self, _: &W) -> bool {
        false
    }

    pub(crate) fn gtk_menubar_for_gtk_window<W>(&self, _: &W) -> Option<gtk::MenuBar> {
        None
    }

    pub(crate) fn show_context_menu_for_gtk_window(
        &mut self,
        _: &[MenuItemKind],
        _: &gtk::Window,
        _: Option<Position>,
    ) -> bool {
        false
    }

    pub(crate) fn gtk_context_menu(&mut self, _: &[MenuItemKind]) -> gtk::Menu {
        unreachable!("no window exists")
    }
}

impl PlatformMenuItem {
    pub(crate) fn destroy(&mut self, _: &[MenuItemKind]) {}

    pub(crate) fn show_context_menu_for_gtk_window(
        &mut self,
        _: &[MenuItemKind],
        _: &gtk::Window,
        _: Option<Position>,
    ) -> bool {
        false
    }

    pub(crate) fn gtk_context_menu(&mut self, _: &[MenuItemKind]) -> gtk::Menu {
        unreachable!("no window exists")
    }
}
