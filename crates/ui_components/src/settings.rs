//! A small, self-contained settings widget: a top tab bar (one tab per page)
//! over a scrollable content area. Deliberately minimal — no search box, no
//! category sidebar — so the consuming app fully controls the contents.
//!
//! Hierarchy:
//!
//! ```ignore
//! Settings              <- tab bar + scrollable body, owns the active-tab state
//!   SettingPage         <- one tab
//!     SettingGroup      <- a titled card of rows
//!       SettingItem     <- label + optional description + a field control
//!         SettingField  <- the control element (switch, dropdown, …)
//! ```
//!
//! All business logic (reading/writing values, instant apply, persistence)
//! lives in the `SettingField` render closures supplied by the caller; this
//! widget only lays them out.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, point,
    prelude::FluentBuilder, px,
};
use gpui_component::{
    ActiveTheme, Sizable, StyledExt, h_flex,
    input::{Input, InputState},
    scroll::ScrollableElement,
    tab::{Tab, TabBar},
    v_flex,
};

/// Boxed render closure for a [`SettingField`].
type FieldRenderer = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// The control element rendered on the right (or below) a setting row.
///
/// The closure is invoked on every render, so it can read live state from the
/// app and wire `on_click` handlers that write back immediately.
#[derive(Clone)]
pub struct SettingField(FieldRenderer);

impl SettingField {
    /// Build a field from a render closure.
    pub fn render<E, R>(render: R) -> Self
    where
        E: IntoElement,
        R: Fn(&mut Window, &mut App) -> E + 'static,
    {
        Self(Rc::new(move |window, cx| {
            render(window, cx).into_any_element()
        }))
    }
}

/// A single setting row.
#[derive(Clone)]
pub struct SettingItem {
    label: SharedString,
    description: Option<SharedString>,
    layout: Axis,
    field: SettingField,
}

impl SettingItem {
    /// Create a row with a label and a field. Defaults to a horizontal layout
    /// (label on the left, field on the right).
    pub fn new(label: impl Into<SharedString>, field: SettingField) -> Self {
        Self {
            label: label.into(),
            description: None,
            layout: Axis::Horizontal,
            field,
        }
    }

    pub fn unlabeled(field: SettingField) -> Self {
        Self {
            label: SharedString::default(),
            description: None,
            layout: Axis::Vertical,
            field,
        }
    }

    /// Add a secondary description under the whole row.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// `Axis::Vertical` stacks the field under the label (used for the folder
    /// list); the default `Axis::Horizontal` puts it on the right.
    pub fn layout(mut self, layout: Axis) -> Self {
        self.layout = layout;
        self
    }

    fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let horizontal = self.layout == Axis::Horizontal;

        let label = div()
            .text_sm()
            .text_color(cx.theme().foreground)
            .child(self.label.clone());
        let description = self.description.clone().map(|desc| {
            div()
                .w_full()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(desc)
        });

        let field = (self.field.0)(window, cx);
        let labeled = !self.label.is_empty();
        let (head, below) = if horizontal {
            let row = div()
                .w_full()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap_3()
                .child(div().flex_1().overflow_hidden().child(label))
                .child(div().flex_shrink_0().child(field));
            (Some(row.into_any_element()), None)
        } else {
            let above = labeled || description.is_some();
            let field = div().when(above, |this| this.pt_2()).child(field);
            (labeled.then(|| label.into_any_element()), Some(field))
        };

        v_flex()
            .w_full()
            .gap_1()
            .children(head)
            .children(description)
            .children(below)
            .into_any_element()
    }
}

/// A titled card grouping related rows.
#[derive(Clone, Default)]
pub struct SettingGroup {
    title: Option<SharedString>,
    description: Option<SharedString>,
    items: Vec<SettingItem>,
    anchor: Option<SharedString>,
    separated: bool,
}

/// Whether every word of `query`, already lower case, is somewhere in `texts`.
fn matches(query: &str, texts: &[Option<&SharedString>]) -> bool {
    let haystack = texts
        .iter()
        .flatten()
        .map(|text| text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    query.split_whitespace().all(|word| haystack.contains(word))
}

/// The cards holding settings that match, each headed by where it lives.
fn search_pages(pages: &[SettingPage], query: &str) -> Vec<SettingGroup> {
    let mut found = Vec::new();
    for page in pages {
        for group in &page.groups {
            let items: Vec<SettingItem> = group
                .items
                .iter()
                .filter(|item| {
                    matches(
                        query,
                        &[
                            Some(&page.title),
                            group.title.as_ref(),
                            group.description.as_ref(),
                            Some(&item.label),
                            item.description.as_ref(),
                        ],
                    )
                })
                .cloned()
                .collect();
            if items.is_empty() {
                continue;
            }
            let title = match &group.title {
                Some(title) => format!("{} \u{203A} {title}", page.title).into(),
                None => page.title.clone(),
            };
            found.push(SettingGroup {
                title: Some(title),
                items,
                ..group.clone()
            });
        }
    }
    found
}

impl SettingGroup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn anchor(mut self, anchor: impl Into<SharedString>) -> Self {
        self.anchor = Some(anchor.into());
        self
    }

    /// Optional heading shown above the card.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn separated(mut self) -> Self {
        self.separated = true;
        self
    }

    pub fn item(mut self, item: SettingItem) -> Self {
        self.items.push(item);
        self
    }

    fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        v_flex()
            .gap_3()
            .when_some(self.title.clone(), |this, title| {
                this.child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
            })
            .child(
                v_flex()
                    .gap_4()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().group_box)
                    .when_some(self.description.clone(), |this, description| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(description),
                        )
                    })
                    .children(self.items.iter().enumerate().map(|(ix, item)| {
                        let rule = self.separated && (ix > 0 || self.description.is_some());
                        div()
                            .w_full()
                            .when(rule, |this| {
                                this.pt_4().border_t_1().border_color(cx.theme().border)
                            })
                            .child(item.render(window, cx))
                    })),
            )
            .into_any_element()
    }
}

/// A single tab's worth of settings.
#[derive(Clone)]
pub struct SettingPage {
    title: SharedString,
    groups: Vec<SettingGroup>,
}

impl SettingPage {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            groups: Vec::new(),
        }
    }

    pub fn group(mut self, group: SettingGroup) -> Self {
        self.groups.push(group);
        self
    }
}

/// Persistent state for the widget: which tab is active and the content scroll
/// position. Held via [`Window::use_keyed_state`] so it survives re-renders.
struct SettingsState {
    active: usize,
    scroll: ScrollHandle,
    request: u64,
}

/// The settings widget. Construct with [`Settings::new`], add [`Settings::pages`],
/// then render it as a child element.
#[derive(IntoElement)]
pub struct Settings {
    id: ElementId,
    pages: Vec<SettingPage>,
    initial_page: usize,
    initial_anchor: Option<SharedString>,
    request: u64,
    on_page_change: Option<PageChangeHandler>,
    sidebar: bool,
    divider: Option<usize>,
    search: Option<Entity<InputState>>,
}

type PageChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

impl Settings {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            pages: Vec::new(),
            initial_page: 0,
            initial_anchor: None,
            request: 0,
            on_page_change: None,
            sidebar: false,
            divider: None,
            search: None,
        }
    }

    /// Lists the tabs down the left side, for when there are many.
    pub fn sidebar(mut self) -> Self {
        self.sidebar = true;
        self
    }

    /// Draws a line in the sidebar above the tab at `index`.
    pub fn divider_before(mut self, index: usize) -> Self {
        self.divider = Some(index);
        self
    }

    /// A search box above the sidebar; while it has text, the matching
    /// settings from every tab are shown instead of the open one.
    pub fn search(mut self, input: Entity<InputState>) -> Self {
        self.search = Some(input);
        self
    }

    pub fn initial_page(mut self, page_ix: usize) -> Self {
        self.initial_page = page_ix;
        self
    }

    pub fn initial_anchor(mut self, anchor: Option<SharedString>) -> Self {
        self.initial_anchor = anchor;
        self
    }

    pub fn page_request(mut self, request: u64) -> Self {
        self.request = request;
        self
    }

    pub fn on_page_change(
        mut self,
        handler: impl Fn(&usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_page_change = Some(Rc::new(handler));
        self
    }

    pub fn pages(mut self, pages: impl IntoIterator<Item = SettingPage>) -> Self {
        self.pages.extend(pages);
        self
    }
}

impl RenderOnce for Settings {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state: Entity<SettingsState> =
            window.use_keyed_state(self.id.clone(), cx, |_, _| SettingsState {
                active: self.initial_page,
                scroll: ScrollHandle::new(),
                request: self.request.wrapping_sub(1),
            });
        if state.read(cx).request != self.request {
            let anchored = self.initial_anchor.as_ref().and_then(|anchor| {
                self.pages.get(self.initial_page).and_then(|page| {
                    page.groups
                        .iter()
                        .position(|group| group.anchor.as_ref() == Some(anchor))
                })
            });
            state.update(cx, |s, _| {
                s.request = self.request;
                s.active = self.initial_page;
                match anchored {
                    Some(ix) => s.scroll.scroll_to_top_of_item(ix),
                    None => s.scroll.set_offset(point(px(0.), px(0.))),
                }
            });
        }

        // Clamped for this render only. The stored `active` can't actually go out of
        // range today (fixed tab set; clicks always store a valid index), so an
        // out-of-range stored value is tolerated rather than written back.
        let active = state
            .read(cx)
            .active
            .min(self.pages.len().saturating_sub(1));
        let scroll = state.read(cx).scroll.clone();

        let tab_bar = TabBar::new("settings-tabs")
            .underline()
            .w_full()
            .flex_shrink_0()
            .px_3()
            .selected_index(active)
            .children(
                self.pages
                    .iter()
                    .map(|page| Tab::new().label(page.title.clone())),
            )
            .on_click({
                let state = state.clone();
                let on_page_change = self.on_page_change.clone();
                move |index, window, cx| {
                    let i = *index;
                    let changed = state.update(cx, |s, cx| {
                        if s.active == i {
                            return false;
                        }
                        s.active = i;
                        s.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                        true
                    });
                    if changed && let Some(handler) = &on_page_change {
                        handler(index, window, cx);
                    }
                }
            });

        let query = self
            .search
            .as_ref()
            .map(|input| input.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let searching = !query.is_empty();
        let shown = if searching {
            search_pages(&self.pages, &query)
        } else {
            self.pages
                .get(active)
                .map(|page| page.groups.clone())
                .unwrap_or_default()
        };
        let mut groups = shown
            .iter()
            .map(|g| g.render(window, cx))
            .collect::<Vec<_>>();
        if searching && groups.is_empty() {
            groups.push(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No settings match")
                    .into_any_element(),
            );
        }

        let content = // `vertical_scrollbar` is only implemented for `Div`, so it goes on
                // this plain (non-stateful) outer container; the inner stateful child
                // owns the scroll position via `track_scroll` against the same handle.
                div()
                    .flex_1()
                    .relative()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .id("settings-content")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .p_4()
                            .gap_6()
                            .children(groups),
                    )
                    .vertical_scrollbar(&scroll);

        if !self.sidebar {
            return v_flex()
                .id(self.id.clone())
                .size_full()
                .child(tab_bar)
                .child(content)
                .into_any_element();
        }

        let list = v_flex()
            .id("settings-sidebar")
            .w(px(190.))
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .p_2()
            .gap_1()
            .border_r_1()
            .border_color(cx.theme().border)
            .children(self.search.as_ref().map(|input| {
                div()
                    .flex_shrink_0()
                    .pb_1()
                    .child(Input::new(input).small().cleanable(true))
            }))
            .children(self.pages.iter().enumerate().map(|(i, page)| {
                let state = state.clone();
                let on_page_change = self.on_page_change.clone();
                let search = self.search.clone();
                div()
                    .id(("settings-side-tab", i))
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .when(self.divider == Some(i), |tab| {
                        tab.mt_2().border_t_1().border_color(cx.theme().border)
                    })
                    .rounded_md()
                    .text_sm()
                    .cursor_pointer()
                    .when(i == active && !searching, |tab| {
                        tab.bg(cx.theme().group_box).font_semibold()
                    })
                    .hover(|tab| tab.bg(cx.theme().group_box))
                    .child(page.title.clone())
                    .on_click(move |_, window, cx| {
                        if let Some(input) = &search {
                            input.update(cx, |input, cx| input.set_value("", window, cx));
                        }
                        state.update(cx, |s, cx| {
                            s.active = i;
                            s.scroll.set_offset(point(px(0.), px(0.)));
                            cx.notify();
                        });
                        if let Some(handler) = &on_page_change {
                            handler(&i, window, cx);
                        }
                    })
            }));
        h_flex()
            .id(self.id.clone())
            .size_full()
            .items_stretch()
            .child(list)
            .child(content.h_full().min_w(px(0.)))
            .into_any_element()
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn a_search_finds_settings_on_any_page() {
        let item = |label: &str| SettingItem::new(label, SettingField::render(|_, _| div()));
        let pages = [
            SettingPage::new("Appearance").group(SettingGroup::new().item(item("Font size"))),
            SettingPage::new("Scrobbling").group(
                SettingGroup::new()
                    .title("Last.fm")
                    .item(item("Love tracks")),
            ),
        ];
        let titles = |query| {
            search_pages(&pages, query)
                .iter()
                .map(|g| g.title.clone().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(titles("font"), ["Appearance"]);
        assert_eq!(titles("love last.fm"), ["Scrobbling \u{203A} Last.fm"]);
        assert!(titles("nothing").is_empty());
    }
}
