//! The screen stack: push, pop, replace, the depth cap and B on the root.
use archr_player::app::{Cx, Frame};
use archr_player::nav::{Button, Hint, Nav, Screen, ScreenId, Stack, MAX_DEPTH};

/// A screen that answers A with a push, X with a replace and B with a pop.
struct Probe(ScreenId);
impl Screen for Probe {
    fn id(&self) -> ScreenId {
        self.0
    }
    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        match b {
            Button::A => Nav::Push(ScreenId::S08a),
            Button::X => Nav::Replace(ScreenId::S07b),
            Button::B => Nav::Pop,
            _ => Nav::Stay,
        }
    }
    fn draw(&mut self, _f: &mut Frame, _cx: &Cx) -> Result<(), String> {
        Ok(())
    }
    fn hints(&self) -> &'static [(Hint, &'static str)] {
        &[]
    }
    fn dirty(&self) -> bool {
        false
    }
}

fn build(id: ScreenId, _cx: &mut Cx) -> Box<dyn Screen> {
    Box::new(Probe(id))
}

#[test]
fn push_pop_returns_to_previous() {
    let mut cx = Cx::fixture(640, 480);
    let mut stack = Stack::new(Box::new(Probe(ScreenId::S07a)));
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S08a);
    assert_eq!(stack.depth(), 2);
    assert!(stack.input(Button::X, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S07b, "replace keeps the depth");
    assert_eq!(stack.depth(), 2);
    assert!(stack.input(Button::Y, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S07b, "Stay stays");
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S07a);
    assert_eq!(stack.depth(), 1);
}

#[test]
fn stack_depth_capped_at_8() {
    assert_eq!(MAX_DEPTH, 8);
    let mut cx = Cx::fixture(640, 480);
    let mut stack = Stack::new(Box::new(Probe(ScreenId::S07a)));
    for _ in 0..20 {
        assert!(stack.input(Button::A, &mut cx, &mut build));
        assert!(stack.depth() <= MAX_DEPTH);
    }
    assert_eq!(stack.depth(), MAX_DEPTH);
    // The root stays at the bottom: B seven times reaches it, the eighth exits.
    for _ in 0..MAX_DEPTH - 1 {
        assert!(stack.input(Button::B, &mut cx, &mut build));
    }
    assert_eq!(stack.top_id(), ScreenId::S07a);
    assert!(!stack.input(Button::B, &mut cx, &mut build));
}

#[test]
fn b_on_root_exits() {
    let mut cx = Cx::fixture(640, 480);
    let mut stack = Stack::new(Box::new(Probe(ScreenId::S07a)));
    assert!(!stack.input(Button::B, &mut cx, &mut build));
    // Nav::Exit from any depth exits too.
    let mut stack = Stack::new(Box::new(Probe(ScreenId::S07a)));
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert!(!stack.apply(Nav::Exit, &mut cx, &mut build));
}
