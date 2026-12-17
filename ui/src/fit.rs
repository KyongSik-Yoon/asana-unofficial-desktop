//! 폭에 맞는 배치를 고르는 위젯. 넓은 것부터 좁은 것 순서로 받은 후보를 실제 글꼴로 재서,
//! 잘리지 않고 들어가는 첫 후보만 그린다(다 안 들어가면 마지막 후보).
//! iced `row` 는 자리가 모자라면 뒤쪽 자식을 남은 폭으로 눌러 글자를 자르므로, 폭이 변하는 머리글·툴바에 쓴다.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::mouse;
use iced::{Element, Event, Length, Rectangle, Size, Vector};

///
/// 상태 트리는 후보마다 둘이다: 앞쪽 n 개는 그리기·이벤트용, 뒤쪽 n 개는 폭 재기 전용.
/// 하나로 같이 쓰면 배치할 때마다 글자 문단의 크기가 바뀌고(`Arc::make_mut`), 이미 그려 달라고 넘긴
/// 약한 참조가 끊겨 글자가 화면에서 사라진다.
pub struct Fit<'a, Message> {
    variants: Vec<Element<'a, Message>>,
}

/// `variants` 는 넓은 것부터. 비어 있으면 안 된다.
pub fn fit<'a, Message: 'a>(variants: Vec<Element<'a, Message>>) -> Fit<'a, Message> {
    debug_assert!(!variants.is_empty());
    Fit { variants }
}

/// 폭 제한 없이, 채움(Fill) 빈칸은 0 으로 접어 "원래 폭"을 재는 한계
fn natural_limits(max_height: f32) -> layout::Limits {
    layout::Limits::with_compression(Size::ZERO, Size::new(f32::INFINITY, max_height), Size::new(true, true))
}

#[cfg(test)]
fn test_renderer() -> iced::Renderer {
    use iced::advanced::renderer::Headless;
    iced_test::futures::futures::executor::block_on(<iced::Renderer as Headless>::new(iced::Font::DEFAULT, iced::Pixels(14.0), None)).expect("renderer")
}

/// 테스트용: 눌리지 않고 그리는 데 필요한 폭
#[cfg(test)]
pub fn natural_width<Message>(mut el: Element<'_, Message>) -> f32 {
    let mut tree = Tree::new(&el);
    el.as_widget_mut().layout(&mut tree, &test_renderer(), &natural_limits(1000.0)).size().width
}

#[derive(Default)]
struct Chosen(usize);

fn chosen(tree: &Tree) -> usize {
    tree.state.downcast_ref::<Chosen>().0
}

impl<'a, Message: 'a> Widget<Message, iced::Theme, iced::Renderer> for Fit<'a, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Chosen>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(Chosen::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.variants.iter().chain(&self.variants).map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let both: Vec<&Element<'a, Message>> = self.variants.iter().chain(&self.variants).collect();
        tree.diff_children(&both);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let max = limits.max();
        let natural = natural_limits(max.height);
        let n = self.variants.len();
        let last = n - 1;
        let pick = (0..last)
            .find(|&i| self.variants[i].as_widget_mut().layout(&mut tree.children[n + i], renderer, &natural).size().width <= max.width + 0.5)
            .unwrap_or(last);
        tree.state.downcast_mut::<Chosen>().0 = pick;
        let node = self.variants[pick].as_widget_mut().layout(&mut tree.children[pick], renderer, limits);
        layout::Node::with_children(node.size(), vec![node])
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
        let i = chosen(tree);
        let inner = layout.children().next().unwrap();
        self.variants[i].as_widget_mut().update(&mut tree.children[i], event, inner, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let i = chosen(tree);
        self.variants[i].as_widget().mouse_interaction(&tree.children[i], layout.children().next().unwrap(), cursor, viewport, renderer)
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
        let i = chosen(tree);
        self.variants[i].as_widget().draw(&tree.children[i], renderer, theme, style, layout.children().next().unwrap(), cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        let i = chosen(tree);
        let inner = layout.children().next().unwrap();
        self.variants[i].as_widget_mut().operate(&mut tree.children[i], inner, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let i = chosen(tree);
        let inner = layout.children().next().unwrap();
        self.variants[i].as_widget_mut().overlay(&mut tree.children[i], inner, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Fit<'a, Message>> for Element<'a, Message> {
    fn from(f: Fit<'a, Message>) -> Self {
        Element::new(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Paragraph = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;

    /// 다시 배치해도 그리기용 문단이 그대로여야 한다(바뀌면 렌더러가 쥔 약한 참조가 끊겨 글자가 사라진다).
    #[test]
    fn relayout_keeps_drawn_paragraph_alive() {
        let renderer = test_renderer();
        let mut el: Element<'_, ()> = fit(vec![iced::widget::text("Customize").into(), iced::widget::text("C").into()]).into();
        let mut tree = Tree::new(&el);
        let limits = layout::Limits::new(Size::ZERO, Size::new(400.0, 100.0));
        let _ = el.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let weak = tree.children[0].state.downcast_ref::<widget::text::State<Paragraph>>().raw().downgrade();
        let _ = el.as_widget_mut().layout(&mut tree, &renderer, &limits);
        assert!(weak.upgrade().is_some());
    }
}
