//! A menu that no window shows. It keeps the state of its items.
use crate::{accelerator::KeyAccelerator, dpi::Position, icon::{BadIcon, Icon, NativeIcon}, items::*,
    util::{AddOp, Counter}, IsMenuItem, MenuId, MenuItemKind, MenuItemType};
use gtk::prelude::IsA;
use std::{cell::RefCell, rc::Rc};

static COUNTER: Counter = Counter::new();
fn new_id(id: Option<MenuId>) -> MenuId { id.unwrap_or_else(|| MenuId(COUNTER.next().to_string())) }

#[derive(Debug, Clone)]
pub struct PlatformIcon;
impl PlatformIcon {
    pub fn from_rgba(_: Vec<u8>, _: u32, _: u32) -> Result<Self, BadIcon> { Ok(Self) }
}

type Children = Vec<Rc<RefCell<MenuChild>>>;
fn add(children: &mut Children, item: &dyn IsMenuItem, op: AddOp) {
    match op { AddOp::Append => children.push(item.child()), AddOp::Insert(at) => children.insert(at, item.child()) }
}
fn remove(children: &mut Children, item: &dyn IsMenuItem) -> crate::Result<()> {
    let at = children.iter().position(|c| c.borrow().id == item.id()).ok_or(crate::Error::NotAChildOfThisMenu)?;
    children.remove(at);
    Ok(())
}
fn items(children: &Children) -> Vec<MenuItemKind> { children.iter().map(|c| c.borrow().kind(c.clone())).collect() }

pub struct Menu { id: MenuId, children: Children }
impl Menu {
    pub fn new(id: Option<MenuId>) -> Self { Self { id: new_id(id), children: Vec::new() } }
    pub fn id(&self) -> &MenuId { &self.id }
    pub fn add_menu_item(&mut self, item: &dyn IsMenuItem, op: AddOp) -> crate::Result<()> { add(&mut self.children, item, op); Ok(()) }
    pub fn remove(&mut self, item: &dyn IsMenuItem) -> crate::Result<()> { remove(&mut self.children, item) }
    pub fn items(&self) -> Vec<MenuItemKind> { items(&self.children) }
    pub fn init_for_gtk_window<W, C>(&mut self, _: &W, _: Option<&C>) -> crate::Result<()> { Ok(()) }
    pub fn remove_for_gtk_window<W>(&mut self, _: &W) -> crate::Result<()> { Ok(()) }
    pub fn hide_for_gtk_window<W>(&mut self, _: &W) -> crate::Result<()> { Ok(()) }
    pub fn show_for_gtk_window<W>(&self, _: &W) -> crate::Result<()> { Ok(()) }
    pub fn is_visible_on_gtk_window<W>(&self, _: &W) -> bool { false }
    pub fn gtk_menubar_for_gtk_window<W>(&self, _: &W) -> Option<gtk::MenuBar> { None }
    pub fn show_context_menu_for_gtk_window(&mut self, _: &impl IsA<gtk::Widget>, _: Option<Position>) -> bool { false }
    pub fn gtk_context_menu(&mut self) -> gtk::Menu { unreachable!("no window exists") }
}

#[derive(Debug, Default)]
pub struct MenuChild {
    item_type: MenuItemType, text: String, enabled: bool, id: MenuId, checked: bool,
    predefined_item_type: Option<PredefinedMenuItemType>, pub children: Option<Children>,
}
impl MenuChild {
    fn make(item_type: MenuItemType, text: &str, enabled: bool, id: Option<MenuId>) -> Self {
        Self { item_type, text: text.to_string(), enabled, id: new_id(id), ..Default::default() }
    }
    pub fn new(text: &str, enabled: bool, _: Option<KeyAccelerator>, id: Option<MenuId>) -> Self { Self::make(MenuItemType::MenuItem, text, enabled, id) }
    pub fn new_submenu(text: &str, enabled: bool, id: Option<MenuId>) -> Self {
        Self { children: Some(Vec::new()), ..Self::make(MenuItemType::Submenu, text, enabled, id) }
    }
    pub(crate) fn new_predefined(kind: PredefinedMenuItemType, text: Option<String>) -> Self {
        let text = text.unwrap_or_else(|| kind.text().to_string());
        Self { predefined_item_type: Some(kind), ..Self::make(MenuItemType::Predefined, &text, true, None) }
    }
    pub fn new_check(text: &str, enabled: bool, checked: bool, _: Option<KeyAccelerator>, id: Option<MenuId>) -> Self {
        Self { checked, ..Self::make(MenuItemType::Check, text, enabled, id) }
    }
    pub fn new_icon(text: &str, enabled: bool, _: Option<Icon>, _: Option<KeyAccelerator>, id: Option<MenuId>) -> Self { Self::make(MenuItemType::Icon, text, enabled, id) }
    pub fn new_native_icon(text: &str, enabled: bool, _: Option<NativeIcon>, _: Option<KeyAccelerator>, id: Option<MenuId>) -> Self { Self::make(MenuItemType::Icon, text, enabled, id) }
    pub(crate) fn item_type(&self) -> MenuItemType { self.item_type }
    pub fn id(&self) -> &MenuId { &self.id }
    pub fn text(&self) -> String { self.text.clone() }
    pub fn set_text(&mut self, text: &str) { self.text = text.to_string() }
    pub fn is_enabled(&self) -> bool { self.enabled }
    pub fn set_enabled(&mut self, enabled: bool) { self.enabled = enabled }
    pub fn set_key_accelerator(&mut self, _: Option<KeyAccelerator>) -> crate::Result<()> { Ok(()) }
    pub fn is_checked(&self) -> bool { self.checked }
    pub fn set_checked(&mut self, checked: bool) { self.checked = checked }
    pub fn set_icon(&mut self, _: Option<Icon>) {}
    pub fn add_menu_item(&mut self, item: &dyn IsMenuItem, op: AddOp) -> crate::Result<()> { add(self.children.get_or_insert_with(Vec::new), item, op); Ok(()) }
    pub fn remove(&mut self, item: &dyn IsMenuItem) -> crate::Result<()> { remove(self.children.get_or_insert_with(Vec::new), item) }
    pub fn items(&self) -> Vec<MenuItemKind> { self.children.as_ref().map(items).unwrap_or_default() }
    pub fn show_context_menu_for_gtk_window(&mut self, _: &impl IsA<gtk::Widget>, _: Option<Position>) -> bool { false }
    pub fn gtk_context_menu(&mut self) -> gtk::Menu { unreachable!("no window exists") }
}
