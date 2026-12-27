//! URLs on their way to the app: a queue that needs no `App`, that costs no
//! frames, and that outlives the last window. Spec M8-1, AC-8, AC-10 and
//! AC-11.

use gpui_kit::{AppContext as _, TestAppContext};
use skylog::app::UrlQueue;

use crate::follow_ui::{WATCH, look};
use crate::outside_ui::{LATER, Outside as _};
use crate::tabs_ui::{Tabs as _, log_files, tabs};
use crate::urls_ui::{NO_FILE, take_urls_from, urls};

// AC-8

#[gpui_kit::test(iterations = 5)]
async fn ac8_what_is_put_before_and_after_comes_in_its_order(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    let (_other, more) = log_files(6);
    let queue = UrlQueue::default();
    queue.put(urls(&[&more[5], &more[1]]));
    queue.put(urls(&more[4..5]));
    ui.settle();
    ui.assert_tabs(&["a.log"], 0, "nothing takes from the queue yet");
    take_urls_from(&queue, cx);
    queue.put(urls(&[&more[3], &more[2]]));
    ui.settle();
    let titles = ["a.log", "f.log", "b.log", "e.log", "d.log", "c.log"];
    ui.assert_gets_tabs(&titles, 5, "three lists").await;
}

#[gpui_kit::test]
async fn ac8_each_list_is_taken_once(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    let (_other, more) = log_files(4);
    let queue = UrlQueue::default();
    queue.put(urls(&more[1..2]));
    take_urls_from(&queue, cx);
    ui.settle();
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, "put before")
        .await;
    queue.put(urls(&more[2..3]));
    ui.settle();
    ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 2, "put after")
        .await;
    // They would come back with the next list.
    ui.click_close(2);
    ui.settle();
    ui.click_close(1);
    ui.settle();
    ui.assert_gets_tabs(&["a.log"], 0, "closed").await;
    queue.put(urls(&more[3..]));
    ui.settle();
    ui.assert_gets_tabs(&["a.log", "d.log"], 1, "one more")
        .await;
}

#[gpui_kit::test]
async fn ac8_a_clone_is_the_same_queue(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    let (_other, more) = log_files(4);
    let queue = UrlQueue::default();
    let clone = queue.clone();
    clone.put(urls(&more[1..2]));
    take_urls_from(&queue, cx);
    drop(queue);
    clone.put(urls(&more[2..3]));
    ui.settle();
    let titles = ["a.log", "b.log", "c.log", "d.log"];
    ui.assert_gets_tabs(&titles[..3], 2, "a clone").await;
    clone.clone().put(urls(&more[3..]));
    ui.settle();
    ui.assert_gets_tabs(&titles, 3, "a clone of the clone")
        .await;
}

// AC-10

#[gpui_kit::test]
async fn ac10_the_window_comes_to_rest(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    let queue = UrlQueue::default();
    take_urls_from(&queue, cx);
    ui.settle();
    let looks = look(&mut ui);
    for frame in 0..WATCH {
        ui.idle(1).await;
        assert_eq!(look(&mut ui), looks, "frame {frame}");
    }
    ui.assert_rests("it waits for URLs").await;
}

// AC-11

#[gpui_kit::test(iterations = 5)]
async fn ac11_a_put_while_the_last_window_closes_and_after_it(cx: &mut TestAppContext) {
    let (_dir, paths, ui) = tabs(1, cx).await;
    let (_other, more) = log_files(3);
    let queue = UrlQueue::default();
    take_urls_from(&queue, cx);
    // It is still on its way when the window closes.
    queue.put(urls(&more[1..2]));
    let mut app = ui.cx.clone();
    app.update_window(ui.window, |_, window, _| {
        queue.put(urls(&more[2..]));
        window.remove_window();
        queue.put(urls(&paths));
    })
    .expect("the window is open");
    let let_it_end = || {
        for _ in 0..LATER {
            std::thread::sleep(std::time::Duration::from_millis(1));
            ui.cx.run_until_parked();
        }
        let open = ui.cx.windows().contains(&ui.window);
        assert!(!open, "the window is still open");
    };
    let_it_end();
    queue.put(urls(&more));
    queue.put(vec![NO_FILE.into()]);
    queue.put(vec![]);
    let_it_end();
}
