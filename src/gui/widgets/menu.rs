use std::rc::Rc;

use iced::alignment::Vertical;
use iced::keyboard::Key;
use iced::keyboard::key::Named;
use iced::widget::{button, column, container, mouse_area, opaque, pin, row, space, stack, text};
use iced::{Border, Color, Element, Length, Padding, Point, Size};

use super::{elide, icon, icon_button, mono, scroll, shadow_menu, text_width, MEDIUM, SANS};
use crate::gui::theme::{dim, radius, size, Colors};

pub struct MenuItem<M> {
    pub label: String,
    pub hint: String,
    pub destructive: bool,
    pub enabled: bool,
    pub selected: bool,
    pub swatch: Option<Color>,
    pub toggle: Option<bool>,
    pub submenu: Option<Vec<MenuEntry<M>>>,
    pub trash: Option<(String, M)>,
    pub on: Option<M>,
}

impl<M> MenuItem<M> {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            hint: String::new(),
            destructive: false,
            enabled: true,
            selected: false,
            swatch: None,
            toggle: None,
            submenu: None,
            trash: None,
            on: None,
        }
    }
    pub fn on(mut self, message: M) -> Self {
        self.on = Some(message);
        self
    }
    pub fn trash(mut self, tooltip: impl Into<String>, message: M) -> Self {
        self.trash = Some((tooltip.into(), message));
        self
    }
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn swatch(mut self, color: Color) -> Self {
        self.swatch = Some(color);
        self
    }
    pub fn toggle(mut self, checked: bool) -> Self {
        self.toggle = Some(checked);
        self
    }
    pub fn submenu(mut self, entries: Vec<MenuEntry<M>>) -> Self {
        self.submenu = Some(entries);
        self
    }
    pub fn entry(self) -> MenuEntry<M> {
        MenuEntry::Item(self)
    }
}

pub enum MenuEntry<M> {
    Item(MenuItem<M>),
    Separator,
}

impl<M> MenuEntry<M> {
    fn height(&self) -> f32 {
        match self {
            MenuEntry::Item(_) => dim::MENU_ITEM_HEIGHT,
            MenuEntry::Separator => 13.0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuState {
    pub position: Point,
    pub path: Vec<usize>,
}

impl MenuState {
    pub fn at(position: Point) -> Self {
        Self {
            position,
            path: Vec::new(),
        }
    }

    pub fn key<M: Clone>(&mut self, key: &Key, entries: &[MenuEntry<M>]) -> MenuKey<M> {
        let Key::Named(named) = key else {
            return MenuKey::Consumed;
        };
        let parents = self.path.len().saturating_sub(1);
        let Some(level) = level_at(entries, &self.path[..parents]) else {
            self.path.clear();
            return MenuKey::Consumed;
        };
        let current = self.path.last().copied();
        match named {
            Named::Escape => {
                let inside = current.is_some_and(|i| submenu_of(level, i).is_some());
                if self.path.len() > 1 || inside {
                    self.path.pop();
                    MenuKey::Consumed
                } else {
                    MenuKey::Dismiss
                }
            }
            Named::ArrowDown | Named::ArrowUp => {
                if let Some(next) = step(level, current, *named == Named::ArrowDown) {
                    self.path.truncate(parents);
                    self.path.push(next);
                }
                MenuKey::Consumed
            }
            Named::ArrowLeft => {
                if self.path.len() > 1 {
                    self.path.pop();
                }
                MenuKey::Consumed
            }
            Named::ArrowRight | Named::Enter | Named::Space => {
                let Some(index) = current else {
                    return MenuKey::Consumed;
                };
                if let Some(children) = submenu_of(level, index) {
                    if let Some(first) = step(children, None, true) {
                        self.path.push(first);
                    }
                    return MenuKey::Consumed;
                }
                match level.get(index) {
                    Some(MenuEntry::Item(item)) if item.enabled && *named != Named::ArrowRight => {
                        item.on.clone().map_or(MenuKey::Consumed, MenuKey::Pick)
                    }
                    _ => MenuKey::Consumed,
                }
            }
            _ => MenuKey::Consumed,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuKey<M> {
    Consumed,
    Dismiss,
    Pick(M),
}

fn submenu_of<M>(entries: &[MenuEntry<M>], index: usize) -> Option<&[MenuEntry<M>]> {
    match entries.get(index) {
        Some(MenuEntry::Item(item)) if item.enabled => item.submenu.as_deref(),
        _ => None,
    }
}

fn level_at<'e, M>(entries: &'e [MenuEntry<M>], path: &[usize]) -> Option<&'e [MenuEntry<M>]> {
    path.iter().try_fold(entries, |level, &index| submenu_of(level, index))
}

fn step<M>(entries: &[MenuEntry<M>], from: Option<usize>, down: bool) -> Option<usize> {
    let count = entries.len();
    if count == 0 {
        return None;
    }
    let mut index = from.unwrap_or(if down { count - 1 } else { 0 });
    for _ in 0..count {
        index = if down { (index + 1) % count } else { (index + count - 1) % count };
        if matches!(&entries[index], MenuEntry::Item(item) if item.enabled) {
            return Some(index);
        }
    }
    None
}

const PAD: f32 = 6.0;
const OVERLAP: f32 = 6.0;

pub fn menu_size<M>(entries: &[MenuEntry<M>], width: f32) -> Size {
    Size::new(width, PAD * 2.0 + entries.iter().map(|e| e.height()).sum::<f32>())
}

fn fitted(size: Size, window: Size) -> Size {
    Size::new(size.width, size.height.min(window.height))
}

fn place(position: Point, panel: Size, window: Size) -> Point {
    let x = if position.x + panel.width > window.width {
        (window.width - panel.width).max(0.0)
    } else {
        position.x
    };
    let y = if position.y + panel.height > window.height {
        (window.height - panel.height).max(0.0)
    } else {
        position.y
    };
    Point::new(x, y)
}

type PathFn<'a, M> = Rc<dyn Fn(Vec<usize>) -> M + 'a>;
type PickFn<'a, M> = Rc<dyn Fn(M) -> M + 'a>;

fn label_room<M>(item: &MenuItem<M>, width: f32) -> f32 {
    let mut used = 20.0;
    if item.swatch.is_some() {
        used += 18.0;
    }
    if item.selected {
        used += 22.0;
    }
    if !item.hint.is_empty() {
        used += 8.0 + text_width(&item.hint, mono(MEDIUM), size::BADGE);
    }
    if item.toggle.is_some() {
        used += 40.0;
    }
    if item.submenu.is_some() {
        used += 20.0;
    }
    if item.trash.is_some() {
        used += 2.0 + dim::COMPACT_BUTTON_HEIGHT;
    }
    (width - used - 1.0).max(0.0)
}

fn item_row<'a, M: Clone + 'a>(
    c: Colors,
    item: &MenuItem<M>,
    open: bool,
    width: f32,
    press: Option<M>,
    pick: &PickFn<'a, M>,
) -> Element<'a, M> {
    let fg = if !item.enabled {
        c.text_disabled
    } else if item.destructive {
        c.text_destructive
    } else {
        c.text_primary
    };
    let mut line = row![].spacing(8).align_y(Vertical::Center);
    if let Some(swatch) = item.swatch {
        line = line.push(
            container(space())
                .width(10)
                .height(10)
                .style(move |_| container::Style {
                    background: Some(swatch.into()),
                    border: Border {
                        radius: 5.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        );
    }
    line = line.push(
        text(elide(&item.label, SANS, size::BODY, label_room(item, width)))
            .size(size::BODY)
            .font(SANS)
            .color(fg)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill),
    );
    if item.selected {
        line = line.push(icon("check", 14.0, c.text_primary));
    }
    if !item.hint.is_empty() {
        line = line.push(
            text(item.hint.clone())
                .size(size::BADGE)
                .font(mono(MEDIUM))
                .color(c.text_muted),
        );
    }
    if let Some(checked) = item.toggle {
        let track = if checked { c.accent } else { c.switch_track_off };
        let knob = if checked { c.text_on_accent } else { c.switch_knob_off };
        let alpha = if item.enabled { 1.0 } else { 0.5 };
        let dot = container(space())
            .width(14)
            .height(14)
            .style(move |_| container::Style {
                background: Some(Color { a: alpha, ..knob }.into()),
                border: Border {
                    radius: 7.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
        let knob_row = if checked {
            row![space::horizontal(), dot]
        } else {
            row![dot, space::horizontal()]
        };
        line = line.push(
            container(knob_row)
                .width(32)
                .height(18)
                .padding(2)
                .style(move |_| container::Style {
                    background: Some(Color { a: alpha, ..track }.into()),
                    border: Border {
                        radius: 9.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        );
    }
    if item.submenu.is_some() {
        line = line.push(icon(
            "chevronRight",
            12.0,
            if item.enabled { c.text_icon } else { c.text_disabled },
        ));
    }
    let mut right = 10.0;
    if let Some((tooltip, message)) = &item.trash {
        right = 4.0;
        line = line.push(
            icon_button(c, "trash")
                .compact()
                .icon_size(14.0)
                .destructive()
                .tooltip(tooltip.clone())
                .on_press(pick(message.clone())),
        );
    }
    let enabled = item.enabled;
    button(
        container(line)
            .padding(Padding { top: 0.0, bottom: 0.0, left: 10.0, right })
            .center_y(dim::MENU_ITEM_HEIGHT)
            .width(Length::Fill),
    )
    .padding(0)
    .width(Length::Fill)
    .on_press_maybe(press)
    .style(move |_, status| {
        let hot = open || matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if hot && enabled {
                Some(c.menu_hover.into())
            } else {
                None
            },
            text_color: fg,
            border: Border {
                radius: radius::SMALL.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn panel<'a, M: Clone + 'a>(
    c: Colors,
    entries: &[MenuEntry<M>],
    prefix: &[usize],
    open: Option<usize>,
    size: Size,
    on_path: &PathFn<'a, M>,
    pick: &PickFn<'a, M>,
) -> Element<'a, M> {
    let mut list = column![].width(Length::Fill);
    for (i, entry) in entries.iter().enumerate() {
        match entry {
            MenuEntry::Separator => {
                list = list.push(
                    container(
                        container(space())
                            .width(Length::Fill)
                            .height(1)
                            .style(move |_| container::Style {
                                background: Some(c.menu_separator.into()),
                                ..container::Style::default()
                            }),
                    )
                    .padding(Padding::from([6.0, 4.0])),
                );
            }
            MenuEntry::Item(item) => {
                let mut here = prefix.to_vec();
                let has_sub = item.submenu.is_some();
                if has_sub {
                    here.push(i);
                }
                let enter = on_path(here.clone());
                let press = if !item.enabled {
                    None
                } else if has_sub {
                    Some(on_path(here))
                } else {
                    item.on.clone().map(|m| pick(m))
                };
                let row = item_row(c, item, open == Some(i), size.width - PAD * 2.0, press, pick);
                list = list.push(mouse_area(row).on_enter(enter));
            }
        }
    }
    let natural = menu_size(entries, size.width).height;
    let body: Element<'a, M> = if natural > size.height {
        scroll(c, list).height(size.height - PAD * 2.0).into()
    } else {
        list.into()
    };
    container(body)
        .padding(PAD)
        .width(size.width)
        .style(move |_| container::Style {
            background: Some(c.bg_menu.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::CARD.into(),
            },
            shadow: shadow_menu(c),
            text_color: Some(c.text_primary),
            ..container::Style::default()
        })
        .into()
}

#[allow(clippy::too_many_arguments)]
pub fn menu_overlay<'a, M: Clone + 'a>(
    c: Colors,
    entries: &[MenuEntry<M>],
    state: &MenuState,
    window: Size,
    width: f32,
    on_path: impl Fn(Vec<usize>) -> M + 'a,
    on_dismiss: M,
    pick: impl Fn(M) -> M + 'a,
) -> Element<'a, M> {
    let on_path: PathFn<'a, M> = Rc::new(on_path);
    let pick: PickFn<'a, M> = Rc::new(pick);
    let mut layers = stack![mouse_area(space().width(Length::Fill).height(Length::Fill))
        .on_press(on_dismiss.clone())
        .on_right_press(on_dismiss)];
    let mut level = entries;
    let mut prefix: Vec<usize> = Vec::new();
    let mut extent = fitted(menu_size(level, width), window);
    let mut origin = place(state.position, extent, window);
    let mut depth = 0;
    loop {
        let open = state.path.get(depth).copied();
        layers = layers.push(
            pin(opaque(panel(c, level, &prefix, open, extent, &on_path, &pick)))
                .x(origin.x)
                .y(origin.y),
        );
        let Some(index) = open else { break };
        let Some(MenuEntry::Item(MenuItem {
            submenu: Some(children),
            ..
        })) = level.get(index)
        else {
            break;
        };
        let offset: f32 = level[..index].iter().map(|e| e.height()).sum();
        let sub = fitted(menu_size(children, width), window);
        let mut x = origin.x + width - OVERLAP;
        if x + sub.width > window.width {
            x = (origin.x - sub.width + OVERLAP).max(0.0);
        }
        let mut y = origin.y + offset;
        if y + sub.height > window.height {
            y = (window.height - sub.height).max(0.0);
        }
        origin = Point::new(x, y);
        extent = sub;
        prefix.push(index);
        level = children;
        depth += 1;
    }
    layers.width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::{mouse, window, Event};
    use iced_runtime::user_interface::{Cache, UserInterface};

    use super::*;

    const WINDOW: Size = Size::new(260.0, 200.0);

    fn software() -> iced::Renderer {
        let mut future = pin!(iced::Renderer::new(SANS, 16.0.into(), Some("tiny-skia")));
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(Some(renderer)) => renderer,
            _ => panic!("the software renderer could not start"),
        }
    }

    fn visit(row: usize, click: bool) -> (Vec<bool>, Vec<i32>) {
        let c = Colors::resolve("zest", true);
        let entries = vec![
            MenuItem::new("plain").on(1).entry(),
            MenuItem::new("off").enabled(false).on(2).entry(),
            MenuItem::new("switch").toggle(true).on(3).entry(),
            MenuItem::new("delete").destructive().on(4).entry(),
        ];
        let row_y = |i: usize| PAD + dim::MENU_ITEM_HEIGHT * (i as f32 + 0.5);
        let mut renderer = software();
        let state = MenuState::at(Point::ORIGIN);
        let menu = menu_overlay(c, &entries, &state, WINDOW, 220.0, |_| 0, -1, |m| m);
        let mut ui = UserInterface::build(menu, WINDOW, Cache::new(), &mut renderer);
        let at = Point::new(60.0, row_y(row));
        let cursor = mouse::Cursor::Available(at);
        let mut events = vec![Event::Mouse(mouse::Event::CursorMoved { position: at })];
        if click {
            events.push(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
            events.push(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)));
        }
        events.push(Event::Window(window::Event::RedrawRequested(std::time::Instant::now())));
        let mut messages = Vec::new();
        let _ = ui.update(&events, cursor, &mut renderer, &mut clipboard::Null, &mut messages);
        ui.draw(&mut renderer, &iced::Theme::Dark, &Style { text_color: c.text_primary }, cursor);
        let rgba = renderer.screenshot(Size::new(260, 200), 1.0, Color::BLACK);
        let pixel = |y: f32| {
            let i = (y as usize * 260 + 150) * 4;
            rgba[i..i + 3].to_vec()
        };
        let plain = pixel(PAD + dim::MENU_ITEM_HEIGHT * 4.0 + 2.0);
        ((0..4).map(|i| pixel(row_y(i)) != plain).collect(), messages.into_iter().filter(|m| *m != 0).collect())
    }

    #[test]
    fn the_row_under_the_mouse_lights_up_and_can_be_clicked() {
        assert_eq!(visit(0, true), (vec![true, false, false, false], vec![1]));
        assert_eq!(visit(1, true), (vec![false; 4], vec![]));
        assert_eq!(visit(2, true), (vec![false, false, true, false], vec![3]));
        assert_eq!(visit(3, false), (vec![false, false, false, true], vec![]));
    }

    #[test]
    fn arrow_keys_walk_the_menu_and_its_submenus() {
        let entries = vec![
            MenuItem::new("off").enabled(false).on(0).entry(),
            MenuItem::new("a").on(1).entry(),
            MenuEntry::Separator,
            MenuItem::new("sub")
                .submenu(vec![MenuItem::new("b").on(2).entry()])
                .entry(),
        ];
        let mut state = MenuState::default();
        let press = |state: &mut MenuState, named| state.key(&Key::Named(named), &entries);
        press(&mut state, Named::ArrowDown);
        assert_eq!(state.path, vec![1]);
        assert_eq!(press(&mut state, Named::Enter), MenuKey::Pick(1));
        press(&mut state, Named::ArrowDown);
        assert_eq!(state.path, vec![3]);
        press(&mut state, Named::ArrowRight);
        assert_eq!(state.path, vec![3, 0]);
        assert_eq!(press(&mut state, Named::Enter), MenuKey::Pick(2));
        press(&mut state, Named::ArrowLeft);
        assert_eq!(state.path, vec![3]);
        press(&mut state, Named::ArrowDown);
        assert_eq!(state.path, vec![1]);
        assert_eq!(press(&mut state, Named::Escape), MenuKey::Dismiss);
    }

    #[test]
    fn a_menu_taller_than_the_window_is_cut_to_fit() {
        let window = Size::new(400.0, 300.0);
        let size = fitted(Size::new(220.0, 650.0), window);
        assert_eq!(size.height, 300.0);
        assert_eq!(place(Point::new(10.0, 50.0), size, window).y, 0.0);
    }

    #[test]
    fn menus_stay_inside_the_window() {
        let window = Size::new(400.0, 300.0);
        let p = place(Point::new(390.0, 290.0), Size::new(220.0, 100.0), window);
        assert_eq!(p, Point::new(180.0, 200.0));
        let entries: Vec<MenuEntry<()>> = vec![MenuItem::new("a").entry(), MenuEntry::Separator];
        assert_eq!(menu_size(&entries, 220.0).height, 12.0 + 32.0 + 13.0);
    }
}
