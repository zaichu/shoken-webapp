use leptos::prelude::*;
use rust_decimal::prelude::ToPrimitive;
use send_wrapper::SendWrapper;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

#[cfg(test)]
mod tests;

pub fn tab_position<T: PartialEq>(all: &[T], current: &T) -> usize {
    all.iter().position(|item| item == current).unwrap_or(0)
}

pub fn url_tab_index_in(path: &str, values: &[&str]) -> Option<usize> {
    let value = crate::urls::tab_query_value(path, "tab")?;
    values.iter().position(|valid| *valid == value)
}

pub fn url_tab_index(values: &[&str]) -> Option<usize> {
    #[cfg(target_arch = "wasm32")]
    let path = crate::app::current_location();
    #[cfg(not(target_arch = "wasm32"))]
    let path = String::new();
    url_tab_index_in(&path, values)
}

pub fn next_tab_index(count: usize, current: usize, key: &str) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        "ArrowRight" => Some((current + 1) % count),
        "ArrowLeft" => Some((current + count - 1) % count),
        "Home" => Some(0),
        "End" => Some(count - 1),
        _ => None,
    }
}

pub fn focus_tab_by_id(id: &str) {
    let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
    else {
        return;
    };
    if let Some(element) = element.dyn_ref::<web_sys::HtmlElement>() {
        crate::ui::focus::focus_without_scroll(element);
    }
}

/// タブ切り替えの矢印キー用。パネルごと描き変わる配置では、切り替え直後は
/// 旧パネルのボタンしか無いため、次の描画を待ってから新ボタンを探す
pub fn focus_tab_by_id_after_paint(id: String) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let restore = Closure::once(Box::new(move || focus_tab_by_id(&id)) as Box<dyn FnOnce()>);
    let _ = window.request_animation_frame(restore.as_ref().unchecked_ref());
    restore.forget();
}

/// 横スワイプでタブを切り替える判定のしきい値。縦スクロールとの区別と端末差を吸収するため少し余裕を持つ
pub const SWIPE_MIN_DISTANCE_PX: f64 = 60.0;
pub const SWIPE_AXIS_RATIO: f64 = 2.0;
pub const SWIPE_EDGE_GUARD_PX: f64 = 20.0;
/// 指に追従し始める移動量。小さめにして指への吸着感を出す
pub const SWIPE_LOCK_PX: f64 = 10.0;
/// 離したときに切り替わる移動量の割合(面の幅に対する比)
pub const SWIPE_COMMIT_FRACTION: f64 = 0.5;
/// 速い払いとみなす速度(px/ms)。最後の数フレームから求める
pub const SWIPE_FLING_PX_PER_MS: f64 = 0.5;
/// 端のタブでそれ以上進めないときの抵抗の掛け方
pub const SWIPE_RUBBER_FACTOR: f64 = 0.35;
pub const SWIPE_RUBBER_MAX_PX: f64 = 96.0;
/// 離したあと隣へ吸い付く・元へ戻る動きの長さ(ms)
pub const SWIPE_SETTLE_MS: f64 = 250.0;
/// 動きの終わりの合図が来なくても受付を再開するまでの余裕(ms)
pub const SWIPE_SETTLE_GUARD_EXTRA_MS: f64 = 150.0;
/// 動きの終わりの合図が来なくても再開するまでの時間(ms)。動きの長さより少し長い
pub const SWIPE_SETTLE_GUARD_MS: f64 = SWIPE_SETTLE_MS + SWIPE_SETTLE_GUARD_EXTRA_MS;
/// 速度の計算に使う直近の時間幅(ms)
pub const SWIPE_VELOCITY_WINDOW_MS: f64 = 100.0;
const MOBILE_MAX_WIDTH_PX: f64 = 1024.0;

/// 動いている間の入力無視が必要か。動きを減らす設定では動きが無いため今のまま受け付ける
pub const fn swipe_should_ignore_input(settling: bool, reduced_motion: bool) -> bool {
    settling && !reduced_motion
}

/// 新しい接触の開始を無視するか。動いている間のタップ・新しいスワイプと2本目の指を無視する
pub const fn swipe_should_ignore_touchstart(
    settling: bool,
    reduced_motion: bool,
    touch_count: usize,
) -> bool {
    if reduced_motion {
        return false;
    }
    settling || touch_count > 1
}

/// スワイプの向き。左へ払うと次のタブ、右へ払うと前のタブに進む
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDirection {
    Prev,
    Next,
}

/// 横の移動が縦の2倍以上かつ約60px以上あるときだけ向きを返す。縦スクロールは無視する
pub fn swipe_step(dx: f64, dy: f64) -> Option<SwipeDirection> {
    if dx.abs() < SWIPE_MIN_DISTANCE_PX {
        return None;
    }
    if dx.abs() < SWIPE_AXIS_RATIO * dy.abs() {
        return None;
    }
    if dx < 0.0 {
        Some(SwipeDirection::Next)
    } else {
        Some(SwipeDirection::Prev)
    }
}

/// スワイプ先のタブ位置。端のタブではそれ以上動かず `None` を返す(キー操作の循環とは別扱い)
pub fn next_swipe_index(count: usize, current: usize, dx: f64, dy: f64) -> Option<usize> {
    let step = swipe_step(dx, dy)?;
    match step {
        SwipeDirection::Next if current + 1 < count => Some(current + 1),
        SwipeDirection::Prev if current > 0 => Some(current - 1),
        _ => None,
    }
}

/// 最後の数フレームの移動から速度(px/ms)を求める。符号は移動方向を表す
pub fn swipe_velocity(samples: &[(f64, f64)]) -> f64 {
    if samples.len() < 2 {
        return 0.0;
    }
    let (last_time, last_x) = samples[samples.len() - 1];
    let cutoff = last_time - SWIPE_VELOCITY_WINDOW_MS;
    let (first_time, first_x) = samples
        .iter()
        .copied()
        .find(|(time, _)| *time >= cutoff)
        .unwrap_or((last_time, last_x));
    let elapsed = last_time - first_time;
    if elapsed <= 0.0 {
        0.0
    } else {
        (last_x - first_x) / elapsed
    }
}

/// 進む先に隣のタブがあるか。端のタブでは外向きに進めない
pub fn swipe_can_advance(count: usize, current: usize, dx: f64) -> bool {
    if count == 0 {
        return false;
    }
    (dx < 0.0 && current + 1 < count) || (dx > 0.0 && current > 0)
}

/// 追従を始めてよい接触か。切り替わらない接触(開閉ボタン起点・端末端・ダイアログ中)では面も動かさない
pub fn swipe_lock_allowed(
    suppressed: bool,
    dialog_open: bool,
    start_x: f64,
    viewport: Option<f64>,
) -> bool {
    if suppressed || dialog_open {
        return false;
    }
    viewport.is_some_and(|width| !is_edge_start(start_x, width))
}

/// スライドの中で指の動きを面の動きに変える。端では抵抗をつけて少しだけ伸びる
pub fn clamp_drag_offset(dx: f64, count: usize, current: usize, width: f64) -> f64 {
    if dx == 0.0 || count == 0 || width <= 0.0 {
        return 0.0;
    }
    if swipe_can_advance(count, current, dx) {
        dx.clamp(-width, width)
    } else {
        (dx * SWIPE_RUBBER_FACTOR).clamp(-SWIPE_RUBBER_MAX_PX, SWIPE_RUBBER_MAX_PX)
    }
}

/// 離したときの行き先。面の幅の約半分以上か速い払いなら隣へ、足りなければ `None`(元へ戻る)
pub fn swipe_commit_index(
    count: usize,
    current: usize,
    dx: f64,
    dy: f64,
    width: f64,
    velocity: f64,
) -> Option<usize> {
    if count == 0 || width <= 0.0 || dx == 0.0 {
        return None;
    }
    if dx.abs() < SWIPE_AXIS_RATIO * dy.abs() {
        return None;
    }
    let flung = velocity.abs() >= SWIPE_FLING_PX_PER_MS && velocity.signum() == dx.signum();
    let far_enough = dx.abs() >= width * SWIPE_COMMIT_FRACTION;
    if !flung && !far_enough {
        return None;
    }
    if dx < 0.0 {
        (current + 1 < count).then_some(current + 1)
    } else {
        current.checked_sub(1)
    }
}

/// 指に追従する下線(ink)を実測のタブ位置へ置く。タブ行の padding や gap があっても
/// 選択中の下線(`.page-tab-list::after`)とずれないよう、左端と幅を隣との間で補間する
pub fn place_ink(list: &web_sys::HtmlElement, current: usize, progress: f64) {
    let Some(ink) = list
        .query_selector(".tab-swipe-ink")
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let tabs = list.query_selector_all(".page-tab").map_or_default(|all| {
        (0..all.length())
            .filter_map(|index| all.item(index))
            .filter_map(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            .collect::<Vec<_>>()
    });
    if tabs.is_empty() {
        return;
    }
    let current = current.min(tabs.len() - 1);
    let neighbor = if progress > 0.0 {
        (current + 1).min(tabs.len() - 1)
    } else if progress < 0.0 {
        current.saturating_sub(1)
    } else {
        current
    };
    let rate = progress.abs().clamp(0.0, 1.0);
    let rect_of = |tab: &web_sys::HtmlElement| {
        let rect = tab.get_bounding_client_rect();
        (rect.x(), rect.width())
    };
    let (from_x, from_width) = rect_of(&tabs[current]);
    let (to_x, to_width) = rect_of(&tabs[neighbor]);
    if from_width <= 0.0 || to_width <= 0.0 {
        return;
    }
    let list_x = list.get_bounding_client_rect().x();
    let left = from_x + (to_x - from_x) * rate - list_x;
    let width = from_width + (to_width - from_width) * rate;
    let _ = ink.style().set_property("left", &format!("{left}px"));
    let _ = ink.style().set_property("width", &format!("{width}px"));
}

/// タブ番号方向の進み具合。左スワイプ(指は負)を正(次へ)で表す
pub fn swipe_progress(drag: f64, width: f64) -> f64 {
    if width <= 0.0 {
        0.0
    } else {
        (-drag / width).clamp(-1.0, 1.0)
    }
}

/// 確定後に面が止まる位置。離した側の外へ流すため指の移動とは逆符号になる
pub fn swipe_settle_offset(current: usize, target: usize, width: f64) -> f64 {
    (current.to_f64().unwrap_or(f64::MAX) - target.to_f64().unwrap_or(f64::MAX)) * width
}

/// 画面の左右の端から始めた接触か。ブラウザの戻る操作とぶつかるため無視する
pub fn is_edge_start(client_x: f64, viewport_width: f64) -> bool {
    client_x < SWIPE_EDGE_GUARD_PX || client_x > viewport_width - SWIPE_EDGE_GUARD_PX
}

/// ダイアログの内側や開閉ボタンの上から始めた接触か。操作中のタブ切り替えを防ぐ
pub fn swipe_start_suppressed(target: &web_sys::EventTarget) -> bool {
    let Some(element) = target.dyn_ref::<web_sys::Element>() else {
        return false;
    };
    element
        .closest("[role=\"dialog\"], button[aria-expanded]")
        .ok()
        .flatten()
        .is_some()
}

fn viewport_width() -> Option<f64> {
    web_sys::window()
        .and_then(|window| window.inner_width().ok())
        .and_then(|width| width.as_f64())
}

/// ダイアログが開いている間は切り替えない
pub fn has_open_dialog() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector("[role=\"dialog\"]").ok().flatten())
        .is_some()
}

fn is_mobile_width() -> bool {
    viewport_width().is_some_and(|width| width < MOBILE_MAX_WIDTH_PX)
}

pub fn prefers_reduced_motion() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|query| query.matches())
}

/// スワイプ中の共有状態。面の追従と下線の滑りを同じ値で動かす
#[derive(Clone, Copy)]
pub struct SwipeMotion {
    pub progress: RwSignal<f64>,
    pub dragging: RwSignal<bool>,
    pub settling: RwSignal<bool>,
}

impl SwipeMotion {
    pub fn new() -> Self {
        Self {
            progress: RwSignal::new(0.0),
            dragging: RwSignal::new(false),
            settling: RwSignal::new(false),
        }
    }
}

impl Default for SwipeMotion {
    fn default() -> Self {
        Self::new()
    }
}

pub fn tab_swipe<T, C>(
    all: &'static [T],
    active: Signal<T>,
    on_pick: Callback<T>,
    criteria: impl Fn() -> C + Send + Sync + 'static,
) -> (SwipeMotion, Signal<usize>, Callback<usize>)
where
    T: Copy + PartialEq + Send + Sync + 'static,
    C: Clone + PartialEq + Send + Sync + 'static,
{
    let motion = SwipeMotion::new();
    let current = Signal::derive(move || tab_position(all, &active.get()));
    let list = Memo::new(move |_| (current.get(), criteria()));
    let positions = StoredValue::new(vec![None::<(C, i32)>; all.len()]);
    Effect::watch(
        move || list.get(),
        move |(index, criteria), _, _| {
            let top = positions.write_value()[*index]
                .take()
                .filter(|(saved, _)| saved == criteria)
                .map_or(0, |(_, top)| top);
            queue_microtask(move || {
                if !positions.is_disposed()
                    && let Some(main) = crate::app::main_content()
                {
                    main.set_scroll_top(top);
                }
            });
        },
        false,
    );
    let on_select = Callback::new(move |next: usize| {
        if let Some(item) = all.get(next) {
            let (index, criteria) = list.get_untracked();
            if index != next
                && let Some(main) = crate::app::main_content()
            {
                positions.write_value()[index] = Some((criteria, main.scroll_top()));
            }
            on_pick.run(*item);
        }
    });
    (motion, current, on_select)
}

#[derive(Default)]
struct SwipeSettle {
    from: f64,
    to: f64,
    target: usize,
    started: f64,
}

/// 指の動きをどちらの向きの操作として受けたか
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SwipeAxis {
    #[default]
    Undecided,
    Horizontal,
    Vertical,
}

#[derive(Default)]
struct SwipeGesture {
    start_x: f64,
    start_y: f64,
    suppressed: bool,
    axis: SwipeAxis,
    reduced: bool,
    width: f64,
    latest_dx: f64,
    latest_dy: f64,
    samples: Vec<(f64, f64)>,
    frame: Option<i32>,
    settle: Option<SwipeSettle>,
}

fn slide_elements(track: &web_sys::HtmlDivElement) -> Vec<web_sys::HtmlElement> {
    let Ok(list) = track.query_selector_all(".tab-swipe-slide") else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|index| list.item(index))
        .filter_map(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

fn slide_position(element: &web_sys::HtmlElement) -> f64 {
    element
        .get_attribute("data-index")
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn place_slides(track: &web_sys::HtmlDivElement, current: usize, drag: f64, width: f64) {
    for element in slide_elements(track) {
        let base = (slide_position(&element) - current.to_f64().unwrap_or(f64::MAX)) * width;
        let offset = base + drag;
        let _ = element
            .style()
            .set_property("transform", &format!("translateX({offset}px)"));
    }
}

fn clear_slides(track: &web_sys::HtmlDivElement) {
    for element in slide_elements(track) {
        let _ = element.style().remove_property("transform");
    }
}

enum TickAction {
    None,
    Apply { drag: f64, again: bool },
    Finish { target: usize },
}

/// 1つの面のスワイプを受け持ち、指の状態から面・下線・選択中のタブを動かす
#[derive(Clone)]
struct SwipeController {
    gesture: Rc<RefCell<SwipeGesture>>,
    mounted: Arc<AtomicBool>,
    track: NodeRef<leptos::html::Div>,
    count: Signal<usize>,
    current: Signal<usize>,
    on_select: Callback<usize>,
    motion: SwipeMotion,
}

impl SwipeController {
    fn new(
        track: NodeRef<leptos::html::Div>,
        count: Signal<usize>,
        current: Signal<usize>,
        on_select: Callback<usize>,
        motion: SwipeMotion,
    ) -> Self {
        let mounted = Arc::new(AtomicBool::new(true));
        on_cleanup({
            let mounted = mounted.clone();
            move || mounted.store(false, Ordering::Relaxed)
        });
        Self {
            gesture: Rc::default(),
            mounted,
            track,
            count,
            current,
            on_select,
            motion,
        }
    }

    fn touch_start(&self, event: &web_sys::TouchEvent) {
        if swipe_should_ignore_touchstart(
            self.motion.settling.get_untracked(),
            prefers_reduced_motion(),
            event.touches().length() as usize,
        ) {
            return;
        }
        self.cancel_frame();
        self.reset_view();
        *self.gesture.borrow_mut() = SwipeGesture {
            reduced: prefers_reduced_motion(),
            ..SwipeGesture::default()
        };
        let Some(touch) = event.touches().get(0) else {
            return;
        };
        let suppressed = event
            .target()
            .is_some_and(|target| swipe_start_suppressed(&target));
        let mut gesture = self.gesture.borrow_mut();
        gesture.start_x = f64::from(touch.client_x());
        gesture.start_y = f64::from(touch.client_y());
        gesture.suppressed = suppressed;
    }

    fn touch_move(&self, event: &web_sys::TouchEvent) {
        if !is_mobile_width() {
            return;
        }
        if self.gesture.borrow().settle.is_some() {
            return;
        }
        if event.touches().length() > 1 {
            return;
        }
        let Some(touch) = event.touches().get(0) else {
            return;
        };
        let x = f64::from(touch.client_x());
        let y = f64::from(touch.client_y());
        let mut gesture = self.gesture.borrow_mut();
        if gesture.reduced {
            return;
        }
        let dx = x - gesture.start_x;
        let dy = y - gesture.start_y;
        if gesture.axis == SwipeAxis::Undecided {
            self.decide_axis(&mut gesture, dx, dy);
        }
        if gesture.axis != SwipeAxis::Horizontal {
            return;
        }
        gesture.latest_dx = dx;
        gesture.latest_dy = dy;
        gesture.samples.push((event.time_stamp(), x));
        if gesture.samples.len() > 8 {
            gesture.samples.remove(0);
        }
        drop(gesture);
        self.request_frame();
    }

    fn decide_axis(&self, gesture: &mut SwipeGesture, dx: f64, dy: f64) {
        if dx.abs() < SWIPE_AXIS_RATIO * dy.abs() {
            if dy.abs() >= SWIPE_LOCK_PX {
                gesture.axis = SwipeAxis::Vertical;
            }
            return;
        }
        if dx.abs() < SWIPE_LOCK_PX {
            return;
        }
        if !swipe_lock_allowed(
            gesture.suppressed,
            has_open_dialog(),
            gesture.start_x,
            viewport_width(),
        ) {
            gesture.axis = SwipeAxis::Vertical;
            return;
        }
        gesture.width = self.track_width();
        if gesture.width <= 0.0 {
            gesture.axis = SwipeAxis::Vertical;
            return;
        }
        gesture.axis = SwipeAxis::Horizontal;
        self.motion.dragging.set(true);
        self.motion.settling.set(true);
    }

    fn touch_end(&self, event: &web_sys::TouchEvent, cancelled: bool) {
        if self.gesture.borrow().settle.is_some() {
            return;
        }
        self.cancel_frame();
        let (locked, start_x, suppressed, width, latest, samples) = {
            let mut gesture = self.gesture.borrow_mut();
            let state = (
                gesture.axis == SwipeAxis::Horizontal,
                gesture.start_x,
                gesture.suppressed,
                gesture.width,
                (gesture.latest_dx, gesture.latest_dy),
                std::mem::take(&mut gesture.samples),
            );
            gesture.axis = SwipeAxis::Undecided;
            state
        };
        if cancelled
            || suppressed
            || has_open_dialog()
            || !is_mobile_width()
            || viewport_width().is_none_or(|viewport| is_edge_start(start_x, viewport))
        {
            self.reset_view();
            return;
        }
        let count = self.count.get_untracked();
        let current = self.current.get_untracked();
        let (mut dx, mut dy) = latest;
        if let Some(touch) = event.changed_touches().get(0) {
            dx = f64::from(touch.client_x()) - start_x;
            dy = f64::from(touch.client_y()) - self.gesture.borrow().start_y;
        }
        if self.gesture.borrow().reduced {
            self.reset_view();
            if let Some(next) = next_swipe_index(count, current, dx, dy) {
                self.on_select.run(next);
            }
            return;
        }
        let (width, from) = if locked {
            (width, clamp_drag_offset(dx, count, current, width))
        } else {
            (self.track_width(), 0.0)
        };
        let velocity = swipe_velocity(&samples);
        let target = swipe_commit_index(count, current, dx, dy, width, velocity).unwrap_or(current);
        self.settle(SwipeSettle {
            from,
            to: swipe_settle_offset(current, target, width),
            target,
            started: js_sys::Date::now(),
        });
    }

    fn settle(&self, settle: SwipeSettle) {
        if settle.from == 0.0 && settle.to == 0.0 {
            self.reset_view();
            return;
        }
        self.gesture.borrow_mut().settle = Some(settle);
        self.motion.settling.set(true);
        self.arm_settle_guard();
        self.request_frame();
    }

    fn arm_settle_guard(&self) {
        let controller = self.clone();
        gloo_timers::callback::Timeout::new(
            SWIPE_SETTLE_GUARD_MS.to_u32().unwrap_or(u32::MAX),
            move || controller.finish_stalled_settle(),
        )
        .forget();
    }

    fn finish_stalled_settle(&self) {
        if !self.mounted.load(Ordering::Relaxed) || !self.motion.settling.get_untracked() {
            return;
        }
        let Some(settle) = self.gesture.borrow_mut().settle.take() else {
            return;
        };
        self.cancel_frame();
        self.gesture.borrow_mut().axis = SwipeAxis::Undecided;
        self.reset_view();
        self.select(settle.target);
    }

    fn request_frame(&self) {
        if self.gesture.borrow().frame.is_some() {
            return;
        }
        let Some(window) = web_sys::window() else {
            return;
        };
        let controller = self.clone();
        let tick = Closure::once(move || controller.tick());
        let id = window
            .request_animation_frame(tick.as_ref().unchecked_ref())
            .ok();
        self.gesture.borrow_mut().frame = id;
        tick.forget();
    }

    fn cancel_frame(&self) {
        let mut gesture = self.gesture.borrow_mut();
        if let Some(id) = gesture.frame.take()
            && let Some(window) = web_sys::window()
        {
            let _ = window.cancel_animation_frame(id);
        }
        gesture.settle = None;
    }

    fn tick(&self) {
        self.gesture.borrow_mut().frame = None;
        if !self.mounted.load(Ordering::Relaxed) {
            return;
        }
        match self.next_action() {
            TickAction::None => {}
            TickAction::Apply { drag, again } => {
                if let Some(track) = self.track.get() {
                    let width = self.gesture.borrow().width;
                    place_slides(&track, self.current.get_untracked(), drag, width);
                    self.motion.progress.set(swipe_progress(drag, width));
                }
                if again {
                    self.request_frame();
                }
            }
            TickAction::Finish { target } => {
                self.reset_view();
                self.gesture.borrow_mut().axis = SwipeAxis::Undecided;
                self.select(target);
            }
        }
    }

    fn next_action(&self) -> TickAction {
        let mut gesture = self.gesture.borrow_mut();
        if let Some(settle) = gesture.settle.take() {
            let rate = ((js_sys::Date::now() - settle.started) / SWIPE_SETTLE_MS).clamp(0.0, 1.0);
            if rate >= 1.0 {
                return TickAction::Finish {
                    target: settle.target,
                };
            }
            let eased = 1.0 - (1.0 - rate).powi(3);
            let drag = settle.from + (settle.to - settle.from) * eased;
            gesture.settle = Some(settle);
            TickAction::Apply { drag, again: true }
        } else if gesture.axis == SwipeAxis::Horizontal {
            TickAction::Apply {
                drag: clamp_drag_offset(
                    gesture.latest_dx,
                    self.count.get_untracked(),
                    self.current.get_untracked(),
                    gesture.width,
                ),
                again: false,
            }
        } else {
            TickAction::None
        }
    }

    fn reset_view(&self) {
        if let Some(track) = self.track.get() {
            clear_slides(&track);
        }
        self.motion.progress.set(0.0);
        self.motion.dragging.set(false);
        self.motion.settling.set(false);
    }

    fn select(&self, target: usize) {
        if target != self.current.get_untracked() {
            self.on_select.run(target);
        }
    }

    fn track_width(&self) -> f64 {
        self.track
            .get()
            .map_or(0.0, |track| f64::from(track.client_width()))
    }
}

/// 面が滑っている間のクリックを、中の部品へ届く前に止める
fn block_clicks_while_settling(area: NodeRef<leptos::html::Div>, settling: RwSignal<bool>) {
    Effect::new(move || {
        let Some(element) = area.get() else {
            return;
        };
        let guard = SendWrapper::new(Closure::wrap(Box::new(move |event: web_sys::MouseEvent| {
            if event.detail() == 0 {
                return;
            }
            if settling.get_untracked() {
                event.prevent_default();
                event.stop_propagation();
            }
        }) as Box<dyn FnMut(_)>));
        let _ = element.add_event_listener_with_callback_and_bool(
            "click",
            guard.as_ref().unchecked_ref(),
            true,
        );
        let pair = SendWrapper::new((element, guard));
        on_cleanup(move || {
            let (target, guard) = &*pair;
            let _ = target.remove_event_listener_with_callback_and_bool(
                "click",
                guard.as_ref().unchecked_ref(),
                true,
            );
        });
    });
}

/// タブ1枚分の器。表示中のものだけ描き、指で引いている間だけ隣を足す
#[component]
pub fn SwipeSlide(
    index: usize,
    #[prop(into)] current: Signal<usize>,
    motion: SwipeMotion,
    children: ChildrenFn,
) -> impl IntoView {
    let mounted = Memo::new(move |_| {
        let value = current.get();
        index == value || (motion.dragging.get() && value.abs_diff(index) == 1)
    });
    view! {
        {move || {
            mounted.get().then(|| view! {
                <div
                    class="tab-swipe-slide"
                    data-index=index.to_string()
                    data-active=move || (current.get() == index).to_string()
                >
                    {children()}
                </div>
            })
        }}
    }
}

/// 下線タブの中身を包む器。スマホ幅で横スワイプだけ拾い、縦スクロール・端からの接触・
/// ダイアログや開閉ボタンの操作中は切り替えない。PC幅では何もしない。
/// 帯(`tabs`)は面の外に1つだけ置き、集計から一覧までを1枚の面として滑らせる
#[component]
pub fn SwipeArea(
    #[prop(into)] testid: String,
    #[prop(into)] count: Signal<usize>,
    #[prop(into)] current: Signal<usize>,
    on_select: Callback<usize>,
    motion: SwipeMotion,
    tabs: Children,
    #[prop(optional)] tabs_on_desktop: bool,
    children: Children,
) -> impl IntoView {
    let track = NodeRef::<leptos::html::Div>::new();
    let area = NodeRef::<leptos::html::Div>::new();
    let controller = SwipeController::new(track, count, current, on_select, motion);
    block_clicks_while_settling(area, motion.settling);
    let on_touchstart = {
        let controller = controller.clone();
        move |event: web_sys::TouchEvent| controller.touch_start(&event)
    };
    let on_touchmove = {
        let controller = controller.clone();
        move |event: web_sys::TouchEvent| controller.touch_move(&event)
    };
    let on_touchend = {
        let controller = controller.clone();
        move |event: web_sys::TouchEvent| controller.touch_end(&event, false)
    };
    let on_touchcancel = move |event: web_sys::TouchEvent| controller.touch_end(&event, true);
    view! {
        <div
            class="content-gutter tab-swipe-area flex-1 min-h-0 lg:flex-none"
            data-testid=testid
            data-settling=move || motion.settling.get().to_string()
            node_ref=area
            on:touchstart=on_touchstart
            on:touchmove=on_touchmove
            on:touchend=on_touchend
            on:touchcancel=on_touchcancel
        >
            <div class=if tabs_on_desktop { "tab-swipe-tabs" } else { "tab-swipe-tabs lg:hidden" }>
                {tabs()}
            </div>
            <div class="tab-swipe-track" node_ref=track>
                {children()}
            </div>
        </div>
    }
}
