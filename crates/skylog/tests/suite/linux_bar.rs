//! What the tests of spec M9-2 in the modules `linux_*.rs` share: the menus as
//! a window draws them, and who draws the title bar.
//!
//! The menu bar and the title bar are those of gpui-component, and so are the
//! ids. The element `app-menu-bar` is only in the paths of others: it is not
//! among those that a test finds, and so has no bounds here.
//!
//! No test presses a mouse button in the free part of the title bar: a window
//! of a test panics on a move and on the window menu.

use gpui_kit::{
    Bounds, Decorations, ElementId, Modifiers, Pixels, Role, Tiling, Window,
    base::test_support::{ElementSnapshot, texts},
    test::{TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    filter_bar::BAR,
    main_view::{LOG_PANE, TAB_BAR},
};

use crate::filter_ui::Ui;

pub const MENU_BAR: &str = "app-menu-bar";
pub const TITLE_BAR: &str = "title-bar";
const POPUP: &str = "popup-menu";
/// The buttons of the title bar, by their ids.
pub const BUTTONS: [&str; 3] = ["minimize", "maximize", "close"];

/// The menus in the order of the row.
pub const TITLES: [&str; 7] = ["File", "Edit", "Filter", "Go", "Marks", "View", "Window"];

/// Skylog draws the title bar of a window that touches no edge of the screen.
pub const CLIENT: Decorations = Decorations::Client {
    tiling: Tiling {
        top: false,
        left: false,
        right: false,
        bottom: false,
    },
};

/// As [`CLIENT`], with a window that fills the screen: it has no shadow.
pub const CLIENT_TILED: Decorations = Decorations::Client {
    tiling: Tiling {
        top: true,
        left: true,
        right: true,
        bottom: true,
    },
};

/// An item of an open menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub checked: bool,
    pub grey: bool,
}

fn has(element: &ElementSnapshot, id: &'static str) -> bool {
    element.path().contains(&ElementId::from(id))
}

/// What is in the row of the menus, or in an open menu: its name and bounds.
#[derive(Clone, Debug)]
pub struct Title {
    pub name: String,
    pub bounds: Bounds<Pixels>,
    pub visible: bool,
    /// Whether it is in a title bar that Skylog draws.
    pub in_title_bar: bool,
}

/// The titles of all menu bars of the window, from left to right.
pub fn titles(window: &Window) -> Vec<Title> {
    let mut found: Vec<Title> = window
        .find_all("menu")
        .into_iter()
        .filter(|title| has(title, MENU_BAR))
        .map(|title| Title {
            name: title.label().unwrap_or_default().to_owned(),
            bounds: title.bounds(),
            visible: title.visible(),
            in_title_bar: has(&title, TITLE_BAR),
        })
        .collect();
    found.sort_by(|a, b| a.bounds.left().partial_cmp(&b.bounds.left()).unwrap());
    found
}

/// The bounds of what is highest in the window below the row: the bar of tabs,
/// the filter bar or the log.
#[track_caller]
pub fn below(window: &Window) -> Bounds<Pixels> {
    let parts = [TAB_BAR, BAR, LOG_PANE].into_iter();
    parts
        .filter_map(|id| window.try_find(id))
        .map(|part| part.bounds())
        .min_by(|a, b| a.top().partial_cmp(&b.top()).unwrap())
        .expect("the window has a log")
}

/// The items of the open menus, with their bounds.
fn items(window: &Window) -> Vec<(Item, Bounds<Pixels>)> {
    let mut found: Vec<_> = window
        .find_all_by_role(Role::MenuItem)
        .into_iter()
        .filter(|item| has(item, POPUP) && has(item, MENU_BAR))
        .map(|item| {
            assert!(item.visible(), "an item that is not visible: {item:?}");
            let bounds = item.bounds();
            let item = Item {
                name: item.label().unwrap_or_default().to_owned(),
                checked: item.checked() == Some(true),
                grey: item.disabled() == Some(true),
            };
            (item, bounds)
        })
        .collect();
    found.sort_by(|(_, a), (_, b)| a.top().partial_cmp(&b.top()).unwrap());
    found
}

/// The menus and the title bar of a window. None of these runs what is due but
/// where it says so, for tests with a scan.
pub trait Bar {
    fn draw_title_bar_by(&mut self, decorations: Decorations);
    /// The names of the menus that are open.
    fn open_menus(&mut self) -> Vec<String>;
    /// Clicks the title of a menu.
    fn click_title(&mut self, menu: &str);
    /// Opens a menu with a click, and gives its items.
    fn open_menu(&mut self, menu: &str) -> Vec<Item>;
    /// Clicks an item of the open menu.
    fn click_item(&mut self, item: &str);
    /// Opens a menu, clicks one of its items, and runs what is due. No menu
    /// is open then.
    fn choose_item(&mut self, menu: &str, item: &str);
    /// The item of a menu that is opened for it, and closed with Escape.
    fn look_at(&mut self, menu: &str, item: &str) -> Item;
    /// The texts of the title bar that Skylog draws, but those of the menus.
    fn title_texts(&mut self) -> Vec<(String, Bounds<Pixels>)>;
}

impl Bar for Ui {
    fn draw_title_bar_by(&mut self, decorations: Decorations) {
        self.cx
            .simulate_window_decorations_change(self.window, decorations);
    }

    fn open_menus(&mut self) -> Vec<String> {
        self.read(|window, _| {
            let menus = window.find_all(POPUP).into_iter();
            menus
                .map(|menu| menu.label().unwrap_or_default().to_owned())
                .collect()
        })
    }

    #[track_caller]
    fn click_title(&mut self, menu: &str) {
        let titles = self.read(|window, _| titles(window));
        let title = titles.iter().find(|title| title.name == menu);
        let title = title.unwrap_or_else(|| panic!("no menu {menu} in the row: {titles:?}"));
        self.click_at(title.bounds.center(), 1, Modifiers::default());
        // The menu is laid out in one frame and drawn in the next.
        self.act(|_, _| {});
    }

    #[track_caller]
    fn open_menu(&mut self, menu: &str) -> Vec<Item> {
        assert!(self.open_menus().is_empty(), "a menu is open already");
        self.click_title(menu);
        assert_eq!(self.open_menus(), [menu], "the menu that a click opens");
        let items = self.read(|window, _| items(window));
        items.into_iter().map(|(item, _)| item).collect()
    }

    #[track_caller]
    fn click_item(&mut self, item: &str) {
        let items = self.read(|window, _| items(window));
        let found = items.iter().find(|(found, _)| found.name == item);
        let (_, bounds) = found.unwrap_or_else(|| panic!("no item {item} in {items:?}"));
        self.click_at(bounds.center(), 1, Modifiers::default());
    }

    #[track_caller]
    fn choose_item(&mut self, menu: &str, item: &str) {
        self.open_menu(menu);
        self.click_item(item);
        self.settle();
        let open = self.open_menus();
        assert!(open.is_empty(), "open after a click on {item}: {open:?}");
    }

    #[track_caller]
    fn look_at(&mut self, menu: &str, item: &str) -> Item {
        let items = self.open_menu(menu);
        let found = items.iter().find(|found| found.name == item).cloned();
        self.press("escape");
        found.unwrap_or_else(|| panic!("no item {item} in {items:?}"))
    }

    fn title_texts(&mut self) -> Vec<(String, Bounds<Pixels>)> {
        let (bar, menus) = (ElementId::from(TITLE_BAR), ElementId::from(MENU_BAR));
        self.read(|window, _| {
            texts(window)
                .iter()
                .filter(|text| text.path().contains(&bar) && !text.path().contains(&menus))
                .filter(|text| text.visible())
                .map(|text| (text.text().to_owned(), text.bounds()))
                .collect()
        })
    }
}
