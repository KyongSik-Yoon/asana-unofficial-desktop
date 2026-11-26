//! 기준 위젯 바로 아래(공간이 모자라면 위)에 뜨는 상호작용 오버레이. 바깥을 누르면 on_dismiss.
//! 웹 Asana 의 날짜·담당자 선택 팝오버에 쓴다.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::mouse;
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

pub struct Popover<'a, Message> {
    base: Element<'a, Message>,
    popup: Element<'a, Message>,
    open: bool,
    on_dismiss: Option<Message>,
    gap: f32,
    keep_open_on_anchor: bool,
}

pub fn popover<'a, Message: 'a>(
    base: impl Into<Element<'a, Message>>,
    popup: Option<Element<'a, Message>>,
    on_dismiss: Message,
) -> Popover<'a, Message> {
    let open = popup.is_some();
    Popover {
        base: base.into(),
        popup: popup.unwrap_or_else(|| iced::widget::space().into()),
        open,
        on_dismiss: Some(on_dismiss),
        gap: 4.0,
        keep_open_on_anchor: false,
    }
}

impl<'a, Message> Popover<'a, Message> {
    /// 기준 위젯(입력 칸 등)을 클릭할 때는 팝오버를 닫지 않고 클릭 이벤트를 그대로 통과시킨다.
    pub fn keep_open_on_anchor(mut self) -> Self {
        self.keep_open_on_anchor = true;
        self
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, iced::Theme, iced::Renderer> for Popover<'a, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.base), Tree::new(&self.popup)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.base.as_widget(), self.popup.as_widget()]);
    }

    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.base.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.base.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.base.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.base.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.base.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.base.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let mut children = tree.children.iter_mut();
        let base_tree = children.next().unwrap();
        let popup_tree = children.next().unwrap();
        let base = self.base.as_widget_mut().overlay(base_tree, layout, renderer, viewport, translation);
        let popup = if self.open {
            Some(overlay::Element::new(Box::new(PopOverlay {
                anchor: layout.bounds() + translation,
                content: &mut self.popup,
                tree: popup_tree,
                on_dismiss: self.on_dismiss.clone(),
                gap: self.gap,
                keep_open_on_anchor: self.keep_open_on_anchor,
            })))
        } else {
            None
        };
        if base.is_some() || popup.is_some() {
            Some(overlay::Group::with_children(base.into_iter().chain(popup).collect()).overlay())
        } else {
            None
        }
    }
}

impl<'a, Message: Clone + 'a> From<Popover<'a, Message>> for Element<'a, Message> {
    fn from(p: Popover<'a, Message>) -> Self {
        Element::new(p)
    }
}

struct PopOverlay<'a, 'b, Message> {
    anchor: Rectangle,
    content: &'b mut Element<'a, Message>,
    tree: &'b mut Tree,
    on_dismiss: Option<Message>,
    gap: f32,
    keep_open_on_anchor: bool,
}

impl<Message: Clone> overlay::Overlay<Message, iced::Theme, iced::Renderer> for PopOverlay<'_, '_, Message> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, bounds);
        let node = self.content.as_widget_mut().layout(self.tree, renderer, &limits);
        let size = node.size();
        let below = self.anchor.y + self.anchor.height + self.gap;
        let y = if below + size.height > bounds.height { (self.anchor.y - size.height - self.gap).max(0.0) } else { below };
        let x = self.anchor.x.min((bounds.width - size.width).max(0.0));
        node.move_to(Point::new(x, y))
    }

    fn draw(&self, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        self.content.as_widget().draw(self.tree, renderer, theme, style, layout, cursor, &layout.bounds());
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        self.content.as_widget_mut().update(self.tree, event, layout, cursor, renderer, clipboard, shell, &layout.bounds());
        // 안쪽 드롭다운 위를 누르면 cursor 가 Unavailable 로 온다 — 그때는 닫지 않는다
        // 입력 칸(anchor) 위를 누르는 경우도 keep_open_on_anchor 면 닫지 않고 클릭을 입력 칸으로 통과시킨다
        if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event
            && cursor.position().is_some()
            && !cursor.is_over(layout.bounds())
            && !(self.keep_open_on_anchor && cursor.is_over(self.anchor))
            && let Some(m) = self.on_dismiss.clone()
        {
            shell.publish(m);
            shell.capture_event();
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        self.content.as_widget_mut().operate(self.tree, layout, renderer, operation);
    }

    /// 팝오버 안의 팝오버(웹 정렬·그룹 패널 안의 드롭다운)
    fn overlay<'c>(&'c mut self, layout: Layout<'c>, renderer: &iced::Renderer) -> Option<overlay::Element<'c, Message, iced::Theme, iced::Renderer>> {
        let bounds = layout.bounds();
        self.content.as_widget_mut().overlay(self.tree, layout, renderer, &bounds, Vector::ZERO)
    }
}

/// 우클릭한 지점에 메뉴를 띄우는 영역(웹 작업 행 우클릭 메뉴)
pub struct ContextArea<'a, Message> {
    base: Element<'a, Message>,
    menu: Element<'a, Message>,
    open: bool,
    on_open: Message,
    on_dismiss: Message,
}

pub fn context_area<'a, Message: 'a>(
    base: impl Into<Element<'a, Message>>,
    menu: Option<Element<'a, Message>>,
    on_open: Message,
    on_dismiss: Message,
) -> ContextArea<'a, Message> {
    let open = menu.is_some();
    ContextArea { base: base.into(), menu: menu.unwrap_or_else(|| iced::widget::space().into()), open, on_open, on_dismiss }
}

#[derive(Default)]
struct ContextState {
    at: Point,
}

impl<'a, Message: Clone + 'a> Widget<Message, iced::Theme, iced::Renderer> for ContextArea<'a, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<ContextState>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(ContextState::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.base), Tree::new(&self.menu)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.base.as_widget(), self.menu.as_widget()]);
    }
    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.base.as_widget().size_hint()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.base.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.base.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) = event
            && let Some(p) = cursor.position_over(layout.bounds())
        {
            tree.state.downcast_mut::<ContextState>().at = p;
            shell.publish(self.on_open.clone());
            shell.capture_event();
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.base.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.base.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        self.base.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let at = tree.state.downcast_ref::<ContextState>().at;
        let mut children = tree.children.iter_mut();
        let base_tree = children.next().unwrap();
        let menu_tree = children.next().unwrap();
        let base = self.base.as_widget_mut().overlay(base_tree, layout, renderer, viewport, translation);
        let menu = if self.open {
            Some(overlay::Element::new(Box::new(PopOverlay {
                anchor: Rectangle { x: at.x + translation.x, y: at.y + translation.y, width: 0.0, height: 0.0 },
                content: &mut self.menu,
                tree: menu_tree,
                on_dismiss: Some(self.on_dismiss.clone()),
                gap: 2.0,
                keep_open_on_anchor: false,
            })))
        } else {
            None
        };
        if base.is_some() || menu.is_some() {
            Some(overlay::Group::with_children(base.into_iter().chain(menu).collect()).overlay())
        } else {
            None
        }
    }
}

impl<'a, Message: Clone + 'a> From<ContextArea<'a, Message>> for Element<'a, Message> {
    fn from(c: ContextArea<'a, Message>) -> Self {
        Element::new(c)
    }
}
