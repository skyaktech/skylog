//! The scrollbar at the bottom of the upper pane, right above the border
//! between the panes. Spec 23-3, AC-9 and AC-10.

use gpui_kit::{
    Bounds, MouseButton, Pixels, Point, TestAppContext, point, px, test::TestEventExt as _,
};

use crate::filter_ui::Ui;
use crate::split_ui::{Pane, Split as _, wide_kept};

/// Where on the scrollbar a press is.
#[derive(Clone, Copy, Debug)]
enum Spot {
    Thumb,
    Beside,
}

/// The track and the thumb at the bottom of the upper pane.
fn scrollbar(ui: &mut Ui) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let view = ui.pane(Pane::Upper);
    ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        let thumb = frame.bottom_thumb.expect("no thumb at the bottom");
        (frame.bottom_track, thumb)
    })
}

/// The middle of each row of pixels of `track`, from the top.
fn pixel_rows(track: Bounds<Pixels>) -> Vec<Pixels> {
    let height = f32::from(track.size.height).round() as usize;
    assert!(height >= 3, "the track is {height} px high");
    (0..height)
        .map(|row| track.top() + px(row as f32 + 0.5))
        .collect()
}

/// Presses at `from` and moves to `to` in two steps, with a frame after
/// each.
fn drag(ui: &mut Ui, from: Point<Pixels>, to: Point<Pixels>) {
    let middle = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
    ui.act(|window, cx| window.pointer_move(from, None, cx));
    ui.act(|window, cx| window.pointer_down(from, MouseButton::Left, cx));
    for at in [middle, to] {
        ui.act(|window, cx| window.pointer_move(at, Some(MouseButton::Left), cx));
    }
    ui.act(|window, cx| window.pointer_up(to, MouseButton::Left, cx));
    ui.settle();
}

/// Drags each row of pixels of the track up and down by 30 px.
async fn assert_border_stays(spot: Spot, cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    let before = ui.upper_height();
    let (track, _) = scrollbar(&mut ui);
    let rows = pixel_rows(track);
    // The lowest first: it is the nearest to the border.
    for (row, y) in rows.into_iter().enumerate().rev() {
        for distance in [30., -30.] {
            ui.scroll_column_in(Pane::Upper, 0);
            let (track, thumb) = scrollbar(&mut ui);
            let x = match spot {
                Spot::Thumb => thumb.center().x,
                Spot::Beside => (thumb.right() + track.right()) / 2.,
            };
            let on_thumb = (thumb.left()..thumb.right()).contains(&x);
            assert_eq!(on_thumb, matches!(spot, Spot::Thumb), "{spot:?}: {x:?}");
            drag(&mut ui, point(x, y), point(x, y + px(distance)));
            let now = ui.upper_height();
            assert!(
                (now - before).abs() <= 1.0,
                "{spot:?}, row {row} of the track, {distance} px: the upper pane is {now} px \
                 high, not {before}"
            );
        }
    }
}

#[gpui_kit::test]
async fn ac9_a_drag_from_the_thumb_leaves_the_border(cx: &mut TestAppContext) {
    assert_border_stays(Spot::Thumb, cx).await;
}

#[gpui_kit::test]
async fn ac9_a_drag_from_beside_the_thumb_leaves_the_border(cx: &mut TestAppContext) {
    assert_border_stays(Spot::Beside, cx).await;
}

#[gpui_kit::test]
async fn ac10_the_lowest_row_of_the_thumb_scrolls_as_its_middle(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    let mut dragged_from = |row: fn(Bounds<Pixels>) -> Pixels| {
        ui.scroll_column_in(Pane::Upper, 0);
        let (_, thumb) = scrollbar(&mut ui);
        let from = point(thumb.center().x, row(thumb));
        drag(&mut ui, from, from + point(px(100.), px(0.)));
        let column = ui.column_in(Pane::Upper);
        (column.column, column.offset)
    };
    let middle = dragged_from(|thumb| thumb.center().y);
    assert!(
        middle.0 > 0,
        "a drag from the middle did not scroll: {middle:?}"
    );
    let lowest = dragged_from(|thumb| thumb.bottom() - px(0.5));
    assert_eq!(lowest, middle, "a drag from the lowest row");
}
